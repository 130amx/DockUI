//! Comandos IPC de contenedores.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{containers, images, supervisor::Engine};
use crate::error::AppResult;
use crate::models::{ContainerAction, ContainerDetails, ContainerItem, CreateContainerSpec, CreateProgress};

#[tauri::command]
pub async fn list_containers(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<ContainerItem>> {
    containers::list(&engine.client().await?).await
}

#[tauri::command]
pub async fn container_action(
    engine: State<'_, Arc<Engine>>,
    id: String,
    action: ContainerAction,
) -> AppResult<()> {
    containers::action(&engine.client().await?, &id, action).await
}

#[tauri::command]
pub async fn remove_container(
    engine: State<'_, Arc<Engine>>,
    id: String,
    force: bool,
    remove_volumes: bool,
) -> AppResult<()> {
    containers::remove(&engine.client().await?, &id, force, remove_volumes).await
}

#[tauri::command]
pub async fn inspect_container(engine: State<'_, Arc<Engine>>, id: String) -> AppResult<ContainerDetails> {
    containers::inspect(&engine.client().await?, &id).await
}

#[tauri::command]
pub async fn create_container(
    engine: State<'_, Arc<Engine>>,
    spec: CreateContainerSpec,
    progress: Channel<CreateProgress>,
) -> AppResult<String> {
    let docker = engine.client().await?;
    containers::create(&docker, spec, |p| {
        let _ = progress.send(p);
    })
    .await
}

#[tauri::command]
pub async fn list_local_image_tags(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<String>> {
    images::local_tags(&engine.client().await?).await
}
