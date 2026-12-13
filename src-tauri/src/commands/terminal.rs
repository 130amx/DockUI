//! Comandos IPC de logs, shell y consola Docker.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{cli, logs, shell::Shells, supervisor::Engine};
use crate::error::AppResult;
use crate::models::{CliEvent, LogEvent, ShellEvent};
use crate::tasks::Tasks;

/// Sigue los logs; devuelve el id de tarea (se detiene con `cancel_task`).
#[tauri::command]
pub async fn logs_follow(
    engine: State<'_, Arc<Engine>>,
    tasks: State<'_, Arc<Tasks>>,
    id: String,
    tail: u32,
    events: Channel<LogEvent>,
) -> AppResult<u32> {
    let docker = engine.client().await?;
    let tail = tail.clamp(1, 10_000);
    Ok(tasks.spawn(async move {
        logs::follow(&docker, &id, tail, |e| {
            let _ = events.send(e);
        })
        .await;
    }))
}

#[tauri::command]
pub async fn shell_open(
    engine: State<'_, Arc<Engine>>,
    shells: State<'_, Arc<Shells>>,
    container: String,
    cols: u16,
    rows: u16,
    events: Channel<ShellEvent>,
) -> AppResult<u32> {
    let docker = engine.client().await?;
    shells
        .open(docker, &container, cols.max(10), rows.max(4), move |e| {
            let _ = events.send(e);
        })
        .await
}

#[tauri::command]
pub async fn shell_write(shells: State<'_, Arc<Shells>>, id: u32, data: String) -> AppResult<()> {
    shells.write(id, &data).await
}

#[tauri::command]
pub async fn shell_resize(shells: State<'_, Arc<Shells>>, id: u32, cols: u16, rows: u16) -> AppResult<()> {
    shells.resize(id, cols.max(10), rows.max(4)).await
}

#[tauri::command]
pub fn shell_close(shells: State<'_, Arc<Shells>>, id: u32) {
    shells.close(id);
}

/// Valida un comando y dice si es destructivo (para pedir confirmación).
#[tauri::command]
pub fn cli_check(line: String) -> AppResult<bool> {
    Ok(cli::is_destructive(&cli::parse(&line)?))
}

#[tauri::command]
pub fn cli_run(tasks: State<'_, Arc<Tasks>>, line: String, events: Channel<CliEvent>) -> AppResult<u32> {
    let args = cli::parse(&line)?;
    Ok(tasks.spawn(async move {
        cli::run(args, move |e| {
            let _ = events.send(e);
        })
        .await;
    }))
}
