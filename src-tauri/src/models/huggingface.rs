use serde::Serialize;
use ts_rs::TS;

/// Resultado de búsqueda en Hugging Face (solo repositorios con GGUF).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HfModel {
    /// `autor/nombre`
    pub id: String,
    #[ts(type = "number")]
    pub downloads: u64,
    #[ts(type = "number")]
    pub likes: u64,
    pub created_at: Option<String>,
    pub pipeline: Option<String>,
}

/// Una cuantización descargable de un repositorio.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HfQuant {
    /// p. ej. `Q4_K_M`
    pub quant: String,
    pub file: String,
    #[ts(type = "number")]
    pub size: u64,
    /// Referencia que entiende Ollama: `hf.co/autor/nombre:Q4_K_M`.
    pub ollama_ref: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HfRepo {
    pub id: String,
    pub quants: Vec<HfQuant>,
    /// Cuantizaciones que solo existen partidas en varios archivos (Ollama no las admite).
    pub split_only: Vec<String>,
}

/// Contenedor Ollama al que se puede descargar.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OllamaTarget {
    pub container: String,
    /// `None` si se puede usar; si no, el motivo.
    pub issue: Option<String>,
}

/// Progreso de una descarga, enviado por streaming.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
#[ts(export)]
pub enum PullEvent {
    Progress {
        status: String,
        #[ts(type = "number | null")]
        completed: Option<u64>,
        #[ts(type = "number | null")]
        total: Option<u64>,
    },
    Done,
    Error { message: String },
}
