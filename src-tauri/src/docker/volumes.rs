//! Volúmenes: lista con uso por contenedor, tamaños, creación, eliminación y limpieza.

use std::collections::HashMap;

use bollard::models::VolumeCreateRequest;
use bollard::query_parameters::{
    DataUsageOptionsBuilder, ListContainersOptionsBuilder, ListVolumesOptions, PruneVolumesOptions,
    RemoveVolumeOptionsBuilder,
};
use bollard::Docker;

use crate::docker::system::container_name;
use crate::error::{AppError, AppResult};
use crate::models::{CreateVolumeSpec, KeyValue, PruneResult, VolumeItem, VolumeUse};

/// nombre de volumen → contenedores que lo montan.
async fn usage(docker: &Docker) -> AppResult<HashMap<String, Vec<VolumeUse>>> {
    let opts = ListContainersOptionsBuilder::default().all(true).build();
    let mut map: HashMap<String, Vec<VolumeUse>> = HashMap::new();
    for c in docker.list_containers(Some(opts)).await? {
        let running = c.state.as_ref().map(|s| s.to_string() == "running").unwrap_or(false);
        for m in c.mounts.clone().unwrap_or_default() {
            let is_volume = m.typ.as_deref().map(|t| t == "volume").unwrap_or(false);
            if let (true, Some(name)) = (is_volume, m.name) {
                map.entry(name).or_default().push(VolumeUse {
                    container: container_name(&c),
                    destination: m.destination.unwrap_or_default(),
                    running,
                });
            }
        }
    }
    Ok(map)
}

/// Docker nombra los volúmenes anónimos con 64 caracteres hexadecimales.
fn is_anonymous(name: &str) -> bool {
    name.len() == 64 && name.chars().all(|c| c.is_ascii_hexdigit())
}

pub async fn list(docker: &Docker) -> AppResult<Vec<VolumeItem>> {
    let (resp, used) = tokio::try_join!(
        async { Ok::<_, AppError>(docker.list_volumes(None::<ListVolumesOptions>).await?) },
        usage(docker)
    )?;
    let mut items: Vec<VolumeItem> = resp
        .volumes
        .unwrap_or_default()
        .into_iter()
        .map(|v| {
            let mut labels: Vec<KeyValue> =
                v.labels.iter().map(|(k, val)| KeyValue { key: k.clone(), value: val.clone() }).collect();
            labels.sort_by(|a, b| a.key.cmp(&b.key));
            VolumeItem {
                anonymous: is_anonymous(&v.name),
                compose_project: v.labels.get("com.docker.compose.project").cloned(),
                used_by: used.get(&v.name).cloned().unwrap_or_default(),
                created: v.created_at.map(|d| d.to_string()),
                name: v.name,
                driver: v.driver,
                mountpoint: v.mountpoint,
                labels,
            }
        })
        .collect();
    // Con nombre primero; después, los anónimos.
    items.sort_by(|a, b| a.anonymous.cmp(&b.anonymous).then(a.name.cmp(&b.name)));
    Ok(items)
}

/// Tamaño de cada volumen (bytes). Puede tardar algo más: se pide aparte.
pub async fn sizes(docker: &Docker) -> AppResult<HashMap<String, i64>> {
    let opts = DataUsageOptionsBuilder::default().verbose(true).build();
    let df = docker.df(Some(opts)).await?;
    let mut map = HashMap::new();
    for v in df.volume_usage.and_then(|u| u.items).unwrap_or_default() {
        let name = v.get("Name").and_then(|n| n.as_str());
        let size = v.get("UsageData").and_then(|u| u.get("Size")).and_then(|s| s.as_i64());
        if let (Some(name), Some(size)) = (name, size) {
            if size >= 0 {
                map.insert(name.to_string(), size);
            }
        }
    }
    Ok(map)
}

pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 128
        && matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

