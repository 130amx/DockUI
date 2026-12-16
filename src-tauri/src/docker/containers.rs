//! Gestión de contenedores: lista, acciones, inspección, eliminación y creación.

use std::collections::HashMap;

use bollard::models::{ContainerCreateBody, HostConfig, PortBinding, RestartPolicy, RestartPolicyNameEnum};
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, InspectContainerOptions, ListContainersOptionsBuilder,
    RemoveContainerOptionsBuilder, RestartContainerOptions, StartContainerOptions,
    StopContainerOptionsBuilder,
};
use bollard::Docker;

use crate::docker::{gpu, images, system};
use crate::error::{AppError, AppResult};
use crate::models::{
    ContainerAction, ContainerDetails, ContainerItem, CreateContainerSpec, CreateProgress, KeyValue,
    MountInfo, NetworkAttachment, PortBrief,
};

const STOP_TIMEOUT_SECS: i32 = 10;

pub async fn list(docker: &Docker) -> AppResult<Vec<ContainerItem>> {
    let opts = ListContainersOptionsBuilder::default().all(true).build();
    let mut items: Vec<ContainerItem> = docker
        .list_containers(Some(opts))
        .await?
        .iter()
        .map(|c| {
            let brief = system::to_brief(c);
            ContainerItem {
                id: brief.id,
                name: brief.name,
                image: brief.image,
                state: brief.state,
                status: brief.status,
                created: brief.created,
                ports: brief.ports,
                compose_project: c
                    .labels
                    .as_ref()
                    .and_then(|l| l.get("com.docker.compose.project").cloned()),
            }
        })
        .collect();
    // En ejecución primero; después, los más recientes.
    items.sort_by(|a, b| {
        (b.state == "running")
            .cmp(&(a.state == "running"))
            .then(b.created.cmp(&a.created))
    });
    Ok(items)
}

pub async fn action(docker: &Docker, id: &str, action: ContainerAction) -> AppResult<()> {
    match action {
        ContainerAction::Start => {
            docker.start_container(id, None::<StartContainerOptions>).await?;
        }
        ContainerAction::Stop => {
            let opts = StopContainerOptionsBuilder::default().t(STOP_TIMEOUT_SECS).build();
            docker.stop_container(id, Some(opts)).await?;
        }
        ContainerAction::Restart => docker.restart_container(id, None::<RestartContainerOptions>).await?,
        ContainerAction::Pause => docker.pause_container(id).await?,
        ContainerAction::Unpause => docker.unpause_container(id).await?,
    }
    Ok(())
}

/// Elimina un contenedor. `force` lo detiene antes si está en ejecución;
/// `remove_volumes` borra también sus volúmenes anónimos.
pub async fn remove(docker: &Docker, id: &str, force: bool, remove_volumes: bool) -> AppResult<()> {
    let opts = RemoveContainerOptionsBuilder::default().force(force).v(remove_volumes).build();
    docker.remove_container(id, Some(opts)).await?;
    Ok(())
}

