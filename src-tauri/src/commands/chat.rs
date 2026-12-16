//! Comandos IPC del chat con modelos de IA en Docker.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::State;

use crate::docker::{ai::AiService, supervisor::Engine};
use crate::error::AppResult;
use crate::models::{AiDiscovery, ChatChunk, ChatMessage};

#[tauri::command]
pub async fn discover_ai_models(
    engine: State<'_, Arc<Engine>>,
    ai: State<'_, Arc<AiService>>,
) -> AppResult<AiDiscovery> {
    let docker = engine.client().await?;
    ai.discover(&docker).await
}

#[tauri::command]
pub fn chat_start(
    ai: State<'_, Arc<AiService>>,
    model_id: String,
    messages: Vec<ChatMessage>,
    tools: Option<bool>,
    channel: Channel<ChatChunk>,
) -> AppResult<u32> {
    ai.start_chat(&model_id, messages, tools.unwrap_or(false), channel)
}

#[tauri::command]
pub fn chat_cancel(ai: State<'_, Arc<AiService>>, id: u32) {
    ai.cancel_chat(id);
}
