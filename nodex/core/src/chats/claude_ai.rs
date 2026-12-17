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

/// Importa un ZIP de exportación o un `conversations.json` suelto. Del ZIP
/// se importan también los proyectos, la memoria y los artefactos (ver
/// `claude_extras`); con la exportación por partes, cada parte por separado.
pub fn import(root: &Path, file: &Path) -> AppResult<SyncReport> {
    let (json, mut zip) = read_export(file)?;
    let mut w = Writer::new(root);
    if let Some(json) = json {
        let list: Vec<Value> = serde_json::from_str(&json)
            .map_err(|_| AppError::InvalidInput("El archivo no tiene el formato de la exportación de claude.ai".into()))?;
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
    }
    if let Some(zip) = zip.as_mut() {
        super::claude_extras::import(root, zip, &mut w.report)?;
        w.touch(Source::ClaudeAi);
    }
    w.finish(Some(Source::ClaudeAi))
}

type Zip = zip::ZipArchive<std::fs::File>;

/// `conversations.json` (si lo hay) y, si es un ZIP con proyectos, memoria o
/// artefactos, el ZIP abierto para importarlos.
fn read_export(file: &Path) -> AppResult<(Option<String>, Option<Zip>)> {
    let bad = |e: String| AppError::InvalidInput(format!("No se pudo leer «{}»: {e}", file.display()));
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return std::fs::read_to_string(file).map(|s| (Some(s), None)).map_err(|e| bad(e.to_string()));
    }
    let f = std::fs::File::open(file).map_err(|e| bad(e.to_string()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| bad("no es un ZIP válido".into()))?;
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let extras = super::claude_extras::present(&names);
    let Some(name) = names.iter().find(|n| n.ends_with("conversations.json")).cloned() else {
        if extras {
            return Ok((None, Some(zip)));
        }
        return Err(match super::exports::part_category(file) {
            // Exportación por partes: eligió light_metadata-000.zip, feedback-000.zip…
            Some(cat) if cat != "conversations" => {
                bad(format!("es la parte «{cat}» de la exportación; los chats están en conversations-000.zip"))
            }
            _ => bad("no contiene conversations.json (¿es la exportación de claude.ai?)".into()),
        });
    };
    let mut out = String::new();
    zip.by_name(&name).map_err(|e| bad(e.to_string()))?.read_to_string(&mut out).map_err(|e| bad(e.to_string()))?;
    Ok((Some(out), extras.then_some(zip)))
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
    let files = super::claude_extras::chat_files(v.get("chat_messages")?.as_array()?);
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
        files,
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

        // Exportación por partes: si se elige otra parte, se dice cuál hay que elegir.
        let meta = tmp.path().join("light_metadata-000.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&meta).unwrap());
        zip.start_file("users.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"[]").unwrap();
        zip.finish().unwrap();
        let err = import(&vault, &meta).unwrap_err().to_string();
        assert!(err.contains("conversations-000.zip"), "{err}");
    }
}

/// Resumen de una conversación de la app de Claude, guardado por Claude
/// mismo con la herramienta `save_chat` de nodex-mcp (la app no guarda los
/// chats en el PC; la exportación trae luego el texto completo).
#[derive(Debug, Clone)]
pub struct ChatSummary {
    /// Id devuelto la primera vez: con él, la misma conversación se actualiza.
    pub id: Option<String>,
    pub title: String,
    /// Lo que pidió el usuario, en una o dos frases.
    pub request: String,
    /// Resumen en Markdown: qué se hizo, decisiones, resultados.
    pub summary: String,
    /// Temas o notas relacionadas: se enlazan como `[[tema]]`.
    pub topics: Vec<String>,
}

/// Carpeta (dentro de `Chats/Claude/claude.ai`) de los resúmenes.
pub const SUMMARIES: &str = "Resúmenes de la app";

/// Guarda (o actualiza) un resumen. Devuelve (id, ruta de la nota).
pub fn save_summary(root: &Path, s: &ChatSummary) -> AppResult<(String, String)> {
    let title = s.title.trim();
    if title.is_empty() || s.summary.trim().is_empty() {
        return Err(AppError::InvalidInput("Faltan el título o el resumen".into()));
    }
    let now = chrono::Local::now().timestamp_millis();
    let id = s
        .id
        .as_deref()
        .map(str::trim)
        .filter(|i| i.starts_with("app-") && i.len() <= 40 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .map(str::to_string)
        .unwrap_or_else(|| format!("app-{now:x}"));
    let mut text = s.summary.trim().to_string();
    let topics: Vec<String> = s
        .topics
        .iter()
        .map(|t| t.trim().trim_start_matches("[[").trim_end_matches("]]").replace(['[', ']', '|', '\n'], ""))
        .filter(|t| !t.is_empty())
        .take(12)
        .collect();
    if !topics.is_empty() {
        let links: Vec<String> = topics.iter().map(|t| format!("[[{t}]]")).collect();
        text.push_str(&format!("\n\n**Temas:** {}", links.join(" · ")));
    }
    let mut messages = Vec::new();
    if !s.request.trim().is_empty() {
        messages.push(Msg { user: true, at: Some(now), text: s.request.trim().to_string() });
    }
    messages.push(Msg { user: false, at: Some(now), text });

    let mut w = Writer::new(root);
    // La fecha de inicio es la de la primera vez que se guardó.
    let started = w.started(Source::ClaudeAi, &id).unwrap_or(now);
    let c = Conversation {
        source: Source::ClaudeAi,
        id: id.clone(),
        title: title_from(title),
        project: Some(SUMMARIES.to_string()),
        cwd: None,
        model: None,
        started,
        ended: now,
        messages,
        files: Vec::new(),
    };
    w.write(&c, &now.to_string())?;
    let path = w.path_of(Source::ClaudeAi, &id).unwrap_or_default();
    w.finish(None)?;
    Ok((id, path))
}

#[cfg(test)]
mod summary_tests {
    use super::*;

    #[test]
    fn saves_and_updates_a_summary() {
        let d = tempfile::tempdir().unwrap();
        let s = ChatSummary {
            id: None,
            title: "Configurar Nginx".into(),
            request: "Cómo pongo Nginx delante de mi app".into(),
            summary: "Proxy inverso en el puerto 80 hacia el 3000.".into(),
            topics: vec!["Nginx".into(), "[[Servidor casero]]".into()],
        };
        let (id, path) = save_summary(d.path(), &s).unwrap();
        assert!(id.starts_with("app-"));
        assert!(path.starts_with("Chats/Claude/claude.ai/Resúmenes de la app/"), "{path}");
        let body = std::fs::read_to_string(d.path().join(&path)).unwrap();
        assert!(body.contains("fuente: claude-ai") && body.contains("[[Servidor casero]]") && body.contains("puerto 80"), "{body}");

        // Con el mismo id se actualiza la misma nota.
        let again = ChatSummary { id: Some(id.clone()), summary: "Ahora también con HTTPS.".into(), ..s };
        let (id2, path2) = save_summary(d.path(), &again).unwrap();
        assert_eq!((id2, path2.clone()), (id, path));
        assert!(std::fs::read_to_string(d.path().join(&path2)).unwrap().contains("HTTPS"));
        // Un id inventado no se usa tal cual.
        let bad = ChatSummary { id: Some("../../x".into()), ..again };
        assert!(save_summary(d.path(), &bad).unwrap().0.starts_with("app-"));
    }
}
