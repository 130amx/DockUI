use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Origen de un modelo de IA detectado en Docker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AiSource {
    /// Contenedor con la imagen de Ollama y el puerto 11434 publicado.
    Ollama,
    /// Docker Model Runner (API compatible con OpenAI).
    ModelRunner,
}

/// Modelo de IA disponible para chatear.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiModel {
    /// Identificador estable: `origen/proveedor/modelo`.
    pub id: String,
    /// Nombre del modelo (p. ej. `qwen2.5-coder:7b`).
    pub name: String,
    pub source: AiSource,
    /// Contenedor que lo sirve, o "Docker Model Runner".
    pub provider: String,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// p. ej. "7.6B".
    pub parameter_size: Option<String>,
    /// p. ej. "Q4_K_M".
    pub quantization: Option<String>,
    pub family: Option<String>,
    /// Entiende imágenes (capacidad «vision» de Ollama).
    pub vision: bool,
    /// Contexto máximo que admite el modelo, en tokens.
    pub context_length: Option<u32>,
    /// URL base del servicio (solo informativa: el backend resuelve el modelo por `id`).
    #[serde(skip)]
    #[ts(skip)]
    pub endpoint: String,
}

/// Servicio de IA encontrado que no se pudo usar (para explicarlo en la interfaz).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiProviderIssue {
    pub provider: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiDiscovery {
    pub models: Vec<AiModel>,
    pub issues: Vec<AiProviderIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatMessage {
    /// "system" | "user" | "assistant"
    pub role: String,
    pub content: String,
    /// Imágenes adjuntas, en base64 (solo modelos con visión de Ollama).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub images: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChatStats {
    pub tokens: u32,
    pub tokens_per_second: Option<f64>,
}

/// Fragmento de la respuesta en streaming.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
#[ts(export)]
pub enum ChatChunk {
    /// Antes de responder: `true` mientras el modelo se carga en memoria,
    /// `false` cuando ya está cargado y lee la conversación.
    Loading { loading: bool },
    /// Texto nuevo de la respuesta.
    Delta { text: String },
    /// El modelo pidió usar una herramienta (modo herramientas; no se ejecuta).
    ToolCall {
        name: String,
        #[ts(type = "Record<string, unknown>")]
        arguments: serde_json::Value,
        /// "read" (solo lee) | "write" (pediría permiso) | "danger" (borra, ejecuta, descarga).
        level: String,
    },
    /// Fin de la respuesta.
    Done { stats: Option<ChatStats> },
    Error { message: String },
}
