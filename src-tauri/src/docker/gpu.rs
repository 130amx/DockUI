//! La gráfica NVIDIA del equipo: qué hay, cuánto se usa, qué contenedores la
//! tienen y cuánto de cada modelo de Ollama cabe en ella.

use std::sync::OnceLock;
use std::time::Duration;

use bollard::models::{ContainerCreateBody, ContainerSummary, DeviceRequest};
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, InspectContainerOptions, ListContainersOptionsBuilder,
    RemoveContainerOptionsBuilder, RenameContainerOptionsBuilder, StartContainerOptions,
    StopContainerOptionsBuilder,
};
use bollard::Docker;
use futures_util::future::join_all;
use serde::Deserialize;

use crate::docker::ai::{is_ollama, ollama_endpoint};
use crate::docker::system::container_state;
use crate::error::{AppError, AppResult};
use crate::models::{GpuContainer, GpuInfo, GpuModel, GpuStatus};

/// Lo que se pide a Docker para dar la gráfica a un contenedor (`--gpus all`).
pub fn all_gpus() -> DeviceRequest {
    DeviceRequest {
        driver: Some(String::new()),
        count: Some(-1),
        capabilities: Some(vec![vec!["gpu".into()]]),
        ..Default::default()
    }
}

/// ¿Esta petición de dispositivos incluye la gráfica?
pub fn wants_gpu(requests: Option<&[DeviceRequest]>) -> bool {
    requests.unwrap_or_default().iter().any(|r| {
        r.driver.as_deref() == Some("nvidia")
            || r.capabilities
                .as_deref()
                .unwrap_or_default()
                .iter()
                .any(|set| set.iter().any(|c| c == "gpu"))
    })
}

pub async fn status(docker: &Docker) -> AppResult<GpuStatus> {
    let gpus = tokio::task::spawn_blocking(read_gpus).await.unwrap_or_default();

    let opts = ListContainersOptionsBuilder::default().all(true).build();
    let (info, containers) = tokio::join!(docker.info(), docker.list_containers(Some(opts)));
    let containers = containers?;
    // Docker Desktop (WSL 2) pasa la gráfica sin runtime aparte si hay driver NVIDIA en Windows.
    let docker_ready = !gpus.is_empty()
        && (cfg!(windows)
            || info
                .ok()
                .and_then(|i| i.runtimes)
                .is_some_and(|r| r.contains_key("nvidia")));

    let (checked, models) = tokio::join!(gpu_containers(docker, &containers), loaded_models(&containers));
    let (with_gpu, without): (Vec<_>, Vec<_>) = checked.into_iter().partition(|(_, has)| *has);
    let suggested = without
        .into_iter()
        .filter(|(c, _)| containers.iter().any(|s| s.id.as_deref() == Some(c.id.as_str()) && wants_gpu_image(s)))
        .map(|(c, _)| c)
        .collect();
    Ok(GpuStatus {
        gpus,
        docker_ready,
        containers: with_gpu.into_iter().map(|(c, _)| c).collect(),
        suggested,
        models,
    })
}

/// Imágenes de IA que casi siempre quieren la gráfica.
fn wants_gpu_image(c: &ContainerSummary) -> bool {
    if is_ollama(c) {
        return true;
    }
    let image = c.image.as_deref().unwrap_or("").to_lowercase();
    let repo = image.split(['@', ':']).next().unwrap_or("");
    let last = repo.rsplit('/').next().unwrap_or("");
    ["vllm", "llama.cpp", "llama-cpp", "text-generation-inference", "localai", "comfyui", "stable-diffusion"]
        .iter()
        .any(|k| last.contains(k))
}

/// Cada contenedor y si tiene la gráfica.
async fn gpu_containers(docker: &Docker, containers: &[ContainerSummary]) -> Vec<(GpuContainer, bool)> {
    let checks = containers.iter().filter_map(|c| c.id.clone().map(|id| (id, c))).map(|(id, c)| async move {
        let details = docker.inspect_container(&id, None::<InspectContainerOptions>).await.ok()?;
        let host = details.host_config?;
        let has = wants_gpu(host.device_requests.as_deref());
        Some((GpuContainer {
            name: c
                .names
                .as_deref()
                .and_then(|n| n.first())
                .map(|n| n.trim_start_matches('/').to_string())
                .unwrap_or_else(|| id.chars().take(12).collect()),
            running: container_state(c) == "running",
            id,
        }, has))
    });
    join_all(checks).await.into_iter().flatten().collect()
}