pub async fn inspect(docker: &Docker, id: &str) -> AppResult<ContainerDetails> {
    let c = docker.inspect_container(id, None::<InspectContainerOptions>).await?;
    let raw = serde_json::to_string_pretty(&c).unwrap_or_default();

    let config = c.config.clone().unwrap_or_default();
    let host = c.host_config.clone().unwrap_or_default();
    let gpu = gpu::wants_gpu(host.device_requests.as_deref());
    let state = c.state.clone().unwrap_or_default();
    let net = c.network_settings.clone().unwrap_or_default();

    let split_kv = |s: &String| {
        let (k, v) = s.split_once('=').unwrap_or((s.as_str(), ""));
        KeyValue { key: k.to_string(), value: v.to_string() }
    };
    let mut labels: Vec<KeyValue> = config
        .labels
        .unwrap_or_default()
        .into_iter()
        .map(|(key, value)| KeyValue { key, value })
        .collect();
    labels.sort_by(|a, b| a.key.cmp(&b.key));

    let mut ports: Vec<PortBrief> = Vec::new();
    for (key, bindings) in net.ports.unwrap_or_default() {
        let (port, proto) = key.split_once('/').unwrap_or((key.as_str(), "tcp"));
        let Ok(private_port) = port.parse::<u16>() else { continue };
        match bindings.filter(|b| !b.is_empty()) {
            Some(bs) => {
                for b in bs {
                    ports.push(PortBrief {
                        private_port,
                        public_port: b.host_port.and_then(|p| p.parse().ok()),
                        ip: b.host_ip,
                        protocol: proto.to_string(),
                    });
                }
            }
            None => ports.push(PortBrief { private_port, public_port: None, ip: None, protocol: proto.to_string() }),
        }
    }
    ports.sort_by_key(|p| (p.private_port, p.public_port, p.protocol.clone()));
    ports.dedup_by(|a, b| a.private_port == b.private_port && a.public_port == b.public_port && a.protocol == b.protocol);

    let command = config
        .entrypoint
        .unwrap_or_default()
        .into_iter()
        .chain(config.cmd.unwrap_or_default())
        .collect::<Vec<_>>()
        .join(" ");

    let restart_policy = host
        .restart_policy
        .and_then(|r| r.name)
        .map(|n| n.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "no".into());

    Ok(ContainerDetails {
        id: c.id.unwrap_or_default(),
        name: c.name.unwrap_or_default().trim_start_matches('/').to_string(),
        image: config.image.unwrap_or_default(),
        image_id: c.image.unwrap_or_default(),
        state: state.status.map(|s| s.to_string()).unwrap_or_default(),
        created: c.created.map(|d| d.to_string()),
        started_at: state.started_at.filter(|s| !s.starts_with("0001")),
        finished_at: state.finished_at.filter(|s| !s.starts_with("0001")),
        exit_code: state.exit_code,
        error: state.error.filter(|e| !e.is_empty()),
        health: state.health.and_then(|h| h.status).map(|s| s.to_string()).filter(|s| !s.is_empty()),
        restart_count: c.restart_count.unwrap_or(0),
        restart_policy,
        command,
        working_dir: config.working_dir.filter(|w| !w.is_empty()),
        env: config.env.unwrap_or_default().iter().map(split_kv).collect(),
        labels,
        ports,
        mounts: c
            .mounts
            .unwrap_or_default()
            .into_iter()
            .map(|m| MountInfo {
                kind: m.typ.unwrap_or_default(),
                name: m.name,
                source: m.source.unwrap_or_default(),
                destination: m.destination.unwrap_or_default(),
                read_only: !m.rw.unwrap_or(true),
            })
            .collect(),
        networks: net
            .networks
            .unwrap_or_default()
            .into_iter()
            .map(|(name, e)| NetworkAttachment {
                name,
                ip_address: e.ip_address.filter(|s| !s.is_empty()),
                gateway: e.gateway.filter(|s| !s.is_empty()),
            })
            .collect(),
        gpu,
        raw,
    })
}

// ── Creación ────────────────────────────────────────────────────────────────

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Divide un comando respetando comillas simples y dobles.
pub fn split_command(cmd: &str) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in cmd.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(ch);
                has_token = true;
            }
            (None, c) if c.is_whitespace() => {
                if has_token || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        return Err(AppError::InvalidInput("El comando tiene comillas sin cerrar".into()));
    }
    if has_token || !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

