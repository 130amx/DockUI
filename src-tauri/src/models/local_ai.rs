//! Herramientas para usar modelos de IA en local y la recomendación según el equipo.

use serde::Serialize;
use ts_rs::TS;

/// Cómo está instalada una herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LocalAiKind {
    /// Contenedor de Docker.
    Container,
    /// Programa de Windows.
    App,
    /// Función de Docker Desktop (Model Runner).
    Docker,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalAiTool {
    /// "ollama-docker", "ollama-app", "lm-studio", "jan", "gpt4all",
    /// "model-runner", "localai", "vllm", "llama-cpp", "open-webui".
    pub id: String,
    pub name: String,
    pub kind: LocalAiKind,
    /// Está en marcha (el contenedor corre o el servidor responde).
    pub running: bool,
    /// Dónde responde su API, si responde.
    pub endpoint: Option<String>,
    /// Modelos que tiene descargados, si se pueden contar.
    pub models: Option<u32>,
    /// Detalle: nombre del contenedor, ruta, «usa la gráfica»…
    pub detail: Option<String>,
    /// Sus modelos aparecen en el Chat de DockUI.
    pub in_dockly: bool,
    /// Solo es una interfaz de chat (no descarga ni ejecuta modelos).
    pub ui_only: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HardwareProfile {
    pub cpu: Option<String>,
    pub cpu_threads: u32,
    /// Memoria RAM del equipo, en MB.
    pub ram_mb: Option<u32>,
    /// Gráfica principal (la de más memoria).
    pub gpu: Option<String>,
    /// Memoria de la gráfica en MB (exacta solo en NVIDIA).
    pub vram_mb: Option<u32>,
    /// "nvidia" | "amd" | "intel" | "other"
    pub gpu_vendor: Option<String>,
    pub docker_ready: bool,
}

/// Qué propone DockUI hacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AiAction {
    /// Crear el contenedor Ollama (con la gráfica si hay NVIDIA).
    CreateOllama,
    /// El contenedor Ollama existe pero está parado.
    StartOllama,
    /// El Ollama de Docker no usa la gráfica NVIDIA que hay.
    EnableGpu,
    /// Descargar el modelo recomendado en Ollama.
    PullModel,
    /// Todo listo: ya tienes lo recomendado.
    Ready,
    /// Instalar un programa externo (LM Studio con gráficas AMD/Intel).
    InstallApp,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiRecommendation {
    /// Herramienta recomendada (id de `LocalAiTool`).
    pub tool: String,
    pub tool_name: String,
    /// Por qué esa herramienta.
    pub tool_reason: String,
    /// Modelo recomendado (referencia de Ollama, p. ej. "qwen3.5:9b").
    pub model: String,
    /// Tamaño aproximado de la descarga, en MB.
    pub model_size_mb: u32,
    /// Por qué ese tamaño de modelo.
    pub model_reason: String,
    /// Modelo más grande que se puede usar con soltura (p. ej. "9B").
    pub max_params: String,
    pub action: AiAction,
    /// Contenedor Ollama al que se refiere la acción (gráfica o descarga).
    pub container: Option<String>,
    /// Para `InstallApp`: la web oficial.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalAiReport {
    pub hardware: HardwareProfile,
    pub tools: Vec<LocalAiTool>,
    pub recommendation: AiRecommendation,
}
