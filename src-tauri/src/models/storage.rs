//! Volúmenes y redes.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::KeyValue;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VolumeItem {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub created: Option<String>,
    /// Volumen anónimo (nombre aleatorio creado por Docker).
    pub anonymous: bool,
    pub compose_project: Option<String>,
    pub labels: Vec<KeyValue>,
    /// Contenedores (en cualquier estado) que lo montan, con la ruta de montaje.
    pub used_by: Vec<VolumeUse>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VolumeUse {
    pub container: String,
    pub destination: String,
    pub running: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateVolumeSpec {
    pub name: String,
    pub labels: Vec<KeyValue>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkItem {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    pub internal: bool,
    /// bridge, host y none: las crea Docker y no se pueden eliminar.
    pub builtin: bool,
    pub created: Option<String>,
    pub compose_project: Option<String>,
    pub containers: Vec<NetworkMember>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkMember {
    pub id: String,
    pub name: String,
    pub ipv4: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateNetworkSpec {
    pub name: String,
    /// "bridge" (por defecto) u otro driver instalado.
    pub driver: String,
    /// CIDR opcional, p. ej. 172.30.0.0/16
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    /// Sin salida a internet.
    pub internal: bool,
}
