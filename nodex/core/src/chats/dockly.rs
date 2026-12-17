//! Guarda las conversaciones del Chat de Dockly (modelos locales con Ollama).
//! Dockly las envía al terminar cada respuesta; también se pueden enviar todas
//! de golpe para importar las antiguas.

use std::path::Path;

use serde::Deserialize;
use ts_rs::TS;

use super::{title_from, Conversation, Msg, Source, SyncReport, Writer};
use crate::error::AppResult;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct DocklyChat {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    /// Última actualización (ms).
    #[ts(type = "number")]
    pub updated_at: i64,
    pub messages: Vec<DocklyMessage>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct DocklyMessage {
    /// "user" | "assistant"
    pub role: String,
    pub content: String,
}

pub fn save(root: &Path, chats: &[DocklyChat]) -> AppResult<SyncReport> {
    let mut w = Writer::new(root);
    for chat in chats {
        let stamp = format!("{}-{}", chat.updated_at, chat.messages.len());
        if w.is_current(Source::Dockly, &chat.id, &stamp) {
            w.skip();
            continue;
        }
        let messages: Vec<Msg> = chat
            .messages
            .iter()
            .filter(|m| m.role == "user" || m.role == "assistant")
            .map(|m| Msg { user: m.role == "user", at: None, text: strip_thinking(&m.content) })
            .filter(|m| !m.text.is_empty())
            .collect();
        let first = messages.iter().find(|m| m.user).map(|m| m.text.clone()).unwrap_or_default();
        let title = if chat.title.trim().is_empty() || chat.title == "Nueva conversación" {
            title_from(&first)
        } else {
            chat.title.clone()
        };
        let c = Conversation {
            source: Source::Dockly,
            id: chat.id.clone(),
            title,
            project: None,
            cwd: None,
            model: chat.model.clone(),
            started: chat.updated_at,
            ended: chat.updated_at,
            messages,
            files: Vec::new(),
        };
        w.write(&c, &stamp)?;
    }
    w.finish(None)
}

/// El razonamiento (`<think>…</think>`) de los modelos locales no se guarda.
fn strip_thinking(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<think>") {
        out.push_str(&rest[..i]);
        match rest[i..].find("</think>") {
            Some(j) => rest = &rest[i + j + "</think>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_dockly_chats() {
        let tmp = tempfile::tempdir().unwrap();
        let chat = DocklyChat {
            id: "x".into(),
            title: "Nueva conversación".into(),
            model: Some("qwen3".into()),
            updated_at: 1_796_000_000_000,
            messages: vec![
                DocklyMessage { role: "user".into(), content: "¿Cómo configuro nginx?".into() },
                DocklyMessage { role: "assistant".into(), content: "<think>a ver</think>Así.".into() },
            ],
        };
        let r = save(tmp.path(), std::slice::from_ref(&chat)).unwrap();
        assert_eq!(r.created, 1);
        let dir = tmp.path().join("Chats/Dockly");
        let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert!(file.file_name().unwrap().to_string_lossy().ends_with("¿Cómo configuro nginx.md"));
        let md = std::fs::read_to_string(file).unwrap();
        assert!(md.contains("Así.") && !md.contains("a ver") && md.contains("## Asistente"));
        assert_eq!(save(tmp.path(), &[chat]).unwrap().unchanged, 1);
    }
}
