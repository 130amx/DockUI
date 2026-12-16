use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::PortBrief;

/// Fila de la lista de contenedores.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContainerItem {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    #[ts(type = "number")]
    pub created: i64,
    pub ports: Vec<PortBrief>,
    /// Proyecto de Docker Compose, si lo tiene.
    pub compose_project: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
    Pause,
    Unpause,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MountInfo {
    /// bind, volume, tmpfs…
    pub kind: String,
    pub name: Option<String>,
    pub source: String,
    pub destination: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkAttachment {
    pub name: String,
    pub ip_address: Option<String>,
    pub gateway: Option<String>,
}

/// Detalles completos de un contenedor (inspección).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContainerDetails {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub state: String,
    pub created: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub exit_code: Option<i64>,
    pub error: Option<String>,
    pub health: Option<String>,
    pub restart_count: i64,
    pub restart_policy: String,
    pub command: String,
    pub working_dir: Option<String>,
    pub env: Vec<KeyValue>,
    pub labels: Vec<KeyValue>,
    pub ports: Vec<PortBrief>,
    pub mounts: Vec<MountInfo>,
    pub networks: Vec<NetworkAttachment>,
    /// Tiene acceso a la gráfica.
    pub gpu: bool,
    /// Respuesta completa de `docker inspect`, formateada.
    pub raw: String,
}

// ── Creación ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PortSpec {
    /// Vacío = Docker elige un puerto libre.
    pub host_port: Option<u16>,
    pub container_port: u16,
    /// "tcp" | "udp"
    pub protocol: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VolumeSpec {
    /// Nombre de volumen o ruta del equipo.
    pub source: String,
    /// Ruta dentro del contenedor (absoluta).
    pub target: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateContainerSpec {
    pub image: String,
    pub name: Option<String>,
    pub ports: Vec<PortSpec>,
    pub env: Vec<KeyValue>,
    pub volumes: Vec<VolumeSpec>,
    /// "no" | "always" | "unless-stopped" | "on-failure"
    pub restart_policy: String,
    /// Comando que sustituye al de la imagen (opcional).
    pub command: Option<String>,
    pub start: bool,
    /// Dar al contenedor acceso a la gráfica NVIDIA (`--gpus all`).
    #[serde(default)]
    #[ts(optional)]
    pub gpu: Option<bool>,
}

/// Progreso de la creación, enviado por streaming.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "stage")]
#[ts(export)]
pub enum CreateProgress {
    /// Descargando la imagen (0–100 si se conoce).
    Pulling { percent: Option<f64>, message: String },
    Creating,
    Starting,
}
