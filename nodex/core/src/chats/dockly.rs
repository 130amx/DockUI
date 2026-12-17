//! Guarda las conversaciones del Chat de DockUI (modelos locales con Ollama).
//! DockUI las envía al terminar cada respuesta; también se pueden enviar todas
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
        if w.is_current(Source::DockUI, &chat.id, &stamp) {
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
            source: Source::DockUI,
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
        let dir = tmp.path().join("Chats/DockUI");
        let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert!(file.file_name().unwrap().to_string_lossy().ends_with("¿Cómo configuro nginx.md"));
        let md = std::fs::read_to_string(file).unwrap();
        assert!(md.contains("Así.") && !md.contains("a ver") && md.contains("## Asistente"));
        assert_eq!(save(tmp.path(), &[chat]).unwrap().unchanged, 1);
    }

    /// DockUI se llamaba Dockly: un vault con la carpeta, los enlaces y el tema
    /// antiguos pasa a los nombres nuevos sin duplicar ni perder chats.
    #[test]
    fn migrates_old_dockly_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let chat = DocklyChat {
            id: "x".into(),
            title: "Probando dockui".into(),
            model: None,
            updated_at: 1_796_000_000_000,
            messages: vec![DocklyMessage { role: "user".into(), content: "¿Cómo uso dockui con docker? dockui me gusta, dockui y docker.".into() }],
        };
        save(root, std::slice::from_ref(&chat)).unwrap();

        // Se deja el vault como lo dejaba Dockly.
        let old = |s: &str| {
            s.replace("Chats/DockUI", "Chats/Dockly")
                .replace("Temas/DockUI|DockUI", "Temas/Dockly|Dockly")
                .replace("|DockUI]]", "|Dockly]]")
                .replace("\"DockUI\"", "\"Dockly\"")
        };
        std::fs::rename(root.join("Chats/DockUI"), root.join("Chats/Dockly")).unwrap();
        std::fs::rename(root.join("Chats/DockUI.md"), root.join("Chats/Dockly.md")).unwrap();
        let note = std::fs::read_dir(root.join("Chats/Dockly")).unwrap().next().unwrap().unwrap().path();
        std::fs::write(&note, old(&std::fs::read_to_string(&note).unwrap())).unwrap();
        for f in [".nodex/chats.json", ".nodex/temas.json"] {
            let p = root.join(f);
            std::fs::write(&p, old(&std::fs::read_to_string(&p).unwrap())).unwrap();
        }
        let _ = std::fs::remove_file(root.join("Chats/Temas/DockUI.md"));
        assert!(std::fs::read_to_string(&note).unwrap().contains("[[Chats/Temas/Dockly|Dockly]]"));

        // Al volver a guardar: se migra y el chat no se duplica.
        let r = save(root, std::slice::from_ref(&chat)).unwrap();
        assert_eq!(r.unchanged, 1);
        assert!(!root.join("Chats/Dockly").exists() && !root.join("Chats/Dockly.md").exists());
        let notes: Vec<_> = std::fs::read_dir(root.join("Chats/DockUI")).unwrap().collect();
        assert_eq!(notes.len(), 1);
        let md = std::fs::read_to_string(notes[0].as_ref().unwrap().path()).unwrap();
        assert!(md.contains("[[Chats/Temas/DockUI|DockUI]]") && !md.contains("Dockly|"), "{md}");
        assert!(root.join("Chats/DockUI.md").is_file());
        assert!(root.join("Chats/Temas/DockUI.md").is_file());
        let state = std::fs::read_to_string(root.join(".nodex/chats.json")).unwrap();
        assert!(state.contains("Chats/DockUI/") && !state.contains("Chats/Dockly"));
        let temas = std::fs::read_to_string(root.join(".nodex/temas.json")).unwrap();
        assert!(temas.contains("\"DockUI\"") && temas.contains("dockui") && temas.contains("dockly"));
        // La segunda vez ya no hay nada que migrar.
        assert_eq!(save(root, &[chat]).unwrap().unchanged, 1);
    }
}
