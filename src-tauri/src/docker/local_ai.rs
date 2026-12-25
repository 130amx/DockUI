//! ¿Qué herramientas para usar modelos de IA en local hay en este equipo
//! (Ollama, LM Studio, Jan, GPT4All, Model Runner, LocalAI…) y cuál conviene
//! según la gráfica, la RAM y el procesador?

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use bollard::models::ContainerSummary;
use bollard::query_parameters::ListContainersOptionsBuilder;
use bollard::Docker;
use serde::Deserialize;

use crate::docker::ai::{is_ollama, ollama_endpoint};
use crate::docker::{gpu, system::container_name};
use crate::models::{AiAction, AiRecommendation, HardwareProfile, LocalAiKind, LocalAiReport, LocalAiTool};

/// Modelos que DockUI recomienda (familia qwen3.5 de la librería de Ollama:
/// entiende imágenes y herramientas) y lo que ocupa cada uno, en MB.
const MODELS: [(&str, u32); 5] = [
    ("qwen3.5:27b", 17_479),
    ("qwen3.5:9b", 6_551),
    ("qwen3.5:4b", 3_324),
    ("qwen3.5:2b", 2_683),
    ("qwen3.5:0.8b", 1_322),
];
/// Memoria de la gráfica que hace falta aparte del modelo (contexto, CUDA…):
/// 1 GB más un 5 % del modelo.
fn gpu_needed(model_mb: u32) -> u32 {
    model_mb + 1_000 + model_mb / 20
}

/// Memoria de la gráfica NVIDIA (la única que Ollama usa dentro de Docker en
/// Windows). Leerla tarda un par de segundos, así que se hace una sola vez.
static NVIDIA_VRAM: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();

/// Lee la memoria de la gráfica en segundo plano, si aún no se ha leído.
pub(crate) fn warm_nvidia_vram() {
    if NVIDIA_VRAM.get().is_none() {
        tokio::task::spawn_blocking(|| {
            NVIDIA_VRAM.get_or_init(|| {
                let hw = read_hardware();
                dedicated_vram(&hw).filter(|_| hw.gpu_vendor.as_deref() == Some("nvidia"))
            })
        });
    }
}

/// Memoria de la gráfica NVIDIA en MB, si ya se conoce.
pub(crate) fn nvidia_vram_mb() -> Option<u32> {
    NVIDIA_VRAM.get().copied().flatten()
}

/// ¿Cabe el modelo entero en la gráfica con un contexto amplio (16k)?
pub(crate) fn fits_with_wide_context(model_bytes: u64, vram_mb: u32) -> bool {
    let model_mb = u32::try_from(model_bytes / 1_048_576).unwrap_or(u32::MAX / 4);
    gpu_needed(model_mb) + 500 <= vram_mb
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_millis(1_500))
        .no_proxy()
        .build()
        .unwrap_or_default()
}

