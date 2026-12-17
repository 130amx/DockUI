//! Importa las conversaciones de Claude Code (`%USERPROFILE%\.claude\projects`).
//!
//! Cada sesión es un `.jsonl`: una línea por evento. El formato no es una API
//! pública, así que se lee con tolerancia: lo que no se entiende se ignora y
//! una sesión ilegible cuenta como fallida sin parar las demás.
//!
//! Se guardan tus mensajes y las respuestas en texto. Las herramientas que usó
//! Claude quedan en una línea cada una; sus resultados, el razonamiento interno
//! y los avisos del sistema (`<system-reminder>`) no se copian.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{parse_time, title_from, Conversation, Msg, Source, Writer};
use crate::error::AppResult;

/// `%USERPROFILE%\.claude\projects`.
pub fn projects_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("projects"))
}

/// Archivos de sesión (`<proyecto>/<sesión>.jsonl`).
pub fn sessions() -> Vec<PathBuf> {
    let Some(dir) = projects_dir() else { return Vec::new() };
    sessions_in(&dir)
}

fn sessions_in(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(dir) else { return out };
    for p in projects.flatten() {
        let Ok(files) = std::fs::read_dir(p.path()) else { continue };
        for f in files.flatten() {
            let path = f.path();
            if path.extension().is_some_and(|e| e == "jsonl") && path.is_file() {
                out.push(path);
            }
        }
    }
    out
}

/// Sincroniza todas las sesiones con el vault.
pub fn sync(root: &Path) -> AppResult<super::SyncReport> {
    sync_from(root, &sessions())
}

pub fn sync_from(root: &Path, files: &[PathBuf]) -> AppResult<super::SyncReport> {
    let mut w = Writer::new(root);
    for file in files {
        let id = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let stamp = std::fs::metadata(file)
            .map(|m| format!("{}-{}", m.len(), crate::fs::millis(m.modified())))
            .unwrap_or_default();
        if w.is_current(Source::ClaudeCode, &id, &stamp) {
            w.skip();
            continue;
        }
        match std::fs::read_to_string(file).ok().and_then(|s| parse(&id, &s)) {
            Some(c) => w.write(&c, &stamp)?,
            None => w.report.failed += 1,
        }
    }
    w.finish(Some(Source::ClaudeCode))
}

