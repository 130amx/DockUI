//! El resto de la exportación de claude.ai, además de los chats:
//!
//! - **Proyectos** (`projects/*.json`): una nota por proyecto con su
//!   descripción, sus instrucciones y sus documentos.
//! - **Memoria** (`memories/*.json`): los archivos de memoria que Claude
//!   guarda sobre ti, tal cual, más un índice.
//! - **Artefactos** (`artifacts/artifacts.json`): la lista de artefactos y
//!   páginas de claude.ai con su enlace (la exportación no trae su contenido;
//!   los archivos que Claude creó en cada chat se guardan junto al chat).
//!
//! Todo vive en `Chats/Claude/claude.ai` y es **generado**: se reescribe al
//! importar una exportación más nueva.

use std::io::Read;

use serde_json::Value;

use super::{date_label, parse_time, safe_name, Source, SyncReport};
use crate::error::{AppError, AppResult};

pub const PROJECTS: &str = "Proyectos";
pub const MEMORY: &str = "Memoria";
pub const ARTIFACTS: &str = "Artefactos";
/// Carpeta (dentro de la de cada fuente) de los archivos creados en los chats.
pub const FILES: &str = "Archivos";

type Zip = zip::ZipArchive<std::fs::File>;

/// ¿Trae el ZIP proyectos, memoria o artefactos?
pub fn present(names: &[String]) -> bool {
    names.iter().any(|n| is_project(n) || is_memory(n) || is_artifacts(n))
}

fn base(n: &str) -> &str {
    n.trim_start_matches("./")
}
fn is_project(n: &str) -> bool {
    let n = base(n);
    n.starts_with("projects/") && n.ends_with(".json")
}
fn is_memory(n: &str) -> bool {
    let n = base(n);
    n.starts_with("memories/") && n.ends_with(".json")
}
fn is_artifacts(n: &str) -> bool {
    base(n) == "artifacts/artifacts.json"
}

/// Importa proyectos, memoria y artefactos del ZIP. Cuenta cada nota escrita
/// en `report` (nueva, cambiada o igual que antes).
pub fn import(root: &std::path::Path, zip: &mut Zip, report: &mut SyncReport) -> AppResult<()> {
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let mut out = Out { root, report };
    let mut memories = Vec::new();
    for n in &names {
        let read = |zip: &mut Zip| -> AppResult<Value> {
            let mut s = String::new();
            zip.by_name(n)
                .map_err(|e| AppError::InvalidInput(e.to_string()))?
                .read_to_string(&mut s)
                .map_err(|e| AppError::InvalidInput(e.to_string()))?;
            serde_json::from_str(&s).map_err(|e| AppError::InvalidInput(format!("«{n}» no es JSON válido: {e}")))
        };
        if is_project(n) {
            match read(zip) {
                Ok(v) => project(&mut out, &v)?,
                Err(_) => out.report.failed += 1,
            }
        } else if is_memory(n) {
            match read(zip) {
                Ok(v) => memories.extend(v.get("memory_files").and_then(Value::as_array).cloned().unwrap_or_default()),
                Err(_) => out.report.failed += 1,
            }
        } else if is_artifacts(n) {
            match read(zip) {
                Ok(v) => artifacts(&mut out, &v)?,
                Err(_) => out.report.failed += 1,
            }
        }
    }
    if !memories.is_empty() {
        memory(&mut out, &memories)?;
    }
    Ok(())
}

struct Out<'a> {
    root: &'a std::path::Path,
    report: &'a mut SyncReport,
}

impl Out<'_> {
    /// Escribe si cambió, y lo cuenta.
    fn write(&mut self, rel: &str, body: &str) -> AppResult<()> {
        let abs = self.root.join(rel);
        match std::fs::read_to_string(&abs) {
            Ok(old) if old == body => {
                self.report.unchanged += 1;
                return Ok(());
            }
            Ok(_) => self.report.updated += 1,
            Err(_) => self.report.created += 1,
        }
        crate::fs::write_atomic(&abs, body.as_bytes()).map_err(|e| AppError::Internal(format!("No se pudo guardar «{rel}»: {e}")))
    }
}