pub async fn report(docker: Option<&Docker>) -> LocalAiReport {
    let http = client();
    let containers = match docker {
        Some(d) => d
            .list_containers(Some(ListContainersOptionsBuilder::default().all(true).build()))
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let gpu_status = match docker {
        Some(d) => gpu::status(d).await.ok(),
        None => None,
    };
    let (hardware, processes) =
        tokio::task::spawn_blocking(|| (read_hardware(), running_processes())).await.unwrap_or_default();
    let mut hardware = hardware;
    if let Some(g) = gpu_status.as_ref().and_then(|s| s.gpus.iter().max_by_key(|g| g.memory_total_mb)) {
        // nvidia-smi da la memoria exacta.
        hardware.gpu = Some(g.name.clone());
        hardware.vram_mb = Some(g.memory_total_mb);
        hardware.gpu_vendor = Some("nvidia".into());
    }
    hardware.docker_ready = docker.is_some();
    let nvidia_in_docker = gpu_status.as_ref().is_some_and(|s| s.docker_ready);
    let gpu_containers: HashSet<String> = gpu_status
        .as_ref()
        .map(|s| s.containers.iter().map(|c| c.id.clone()).collect())
        .unwrap_or_default();

    let mut tools = Vec::new();

    // --- Contenedores ---
    let mut ollama_models: Vec<String> = Vec::new();
    let mut docker_ollama_on_11434 = false;
    let mut main_ollama: Option<(String, bool, bool)> = None; // (nombre, en marcha, con gráfica)
    for c in &containers {
        let Some((id, name, ui_only)) = container_tool(c) else { continue };
        let running = c.state.as_ref().map(|s| s.to_string()) == Some("running".into());
        let cname = container_name(c);
        let has_gpu = c.id.as_ref().is_some_and(|i| gpu_containers.contains(i));
        let mut tool = LocalAiTool {
            id: id.into(),
            name: name.into(),
            kind: LocalAiKind::Container,
            running,
            endpoint: None,
            models: None,
            detail: Some(format!(
                "Contenedor «{cname}»{}",
                if has_gpu { " · usa la gráfica" } else { "" }
            )),
            in_dockly: id == "ollama-docker",
            ui_only,
        };
        if id == "ollama-docker" {
            let endpoint = ollama_endpoint(c);
            if endpoint.as_deref().is_some_and(|e| e.ends_with(":11434")) {
                docker_ollama_on_11434 = true;
            }
            if running {
                if let Some(e) = &endpoint {
                    if let Some(names) = ollama_tags(&http, e).await {
                        tool.models = Some(names.len() as u32);
                        if main_ollama.is_none() || !main_ollama.as_ref().unwrap().1 {
                            ollama_models = names;
                        }
                    }
                }
            }
            tool.endpoint = endpoint;
            // El que está en marcha (y con gráfica) manda.
            let better = match &main_ollama {
                None => true,
                Some((_, r, g)) => (running, has_gpu) > (*r, *g),
            };
            if better {
                main_ollama = Some((cname.clone(), running, has_gpu));
            }
        }
        tools.push(tool);
    }

    // --- Docker Model Runner (función de Docker Desktop) ---
    if docker.is_some() {
        let n = openai_models(&http, "http://127.0.0.1:12434/engines/v1/models").await;
        let supported = crate::docker::desktop::installed_version()
            .is_some_and(|v| !crate::docker::desktop::is_newer("4.40.0", &v));
        if n.is_some() || supported {
            tools.push(LocalAiTool {
                id: "model-runner".into(),
                name: "Docker Model Runner".into(),
                kind: LocalAiKind::Docker,
                running: n.is_some(),
                endpoint: n.map(|_| "http://127.0.0.1:12434".into()),
                models: n,
                detail: Some(if n.is_some() {
                    "Incluido en Docker Desktop".into()
                } else {
                    "Incluido en Docker Desktop, sin activar (Settings → AI)".into()
                }),
                in_dockly: true,
                ui_only: false,
            });
        }
    }

    // --- Programas de Windows ---
    for app in APPS {
        let path = app.paths.iter().map(|p| expand(p)).find(|p| p.exists());
        let process = app.processes.iter().any(|p| processes.contains(*p));
        // Ollama de Windows y el de Docker usan el mismo puerto: si es del
        // contenedor, no se le atribuye al programa.
        let port_is_docker = app.id == "ollama-app" && docker_ollama_on_11434;
        let models = if port_is_docker {
            None
        } else if app.id == "ollama-app" {
            ollama_tags(&http, &format!("http://127.0.0.1:{}", app.port)).await.map(|v| v.len() as u32)
        } else {
            openai_models(&http, &format!("http://127.0.0.1:{}/v1/models", app.port)).await
        };
        if path.is_none() && !process && models.is_none() {
            continue;
        }
        tools.push(LocalAiTool {
            id: app.id.into(),
            name: app.name.into(),
            kind: LocalAiKind::App,
            running: process || models.is_some(),
            endpoint: models.map(|_| format!("http://127.0.0.1:{}", app.port)),
            models,
            detail: Some(match (&path, models.is_some()) {
                (_, true) => format!("Servidor activo en el puerto {}", app.port),
                (Some(_), false) if process => "Abierto, con el servidor apagado".into(),
                (Some(_), false) => "Instalado".into(),
                (None, _) => "En marcha".into(),
            }),
            in_dockly: false,
            ui_only: false,
        });
    }

    let recommendation = recommend(&hardware, &tools, nvidia_in_docker, main_ollama.as_ref(), &ollama_models);
    LocalAiReport { hardware, tools, recommendation }
}

/// Contenedores conocidos: (id, nombre, solo interfaz).
fn container_tool(c: &ContainerSummary) -> Option<(&'static str, &'static str, bool)> {
    if is_ollama(c) {
        return Some(("ollama-docker", "Ollama (Docker)", false));
    }
    let image = c.image.as_deref().unwrap_or("").to_lowercase();
    let repo = image.split(['@', ':']).next().unwrap_or("");
    let has = |s: &str| repo.contains(s);
    if has("localai") {
        Some(("localai", "LocalAI", false))
    } else if has("vllm") {
        Some(("vllm", "vLLM", false))
    } else if has("llama.cpp") || has("llama-cpp") || has("llamacpp") {
        Some(("llama-cpp", "llama.cpp", false))
    } else if has("open-webui") {
        Some(("open-webui", "Open WebUI", true))
    } else {
        None
    }
}

struct App {
    id: &'static str,
    name: &'static str,
    /// Rutas típicas; `%VAR%` se sustituye por la variable de entorno.
    paths: &'static [&'static str],
    /// Procesos (en minúsculas).
    processes: &'static [&'static str],
    port: u16,
}

