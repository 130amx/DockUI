//! Redes: lista con contenedores conectados, creación, eliminación, conectar/desconectar.

use std::net::IpAddr;

use bollard::models::{Ipam, IpamConfig, NetworkConnectRequest, NetworkCreateRequest, NetworkDisconnectRequest};
use bollard::query_parameters::{InspectNetworkOptions, ListNetworksOptions};
use bollard::Docker;

use crate::error::{AppError, AppResult};
use crate::models::{CreateNetworkSpec, NetworkItem, NetworkMember};

const BUILTIN: [&str; 3] = ["bridge", "host", "none"];

pub async fn list(docker: &Docker) -> AppResult<Vec<NetworkItem>> {
    let nets = docker.list_networks(None::<ListNetworksOptions>).await?;
    // La lista no incluye los contenedores: se inspecciona cada red (en paralelo).
    let inspected = futures_util::future::join_all(nets.iter().map(|n| {
        let id = n.id.clone().unwrap_or_default();
        async move { docker.inspect_network(&id, None::<InspectNetworkOptions>).await.ok() }
    }))
    .await;

    let mut items: Vec<NetworkItem> = nets
        .into_iter()
        .zip(inspected)
        .map(|(n, full)| {
            let name = n.name.clone().unwrap_or_default();
            let cfg = n.ipam.as_ref().and_then(|i| i.config.as_ref()).and_then(|c| c.first().cloned());
            let mut containers: Vec<NetworkMember> = full
                .and_then(|f| f.containers)
                .unwrap_or_default()
                .into_iter()
                .map(|(id, e)| NetworkMember {
                    id,
                    name: e.name.unwrap_or_default(),
                    ipv4: e.ipv4_address.filter(|s| !s.is_empty()),
                })
                .collect();
            containers.sort_by(|a, b| a.name.cmp(&b.name));
            NetworkItem {
                id: n.id.unwrap_or_default(),
                builtin: BUILTIN.contains(&name.as_str()),
                driver: n.driver.unwrap_or_default(),
                scope: n.scope.unwrap_or_default(),
                subnet: cfg.as_ref().and_then(|c| c.subnet.clone()),
                gateway: cfg.and_then(|c| c.gateway),
                internal: n.internal.unwrap_or(false),
                created: n.created.map(|d| d.to_string()),
                compose_project: n.labels.as_ref().and_then(|l| l.get("com.docker.compose.project").cloned()),
                containers,
                name,
            }
        })
        .collect();
    // Las propias primero; las de Docker al final.
    items.sort_by(|a, b| a.builtin.cmp(&b.builtin).then(a.name.cmp(&b.name)));
    Ok(items)
}

fn valid_cidr(s: &str) -> bool {
    match s.split_once('/') {
        Some((ip, bits)) => {
            let Ok(ip) = ip.parse::<IpAddr>() else { return false };
            let max = if ip.is_ipv4() { 32 } else { 128 };
            bits.parse::<u8>().map(|b| b <= max).unwrap_or(false)
        }
        None => false,
    }
}

pub async fn create(docker: &Docker, spec: CreateNetworkSpec) -> AppResult<String> {
    let name = spec.name.trim();
    if !crate::docker::volumes::valid_name(name) {
        return Err(AppError::InvalidInput(
            "El nombre solo puede tener letras, números, '_', '.' y '-', y debe empezar por letra o número".into(),
        ));
    }
    if BUILTIN.contains(&name) {
        return Err(AppError::InvalidInput(format!("«{name}» está reservado por Docker")));
    }
    let driver = match spec.driver.trim() {
        "" => "bridge",
        d if d.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':')) => d,
        d => return Err(AppError::InvalidInput(format!("Driver no válido: {d}"))),
    };
    let subnet = spec.subnet.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let gateway = spec.gateway.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = subnet {
        if !valid_cidr(s) {
            return Err(AppError::InvalidInput(format!("Subred no válida: {s} (ejemplo: 172.30.0.0/16)")));
        }
    }
    if let Some(g) = gateway {
        if subnet.is_none() {
            return Err(AppError::InvalidInput("Para indicar la puerta de enlace hace falta la subred".into()));
        }
        if g.parse::<IpAddr>().is_err() {
            return Err(AppError::InvalidInput(format!("Puerta de enlace no válida: {g}")));
        }
    }
    if docker.inspect_network(name, None::<InspectNetworkOptions>).await.is_ok() {
        return Err(AppError::Conflict(format!("Ya existe una red llamada {name}")));
    }
    let r = docker
        .create_network(NetworkCreateRequest {
            name: name.to_string(),
            driver: Some(driver.to_string()),
            internal: Some(spec.internal),
            attachable: Some(true),
            ipam: subnet.map(|s| Ipam {
                config: Some(vec![IpamConfig {
                    subnet: Some(s.to_string()),
                    gateway: gateway.map(str::to_string),
                    ..Default::default()
                }]),
                ..Default::default()
            }),
            ..Default::default()
        })
        .await?;
    Ok(r.id)
}

