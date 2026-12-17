//! Comandos IPC del sistema y el dashboard. Solo traducen: la lógica vive en `docker/`.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{desktop, gpu, local_ai, stats::StatsHub, supervisor::Engine, system};
use crate::error::{AppError, AppResult};
use crate::models::{
    DashboardSummary, DesktopInstallProgress, DockerDesktopInfo, EngineStatus, GpuStatus, LocalAiReport,
    ResourceSample,
};
use crate::settings::{Settings, SettingsStore};

#[tauri::command]
pub fn get_engine_status(engine: State<'_, Arc<Engine>>) -> EngineStatus {
    engine.status()
}

#[tauri::command]
pub async fn retry_connection(engine: State<'_, Arc<Engine>>) -> AppResult<EngineStatus> {
    Ok(engine.retry().await)
}

/// Abre Docker Desktop desde su ruta de instalación estándar (sin argumentos del usuario).
#[tauri::command]
pub fn launch_docker_desktop(engine: State<'_, Arc<Engine>>) -> AppResult<()> {
    engine.launch_docker_desktop()
}

#[tauri::command]
pub fn get_settings(store: State<'_, Arc<SettingsStore>>) -> Settings {
    store.get()
}

#[tauri::command]
pub fn set_settings(store: State<'_, Arc<SettingsStore>>, mut settings: Settings) -> AppResult<Settings> {
    // El vault de NodeX solo se cambia con `nodex_open_vault` (que lo valida);
    // aquí se conserva aunque la interfaz envíe una copia antigua de los ajustes.
    settings.nodex_vault = store.get().nodex_vault;
    store
        .set(settings)
        .map_err(|e| AppError::Internal(format!("No se pudieron guardar los ajustes: {e}")))?;
    Ok(store.get())
}

#[tauri::command]
pub async fn get_dashboard_summary(engine: State<'_, Arc<Engine>>) -> AppResult<DashboardSummary> {
    let docker = engine.client().await?;
    system::dashboard_summary(&docker).await
}

/// Herramientas de IA local del equipo y cuál conviene según el hardware.
#[tauri::command]
pub async fn get_local_ai_report(engine: State<'_, Arc<Engine>>) -> AppResult<LocalAiReport> {
    let docker = engine.client().await.ok();
    Ok(local_ai::report(docker.as_ref()).await)
}

/// Versión de Docker Desktop instalada y la última publicada.
#[tauri::command]
pub async fn get_docker_desktop_info() -> DockerDesktopInfo {
    desktop::info().await
}

/// Descarga e instala (o actualiza) Docker Desktop y lo arranca.
/// Devuelve `true` si Windows necesita reiniciarse para terminar.
#[tauri::command]
pub async fn install_docker_desktop(
    engine: State<'_, Arc<Engine>>,
    progress: Channel<DesktopInstallProgress>,
) -> AppResult<bool> {
    let restart = desktop::install(|p| {
        let _ = progress.send(p);
    })
    .await?;
    if !restart {
        // Recién instalado: se abre para que el Engine arranque y Dockly conecte.
        let _ = engine.launch_docker_desktop();
    }
    Ok(restart)
}

/// La gráfica: uso, contenedores con acceso y modelos de Ollama cargados.
#[tauri::command]
pub async fn get_gpu_status(engine: State<'_, Arc<Engine>>) -> AppResult<GpuStatus> {
    let docker = engine.client().await?;
    gpu::status(&docker).await
}

/// Vuelve a crear un contenedor con acceso a la gráfica (mismos datos y nombre).
#[tauri::command]
pub async fn enable_container_gpu(engine: State<'_, Arc<Engine>>, id: String) -> AppResult<String> {
    let docker = engine.client().await?;
    gpu::enable(&docker, &id).await
}

#[tauri::command]
pub fn subscribe_resource_stats(
    hub: State<'_, Arc<StatsHub>>,
    engine: State<'_, Arc<Engine>>,
    channel: Channel<ResourceSample>,
) -> u32 {
    hub.subscribe(engine.inner().clone(), channel)
}

#[tauri::command]
pub fn unsubscribe_resource_stats(hub: State<'_, Arc<StatsHub>>, id: u32) {
    hub.unsubscribe(id);
}
