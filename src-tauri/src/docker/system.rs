//! Información del Engine y resumen del dashboard.

use bollard::models::ContainerSummary;
use bollard::query_parameters::{
    ListContainersOptionsBuilder, ListImagesOptions, ListNetworksOptions, ListVolumesOptions,
};
use bollard::Docker;

use crate::error::AppResult;
use crate::models::{
    ContainerBrief, ContainerCounts, DashboardSummary, EngineInfo, ImageCounts, PortBrief,
};

const RECENT_LIMIT: usize = 6;

pub async fn engine_info(docker: &Docker) -> AppResult<EngineInfo> {
    let (version, info) = tokio::try_join!(docker.version(), docker.info())?;
    Ok(EngineInfo {
        version: version.version.unwrap_or_default(),
        api_version: version.api_version.unwrap_or_default(),
        os_type: info.os_type.unwrap_or_default(),
        arch: info.architecture.or(version.arch).unwrap_or_default(),
        kernel_version: info.kernel_version.unwrap_or_default(),
        operating_system: info.operating_system.unwrap_or_default(),
        host_name: info.name.unwrap_or_default(),
        cpus: info.ncpu.unwrap_or(0).max(0) as u32,
        memory_total: info.mem_total.unwrap_or(0).max(0) as u64,
    })
}

/// Nombre legible de un contenedor (Docker devuelve "/nombre").
pub fn container_name(c: &ContainerSummary) -> String {
    c.names
        .as_ref()
        .and_then(|n| n.first())
        .map(|n| n.trim_start_matches('/').to_string())
        .unwrap_or_else(|| c.id.as_deref().unwrap_or("").chars().take(12).collect())
}

pub fn container_state(c: &ContainerSummary) -> String {
    c.state.map(|s| s.to_string()).unwrap_or_default()
}

pub fn to_brief(c: &ContainerSummary) -> ContainerBrief {
    let mut ports: Vec<PortBrief> = c
        .ports
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|p| PortBrief {
            private_port: p.private_port,
            public_port: p.public_port,
            ip: p.ip.clone(),
            protocol: p.typ.map(|t| t.to_string()).unwrap_or_else(|| "tcp".into()),
        })
        .collect();
    // Docker repite cada puerto para IPv4 e IPv6: nos quedamos con uno.
    ports.sort_by_key(|p| (p.public_port, p.private_port, p.protocol.clone()));
    ports.dedup_by(|a, b| {
        a.public_port == b.public_port && a.private_port == b.private_port && a.protocol == b.protocol
    });

    ContainerBrief {
        id: c.id.clone().unwrap_or_default(),
        name: container_name(c),
        image: c.image.clone().unwrap_or_default(),
        state: container_state(c),
        status: c.status.clone().unwrap_or_default(),
        created: c.created.unwrap_or(0),
        ports,
    }
}

/// Recuento de contenedores, imágenes, volúmenes y redes en paralelo.
pub async fn dashboard_summary(docker: &Docker) -> AppResult<DashboardSummary> {
    let all = ListContainersOptionsBuilder::default().all(true).build();
    let (containers, images, volumes, networks) = tokio::try_join!(
        docker.list_containers(Some(all)),
        docker.list_images(None::<ListImagesOptions>),
        docker.list_volumes(None::<ListVolumesOptions>),
        docker.list_networks(None::<ListNetworksOptions>),
    )?;

    let mut counts = ContainerCounts { total: containers.len() as u32, ..Default::default() };
    for c in &containers {
        match container_state(c).as_str() {
            "running" | "restarting" => counts.running += 1,
            "paused" => counts.paused += 1,
            _ => counts.stopped += 1,
        }
    }

    let image_counts = ImageCounts {
        total: images.len() as u32,
        size: images.iter().map(|i| i.size.max(0) as u64).sum(),
    };

    let mut recent: Vec<&ContainerSummary> = containers.iter().collect();
    recent.sort_by_key(|c| std::cmp::Reverse(c.created.unwrap_or(0)));

    Ok(DashboardSummary {
        containers: counts,
        images: image_counts,
        volumes: volumes.volumes.map(|v| v.len()).unwrap_or(0) as u32,
        networks: networks.len() as u32,
        recent: recent.into_iter().take(RECENT_LIMIT).map(to_brief).collect(),
    })
}

/// Pruebas contra el Docker Engine real (no hay mocks): `cargo test -- --ignored`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::connection;

    fn cli_count(args: &[&str]) -> u32 {
        let out = std::process::Command::new("docker").args(args).output().expect("docker CLI");
        String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).count() as u32
    }

    #[tokio::test]
    #[ignore = "requiere Docker Engine en ejecución"]
    async fn summary_matches_docker_cli() {
        let docker = connection::connect().await.expect("conexión con el Engine");
        let info = engine_info(&docker).await.expect("info");
        assert!(!info.version.is_empty());
        assert!(info.cpus > 0);

        let s = dashboard_summary(&docker).await.expect("resumen");
        assert_eq!(s.containers.total, cli_count(&["ps", "-aq"]));
        assert_eq!(s.containers.running, cli_count(&["ps", "-q", "--filter", "status=running"]) + cli_count(&["ps", "-q", "--filter", "status=restarting"]));
        // `docker images -q` repite el ID por cada etiqueta: se cuentan IDs únicos.
        let out = std::process::Command::new("docker")
            .args(["images", "-q", "--no-trunc"])
            .output()
            .expect("docker CLI");
        let ids: std::collections::HashSet<String> =
            String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect();
        assert_eq!(s.images.total as usize, ids.len());
        assert_eq!(s.volumes, cli_count(&["volume", "ls", "-q"]));
        assert_eq!(s.networks, cli_count(&["network", "ls", "-q"]));
        println!("{s:#?}");
    }
}
