//! Importa la exportación de claude.ai (Ajustes → Privacidad → Exportar datos).
//!
//! Los chats de claude.ai y de la app de Claude no se guardan en el PC: esta
//! exportación (un ZIP con `conversations.json`) es la forma oficial de
//! obtenerlos. Reimportar un ZIP más nuevo actualiza sin duplicar.

use std::io::Read;
use std::path::Path;

use serde_json::Value;

use super::{parse_time, title_from, Conversation, Msg, Source, SyncReport, Writer};
use crate::error::{AppError, AppResult};

/// Importa un ZIP de exportación o un `conversations.json` suelto.
pub fn import(root: &Path, file: &Path) -> AppResult<SyncReport> {
    let json = read_conversations(file)?;
    let list: Vec<Value> = serde_json::from_str(&json)
        .map_err(|_| AppError::InvalidInput("El archivo no tiene el formato de la exportación de claude.ai".into()))?;
    let mut w = Writer::new(root);
    for v in &list {
        let Some(id) = v.get("uuid").and_then(Value::as_str) else {
            w.report.failed += 1;
            continue;
        };
        let stamp = v.get("updated_at").and_then(Value::as_str).unwrap_or("").to_string();
        if !stamp.is_empty() && w.is_current(Source::ClaudeAi, id, &stamp) {
            w.skip();
            continue;
        }
        match parse(v) {
            Some(c) => w.write(&c, &stamp)?,
            None => w.report.failed += 1,
        }
    }
    w.finish(Some(Source::ClaudeAi))
}

fn read_conversations(file: &Path) -> AppResult<String> {
    let bad = |e: String| AppError::InvalidInput(format!("No se pudo leer «{}»: {e}", file.display()));
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return std::fs::read_to_string(file).map_err(|e| bad(e.to_string()));
    }
    let f = std::fs::File::open(file).map_err(|e| bad(e.to_string()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| bad("no es un ZIP válido".into()))?;
    let name = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().and_then(|e| e.name().ok().map(|n| n.to_string())))
        .find(|n| n.ends_with("conversations.json"))
        .ok_or_else(|| bad("no contiene conversations.json (¿es la exportación de claude.ai?)".into()))?;
    let mut out = String::new();
    zip.by_name(&name).map_err(|e| bad(e.to_string()))?.read_to_string(&mut out).map_err(|e| bad(e.to_string()))?;
    Ok(out)
}

fn parse(v: &Value) -> Option<Conversation> {
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    let id = s("uuid")?.to_string();
    let mut messages = Vec::new();
    for m in v.get("chat_messages")?.as_array()? {
        let user = m.get("sender").and_then(Value::as_str) == Some("human");
        let at = m.get("created_at").and_then(Value::as_str).and_then(parse_time);
        let mut text = message_text(m);
        for key in ["attachments", "files"] {
            for a in m.get(key).and_then(Value::as_array).into_iter().flatten() {
                if let Some(n) = a.get("file_name").and_then(Value::as_str) {
                    text.push_str(&format!("\n\n*[adjunto: {n}]*"));
                }
            }
        }
        let text = text.trim().to_string();
        if !text.is_empty() {
            messages.push(Msg { user, at, text });
        }
    }
    let first_user = messages.iter().find(|m| m.user).map(|m| m.text.clone()).unwrap_or_default();
    let title = s("name").map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| title_from(&first_user));
    let started = s("created_at").and_then(parse_time).or_else(|| messages.first().and_then(|m| m.at)).unwrap_or(0);
    let ended = s("updated_at").and_then(parse_time).unwrap_or(started);
    Some(Conversation {
        source: Source::ClaudeAi,
        id,
        title,
        project: None,
        cwd: None,
        model: s("model").map(str::to_string),
        started,
        ended,
        messages,
    })
}

/// Texto del mensaje: los bloques `content` si existen (más fieles), si no `text`.
fn message_text(m: &Value) -> String {
    let blocks: Vec<String> = m
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    if blocks.is_empty() {
        m.get("text").and_then(Value::as_str).unwrap_or("").to_string()
    } else {
        blocks.join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const EXPORT: &str = r#"[
      {"uuid":"c1","name":"Ideas para el TFG","created_at":"2026-11-03T09:00:00Z","updated_at":"2026-11-03T10:00:00Z",
       "chat_messages":[
         {"sender":"human","created_at":"2026-11-03T09:00:00Z","text":"Dame ideas","content":[{"type":"text","text":"Dame ideas"}],"attachments":[{"file_name":"notas.pdf"}]},
         {"sender":"assistant","created_at":"2026-11-03T09:00:10Z","text":"","content":[{"type":"text","text":"Aquí van."}]}]},
      {"uuid":"c2","name":"","created_at":"2026-11-04T09:00:00Z","updated_at":"2026-11-04T09:00:00Z",
       "chat_messages":[{"sender":"human","text":"Sin título aquí"}]},
      {"nada":true}
    ]"#;

    #[test]
    fn imports_a_zip_export() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("export.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        zip.start_file("conversations.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(EXPORT.as_bytes()).unwrap();
        zip.finish().unwrap();

        let vault = tmp.path().join("v");
        std::fs::create_dir_all(&vault).unwrap();
        let r = import(&vault, &zip_path).unwrap();
        assert_eq!((r.created, r.failed), (2, 1));
        let dir = vault.join("Chats/Claude/claude.ai");
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().any(|n| n.ends_with("Ideas para el TFG.md")), "{names:?}");
        assert!(names.iter().any(|n| n.ends_with("Sin título aquí.md")), "{names:?}");
        let note = std::fs::read_to_string(dir.join(names.iter().find(|n| n.contains("TFG")).unwrap())).unwrap();
        assert!(note.contains("*[adjunto: notas.pdf]*") && note.contains("Aquí van."));

        // Reimportar el mismo ZIP no cambia nada.
        let r = import(&vault, &zip_path).unwrap();
        assert_eq!((r.created, r.updated, r.unchanged), (0, 0, 2));
        assert!(import(&vault, &tmp.path().join("no.zip")).is_err());
    }
}