/// Da la gráfica a un contenedor que se creó sin ella. Docker no permite
/// cambiarlo en caliente, así que se vuelve a crear con la misma configuración,
/// los mismos volúmenes (también los anónimos) y el mismo nombre. Si algo falla,
/// se deja el original como estaba. Devuelve el id del contenedor nuevo.
pub async fn enable(docker: &Docker, id: &str) -> AppResult<String> {
    let old = docker.inspect_container(id, None::<InspectContainerOptions>).await?;
    let old_id = old.id.clone().unwrap_or_else(|| id.to_string());
    let name = old.name.as_deref().unwrap_or("").trim_start_matches('/').to_string();
    let mut host = old.host_config.clone().unwrap_or_default();
    if wants_gpu(host.device_requests.as_deref()) {
        return Ok(old_id);
    }
    if name.is_empty() {
        return Err(AppError::InvalidInput("El contenedor no tiene nombre".into()));
    }
    let running = old.state.as_ref().and_then(|s| s.running).unwrap_or(false);

    // Mismos datos: los volúmenes anónimos se enlazan por su nombre para no perderlos.
    let mut binds = host.binds.clone().unwrap_or_default();
    for m in old.mounts.as_deref().unwrap_or_default() {
        let (Some("volume"), Some(vol), Some(dest)) = (m.typ.as_deref(), m.name.as_deref(), m.destination.as_deref())
        else {
            continue;
        };
        let covered = binds.iter().any(|b| b.split(':').nth(1) == Some(dest))
            || host.mounts.as_deref().unwrap_or_default().iter().any(|hm| hm.target.as_deref() == Some(dest));
        if !covered {
            let mode = if m.rw == Some(false) { ":ro" } else { "" };
            binds.push(format!("{vol}:{dest}{mode}"));
        }
    }
    host.binds = (!binds.is_empty()).then_some(binds);
    let mut requests = host.device_requests.take().unwrap_or_default();
    requests.push(all_gpus());
    host.device_requests = Some(requests);

    let c = old.config.clone().unwrap_or_default();
    let body = ContainerCreateBody {
        hostname: None, // el id del contenedor nuevo
        domainname: c.domainname,
        user: c.user,
        attach_stdin: c.attach_stdin,
        attach_stdout: c.attach_stdout,
        attach_stderr: c.attach_stderr,
        exposed_ports: c.exposed_ports,
        tty: c.tty,
        open_stdin: c.open_stdin,
        stdin_once: c.stdin_once,
        env: c.env,
        cmd: c.cmd,
        healthcheck: c.healthcheck,
        args_escaped: c.args_escaped,
        image: c.image,
        volumes: c.volumes,
        working_dir: c.working_dir,
        entrypoint: c.entrypoint,
        network_disabled: c.network_disabled,
        on_build: c.on_build,
        labels: c.labels,
        stop_signal: c.stop_signal,
        stop_timeout: c.stop_timeout,
        shell: c.shell,
        host_config: Some(host),
        networking_config: None,
    };

    // 1. Apartar el original (parado y con otro nombre) para poder volver atrás.
    let backup = format!("{name}-sin-gpu");
    if running {
        docker.stop_container(&old_id, Some(StopContainerOptionsBuilder::default().t(10).build())).await?;
    }
    docker.rename_container(&old_id, RenameContainerOptionsBuilder::default().name(&backup).build()).await?;

    // 2. Crear el nuevo con la gráfica y arrancarlo si el original lo estaba.
    let attempt = async {
        let created = docker
            .create_container(Some(CreateContainerOptionsBuilder::default().name(&name).build()), body)
            .await?;
        if running {
            if let Err(e) = docker.start_container(&created.id, None::<StartContainerOptions>).await {
                let _ = docker
                    .remove_container(&created.id, Some(RemoveContainerOptionsBuilder::default().force(true).build()))
                    .await;
                return Err(AppError::from(e));
            }
        }
        Ok::<_, AppError>(created.id)
    };
    match attempt.await {
        Ok(new_id) => {
            // 3. Borrar el original, sin tocar sus volúmenes (ahora los usa el nuevo).
            let _ = docker.remove_container(&old_id, Some(RemoveContainerOptionsBuilder::default().v(false).build())).await;
            Ok(new_id)
        }
        Err(e) => {
            let _ = docker.rename_container(&old_id, RenameContainerOptionsBuilder::default().name(&name).build()).await;
            if running {
                let _ = docker.start_container(&old_id, None::<StartContainerOptions>).await;
            }
            Err(AppError::Docker(format!("No se pudo activar la gráfica: {e}. El contenedor sigue como estaba.")))
        }
    }
}

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(3))
            .build()
            .expect("cliente HTTP")
    })
}

#[derive(Deserialize)]
struct PsResponse {
    #[serde(default)]
    models: Vec<PsModel>,
}

#[derive(Deserialize)]
struct PsModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
}

/// Modelos cargados en cada Ollama en marcha (`GET /api/ps`).
async fn loaded_models(containers: &[ContainerSummary]) -> Vec<GpuModel> {
    let lookups = containers
        .iter()
        .filter(|c| is_ollama(c) && container_state(c) == "running")
        .filter_map(ollama_endpoint)
        .map(|endpoint| async move {
            let resp = http().get(format!("{endpoint}/api/ps")).send().await.ok()?;
            resp.json::<PsResponse>().await.ok()
        });
    join_all(lookups)
        .await
        .into_iter()
        .flatten()
        .flat_map(|r| r.models)
        .map(|m| GpuModel { name: m.name, size: m.size, size_vram: m.size_vram.min(m.size) })
        .collect()
}

