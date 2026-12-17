use serde::Serialize;
use ts_rs::TS;

/// Estado de la conexión con Docker Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EngineState {
    Connecting,
    Connected,
    NotInstalled,
    NotRunning,
    PermissionDenied,
    Error,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EngineInfo {
    pub version: String,
    pub api_version: String,
    pub os_type: String,
    pub arch: String,
    pub kernel_version: String,
    pub operating_system: String,
    pub host_name: String,
    pub cpus: u32,
    #[ts(type = "number")]
    pub memory_total: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EngineStatus {
    pub state: EngineState,
    /// Endpoint al que se intenta conectar (p. ej. `npipe:////./pipe/docker_engine`).
    pub endpoint: String,
    /// Detalle técnico del último error, si lo hay.
    pub message: Option<String>,
    pub info: Option<EngineInfo>,
    /// Docker Desktop está instalado y se puede lanzar desde DockUI.
    pub docker_desktop_available: bool,
    /// DockUI ha abierto Docker Desktop y está esperando a que el Engine responda.
    pub launching: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContainerCounts {
    pub total: u32,
    pub running: u32,
    pub paused: u32,
    pub stopped: u32,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageCounts {
    pub total: u32,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PortBrief {
    pub private_port: u16,
    pub public_port: Option<u16>,
    pub ip: Option<String>,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContainerBrief {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, paused, created, restarting, removing, dead
    pub state: String,
    /// Texto de estado de Docker ("Up 3 minutes").
    pub status: String,
    /// Unix (segundos).
    #[ts(type = "number")]
    pub created: i64,
    pub ports: Vec<PortBrief>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DashboardSummary {
    pub containers: ContainerCounts,
    pub images: ImageCounts,
    pub volumes: u32,
    pub networks: u32,
    pub recent: Vec<ContainerBrief>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContainerUsage {
    pub id: String,
    pub name: String,
    /// Porcentaje sobre la capacidad total del host (0–100).
    pub cpu_percent: f64,
    #[ts(type = "number")]
    pub memory_used: u64,
}

/// Muestra agregada de recursos de todos los contenedores en ejecución.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceSample {
    /// Unix (milisegundos).
    #[ts(type = "number")]
    pub timestamp: i64,
    /// Porcentaje sobre la capacidad total de CPU del host (0–100).
    pub cpu_percent: f64,
    #[ts(type = "number")]
    pub memory_used: u64,
    #[ts(type = "number")]
    pub memory_total: u64,
    pub running: u32,
    /// Consumo por contenedor en ejecución, de mayor a menor.
    pub containers: Vec<ContainerUsage>,
}

/// Evento del Engine reenviado al frontend (solo para invalidar cachés).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DockerEvent {
    /// container, image, volume, network…
    pub kind: String,
    pub action: String,
    pub id: Option<String>,
}

/// Docker Desktop: versión instalada y la última publicada por Docker.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DockerDesktopInfo {
    /// Versión instalada (p. ej. "4.98.0"); `None` si no está instalado.
    pub installed: Option<String>,
    /// Última versión publicada; `None` si no se pudo consultar (sin internet…).
    pub latest: Option<String>,
    /// Tamaño del instalador, en bytes.
    #[ts(type = "number | null")]
    pub download_size: Option<u64>,
    /// Hay una versión más nueva que la instalada.
    pub update_available: bool,
    /// DockUI puede instalarlo por ti (Windows de 64 bits).
    pub can_install: bool,
}

/// Progreso de la instalación o actualización de Docker Desktop.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "stage")]
#[ts(export)]
pub enum DesktopInstallProgress {
    /// Descargando el instalador oficial.
    Downloading {
        #[ts(type = "number")]
        downloaded: u64,
        #[ts(type = "number | null")]
        total: Option<u64>,
    },
    /// Comprobando la firma digital del instalador.
    Verifying,
    /// Instalando: Windows pide permiso de administrador.
    Installing,
    /// Terminado. `restart`: Windows necesita reiniciarse para acabar (WSL).
    Done { restart: bool },
}
