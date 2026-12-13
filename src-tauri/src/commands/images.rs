//! Comandos IPC de imágenes.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{images, supervisor::Engine};
use crate::error::AppResult;
use crate::models::{HubImage, ImageDetails, ImageItem, PruneResult, PullEvent};
use crate::tasks::Tasks;

#[tauri::command]
pub async fn list_images(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<ImageItem>> {
    images::list(&engine.client().await?).await
}

#[tauri::command]
pub async fn inspect_image(engine: State<'_, Arc<Engine>>, id: String) -> AppResult<ImageDetails> {
    images::inspect(&engine.client().await?, &id).await
}

#[tauri::command]
pub async fn remove_image(engine: State<'_, Arc<Engine>>, id: String) -> AppResult<()> {
    images::remove(&engine.client().await?, &id).await
}

#[tauri::command]
pub async fn prune_images(engine: State<'_, Arc<Engine>>) -> AppResult<PruneResult> {
    images::prune_dangling(&engine.client().await?).await
}

#[tauri::command]
pub async fn search_hub(engine: State<'_, Arc<Engine>>, term: String) -> AppResult<Vec<HubImage>> {
    images::search_hub(&engine.client().await?, &term).await
}

/// Descarga en segundo plano. Devuelve `(id de tarea, referencia normalizada)`.
#[tauri::command]
pub async fn pull_image(
    engine: State<'_, Arc<Engine>>,
    tasks: State<'_, Arc<Tasks>>,
    reference: String,
    events: Channel<PullEvent>,
) -> AppResult<(u32, String)> {
    let reference = images::validate_ref(&reference)?;
    let docker = engine.client().await?;
    let r = reference.clone();
    let id = tasks.spawn(async move {
        let result = images::pull(&docker, &r, |p, status| {
            let _ = events.send(PullEvent::Progress {
                status,
                completed: (p.total > 0).then_some(p.completed),
                total: (p.total > 0).then_some(p.total),
            });
        })
        .await;
        let _ = events.send(match result {
            Ok(()) => PullEvent::Done,
            Err(e) => PullEvent::Error { message: e.to_string() },
        });
    });
    Ok((id, reference))
}

#[tauri::command]
pub fn cancel_task(tasks: State<'_, Arc<Tasks>>, id: u32) {
    tasks.cancel(id);
}