const APPS: &[App] = &[
    App {
        id: "ollama-app",
        name: "Ollama (Windows)",
        paths: &[r"%LOCALAPPDATA%\Programs\Ollama\ollama.exe"],
        processes: &["ollama.exe", "ollama app.exe"],
        port: 11434,
    },
    App {
        id: "lm-studio",
        name: "LM Studio",
        paths: &[
            r"%LOCALAPPDATA%\Programs\LM Studio\LM Studio.exe",
            r"%LOCALAPPDATA%\Programs\lm-studio\LM Studio.exe",
            r"%ProgramFiles%\LM Studio\LM Studio.exe",
        ],
        processes: &["lm studio.exe"],
        port: 1234,
    },
    App {
        id: "jan",
        name: "Jan",
        paths: &[r"%LOCALAPPDATA%\Programs\jan\Jan.exe", r"%LOCALAPPDATA%\Programs\Jan\Jan.exe"],
        processes: &["jan.exe"],
        port: 1337,
    },
    App {
        id: "gpt4all",
        name: "GPT4All",
        paths: &[
            r"%USERPROFILE%\gpt4all\bin\chat.exe",
            r"%LOCALAPPDATA%\Programs\nomic.ai\GPT4All\bin\chat.exe",
            r"%ProgramFiles%\nomic.ai\GPT4All\bin\chat.exe",
        ],
        processes: &[],
        port: 4891,
    },
];

fn expand(p: &str) -> PathBuf {
    let mut out = String::new();
    let mut rest = p;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                out.push_str(&std::env::var(&after[..end]).unwrap_or_default());
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    PathBuf::from(out)
}

async fn ollama_tags(http: &reqwest::Client, endpoint: &str) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct Tags {
        #[serde(default)]
        models: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }
    let t: Tags = http.get(format!("{endpoint}/api/tags")).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    Some(t.models.into_iter().map(|m| m.name).collect())
}

/// Servidores compatibles con OpenAI: cuántos modelos ofrecen.
async fn openai_models(http: &reqwest::Client, url: &str) -> Option<u32> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        data: Vec<serde_json::Value>,
    }
    let l: List = http.get(url).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    Some(l.data.len() as u32)
}