/// Lee las gráficas NVIDIA con `nvidia-smi` (lo instala el driver). Sin driver, nada.
fn read_gpus() -> Vec<GpuInfo> {
    let mut cmd = std::process::Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,driver_version,memory.total,memory.used,utilization.gpu,temperature.gpu,power.draw",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => parse_smi(&String::from_utf8_lossy(&out.stdout)),
        _ => Vec::new(),
    }
}

fn parse_smi(text: &str) -> Vec<GpuInfo> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(',').map(str::trim).collect();
            if f.len() < 7 || f[0].is_empty() {
                return None;
            }
            // "[N/A]" o "[Not Supported]" en portátiles y gráficas viejas.
            let num = |s: &str| s.parse::<f32>().ok();
            Some(GpuInfo {
                name: f[0].to_string(),
                driver: f[1].to_string(),
                memory_total_mb: num(f[2])? as u32,
                memory_used_mb: num(f[3]).unwrap_or(0.0) as u32,
                utilization: num(f[4]).map(|v| v as u32),
                temperature: num(f[5]).map(|v| v as u32),
                power_watts: num(f[6]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvidia_smi() {
        let out = "NVIDIA GeForce RTX 5050 Laptop GPU, 621.40, 8151, 6338, 97, 71, 54.32\n\
                   Tesla T4, 535.1, 15360, 0, [N/A], [N/A], [N/A]\n\
                   \n";
        let g = parse_smi(out);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].name, "NVIDIA GeForce RTX 5050 Laptop GPU");
        assert_eq!((g[0].memory_total_mb, g[0].memory_used_mb), (8151, 6338));
        assert_eq!((g[0].utilization, g[0].temperature), (Some(97), Some(71)));
        assert_eq!(g[1].utilization, None);
        assert_eq!(g[1].power_watts, None);
    }

    #[test]
    fn detects_gpu_requests() {
        assert!(wants_gpu(Some(&[all_gpus()])));
        assert!(wants_gpu(Some(&[DeviceRequest { driver: Some("nvidia".into()), ..Default::default() }])));
        assert!(!wants_gpu(Some(&[DeviceRequest::default()])));
        assert!(!wants_gpu(None));
    }

    /// Contra el Engine real y la gráfica: un contenedor con un volumen con nombre
    /// y otro anónimo pasa a tener la gráfica sin perder datos, nombre ni puertos.
    #[tokio::test]
    #[ignore = "requiere Docker Engine con gráfica NVIDIA (usa alpine)"]
    async fn enable_keeps_data_against_real_engine() {
        use crate::docker::{connection, containers};
        use crate::models::{CreateContainerSpec, PortSpec, VolumeSpec};

        let docker = connection::connect().await.expect("Engine");
        let tag = std::process::id();
        let name = format!("dockly-gpu-test-{tag}");
        let vol = format!("dockly-gpu-test-{tag}");
        let id = containers::create(
            &docker,
            CreateContainerSpec {
                image: "alpine:latest".into(),
                name: Some(name.clone()),
                ports: vec![PortSpec { host_port: Some(18089), container_port: 80, protocol: "tcp".into() }],
                env: vec![],
                volumes: vec![VolumeSpec { source: vol.clone(), target: "/data".into(), read_only: false }],
                restart_policy: "no".into(),
                command: Some("sleep 300".into()),
                start: true,
                gpu: None,
            },
            |_| {},
        )
        .await
        .expect("crear");
        let before = containers::inspect(&docker, &id).await.expect("inspect");
        assert!(!before.gpu);

        let result = enable(&docker, &id).await;
        let new_id = result.as_ref().cloned().unwrap_or_else(|_| id.clone());
        let after = containers::inspect(&docker, &new_id).await;

        // Limpieza siempre, pase lo que pase.
        let _ = containers::remove(&docker, &new_id, true, false).await;
        let _ = docker.remove_container(&format!("{name}-sin-gpu"), Some(RemoveContainerOptionsBuilder::default().force(true).build())).await;
        let _ = docker.remove_volume(&vol, None::<bollard::query_parameters::RemoveVolumeOptions>).await;

        let new_id = result.expect("activar la gráfica");
        assert_ne!(new_id, id);
        let after = after.expect("inspect nuevo");
        assert!(after.gpu, "tiene la gráfica");
        assert_eq!(after.name, name);
        assert_eq!(after.state, "running");
        assert!(after.mounts.iter().any(|m| m.name.as_deref() == Some(vol.as_str()) && m.destination == "/data"));
        assert!(after.ports.iter().any(|p| p.public_port == Some(18089)));
    }
}

