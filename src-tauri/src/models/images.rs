use serde::Serialize;
use ts_rs::TS;

use super::KeyValue;

/// Fila de la lista de imágenes.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageItem {
    pub id: String,
    /// `repo:etiqueta`; vacío si la imagen no tiene etiqueta (huérfana).
    pub tags: Vec<String>,
    #[ts(type = "number")]
    pub size: i64,
    #[ts(type = "number")]
    pub created: i64,
    /// Contenedores (en cualquier estado) que la usan.
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageLayer {
    pub created_by: String,
    #[ts(type = "number")]
    pub size: i64,
    #[ts(type = "number")]
    pub created: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageDetails {
    pub id: String,
    pub tags: Vec<String>,
    pub digests: Vec<String>,
    #[ts(type = "number")]
    pub size: i64,
    pub created: Option<String>,
    pub platform: String,
    pub author: Option<String>,
    pub command: String,
    pub working_dir: Option<String>,
    pub user: Option<String>,
    pub exposed_ports: Vec<String>,
    pub volumes: Vec<String>,
    pub env: Vec<KeyValue>,
    pub labels: Vec<KeyValue>,
    pub layers: Vec<ImageLayer>,
    pub used_by: Vec<String>,
    pub raw: String,
}

/// Resultado de búsqueda en Docker Hub.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HubImage {
    pub name: String,
    pub description: String,
    #[ts(type = "number")]
    pub stars: i64,
    pub official: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PruneResult {
    pub deleted: u32,
    #[ts(type = "number")]
    pub space_reclaimed: i64,
}
