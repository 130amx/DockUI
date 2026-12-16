use serde::Serialize;
use ts_rs::TS;

/// Una gráfica NVIDIA del equipo, leída con `nvidia-smi`.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GpuInfo {
    pub name: String,
    pub driver: String,
    /// Memoria de la gráfica (VRAM), en MiB.
    pub memory_total_mb: u32,
    pub memory_used_mb: u32,
    /// Uso del procesador gráfico, 0–100.
    pub utilization: Option<u32>,
    /// Grados centígrados.
    pub temperature: Option<u32>,
    /// Consumo en vatios.
    pub power_watts: Option<f32>,
}

/// Contenedor que tiene acceso a la gráfica.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GpuContainer {
    pub id: String,
    pub name: String,
    pub running: bool,
}

/// Modelo cargado en Ollama y cuánto de él está en la gráfica.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GpuModel {
    pub name: String,
    /// Tamaño total en memoria, en bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// Parte en la memoria de la gráfica, en bytes.
    #[ts(type = "number")]
    pub size_vram: u64,
}

/// Todo lo que Dockly sabe de la gráfica.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GpuStatus {
    /// Vacío si no hay gráfica NVIDIA (o falta su driver).
    pub gpus: Vec<GpuInfo>,
    /// Docker puede pasar la gráfica a los contenedores (`--gpus all`).
    pub docker_ready: bool,
    /// Contenedores creados con acceso a la gráfica.
    pub containers: Vec<GpuContainer>,
    /// Contenedores de IA (Ollama, vLLM…) que irían más rápido con la gráfica.
    pub suggested: Vec<GpuContainer>,
    /// Modelos que Ollama tiene cargados ahora mismo.
    pub models: Vec<GpuModel>,
}