/// Convierte una sesión en conversación. `None` si no se entiende nada.
pub fn parse(id: &str, jsonl: &str) -> Option<Conversation> {
    let mut title: Option<String> = None;
    let mut agent: Option<String> = None;
    let mut cwd: Option<String> = None;
    let mut relocated: Option<String> = None;
    let mut model: Option<String> = None;
    let mut messages: Vec<Msg> = Vec::new();
    let mut understood = false;

    for line in jsonl.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        understood = true;
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        match v.get("type").and_then(Value::as_str) {
            Some("custom-title") => title = s("customTitle").or(title),
            Some("agent-name") => agent = s("agentName").or(agent),
            Some("relocated") => relocated = s("relocatedCwd").or(relocated),
            Some(kind @ ("user" | "assistant")) => {
                if v.get("isSidechain").and_then(Value::as_bool) == Some(true)
                    || v.get("isMeta").and_then(Value::as_bool) == Some(true)
                {
                    continue;
                }
                if cwd.is_none() {
                    cwd = s("cwd");
                }
                let at = s("timestamp").as_deref().and_then(parse_time);
                let Some(msg) = v.get("message") else { continue };
                if kind == "user" {
                    let compact = v.get("isCompactSummary").and_then(Value::as_bool) == Some(true);
                    if let Some(text) = user_text(msg.get("content")?) {
                        let text = if compact {
                            format!("> **Resumen automático** de la parte anterior de la conversación.\n\n{text}")
                        } else {
                            text
                        };
                        messages.push(Msg { user: true, at, text });
                    }
                } else {
                    if let Some(m) = msg.get("model").and_then(Value::as_str) {
                        if !m.starts_with('<') {
                            model = Some(m.to_string());
                        }
                    }
                    let parts = assistant_parts(msg.get("content"));
                    if parts.is_empty() {
                        continue;
                    }
                    match messages.last_mut() {
                        Some(last) if !last.user => {
                            for p in parts {
                                append(&mut last.text, &p);
                            }
                        }
                        _ => {
                            let mut text = String::new();
                            for p in parts {
                                append(&mut text, &p);
                            }
                            messages.push(Msg { user: false, at, text });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !understood {
        return None;
    }
    messages.iter_mut().for_each(|m| finish_text(&mut m.text));
    let cwd = relocated.or(cwd);
    let first_user = messages.iter().find(|m| m.user).map(|m| m.text.clone()).unwrap_or_default();
    let started = messages.iter().find_map(|m| m.at).unwrap_or(0);
    let ended = messages.iter().rev().find_map(|m| m.at).unwrap_or(started);
    Some(Conversation {
        source: Source::ClaudeCode,
        id: id.to_string(),
        title: title.or(agent).unwrap_or_else(|| title_from(&first_user)),
        project: cwd.as_deref().map(project_name),
        cwd,
        model,
        started,
        ended,
        messages,
        // Los archivos de Claude Code ya están en el PC, en su proyecto.
        files: Vec::new(),
    })
}

/// Nombre del proyecto a partir de la carpeta de trabajo.
fn project_name(cwd: &str) -> String {
    let lower = cwd.to_lowercase();
    if lower.contains("scratch-workspaces") || lower.contains(r"\appdata\") {
        return "Sin proyecto".into();
    }
    cwd.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or("Sin proyecto").into()
}

/// Une trozos: las líneas de herramientas van seguidas (una lista), el resto
/// separado por un párrafo. `\u{0}` marca "lo último fue una herramienta" y se
/// quita al terminar (ver [`finish_text`]).
fn append(out: &mut String, part: &str) {
    let after_tool = out.ends_with('\u{0}');
    if after_tool {
        out.pop();
    }
    let tool = part.starts_with("- `");
    if !out.is_empty() {
        out.push_str(if after_tool && tool { "\n" } else { "\n\n" });
    }
    out.push_str(part);
    if tool {
        out.push('\u{0}');
    }
}

fn finish_text(t: &mut String) {
    t.retain(|c| c != '\u{0}');
}

fn assistant_parts(content: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    match content {
        Some(Value::String(s)) if !s.trim().is_empty() => out.push(s.trim().to_string()),
        Some(Value::Array(blocks)) => {
            for b in blocks {
                match b.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(t) = b.get("text").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) {
                            out.push(t.to_string());
                        }
                    }
                    Some("tool_use") => out.push(tool_line(b)),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    out
}

/// `- `Bash` · Ejecuta los tests` (una línea por herramienta).
fn tool_line(b: &Value) -> String {
    let name = b.get("name").and_then(Value::as_str).unwrap_or("herramienta");
    let name = name.rsplit("__").next().unwrap_or(name);
    let input = b.get("input");
    let detail = ["description", "action_summary", "command", "file_path", "path", "pattern", "query", "url", "skill", "prompt"]
        .iter()
        .find_map(|k| input.and_then(|i| i.get(*k)).and_then(Value::as_str))
        .map(|s| {
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = one.chars().take(110).collect();
            if one.chars().count() > 110 { format!("{short}…") } else { short }
        });
    match detail {
        Some(d) => format!("- `{name}` · {}", d.replace('`', "'")),
        None => format!("- `{name}`"),
    }
}

/// Texto que escribió el usuario, sin avisos del sistema ni resultados de herramientas.
fn user_text(content: &Value) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    match content {
        Value::String(s) => parts.push(s.clone()),
        Value::Array(blocks) => {
            for b in blocks {
                match b.get("type").and_then(Value::as_str) {
                    Some("tool_result") => return None,
                    Some("text") => parts.push(b.get("text").and_then(Value::as_str).unwrap_or("").to_string()),
                    Some("image") => parts.push("*[imagen]*".into()),
                    Some("document") => parts.push("*[documento]*".into()),
                    _ => {}
                }
            }
        }
        _ => return None,
    }
    let text = clean(&parts.join("\n\n"));
    (!text.is_empty()).then_some(text)
}

/// Quita bloques que no escribió la persona.
fn clean(text: &str) -> String {
    let mut s = text.to_string();
    for tag in [
        "system-reminder",
        "local-command-stdout",
        "local-command-stderr",
        "local-command-caveat",
        "command-message",
        "task-notification",
        "ide_opened_file",
        "ide_selection",
    ] {
        s = strip_tag(&s, tag);
    }
    // Texto pegado: se conserva el contenido, sin la etiqueta que lo envuelve.
    s = unwrap_tag(&s, "pasted_content", "*Texto pegado:*\n\n");
    // `/comando args` en lugar de las etiquetas que lo envuelven.
    if let Some(name) = between(&s, "<command-name>", "</command-name>") {
        let args = between(&s, "<command-args>", "</command-args>").unwrap_or_default();
        s = format!("`{} {}`", name.trim(), args.trim()).replace(" `", "`");
    }
    let s = s.trim();
    if s.starts_with("Caveat: The messages below") {
        return String::new();
    }
    if s == "[Request interrupted by user]" || s == "[Request interrupted by user for tool use]" {
        return "*(interrumpido)*".into();
    }
    s.to_string()
}

fn between(s: &str, open: &str, close: &str) -> Option<String> {
    let a = s.find(open)? + open.len();
    let b = s[a..].find(close)? + a;
    Some(s[a..b].to_string())
}

/// Sustituye `<tag …>` por `prefix` y quita `</tag>`, conservando el contenido.
fn unwrap_tag(s: &str, tag: &str, prefix: &str) -> String {
    // Cierres primero (`</tag>` o `</tag id="…">`), luego aperturas.
    let s = replace_tags(s, &format!("</{tag}"), "");
    replace_tags(&s, &format!("<{tag}"), prefix)
}

/// Sustituye cada `start…>` por `with`.
fn replace_tags(s: &str, start: &str, with: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(start) {
        out.push_str(&rest[..i]);
        let Some(end) = rest[i..].find('>') else { break };
        out.push_str(with);
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out
}

fn strip_tag(s: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        match rest[i..].find(&close) {
            Some(j) => rest = &rest[i + j + close.len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"type":"queue-operation","operation":"enqueue"}
{"type":"user","isSidechain":false,"cwd":"C:\\Users\\a\\Desktop\\DockUI","timestamp":"2026-12-11T10:00:00Z","message":{"role":"user","content":[{"type":"text","text":"<system-reminder>secreto: a@b.c</system-reminder>Haz la fase 2"}]}}
{"type":"assistant","isSidechain":false,"timestamp":"2026-12-11T10:00:05Z","message":{"model":"claude-opus-5-5","content":[{"type":"thinking","thinking":"privado"},{"type":"text","text":"Voy."}]}}
{"type":"assistant","isSidechain":false,"timestamp":"2026-12-11T10:00:06Z","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"cargo test","description":"Run tests"}}]}}
{"type":"assistant","isSidechain":false,"timestamp":"2026-12-11T10:00:07Z","message":{"content":[{"type":"tool_use","name":"mcp__x__Read","input":{"file_path":"a.rs"}}]}}
{"type":"user","isSidechain":false,"timestamp":"2026-12-11T10:00:08Z","message":{"role":"user","content":[{"type":"tool_result","content":"salida enorme"}]}}
{"type":"assistant","isSidechain":false,"timestamp":"2026-12-11T10:00:09Z","message":{"content":[{"type":"text","text":"Hecho."}]}}
{"type":"user","isSidechain":true,"timestamp":"2026-12-11T10:00:10Z","message":{"role":"user","content":"subagente"}}
{"type":"user","isSidechain":false,"timestamp":"2026-12-11T10:01:00Z","message":{"role":"user","content":"[Request interrupted by user]"}}
{"type":"custom-title","customTitle":"Fase 2 de NodeX"}
línea rota {"#;

    #[test]
    fn parses_a_session() {
        let c = parse("abc", SAMPLE).unwrap();
        assert_eq!(c.title, "Fase 2 de NodeX");
        assert_eq!(c.project.as_deref(), Some("DockUI"));
        assert_eq!(c.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(c.messages.len(), 3, "{:#?}", c.messages);
        assert_eq!(c.messages[0].text, "Haz la fase 2");
        let reply = &c.messages[1].text;
        assert!(reply.starts_with("Voy."));
        assert!(reply.contains("- `Bash` · Run tests\n- `Read` · a.rs"), "{reply}");
        assert!(reply.ends_with("Hecho."));
        assert!(!reply.contains("privado") && !reply.contains("salida enorme"));
        assert_eq!(c.messages[2].text, "*(interrumpido)*");
        let md = super::super::render(&c, "[[x]]");
        assert!(!md.contains("a@b.c") && !md.contains('\u{0}'));
    }

    #[test]
    fn projects_and_commands() {
        assert_eq!(project_name(r"C:\Users\a\Desktop\proyecto emprendedor"), "proyecto emprendedor");
        assert_eq!(project_name(r"C:\Users\a\AppData\Local\Claude-Data\scratch-workspaces\x"), "Sin proyecto");
        assert_eq!(clean("<command-name>/review</command-name><command-args>42</command-args>"), "`/review 42`");
        assert_eq!(clean("mira:\n<pasted_content id=\"x\">\nhola\n</pasted_content id=\"x\">"), "mira:\n*Texto pegado:*\n\n\nhola");
    }

    #[test]
    fn syncs_incrementally() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("projects/C--x-DockUI");
        std::fs::create_dir_all(&src).unwrap();
        let f = src.join("abc.jsonl");
        std::fs::write(&f, SAMPLE).unwrap();
        let vault = tmp.path().join("v");
        std::fs::create_dir_all(&vault).unwrap();
        let r = sync_from(&vault, std::slice::from_ref(&f)).unwrap();
        assert_eq!(r.created, 1);
        let r = sync_from(&vault, std::slice::from_ref(&f)).unwrap();
        assert_eq!((r.created, r.unchanged), (0, 1));
        std::fs::write(&f, format!("{SAMPLE}\n{{\"type\":\"user\",\"timestamp\":\"2026-12-11T11:00:00Z\",\"message\":{{\"content\":\"más\"}}}}")).unwrap();
        let r = sync_from(&vault, &[f]).unwrap();
        assert_eq!(r.updated, 1);
        assert!(sessions_in(&tmp.path().join("projects")).len() == 1);
    }
}
