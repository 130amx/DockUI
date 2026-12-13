//! Comandos IPC de la app NodeX instalada (detectarla y abrirla).

use crate::error::{AppError, AppResult};
use crate::extensions::nodex_app::{self, NodexApp};

/// ¿Está NodeX instalado? (lee el registro: va en un hilo aparte).
#[tauri::command]
pub async fn nodex_app_status() -> AppResult<NodexApp> {
    tauri::async_runtime::spawn_blocking(nodex_app::detect)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// Abre NodeX, opcionalmente en una nota.
#[tauri::command]
pub async fn nodex_app_open(note: Option<String>) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || nodex_app::open(note.as_deref()))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}