fn powershell(script: &str) -> Option<String> {
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Procesador, RAM y gráficas (la memoria de vídeo, del registro: exacta en
/// todas las marcas, no como la de WMI, que se queda en 4 GB).
fn read_hardware() -> HardwareProfile {
    let threads = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
    let mut hw = HardwareProfile {
        cpu: None,
        cpu_threads: threads,
        ram_mb: None,
        gpu: None,
        vram_mb: None,
        gpu_vendor: None,
        docker_ready: false,
    };
    if !cfg!(windows) {
        return hw;
    }
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
"CPU|$((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
"RAM|$((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory)"
Get-ItemProperty 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' |
  Where-Object { $_.'HardwareInformation.qwMemorySize' } |
  ForEach-Object { "GPU|$($_.DriverDesc)|$($_.'HardwareInformation.qwMemorySize')" }
"#;
    if let Some(out) = powershell(script) {
        parse_hardware(&out, &mut hw);
    }
    hw
}

fn parse_hardware(text: &str, hw: &mut HardwareProfile) {
    let mut best: Option<(String, u64)> = None;
    for line in text.lines() {
        let parts: Vec<&str> = line.trim().split('|').collect();
        match parts.as_slice() {
            ["CPU", name] if !name.trim().is_empty() => hw.cpu = Some(name.trim().to_string()),
            ["RAM", bytes] => hw.ram_mb = bytes.trim().parse::<u64>().ok().map(|b| (b / 1_048_576) as u32),
            ["GPU", name, bytes] => {
                let name = name.trim();
                let lower = name.to_lowercase();
                if lower.contains("basic display") || lower.contains("virtual") || lower.contains("parsec") {
                    continue;
                }
                let bytes = bytes.trim().parse::<u64>().unwrap_or(0);
                if best.as_ref().is_none_or(|(_, b)| bytes > *b) {
                    best = Some((name.to_string(), bytes));
                }
            }
            _ => {}
        }
    }
    if let Some((name, bytes)) = best {
        let lower = name.to_lowercase();
        hw.gpu_vendor = Some(
            if lower.contains("nvidia") {
                "nvidia"
            } else if lower.contains("amd") || lower.contains("radeon") {
                "amd"
            } else if lower.contains("intel") {
                "intel"
            } else {
                "other"
            }
            .into(),
        );
        hw.gpu = Some(name);
        hw.vram_mb = Some((bytes / 1_048_576) as u32);
    }
}

/// Nombres (en minúsculas) de los procesos en marcha.
fn running_processes() -> HashSet<String> {
    let mut cmd = std::process::Command::new("tasklist");
    cmd.args(["/FO", "CSV", "/NH"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else { return HashSet::new() };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix('"')?.split('"').next())
        .map(str::to_lowercase)
        .collect()
}

/// Gráfica dedicada que sirve para IA (las integradas comparten la RAM).
fn dedicated_vram(hw: &HardwareProfile) -> Option<u32> {
    let vram = hw.vram_mb?;
    let vendor = hw.gpu_vendor.as_deref()?;
    let integrated = vendor == "intel" && !hw.gpu.as_deref().unwrap_or("").to_lowercase().contains("arc");
    (vram >= 3_500 && !integrated).then_some(vram)
}

/// La recomendación: qué herramienta usar, qué modelo y qué hacer ahora.
pub fn recommend(
    hw: &HardwareProfile,
    tools: &[LocalAiTool],
    nvidia_in_docker: bool,
    ollama: Option<&(String, bool, bool)>,
    ollama_models: &[String],
) -> AiRecommendation {
    let vram = dedicated_vram(hw);
    let vendor = hw.gpu_vendor.as_deref().unwrap_or("");
    let ram = hw.ram_mb.unwrap_or(8_192);

    // --- Modelo ---
    let (model, size, model_reason) = match vram {
        Some(v) => {
            let (m, s) = MODELS
                .iter()
                .find(|(_, s)| gpu_needed(*s) <= v)
                .copied()
                .unwrap_or(MODELS[MODELS.len() - 1]);
            (
                m,
                s,
                format!(
                    "Cabe entero en los {:.0} GB de tu gráfica, que es lo que lo hace rápido. Uno más grande no cabría y se iría al procesador (mucho más lento).",
                    v as f32 / 1024.0
                ),
            )
        }
        None => {
            let (m, s) = MODELS
                .iter()
                .find(|(_, s)| (*s as f32) <= ram as f32 * 0.35)
                .copied()
                .unwrap_or(MODELS[MODELS.len() - 1]);
            (
                m,
                s,
                format!(
                    "Sin gráfica dedicada, el modelo va en el procesador y la RAM ({:.0} GB): este tamaño responde a una velocidad razonable.",
                    ram as f32 / 1024.0
                ),
            )
        }
    };
    let max_params = model.rsplit(':').next().unwrap_or("").to_uppercase();

    let has = |id: &str| tools.iter().find(|t| t.id == id);
    let mut rec = AiRecommendation {
        tool: "ollama-docker".into(),
        tool_name: "Ollama en Docker".into(),
        tool_reason: String::new(),
        model: model.into(),
        model_size_mb: size,
        model_reason,
        max_params,
        action: AiAction::Ready,
        container: None,
        url: None,
    };

    // AMD o Intel Arc: Ollama en Docker no puede usarlas en Windows; LM Studio sí (Vulkan).
    if vram.is_some() && (vendor == "amd" || vendor == "intel") && ollama.is_none() {
        rec.tool = "lm-studio".into();
        rec.tool_name = "LM Studio".into();
        rec.tool_reason = format!(
            "Tu gráfica es {}: Ollama en Docker solo puede usar gráficas NVIDIA en Windows. LM Studio usa la tuya (Vulkan) y descarga los modelos con un clic.",
            if vendor == "amd" { "AMD" } else { "Intel Arc" }
        );
        rec.action = if has("lm-studio").is_some() { AiAction::Ready } else { AiAction::InstallApp };
        rec.url = Some("https://lmstudio.ai".into());
        return rec;
    }

    let gpu_note = if vendor == "nvidia" && nvidia_in_docker {
        " con tu gráfica NVIDIA"
    } else {
        ""
    };
    match ollama {
        Some((name, running, has_gpu)) => {
            rec.container = Some(name.clone());
            rec.tool_reason = format!(
                "Ya lo tienes{gpu_note}. Es lo que mejor se integra con DockUI: sus modelos salen en el Chat, y aquí descargas más desde Hugging Face."
            );
            let downloaded = ollama_models.iter().any(|m| m == model || m == &format!("{model}:latest"));
            rec.action = if vendor == "nvidia" && nvidia_in_docker && !has_gpu {
                rec.tool_reason = format!(
                    "Ya lo tienes, pero «{name}» no usa tu gráfica NVIDIA: con ella los modelos van varias veces más rápido."
                );
                AiAction::EnableGpu
            } else if !*running {
                rec.tool_reason = format!(
                    "Ya lo tienes{gpu_note}, pero «{name}» está parado. Es lo que mejor se integra con DockUI: sus modelos salen en el Chat."
                );
                AiAction::StartOllama
            } else if !downloaded {
                AiAction::PullModel
            } else {
                AiAction::Ready
            };
        }
        None => {
            let others: Vec<&str> = tools
                .iter()
                .filter(|t| !t.ui_only && t.id != "model-runner")
                .map(|t| t.name.as_str())
                .collect();
            rec.tool_reason = format!(
                "DockUI lo crea con un clic{gpu_note}. Es lo que mejor se integra con DockUI: sus modelos salen en el Chat, y descargas más desde Hugging Face.{}",
                if others.is_empty() {
                    String::new()
                } else {
                    format!(" (Tus modelos de {} no se pierden: puedes seguir usándolos.)", others.join(", "))
                }
            );
            rec.action = if hw.docker_ready { AiAction::CreateOllama } else { AiAction::Ready };
        }
    }
    rec
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(gpu: Option<(&str, &str, u32)>, ram_gb: u32) -> HardwareProfile {
        HardwareProfile {
            cpu: Some("CPU".into()),
            cpu_threads: 8,
            ram_mb: Some(ram_gb * 1024),
            gpu: gpu.map(|g| g.0.into()),
            gpu_vendor: gpu.map(|g| g.1.into()),
            vram_mb: gpu.map(|g| g.2),
            docker_ready: true,
        }
    }

    #[test]
    fn picks_model_by_vram_or_ram() {
        let r = recommend(&hw(Some(("RTX 5050", "nvidia", 8_151)), 16), &[], true, None, &[]);
        assert_eq!(r.model, "qwen3.5:9b");
        assert_eq!(r.max_params, "9B");
        assert_eq!(r.action, AiAction::CreateOllama);
        assert_eq!(recommend(&hw(Some(("RTX 4090", "nvidia", 24_564)), 64), &[], true, None, &[]).model, "qwen3.5:27b");
        assert_eq!(recommend(&hw(Some(("RTX 3050", "nvidia", 4_096)), 16), &[], true, None, &[]).model, "qwen3.5:2b");
        // Sin gráfica: según la RAM.
        assert_eq!(recommend(&hw(None, 16), &[], false, None, &[]).model, "qwen3.5:4b");
        assert_eq!(recommend(&hw(None, 8), &[], false, None, &[]).model, "qwen3.5:2b");
        assert_eq!(recommend(&hw(None, 4), &[], false, None, &[]).model, "qwen3.5:0.8b");
        // La integrada de Intel no cuenta como gráfica.
        assert_eq!(recommend(&hw(Some(("Intel UHD", "intel", 2_048)), 16), &[], false, None, &[]).model, "qwen3.5:4b");
    }

    #[test]
    fn suggests_next_step() {
        let h = hw(Some(("RTX 5050", "nvidia", 8_151)), 16);
        let o = ("ollama".to_string(), true, false);
        assert_eq!(recommend(&h, &[], true, Some(&o), &[]).action, AiAction::EnableGpu);
        let o = ("ollama".to_string(), true, true);
        assert_eq!(recommend(&h, &[], true, Some(&o), &[]).action, AiAction::PullModel);
        let stopped = ("ollama".to_string(), false, true);
        assert_eq!(recommend(&h, &[], true, Some(&stopped), &[]).action, AiAction::StartOllama);
        let have = vec!["qwen3.5:9b".to_string()];
        let r = recommend(&h, &[], true, Some(&o), &have);
        assert_eq!(r.action, AiAction::Ready);
        assert_eq!(r.container.as_deref(), Some("ollama"));
        // AMD: LM Studio, que sí usa la gráfica.
        let r = recommend(&hw(Some(("Radeon RX 7800 XT", "amd", 16_384)), 32), &[], false, None, &[]);
        assert_eq!((r.tool.as_str(), r.action), ("lm-studio", AiAction::InstallApp));
        assert_eq!(r.model, "qwen3.5:9b");
    }

    #[test]
    fn reads_hardware_output() {
        let mut h = hw(None, 0);
        h.ram_mb = None;
        parse_hardware(
            "CPU|13th Gen Intel(R) Core(TM) i7-13620H\nRAM|16788992000\nGPU|Microsoft Basic Display Adapter|0\nGPU|Intel(R) UHD Graphics|134217728\nGPU|NVIDIA GeForce RTX 5050 Laptop GPU|8546942976\n",
            &mut h,
        );
        assert_eq!(h.cpu.as_deref(), Some("13th Gen Intel(R) Core(TM) i7-13620H"));
        assert_eq!(h.ram_mb, Some(16_011));
        assert_eq!(h.gpu.as_deref(), Some("NVIDIA GeForce RTX 5050 Laptop GPU"));
        assert_eq!((h.vram_mb, h.gpu_vendor.as_deref()), (Some(8_151), Some("nvidia")));
    }

    #[test]
    fn expands_env_paths() {
        std::env::set_var("DOCKLY_TEST_DIR", r"C:\x");
        assert_eq!(expand(r"%DOCKLY_TEST_DIR%\a.exe"), PathBuf::from(r"C:\x\a.exe"));
        assert_eq!(expand("sin%"), PathBuf::from("sin%"));
    }

    /// En este equipo, de verdad: imprime lo que detecta.
    #[tokio::test]
    #[ignore = "requiere Docker"]
    async fn reports_this_machine() {
        let docker = Docker::connect_with_local_defaults().ok();
        let r = report(docker.as_ref()).await;
        println!("{r:#?}");
        assert!(r.hardware.ram_mb.is_some());
    }
}