fn dir() -> &'static str {
    Source::ClaudeAi.dir()
}

fn q(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn header(tipo: &str, id: Option<&str>, title: &str, what: &str) -> String {
    let mut md = format!("---\nfuente: claude-ai\ntipo: {}\n", q(tipo));
    if let Some(id) = id {
        md.push_str(&format!("id: {}\n", q(id)));
    }
    md.push_str(&format!(
        "tags: [claude-ai, {}]\n---\n\n# {title}\n\n> {what} Importado por NodeX desde la exportación de claude.ai · [[{}|claude.ai]]\n> Se actualiza al importar una exportación más nueva: si quieres editar algo, cópialo a otra nota.\n\n",
        tipo.replace(' ', "-"),
        dir()
    ));
    md
}

// ---------- proyectos ----------

fn project(out: &mut Out, v: &Value) -> AppResult<()> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim();
    // El proyecto de ejemplo que crea claude.ai no es tuyo.
    if v.get("is_starter_project").and_then(Value::as_bool) == Some(true) || s("name").is_empty() {
        return Ok(());
    }
    let name = safe_name(s("name"), 80);
    let folder = format!("{}/{PROJECTS}/{name}", dir());
    let mut md = header("proyecto", Some(s("uuid")), s("name"), "Proyecto de claude.ai.");
    if let Some(ms) = parse_time(s("created_at")) {
        md.push_str(&format!("Creado el {}.\n\n", date_label(ms)));
    }
    if !s("description").is_empty() {
        md.push_str(&format!("## Descripción\n\n{}\n\n", s("description")));
    }
    md.push_str("## Instrucciones\n\n");
    md.push_str(if s("prompt_template").is_empty() { "*Sin instrucciones.*" } else { s("prompt_template") });
    md.push_str("\n\n## Documentos\n\n");
    let docs = v.get("docs").and_then(Value::as_array).cloned().unwrap_or_default();
    if docs.is_empty() {
        md.push_str("*Sin documentos.*\n");
    }
    for d in &docs {
        let file = d.get("filename").and_then(Value::as_str).unwrap_or("documento");
        let content = d.get("content").and_then(Value::as_str).unwrap_or("");
        let mut fname = safe_name(file, 100);
        if !fname.to_lowercase().ends_with(".md") {
            fname.push_str(".md");
        }
        let rel = format!("{folder}/{fname}");
        out.write(&rel, content)?;
        md.push_str(&format!("- [[{}|{}]]\n", rel.trim_end_matches(".md"), file.replace(['[', ']', '|'], "")));
    }
    out.write(&format!("{}/{PROJECTS}/{name}.md", dir()), &md)
}

// ---------- memoria ----------

fn memory(out: &mut Out, files: &[Value]) -> AppResult<()> {
    let mut md = header(
        "memoria",
        None,
        "Memoria de Claude",
        "Lo que Claude recuerda de ti en claude.ai (Ajustes → Memoria).",
    );
    let mut lines = Vec::new();
    for f in files {
        let path = f.get("path").and_then(Value::as_str).unwrap_or("");
        let content = f.get("content").and_then(Value::as_str).unwrap_or("");
        let parts: Vec<String> = path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").map(|p| safe_name(p, 100)).collect();
        if parts.is_empty() || content.trim().is_empty() {
            continue;
        }
        let mut rel = format!("{}/{MEMORY}/{}", dir(), parts.join("/"));
        if !rel.to_lowercase().ends_with(".md") {
            rel.push_str(".md");
        }
        out.write(&rel, content)?;
        let desc = frontmatter_field(content, "description").unwrap_or_default();
        let label = parts.last().map(|p| p.trim_end_matches(".md").to_string()).unwrap_or_default();
        let when = f.get("updated_at").and_then(Value::as_str).and_then(parse_time).map(date_label).unwrap_or_default();
        let mut line = format!("- [[{}|{}]]", rel.trim_end_matches(".md"), label.replace(['[', ']', '|'], ""));
        if !desc.is_empty() {
            line.push_str(&format!(": {desc}"));
        }
        if !when.is_empty() {
            line.push_str(&format!(" · {when}"));
        }
        lines.push(line);
    }
    lines.sort();
    md.push_str(&format!("{} archivos de memoria.\n\n", lines.len()));
    for l in lines {
        md.push_str(&l);
        md.push('\n');
    }
    out.write(&format!("{}/{MEMORY}.md", dir()), &md)
}