/// Elimina una red. Las de Docker no se pueden eliminar; con contenedores
/// conectados, hay que desconectarlos antes.
pub async fn remove(docker: &Docker, id: &str) -> AppResult<()> {
    let n = list(docker)
        .await?
        .into_iter()
        .find(|n| n.id == id)
        .ok_or_else(|| AppError::NotFound("La red ya no existe".into()))?;
    if n.builtin {
        return Err(AppError::InvalidInput(format!("«{}» es una red de Docker y no se puede eliminar", n.name)));
    }
    if !n.containers.is_empty() {
        let names: Vec<&str> = n.containers.iter().map(|c| c.name.as_str()).collect();
        return Err(AppError::Conflict(format!(
            "Tiene contenedores conectados: {}. Desconéctalos antes.",
            names.join(", ")
        )));
    }
    docker.remove_network(id).await?;
    Ok(())
}

pub async fn connect(docker: &Docker, network: &str, container: &str) -> AppResult<()> {
    docker
        .connect_network(network, NetworkConnectRequest { container: container.to_string(), endpoint_config: None })
        .await?;
    Ok(())
}

pub async fn disconnect(docker: &Docker, network: &str, container: &str) -> AppResult<()> {
    docker
        .disconnect_network(network, NetworkDisconnectRequest { container: container.to_string(), force: Some(false) })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_cidr() {
        assert!(valid_cidr("172.30.0.0/16"));
        assert!(valid_cidr("fd00::/64"));
        assert!(!valid_cidr("172.30.0.0"));
        assert!(!valid_cidr("172.30.0.0/33"));
        assert!(!valid_cidr("hola/16"));
    }

    /// Contra el Engine real: crear con subred, conectar un contenedor, bloquear
    /// el borrado, desconectar y eliminar.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y la imagen alpine"]
    async fn network_lifecycle_against_real_engine() {
        use crate::docker::{connection, containers};
        use crate::models::CreateContainerSpec;

        let docker = connection::connect().await.expect("Engine");
        let name = format!("dockly-net-test-{}", std::process::id());
        let spec = |subnet: Option<&str>| CreateNetworkSpec {
            name: name.clone(),
            driver: "bridge".into(),
            subnet: subnet.map(str::to_string),
            gateway: None,
            internal: false,
        };
        assert!(create(&docker, CreateNetworkSpec { subnet: Some("mal".into()), ..spec(None) }).await.is_err());
        let id = create(&docker, spec(Some("172.31.250.0/24"))).await.expect("crear");

        let cid = containers::create(
            &docker,
            CreateContainerSpec {
                image: "alpine:latest".into(),
                name: Some(format!("{name}-c")),
                ports: vec![],
                env: vec![],
                volumes: vec![],
                restart_policy: "no".into(),
                command: Some("sleep 60".into()),
                start: true,
                gpu: None,
            },
            |_| {},
        )
        .await
        .expect("contenedor");
        connect(&docker, &id, &cid).await.expect("conectar");

        let n = list(&docker).await.unwrap().into_iter().find(|n| n.id == id).expect("en la lista");
        println!("subred {:?} · miembros {:?}", n.subnet, n.containers);
        assert_eq!(n.subnet.as_deref(), Some("172.31.250.0/24"));
        assert_eq!(n.containers.len(), 1);
        assert!(n.containers[0].ipv4.as_deref().unwrap_or("").starts_with("172.31.250."));

        assert!(remove(&docker, &id).await.is_err(), "con miembros debe negarse");
        let bridge = list(&docker).await.unwrap().into_iter().find(|n| n.name == "bridge").unwrap();
        assert!(remove(&docker, &bridge.id).await.is_err(), "bridge no se elimina");

        disconnect(&docker, &id, &cid).await.expect("desconectar");
        remove(&docker, &id).await.expect("eliminar");
        containers::remove(&docker, &cid, true, true).await.unwrap();
    }
}
