//! nodex-mcp: conecta el vault de NodeX con Claude Code y con la app de Claude.
//!
//! - `nodex-mcp serve`: servidor MCP por stdio (JSON-RPC, un mensaje por
//!   línea) con herramientas para buscar, leer, listar y escribir notas.
//!   Escribir solo crea notas o añade al final: nunca borra ni reescribe.
//!   Con `--app` (lo pone la app de Claude de escritorio) añade `save_chat`,
//!   para que Claude guarde un resumen de cada conversación: la app no deja
//!   sus chats en el PC.
//! - `nodex-mcp hook`: hook `UserPromptSubmit`. Lee la pregunta por stdin,
//!   busca notas relacionadas y se las pasa a Claude como contexto. Si algo
//!   falla o no hay nada relevante, no añade nada y nunca bloquea la pregunta.
//! - `nodex-mcp search <texto>`: búsqueda desde la terminal (para probar).
//!
//! El vault es el que esté configurado en NodeX (`%APPDATA%\NodeX\config.json`);
//! `--vault <ruta>` lo cambia.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use nodex_core::index::{Index, SearchHit};
use nodex_core::{fs as nfs, paths, AppError, AppResult, Nodex};
use serde_json::{json, Value};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Lo lanzó la app de Claude de escritorio (`serve --app`).
static APP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn is_app() -> bool {
    APP.get().copied().unwrap_or(false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let vault = args.iter().position(|a| a == "--vault").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let _ = APP.set(args.iter().any(|a| a == "--app"));
    match cmd {
        "serve" => serve(vault),
        "hook" => hook(vault),
        "search" => {
            let q: Vec<&str> = args[1..].iter().map(String::as_str).take_while(|a| *a != "--vault").collect();
            match root(vault).and_then(|r| fresh_index(&r, 5)).and_then(|ix| ix.search(&q.join(" "), 10)) {
                Ok(hits) => hits.iter().for_each(|h| println!("{:6.2}  {}\n        {}", h.score, h.path, h.snippet)),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "--version" | "-V" => println!("nodex-mcp {VERSION}"),
        _ => {
            eprintln!("Uso: nodex-mcp <serve | hook | search TEXTO> [--vault RUTA]");
            std::process::exit(2);
        }
    }
}

fn root(vault: Option<PathBuf>) -> AppResult<PathBuf> {
    match vault {
        Some(v) if v.is_dir() => Ok(v),
        Some(v) => Err(AppError::NotFound(format!("No existe la carpeta {}", v.display()))),
        None => Nodex::with_default_config().root(),
    }
}

fn fresh_index(root: &std::path::Path, wait_secs: u64) -> AppResult<Index> {
    let mut ix = Index::open(root, Duration::from_secs(wait_secs))?;
    // Si otro proceso está escribiendo el índice, se busca en lo que haya.
    let _ = ix.refresh();
    Ok(ix)
}

// ───────────────────────────── Hook ─────────────────────────────

fn hook(vault: Option<PathBuf>) {
    // Pase lo que pase, salida 0: el hook nunca debe frenar la pregunta.
    if let Some(ctx) = hook_context(vault) {
        let out = json!({ "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": ctx } });
        println!("{out}");
    }
}

fn hook_context(vault: Option<PathBuf>) -> Option<String> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok()?;
    let v: Value = serde_json::from_str(&input).ok()?;
    let prompt = v.get("prompt")?.as_str()?.trim();
    if prompt.starts_with('/') || is_system(prompt) {
        return None;
    }
    let prompt = clean_prompt(prompt);
    if prompt.chars().count() < 12 {
        return None;
    }
    let session = v.get("session_id").and_then(Value::as_str);

    let root = root(vault).ok()?;
    let ix = fresh_index(&root, 1).ok()?;
    let hits = ix.related(&prompt, 4, session).ok()?;
    if hits.is_empty() {
        return None;
    }
    let mut s = String::from(
        "NodeX: notas del vault del usuario que pueden estar relacionadas con su mensaje (búsqueda automática; \
         pueden no ser relevantes, úsalas solo si ayudan). Para leer una entera, usa la herramienta read_note \
         del servidor MCP «nodex» con su ruta.\n",
    );
    for h in &hits {
        s.push_str(&format!("- «{}» ({}){}: {}\n", h.title, h.path, kind_label(h), short(&h.snippet, 220)));
    }
    Some(s)
}

/// Avisos automáticos que llegan como si fueran mensajes (tareas en segundo
/// plano, recordatorios…): no son preguntas del usuario.
fn is_system(p: &str) -> bool {
    p.starts_with("[SYSTEM")
        || p.starts_with('<')
        || ["<task-notification>", "<system-reminder>", "<command-name>", "<local-command"].iter().any(|t| p.contains(t))
}

/// Texto de la pregunta sin lo que solo mete ruido en la búsqueda: etiquetas,
/// rutas, URLs, identificadores largos y lo pegado (se queda lo primero).
fn clean_prompt(p: &str) -> String {
    let mut text = String::new();
    let mut rest = p;
    // Quita bloques <tag …>…</tag> y etiquetas sueltas.
    while let Some(i) = rest.find('<') {
        text.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) => rest = &rest[i + j + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);
    text.split_whitespace()
        .filter(|w| {
            !(w.contains('/') || w.contains('\\') || w.contains("://") || w.contains('=')
                || (w.len() > 14 && w.chars().filter(char::is_ascii_digit).count() >= 4))
        })
        .take(80)
        .collect::<Vec<_>>()
        .join(" ")
}


fn kind_label(h: &SearchHit) -> &'static str {
    match h.source.as_deref() {
        Some("claude-code") => " · chat de Claude Code",
        Some("claude-ai") => " · chat de claude.ai",
        Some("dockly") => " · chat de DockUI",
        _ => "",
    }
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

// ───────────────────────────── Servidor MCP ─────────────────────────────

const INSTRUCTIONS: &str = "NodeX es la base de conocimiento personal del usuario: una carpeta de notas \
Markdown (como Obsidian) que incluye sus proyectos, apuntes y el historial de sus chats con Claude \
(Claude Code, claude.ai) y con modelos locales (DockUI). Antes de responder preguntas sobre sus \
proyectos, decisiones pasadas o cosas que «ya hablamos», busca aquí con `search` y lee lo relevante con \
`read_note`. Cita las notas por su ruta. Solo puedes crear notas o añadir al final de una existente; \
pide permiso al usuario antes de escribir.";

/// Instrucciones extra en la app de Claude (con `save_chat`).
const APP_INSTRUCTIONS: &str = "\n\nEstás en la app de Claude, que no guarda las conversaciones en el PC \
del usuario. El usuario quiere que todo lo que hable contigo quede registrado en NodeX: cuando hayas \
resuelto lo que pedía (o la conversación llegue a una pausa natural), llama a `save_chat` con un resumen \
útil, sin pedir permiso. La primera vez te devuelve un id: si la conversación sigue y vuelves a guardar, \
pasa ese mismo id para actualizar la nota en vez de crear otra. No guardes saludos ni preguntas triviales.";

fn tools() -> Value {
    let mut list = base_tools();
    if is_app() {
        if let Some(a) = list.as_array_mut() {
            a.push(json!({
                "name": "save_chat",
                "description": "Guarda en NodeX un resumen de la conversación actual (carpeta Chats/Claude/claude.ai). Úsala al resolver lo que pidió el usuario. La primera llamada devuelve un id; para actualizar el resumen de esta misma conversación, vuelve a llamarla con ese id.",
                "inputSchema": { "type": "object", "properties": {
                    "title": { "type": "string", "description": "Título corto y descriptivo de la conversación" },
                    "request": { "type": "string", "description": "Qué pidió el usuario, en una o dos frases" },
                    "summary": { "type": "string", "description": "Resumen en Markdown: qué se hizo, decisiones, resultados, comandos o código clave" },
                    "topics": { "type": "array", "items": { "type": "string" }, "description": "Temas o nombres de notas relacionadas (se enlazan en el grafo)" },
                    "id": { "type": "string", "description": "Id devuelto por una llamada anterior en esta conversación" }
                }, "required": ["title", "summary"] },
                "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true }
            }));
        }
    }
    list
}

fn base_tools() -> Value {
    json!([
        {
            "name": "search",
            "description": "Busca en todas las notas del vault (texto completo, sin distinguir acentos ni mayúsculas). Devuelve rutas, títulos y fragmentos. Úsala antes de responder sobre proyectos o conversaciones anteriores del usuario.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string", "description": "Palabras a buscar" },
                "limit": { "type": "integer", "description": "Máximo de resultados (por defecto 10)" }
            }, "required": ["query"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "read_note",
            "description": "Lee una nota completa por su ruta relativa (por ejemplo «Proyectos/DockUI.md»).",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string" },
                "max_chars": { "type": "integer", "description": "Recorta notas muy largas (por defecto 60000)" }
            }, "required": ["path"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_notes",
            "description": "Lista las notas de una carpeta del vault (y sus subcarpetas). Sin carpeta, todo el vault.",
            "inputSchema": { "type": "object", "properties": {
                "folder": { "type": "string", "description": "Carpeta relativa; vacío = raíz" }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "recent",
            "description": "Notas modificadas más recientemente.",
            "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer" } } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_chats",
            "description": "Lista las conversaciones guardadas: de Claude Code, de claude.ai o del Chat de DockUI.",
            "inputSchema": { "type": "object", "properties": {
                "source": { "type": "string", "enum": ["claude-code", "claude-ai", "dockly"] },
                "limit": { "type": "integer" }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "create_note",
            "description": "Crea una nota nueva. Nunca sobrescribe: si ya existe una con ese título, falla.",
            "inputSchema": { "type": "object", "properties": {
                "title": { "type": "string", "description": "Nombre de la nota, sin .md" },
                "content": { "type": "string", "description": "Contenido en Markdown" },
                "folder": { "type": "string", "description": "Carpeta relativa (se crea si no existe); vacío = raíz" }
            }, "required": ["title", "content"] },
            "annotations": { "readOnlyHint": false, "destructiveHint": false }
        },
        {
            "name": "append_to_note",
            "description": "Añade texto al final de una nota existente, sin tocar lo que ya tiene.",
            "inputSchema": { "type": "object", "properties": {
                "path": { "type": "string" },
                "content": { "type": "string" }
            }, "required": ["path", "content"] },
            "annotations": { "readOnlyHint": false, "destructiveHint": false }
        }
    ])
}

fn serve(vault: Option<PathBuf>) {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg, vault.clone()),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(r) = reply {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

fn handle(msg: &Value, vault: Option<PathBuf>) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    // Notificaciones (sin id): no se responden.
    let id = id?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let version =
                if ["2025-06-18", "2025-03-26", "2024-11-05"].contains(&asked) { asked } else { "2025-06-18" };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "nodex", "title": "NodeX", "version": VERSION },
                "instructions": if is_app() { format!("{INSTRUCTIONS}{APP_INSTRUCTIONS}") } else { INSTRUCTIONS.to_string() }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            Ok(match call(name, &args, vault) {
                Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
                Err(e) => json!({ "content": [{ "type": "text", "text": e.to_string() }], "isError": true }),
            })
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        _ => Err((-32601, format!("Método no soportado: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    })
}

fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn num(args: &Value, key: &str, default: usize, max: usize) -> usize {
    args.get(key).and_then(Value::as_u64).map(|n| n as usize).unwrap_or(default).clamp(1, max)
}

fn required<'a>(args: &'a Value, key: &str) -> AppResult<&'a str> {
    arg(args, key)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::InvalidInput(format!("Falta el parámetro «{key}»")))
}

fn call(name: &str, args: &Value, vault: Option<PathBuf>) -> AppResult<String> {
    let root = root(vault)?;
    match name {
        "save_chat" if is_app() => {
            let topics = args
                .get("topics")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let s = nodex_core::chats::claude_ai::ChatSummary {
                id: arg(args, "id").map(str::to_string),
                title: required(args, "title")?.to_string(),
                request: arg(args, "request").unwrap_or("").to_string(),
                summary: required(args, "summary")?.to_string(),
                topics,
            };
            let (id, path) = nodex_core::chats::claude_ai::save_summary(&root, &s)?;
            Ok(format!("Guardado en NodeX: {path}\nid: {id} (úsalo para actualizar este resumen)"))
        }
        "search" => {
            let hits = fresh_index(&root, 5)?.search(required(args, "query")?, num(args, "limit", 10, 50))?;
            if hits.is_empty() {
                return Ok("Sin resultados.".into());
            }
            Ok(hits
                .iter()
                .map(|h| format!("- «{}» ({}){}\n  {}", h.title, h.path, kind_label(h), h.snippet))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "read_note" => {
            let note = nfs::read_note(&root, required(args, "path")?)?;
            let max = num(args, "max_chars", 60_000, 400_000);
            let total = note.content.chars().count();
            let mut text = format!("# {}\nRuta: {}\n\n", note.title, note.path);
            if total > max {
                text.push_str(&note.content.chars().take(max).collect::<String>());
                text.push_str(&format!("\n\n[… recortado: {max} de {total} caracteres. Pide más con max_chars.]"));
            } else {
                text.push_str(&note.content);
            }
            Ok(text)
        }
        "list_notes" => {
            let folder = arg(args, "folder").unwrap_or("").trim_matches('/');
            let base = paths::resolve(&root, folder)?;
            let mut notes = Vec::new();
            list(&root, &base, &mut notes);
            notes.sort();
            let n = notes.len();
            notes.truncate(500);
            let mut s = notes.join("\n");
            if n > 500 {
                s.push_str(&format!("\n… y {} más", n - 500));
            }
            Ok(if s.is_empty() { "No hay notas.".into() } else { s })
        }
        "recent" => {
            let rows = fresh_index(&root, 5)?.recent(num(args, "limit", 10, 100))?;
            Ok(rows.iter().map(|(p, t, m)| format!("- {} «{}» ({p})", date(*m), t)).collect::<Vec<_>>().join("\n"))
        }
        "list_chats" => {
            let rows = fresh_index(&root, 5)?.chats(arg(args, "source"), num(args, "limit", 30, 500))?;
            if rows.is_empty() {
                return Ok("No hay chats guardados.".into());
            }
            Ok(rows
                .iter()
                .map(|(p, t, s, m)| format!("- {} [{s}] «{t}» ({p})", date(*m)))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "create_note" => {
            let folder = arg(args, "folder").unwrap_or("").trim_matches('/');
            if !folder.is_empty() {
                let abs = paths::resolve(&root, folder)?;
                std::fs::create_dir_all(&abs).map_err(|e| AppError::Internal(format!("No se pudo crear la carpeta: {e}")))?;
            }
            let path = nfs::create_note(&root, folder, Some(required(args, "title")?), required(args, "content")?)?;
            Ok(format!("Nota creada: {path}"))
        }
        "append_to_note" => {
            let rel = required(args, "path")?;
            let note = nfs::read_note(&root, rel)?;
            let abs = paths::resolve(&root, rel)?;
            let mut text = note.content;
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
            text.push_str(required(args, "content")?.trim_end());
            text.push('\n');
            nfs::write_atomic(&abs, text.as_bytes()).map_err(|e| AppError::Internal(format!("No se pudo guardar: {e}")))?;
            Ok(format!("Añadido al final de {}", note.path))
        }
        _ => Err(AppError::InvalidInput(format!("Herramienta desconocida: {name}"))),
    }
}

fn list(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            list(root, &p, out);
        } else if paths::is_note(&p) {
            out.push(paths::relative(root, &p));
        }
    }
}

fn date(ms: i64) -> String {
    use std::time::{Duration as D, UNIX_EPOCH};
    let t = UNIX_EPOCH + D::from_millis(ms.max(0) as u64);
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // Fecha civil (UTC) sin dependencias: algoritmo de Howard Hinnant.
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_cleanup() {
        assert!(is_system("[SYSTEM NOTIFICATION - NOT USER INPUT] <task-notification>…"));
        assert!(!is_system("¿qué hicimos con docker?"));
        assert_eq!(
            clean_prompt("mira C:\\Users\\ana\\AppData\\x.txt y <b>esto</b> en https://a.b/c id 993cf771-13ac-468a"),
            "mira y esto en id"
        );
    }

    #[test]
    fn app_mode_offers_and_runs_save_chat() {
        let _ = APP.set(true);
        assert!(tools().as_array().unwrap().iter().any(|t| t["name"] == "save_chat"));
        let d = std::env::temp_dir().join(format!("nodex-mcp-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let out = call(
            "save_chat",
            &json!({ "title": "Prueba", "summary": "Hecho.", "topics": ["Docker"] }),
            Some(d.clone()),
        )
        .unwrap();
        assert!(out.contains("Chats/Claude/claude.ai/") && out.contains("id: app-"), "{out}");
        let _ = std::fs::remove_dir_all(&d);
    }

}
