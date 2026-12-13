//! Comandos IPC de volúmenes y redes.

use std::collections::HashMap;
use std::sync::Arc;

use tauri::State;

use crate::docker::{networks, supervisor::Engine, volumes};
use crate::error::AppResult;
use crate::models::{CreateNetworkSpec, CreateVolumeSpec, NetworkItem, PruneResult, VolumeItem};

#[tauri::command]
pub async fn list_volumes(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<VolumeItem>> {
    volumes::list(&engine.client().await?).await
}

#[tauri::command]
pub async fn volume_sizes(engine: State<'_, Arc<Engine>>) -> AppResult<HashMap<String, i64>> {
    volumes::sizes(&engine.client().await?).await
}

#[tauri::command]
pub async fn create_volume(engine: State<'_, Arc<Engine>>, spec: CreateVolumeSpec) -> AppResult<String> {
    volumes::create(&engine.client().await?, spec).await
}

#[tauri::command]
pub async fn remove_volume(engine: State<'_, Arc<Engine>>, name: String) -> AppResult<()> {
    volumes::remove(&engine.client().await?, &name).await
}

#[tauri::command]
pub async fn prune_volumes(engine: State<'_, Arc<Engine>>) -> AppResult<PruneResult> {
    volumes::prune(&engine.client().await?).await
}

#[tauri::command]
pub async fn list_networks(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<NetworkItem>> {
    networks::list(&engine.client().await?).await
}

#[tauri::command]
pub async fn create_network(engine: State<'_, Arc<Engine>>, spec: CreateNetworkSpec) -> AppResult<String> {
    networks::create(&engine.client().await?, spec).await
}

#[tauri::command]
pub async fn remove_network(engine: State<'_, Arc<Engine>>, id: String) -> AppResult<()> {
    networks::remove(&engine.client().await?, &id).await
}

#[tauri::command]
pub async fn connect_network(engine: State<'_, Arc<Engine>>, network: String, container: String) -> AppResult<()> {
    networks::connect(&engine.client().await?, &network, &container).await
}

#[tauri::command]
pub async fn disconnect_network(engine: State<'_, Arc<Engine>>, network: String, container: String) -> AppResult<()> {
    networks::disconnect(&engine.client().await?, &network, &container).await
}
