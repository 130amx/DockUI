//! Comandos IPC de la extensión Hugging Face.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{ai::AiService, supervisor::Engine};
use crate::error::AppResult;
use crate::extensions::huggingface::HuggingFace;
use crate::models::{HfModel, HfRepo, OllamaDownloads, OllamaTarget, PullEvent};

#[tauri::command]
pub async fn hf_search(hf: State<'_, Arc<HuggingFace>>, query: String) -> AppResult<Vec<HfModel>> {
    hf.search(&query).await
}

#[tauri::command]
pub async fn hf_repo(hf: State<'_, Arc<HuggingFace>>, id: String) -> AppResult<HfRepo> {
    hf.repo(&id).await
}

#[tauri::command]
pub async fn hf_targets(engine: State<'_, Arc<Engine>>) -> AppResult<Vec<OllamaTarget>> {
    HuggingFace::targets(&engine.client().await?).await
}

#[tauri::command]
pub async fn hf_downloads(engine: State<'_, Arc<Engine>>, container: String) -> AppResult<OllamaDownloads> {
    HuggingFace::downloads(&engine.client().await?, &container).await
}

#[tauri::command]
pub async fn hf_pull(
    engine: State<'_, Arc<Engine>>,
    hf: State<'_, Arc<HuggingFace>>,
    container: String,
    reference: String,
    events: Channel<PullEvent>,
) -> AppResult<u32> {
    let docker = engine.client().await?;
    hf.start_pull(&docker, &container, &reference, move |e| {
        let _ = events.send(e);
    })
    .await
}

#[tauri::command]
pub fn hf_cancel_pull(hf: State<'_, Arc<HuggingFace>>, id: u32) {
    hf.cancel_pull(id);
}

#[tauri::command]
pub async fn delete_ai_model(ai: State<'_, Arc<AiService>>, model_id: String) -> AppResult<()> {
    ai.delete_model(&model_id).await
}