fn frontmatter_field(text: &str, key: &str) -> Option<String> {
    let rest = text.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    rest[..end].lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

// ---------- artefactos ----------

fn artifacts(out: &mut Out, v: &Value) -> AppResult<()> {
    let list = v.get("artifacts").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut md = header(
        "artefactos",
        None,
        "Artefactos de claude.ai",
        "Artefactos y páginas que creaste en claude.ai, con su enlace.",
    );
    md.push_str(&format!(
        "La exportación no incluye su contenido: ábrelos con el enlace. Los archivos que Claude creó dentro de cada chat sí se guardan, en `{FILES}/`, enlazados desde su conversación.\n\n"
    ));
    let mut rows: Vec<(i64, String)> = list
        .iter()
        .map(|a| {
            let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").trim();
            let at = parse_time(s("created_at")).unwrap_or(0);
            let kind = match s("type") {
                "claude_docs" => "documento",
                "claude_design" => "diseño",
                "code" => "código",
                other => other,
            };
            let title = if s("title").is_empty() { "Sin título" } else { s("title") };
            let link = s("link");
            let line = if link.is_empty() {
                format!("- **{title}** · {kind} · {}\n", date_label(at))
            } else {
                format!("- [{}]({link}) · {kind} · {}\n", title.replace(['[', ']'], ""), date_label(at))
            };
            (at, line)
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    md.push_str(&format!("{} artefactos.\n\n", rows.len()));
    for (_, l) in rows {
        md.push_str(&l);
    }
    out.write(&format!("{}/{ARTIFACTS}.md", dir()), &md)
}

// ---------- archivos creados en los chats ----------

/// Archivos que Claude creó en una conversación (herramientas `create_file`,
/// `Write` y `str_replace`), con su última versión. Devuelve (nombre, contenido).
pub fn chat_files(messages: &[Value]) -> Vec<(String, String)> {
    const MAX: usize = 5 * 1024 * 1024;
    // ruta original → contenido, en orden de aparición
    let mut files: Vec<(String, String)> = Vec::new();
    for m in messages {
        for b in m.get("content").and_then(Value::as_array).into_iter().flatten() {
            if b.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            let input = b.get("input").cloned().unwrap_or(Value::Null);
            let s = |k: &str| input.get(k).and_then(Value::as_str);
            let name = b.get("name").and_then(Value::as_str).unwrap_or("");
            let (path, content) = match name {
                "create_file" => (s("path"), s("file_text").map(str::to_string)),
                "Write" => (s("file_path"), s("content").map(str::to_string)),
                "str_replace" | "Edit" => {
                    let path = s("path").or(s("file_path"));
                    let (old, new) = (s("old_str").or(s("old_string")), s("new_str").or(s("new_string")).unwrap_or(""));
                    let edited = path.zip(old).and_then(|(p, old)| {
                        files.iter().find(|(fp, _)| fp == p).filter(|(_, c)| c.contains(old)).map(|(_, c)| c.replacen(old, new, 1))
                    });
                    (path, edited)
                }
                _ => continue,
            };
            let (Some(path), Some(content)) = (path, content) else { continue };
            if content.len() > MAX || content.trim().is_empty() {
                continue;
            }
            match files.iter_mut().find(|(p, _)| p == path) {
                Some(f) => f.1 = content,
                None => files.push((path.to_string(), content)),
            }
        }
    }
    // Nombre de archivo: el de la ruta; si dos coinciden, con su carpeta delante.
    let mut out: Vec<(String, String)> = Vec::new();
    for (path, content) in files {
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        let Some(last) = parts.last() else { continue };
        let mut name = safe_name(last, 100);
        if out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            let parent = parts.len().checked_sub(2).map(|i| safe_name(parts[i], 40)).unwrap_or_default();
            name = safe_name(&format!("{parent} {last}"), 140);
        }
        let mut n = 2;
        let base = name.clone();
        while out.iter().any(|(x, _)| x.eq_ignore_ascii_case(&name)) {
            name = match base.rsplit_once('.') {
                Some((a, ext)) => format!("{a} ({n}).{ext}"),
                None => format!("{base} ({n})"),
            };
            n += 1;
        }
        out.push((name, content));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn rescues_files_with_their_last_version() {
        let msgs: Vec<Value> = serde_json::from_str(
            r#"[{"content":[
                {"type":"tool_use","name":"create_file","input":{"path":"/mnt/user-data/outputs/web.html","file_text":"<h1>Hola</h1>"}},
                {"type":"tool_use","name":"str_replace","input":{"path":"/mnt/user-data/outputs/web.html","old_str":"Hola","new_str":"Adiós"}},
                {"type":"tool_use","name":"create_file","input":{"path":"/home/claude/a/notas.md","file_text":"uno"}},
                {"type":"tool_use","name":"Write","input":{"file_path":"C:\\x\\b\\notas.md","content":"dos"}},
                {"type":"tool_use","name":"bash_tool","input":{"command":"ls"}},
                {"type":"tool_use","name":"create_file","input":{"path":"/vacio.txt","file_text":"  "}}
            ]}]"#,
        )
        .unwrap();
        let files = chat_files(&msgs);
        assert_eq!(
            files,
            vec![("web.html".into(), "<h1>Adiós</h1>".into()), ("notas.md".into(), "uno".into()), ("b notas.md".into(), "dos".into())]
        );
    }

    #[test]
    fn imports_projects_memory_and_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("export.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let mut add = |n: &str, b: &str| {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        };
        add("projects/p1.json", r#"{"uuid":"p1","name":"Web de coches","description":"Alquiler","prompt_template":"Responde en español","created_at":"2026-11-16T15:57:02+00:00","docs":[{"filename":"briefing.txt","content":"Precios y flota"}]}"#);
        add("projects/p2.json", r#"{"uuid":"p2","name":"How to use Claude","is_starter_project":true,"docs":[]}"#);
        add("memories/u.json", r#"{"memory_files":[{"path":"/areas/redes.md","content":"---\nname: redes\ndescription: Prácticas de redes\n---\nUsa Webmin","updated_at":"2026-11-10T13:40:47+00:00"}]}"#);
        add("artifacts/artifacts.json", r#"{"artifacts":[{"title":"Guía LUKS","type":"claude_docs","link":"https://claude.ai/artifact/x","created_at":"2026-11-24T11:17:20+00:00"}]}"#);
        z.finish().unwrap();

        let vault = tmp.path().join("v");
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let mut r = SyncReport::default();
        import(&vault, &mut zip, &mut r).unwrap();
        let d = vault.join("Chats/Claude/claude.ai");
        let p = std::fs::read_to_string(d.join("Proyectos/Web de coches.md")).unwrap();
        assert!(p.contains("Responde en español") && p.contains("[[Chats/Claude/claude.ai/Proyectos/Web de coches/briefing.txt|briefing.txt]]"), "{p}");
        assert_eq!(std::fs::read_to_string(d.join("Proyectos/Web de coches/briefing.txt.md")).unwrap(), "Precios y flota");
        assert!(!d.join("Proyectos/How to use Claude.md").exists(), "el de ejemplo no");
        assert!(std::fs::read_to_string(d.join("Memoria/areas/redes.md")).unwrap().contains("Usa Webmin"));
        let m = std::fs::read_to_string(d.join("Memoria.md")).unwrap();
        assert!(m.contains("[[Chats/Claude/claude.ai/Memoria/areas/redes|redes]]: Prácticas de redes"), "{m}");
        assert!(std::fs::read_to_string(d.join("Artefactos.md")).unwrap().contains("[Guía LUKS](https://claude.ai/artifact/x) · documento"));
        assert_eq!((r.created, r.updated, r.unchanged), (5, 0, 0));

        // Reimportar no cambia nada.
        let mut r = SyncReport::default();
        import(&vault, &mut zip, &mut r).unwrap();
        assert_eq!((r.created, r.updated, r.unchanged), (0, 0, 5));
    }
}