/// Valida la especificación y la convierte en la configuración de la API.
fn build_config(spec: &CreateContainerSpec, image: &str) -> AppResult<ContainerCreateBody> {
    let mut exposed = Vec::new();
    let mut bindings: HashMap<String, Option<Vec<PortBinding>>> = HashMap::new();
    for p in &spec.ports {
        if p.container_port == 0 {
            return Err(AppError::InvalidInput("El puerto del contenedor no puede ser 0".into()));
        }
        let proto = match p.protocol.as_str() {
            "tcp" | "udp" => p.protocol.as_str(),
            other => return Err(AppError::InvalidInput(format!("Protocolo no válido: {other}"))),
        };
        let key = format!("{}/{proto}", p.container_port);
        exposed.push(key.clone());
        bindings.entry(key).or_insert_with(|| Some(Vec::new())).get_or_insert_with(Vec::new).push(
            PortBinding {
                host_ip: None,
                host_port: Some(p.host_port.filter(|h| *h > 0).map(|h| h.to_string()).unwrap_or_default()),
            },
        );
    }

    let mut env = Vec::new();
    for kv in &spec.env {
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        if key.contains('=') || key.contains(char::is_whitespace) {
            return Err(AppError::InvalidInput(format!("Nombre de variable no válido: {key}")));
        }
        env.push(format!("{key}={}", kv.value));
    }

    let mut binds = Vec::new();
    for v in &spec.volumes {
        let (src, dst) = (v.source.trim(), v.target.trim());
        if src.is_empty() && dst.is_empty() {
            continue;
        }
        if src.is_empty() || !dst.starts_with('/') {
            return Err(AppError::InvalidInput(format!(
                "Volumen no válido: el origen es obligatorio y el destino debe ser una ruta absoluta (/datos). Recibido: {src} → {dst}"
            )));
        }
        binds.push(format!("{src}:{dst}{}", if v.read_only { ":ro" } else { "" }));
    }

    let restart = match spec.restart_policy.as_str() {
        "" | "no" => RestartPolicyNameEnum::NO,
        "always" => RestartPolicyNameEnum::ALWAYS,
        "unless-stopped" => RestartPolicyNameEnum::UNLESS_STOPPED,
        "on-failure" => RestartPolicyNameEnum::ON_FAILURE,
        other => return Err(AppError::InvalidInput(format!("Política de reinicio no válida: {other}"))),
    };

    let cmd = match spec.command.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => Some(split_command(c)?),
        None => None,
    };

    Ok(ContainerCreateBody {
        image: Some(image.to_string()),
        env: (!env.is_empty()).then_some(env),
        cmd,
        exposed_ports: (!exposed.is_empty()).then_some(exposed),
        host_config: Some(HostConfig {
            port_bindings: (!bindings.is_empty()).then_some(bindings),
            binds: (!binds.is_empty()).then_some(binds),
            restart_policy: Some(RestartPolicy { name: Some(restart), maximum_retry_count: None }),
            device_requests: spec.gpu.unwrap_or(false).then(|| vec![gpu::all_gpus()]),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// Crea (y opcionalmente inicia) un contenedor. Descarga la imagen si no está.
/// Devuelve el id del contenedor creado.
pub async fn create(
    docker: &Docker,
    spec: CreateContainerSpec,
    mut progress: impl FnMut(CreateProgress),
) -> AppResult<String> {
    let image = images::normalize_ref(&spec.image);
    if spec.image.trim().is_empty() || image.contains(char::is_whitespace) {
        return Err(AppError::InvalidInput("Indica una imagen válida (p. ej. nginx:latest)".into()));
    }
    let name = spec.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if let Some(n) = name {
        if !valid_name(n) {
            return Err(AppError::InvalidInput(
                "El nombre solo puede tener letras, números, '_', '.' y '-', y debe empezar por letra o número".into(),
            ));
        }
    }
    // Validar antes de descargar nada.
    let config = build_config(&spec, &image)?;

    if !images::exists(docker, &image).await? {
        progress(CreateProgress::Pulling { percent: None, message: format!("Descargando {image}") });
        images::pull(docker, &image, |p, message| {
            progress(CreateProgress::Pulling { percent: p.percent(), message })
        })
        .await?;
    }

    progress(CreateProgress::Creating);
    let mut opts = CreateContainerOptionsBuilder::default();
    if let Some(n) = name {
        opts = opts.name(n);
    }
    let created = docker.create_container(Some(opts.build()), config).await?;

    if spec.start {
        progress(CreateProgress::Starting);
        if let Err(e) = docker.start_container(&created.id, None::<StartContainerOptions>).await {
            // Se queda creado: se informa del error al arrancar (p. ej. puerto ocupado).
            return Err(AppError::Docker(format!(
                "El contenedor se creó, pero no pudo iniciarse: {}",
                AppError::from(e)
            )));
        }
    }
    Ok(created.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_commands_with_quotes() {
        assert_eq!(split_command("sleep 30").unwrap(), vec!["sleep", "30"]);
        assert_eq!(
            split_command(r#"sh -c "echo hola && sleep 5""#).unwrap(),
            vec!["sh", "-c", "echo hola && sleep 5"]
        );
        assert_eq!(split_command("echo ''").unwrap(), vec!["echo", ""]);
        assert!(split_command("echo \"abierto").is_err());
    }

    #[test]
    fn validates_names() {
        assert!(valid_name("web-1"));
        assert!(valid_name("db_2.test"));
        assert!(!valid_name("-web"));
        assert!(!valid_name("mi contenedor"));
    }

    /// Ciclo de vida completo contra el Engine real: crear (con descarga),
    /// inspeccionar, pausar, reanudar, detener, iniciar, reiniciar y eliminar.
    #[tokio::test]
    #[ignore = "requiere Docker Engine; descarga alpine si no está"]
    async fn full_lifecycle_against_real_engine() {
        use crate::docker::connection;
        use crate::models::{PortSpec, VolumeSpec};

        let docker = connection::connect().await.expect("Engine");
        let had_alpine = images::exists(&docker, "alpine:latest").await.unwrap();
        let name = format!("dockly-test-{}", std::process::id());
        let mut stages = Vec::new();
        let spec = CreateContainerSpec {
            image: "alpine".into(),
            name: Some(name.clone()),
            ports: vec![PortSpec { host_port: None, container_port: 8080, protocol: "tcp".into() }],
            env: vec![KeyValue { key: "DOCKLY".into(), value: "si".into() }],
            volumes: vec![VolumeSpec { source: format!("{name}-data"), target: "/data".into(), read_only: false }],
            restart_policy: "unless-stopped".into(),
            command: Some(r#"sh -c "sleep 300""#.into()),
            start: true,
            gpu: None,
        };
        let id = create(&docker, spec, |p| stages.push(format!("{p:?}"))).await.expect("crear");
        println!("etapas: {}", stages.len());

        let d = inspect(&docker, &id).await.expect("inspeccionar");
        assert_eq!(d.name, name);
        assert_eq!(d.state, "running");
        assert_eq!(d.restart_policy, "unless-stopped");
        assert!(d.env.iter().any(|e| e.key == "DOCKLY" && e.value == "si"));
        assert!(d.mounts.iter().any(|m| m.destination == "/data"));
        assert!(d.ports.iter().any(|p| p.private_port == 8080 && p.public_port.is_some()));
        assert_eq!(d.command, "sh -c sleep 300");

        let state = |docker: Docker, id: String| async move { inspect(&docker, &id).await.unwrap().state };
        action(&docker, &id, ContainerAction::Pause).await.expect("pausar");
        assert_eq!(state(docker.clone(), id.clone()).await, "paused");
        action(&docker, &id, ContainerAction::Unpause).await.expect("reanudar");
        assert_eq!(state(docker.clone(), id.clone()).await, "running");
        action(&docker, &id, ContainerAction::Stop).await.expect("detener");
        assert_eq!(state(docker.clone(), id.clone()).await, "exited");
        action(&docker, &id, ContainerAction::Start).await.expect("iniciar");
        assert_eq!(state(docker.clone(), id.clone()).await, "running");
        action(&docker, &id, ContainerAction::Restart).await.expect("reiniciar");
        assert_eq!(state(docker.clone(), id.clone()).await, "running");

        assert!(list(&docker).await.unwrap().iter().any(|c| c.id == id));
        remove(&docker, &id, true, true).await.expect("eliminar");
        assert!(!list(&docker).await.unwrap().iter().any(|c| c.id == id));

        // Limpieza del volumen con nombre creado por la prueba.
        let _ = docker
            .remove_volume(&format!("{name}-data"), None::<bollard::query_parameters::RemoveVolumeOptions>)
            .await;
        if !had_alpine {
            let _ = docker
                .remove_image("alpine:latest", None::<bollard::query_parameters::RemoveImageOptions>, None)
                .await;
        }
    }
}