pub async fn create(docker: &Docker, spec: CreateVolumeSpec) -> AppResult<String> {
    let name = spec.name.trim();
    if !valid_name(name) {
        return Err(AppError::InvalidInput(
            "El nombre solo puede tener letras, números, '_', '.' y '-', y debe empezar por letra o número".into(),
        ));
    }
    if docker.inspect_volume(name).await.is_ok() {
        return Err(AppError::Conflict(format!("Ya existe un volumen llamado {name}")));
    }
    let labels: HashMap<String, String> = spec
        .labels
        .into_iter()
        .filter(|l| !l.key.trim().is_empty())
        .map(|l| (l.key.trim().to_string(), l.value))
        .collect();
    let v = docker
        .create_volume(VolumeCreateRequest {
            name: Some(name.to_string()),
            driver: Some("local".into()),
            labels: (!labels.is_empty()).then_some(labels),
            ..Default::default()
        })
        .await?;
    Ok(v.name)
}

/// Elimina un volumen. Se niega si algún contenedor (aunque esté parado) lo monta.
pub async fn remove(docker: &Docker, name: &str) -> AppResult<()> {
    let used = usage(docker).await?;
    if let Some(users) = used.get(name).filter(|u| !u.is_empty()) {
        let names: Vec<&str> = users.iter().map(|u| u.container.as_str()).collect();
        return Err(AppError::Conflict(format!(
            "Lo usan estos contenedores: {}. Elimínalos antes.",
            names.join(", ")
        )));
    }
    docker
        .remove_volume(name, Some(RemoveVolumeOptionsBuilder::default().force(false).build()))
        .await?;
    Ok(())
}

/// Elimina los volúmenes **anónimos** que no usa ningún contenedor.
/// (Desde la API 1.42 es el comportamiento por defecto: los volúmenes con
/// nombre no se tocan.)
pub async fn prune(docker: &Docker) -> AppResult<PruneResult> {
    let r = docker.prune_volumes(None::<PruneVolumesOptions>).await?;
    Ok(PruneResult {
        deleted: r.volumes_deleted.map(|v| v.len() as u32).unwrap_or(0),
        space_reclaimed: r.space_reclaimed.unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_anonymous_volumes() {
        assert!(is_anonymous(&"a".repeat(64)));
        assert!(!is_anonymous("ollama"));
        assert!(!is_anonymous(&"z".repeat(64)));
    }

    /// Contra el Engine real: crear, ver uso y tamaño, bloquear el borrado en uso, eliminar.
    #[tokio::test]
    #[ignore = "requiere Docker Engine (usa la imagen alpine si está; si no, la descarga)"]
    async fn volume_lifecycle_against_real_engine() {
        use crate::docker::{connection, containers};
        use crate::models::{CreateContainerSpec, VolumeSpec};

        let docker = connection::connect().await.expect("Engine");
        let name = format!("dockly-vol-test-{}", std::process::id());
        create(&docker, CreateVolumeSpec { name: name.clone(), labels: vec![KeyValue { key: "dockly".into(), value: "test".into() }] })
            .await
            .expect("crear");
        assert!(create(&docker, CreateVolumeSpec { name: name.clone(), labels: vec![] }).await.is_err(), "duplicado");

        // Un contenedor que escribe 1 MB en el volumen.
        let cid = containers::create(
            &docker,
            CreateContainerSpec {
                image: "alpine:latest".into(),
                name: Some(format!("{name}-c")),
                ports: vec![],
                env: vec![],
                volumes: vec![VolumeSpec { source: name.clone(), target: "/data".into(), read_only: false }],
                restart_policy: "no".into(),
                command: Some("dd if=/dev/zero of=/data/f bs=1024 count=1024".into()),
                start: true,
                gpu: None,
            },
            |_| {},
        )
        .await
        .expect("contenedor");
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;

        let v = list(&docker).await.unwrap().into_iter().find(|v| v.name == name).expect("en la lista");
        assert_eq!(v.used_by.len(), 1);
        assert_eq!(v.used_by[0].destination, "/data");
        assert!(v.labels.iter().any(|l| l.key == "dockly"));
        let size = sizes(&docker).await.unwrap().get(&name).copied();
        println!("tamaño: {size:?}");
        assert!(size.unwrap_or(0) >= 1024 * 1024);

        let err = remove(&docker, &name).await.expect_err("debe negarse");
        println!("bloqueo: {err}");
        containers::remove(&docker, &cid, true, false).await.unwrap();
        remove(&docker, &name).await.expect("eliminar");
        assert!(!list(&docker).await.unwrap().iter().any(|v| v.name == name));
    }
}
