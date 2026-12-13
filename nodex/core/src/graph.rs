//! Grafo del vault: cada nota es un nodo y cada enlace una arista.
//!
//! Se reconocen `[[wikilinks]]` (con `|alias` y `#sección`), `![[incrustados]]`,
//! enlaces Markdown a otras notas (`[texto](carpeta/nota.md)`), `#etiquetas`
//! en el texto y las `tags` y propiedades de la cabecera YAML. Lo que hay
//! dentro de bloques de código no cuenta.
//!
//! Un `[[enlace]]` sin ruta se resuelve como en Obsidian: por nombre de nota en
//! todo el vault (si hay varias, la de ruta más corta).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use crate::error::AppResult;
use crate::models::{EntryKind, TreeEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub enum NodeKind {
    Note,
    /// Archivo enlazado que no es una nota (imagen, PDF…).
    File,
    Tag,
    /// Enlace a una nota que aún no existe.
    Missing,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct GraphNode {
    /// Ruta relativa (notas y archivos), `#etiqueta` o `?destino` (inexistentes).
    pub id: String,
    pub label: String,
    pub kind: NodeKind,
    /// Carpeta (notas y archivos).
    pub folder: String,
    pub tags: Vec<String>,
    /// Propiedades de la cabecera YAML con un solo valor (`fuente`, `tipo`…).
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct GraphLink {
    pub source: String,
    pub target: String,
    /// Enlace a una etiqueta (no a una nota).
    pub tag: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct GraphData {
    pub nodes: Vec<GraphNode>,
    pub links: Vec<GraphLink>,
}

/// Lo que se extrae de una nota.
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub links: Vec<String>,
    pub tags: Vec<String>,
    pub props: BTreeMap<String, String>,
}

pub fn build(root: &Path, tree: &[TreeEntry]) -> AppResult<GraphData> {
    let mut files: Vec<&TreeEntry> = Vec::new();
    collect(tree, &mut files);

    let resolver = Resolver::new(&files);

    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut links: Vec<GraphLink> = Vec::new();
    let mut seen_extra: HashSet<String> = HashSet::new();
    let mut linked_files: HashSet<String> = HashSet::new();
    let mut seen_links: HashSet<(String, String)> = HashSet::new();

    for f in files.iter().filter(|f| f.kind == EntryKind::Note) {
        let text = std::fs::read_to_string(root.join(&f.path)).unwrap_or_default();
        let p = parse(&text);
        let dir = crate::paths::parent(&f.path);
        for raw in &p.links {
            let target = match resolver.resolve(raw, dir) {
                Some(t) => {
                    if t.kind != EntryKind::Note {
                        linked_files.insert(t.path.clone());
                    }
                    t.path.clone()
                }
                None => {
                    let id = format!("?{}", raw.to_lowercase());
                    if seen_extra.insert(id.clone()) {
                        nodes.push(GraphNode {
                            id: id.clone(),
                            label: raw.rsplit('/').next().unwrap_or(raw).to_string(),
                            kind: NodeKind::Missing,
                            folder: String::new(),
                            tags: Vec::new(),
                            props: BTreeMap::new(),
                        });
                    }
                    id
                }
            };
            if target != f.path && seen_links.insert((f.path.clone(), target.clone())) {
                links.push(GraphLink { source: f.path.clone(), target, tag: false });
            }
        }
        for t in &p.tags {
            let id = format!("#{t}");
            if seen_extra.insert(id.clone()) {
                nodes.push(GraphNode {
                    id: id.clone(),
                    label: id.clone(),
                    kind: NodeKind::Tag,
                    folder: String::new(),
                    tags: Vec::new(),
                    props: BTreeMap::new(),
                });
            }
            links.push(GraphLink { source: f.path.clone(), target: id, tag: true });
        }
        nodes.push(GraphNode {
            id: f.path.clone(),
            label: f.name.clone(),
            kind: NodeKind::Note,
            folder: dir.to_string(),
            tags: p.tags,
            props: p.props,
        });
    }
    // Solo los archivos que alguna nota enlaza (como hace Obsidian con los adjuntos).
    for f in files.iter().filter(|f| f.kind == EntryKind::File && linked_files.contains(&f.path)) {
        nodes.push(GraphNode {
            id: f.path.clone(),
            label: f.name.clone(),
            kind: NodeKind::File,
            folder: crate::paths::parent(&f.path).to_string(),
            tags: Vec::new(),
            props: BTreeMap::new(),
        });
    }
    Ok(GraphData { nodes, links })
}

fn collect<'a>(entries: &'a [TreeEntry], out: &mut Vec<&'a TreeEntry>) {
    for e in entries {
        if e.kind == EntryKind::Folder {
            collect(&e.children, out);
        } else {
            out.push(e);
        }
    }
}

/// Resuelve enlaces como Obsidian: ruta exacta (desde la raíz o relativa a
/// la nota) o, si es solo un nombre, la nota con ese nombre de ruta más corta.
pub struct Resolver<'a> {
    by_path: HashMap<String, &'a TreeEntry>,
    by_name: HashMap<String, Vec<&'a TreeEntry>>,
}

impl<'a> Resolver<'a> {
    pub fn new(files: &[&'a TreeEntry]) -> Self {
        let mut by_path: HashMap<String, &TreeEntry> = HashMap::new();
        let mut by_name: HashMap<String, Vec<&TreeEntry>> = HashMap::new();
        for f in files {
            let lower = f.path.to_lowercase();
            by_path.insert(lower.clone(), f);
            if f.kind == EntryKind::Note {
                by_path.insert(lower.trim_end_matches(".md").to_string(), f);
            }
            let file_name = f.path.rsplit('/').next().unwrap_or(&f.path).to_lowercase();
            by_name.entry(file_name.trim_end_matches(".md").to_string()).or_default().push(f);
            if f.kind != EntryKind::Note {
                by_name.entry(file_name).or_default().push(f);
            }
        }
        for list in by_name.values_mut() {
            list.sort_by_key(|e| (e.path.len(), e.path.clone()));
        }
        Self { by_path, by_name }
    }

    pub fn resolve(&self, raw: &str, dir: &str) -> Option<&'a TreeEntry> {
        let t = raw.trim().trim_start_matches("./").to_lowercase();
        if t.is_empty() {
            return None;
        }
        if t.contains('/') {
            let rel = if dir.is_empty() { t.clone() } else { format!("{}/{t}", dir.to_lowercase()) };
            for cand in [t.clone(), normalize(&rel)] {
                if let Some(e) = self.by_path.get(&cand) {
                    return Some(e);
                }
            }
            return None;
        }
        self.by_name.get(t.trim_end_matches(".md")).or_else(|| self.by_name.get(&t)).and_then(|v| v.first().copied())
    }
}

/// Ruta de la nota o archivo al que apunta `raw` desde la nota `from`.
pub fn resolve_link(tree: &[TreeEntry], from: &str, raw: &str) -> Option<String> {
    let mut files = Vec::new();
    collect(tree, &mut files);
    Resolver::new(&files).resolve(raw, crate::paths::parent(from)).map(|e| e.path.clone())
}

/// Una nota que enlaza a otra.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct Backlink {
    pub path: String,
    pub title: String,
    /// Línea donde aparece el enlace.
    pub context: String,
}

/// Notas que enlazan a `target`, con la línea del primer enlace.
pub fn backlinks(root: &Path, tree: &[TreeEntry], target: &str) -> Vec<Backlink> {
    let mut files = Vec::new();
    collect(tree, &mut files);
    let resolver = Resolver::new(&files);
    let mut out = Vec::new();
    for f in files.iter().filter(|f| f.kind == EntryKind::Note && f.path != target) {
        let Ok(text) = std::fs::read_to_string(root.join(&f.path)) else { continue };
        if !text.contains('[') {
            continue;
        }
        let dir = crate::paths::parent(&f.path);
        let body = frontmatter(&text).map_or(text.as_str(), |(_, b)| b);
        for line in body.lines() {
            if !line.contains('[') {
                continue;
            }
            let mut p = Parsed::default();
            scan_line(line, &mut p);
            if p.links.iter().any(|l| resolver.resolve(l, dir).is_some_and(|e| e.path == target)) {
                let context: String = line.trim().chars().take(240).collect();
                out.push(Backlink { path: f.path.clone(), title: f.name.clone(), context });
                break;
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Quita `..` y `.` de una ruta relativa.
fn normalize(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for s in p.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Extrae enlaces, etiquetas y propiedades de una nota.
pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let body = match frontmatter(text) {
        Some((fm, rest)) => {
            read_frontmatter(fm, &mut out);
            rest
        }
        None => text,
    };
    let mut in_fence = false;
    for line in body.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        scan_line(&strip_inline_code(line), &mut out);
    }
    let mut seen = HashSet::new();
    out.tags.retain(|t| seen.insert(t.to_lowercase()));
    out
}

fn frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    let end = rest.find("\n---")?;
    let after = &rest[end + 4..];
    let after = after.strip_prefix('\r').unwrap_or(after);
    Some((&rest[..end], after.strip_prefix('\n').unwrap_or(after)))
}

fn read_frontmatter(fm: &str, out: &mut Parsed) {
    let mut list_key: Option<String> = None;
    for line in fm.lines() {
        if let Some(item) = line.trim_start().strip_prefix("- ") {
            if list_key.as_deref().is_some_and(|k| k == "tags" || k == "tag") {
                add_tag(&mut out.tags, unquote(item));
            }
            continue;
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        if line.starts_with(' ') {
            continue;
        }
        let key = k.trim().to_lowercase();
        let v = v.trim();
        if v.is_empty() {
            list_key = Some(key);
            continue;
        }
        list_key = None;
        if key == "tags" || key == "tag" {
            for t in v.trim_start_matches('[').trim_end_matches(']').split(',') {
                add_tag(&mut out.tags, unquote(t));
            }
        } else if !v.starts_with('[') {
            out.props.insert(key, unquote(v).to_string());
        }
    }
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).or_else(|| s.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))).unwrap_or(s)
}

fn add_tag(tags: &mut Vec<String>, t: &str) {
    let t = t.trim().trim_start_matches('#');
    if !t.is_empty() && t.chars().any(|c| !c.is_ascii_digit()) && !is_hex_color(t) {
        tags.push(t.to_string());
    }
}

/// `#1a2b3c`, `#fff0`… son colores, no etiquetas (abundan en los chats de
/// código). Se exige algún dígito para no descartar palabras como `#cafe`.
fn is_hex_color(t: &str) -> bool {
    matches!(t.len(), 3 | 4 | 6 | 8) && t.chars().all(|c| c.is_ascii_hexdigit()) && t.chars().any(|c| c.is_ascii_digit())
}

fn strip_inline_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
        } else if !in_code {
            out.push(c);
        }
    }
    out
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

fn scan_line(line: &str, out: &mut Parsed) {
    // [[wikilinks]] y ![[incrustados]]
    let mut rest = line;
    while let Some(i) = rest.find("[[") {
        let after = &rest[i + 2..];
        let Some(j) = after.find("]]") else { break };
        let inner = &after[..j];
        let target = inner.split('|').next().unwrap_or("").split('#').next().unwrap_or("").trim();
        if !target.is_empty() {
            out.links.push(target.to_string());
        }
        rest = &after[j + 2..];
    }
    // [texto](nota.md)
    let mut rest = line;
    while let Some(i) = rest.find("](") {
        let after = &rest[i + 2..];
        let Some(j) = after.find(')') else { break };
        let target = after[..j].split('#').next().unwrap_or("").trim();
        let lower = target.to_lowercase();
        if !lower.contains("://") && !lower.starts_with("mailto:") && !target.is_empty() {
            out.links.push(target.replace("%20", " "));
        }
        rest = &after[j + 1..];
    }
    // #etiquetas (no títulos ni anclas dentro de enlaces)
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' && (i == 0 || chars[i - 1].is_whitespace()) {
            let start = i + 1;
            let mut end = start;
            while end < chars.len() && is_tag_char(chars[end]) {
                end += 1;
            }
            if end > start {
                let tag: String = chars[start..end].iter().collect();
                add_tag(&mut out.tags, tag.trim_end_matches('/'));
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links_tags_and_props() {
        let p = parse(
            "---\nfuente: claude-code\ntipo: \"índice\"\ntags: [chat, claude-code]\nalias:\n  - x\n---\n\n# Título\n\
             Ver [[Docker/web|la web]] y [[Ideas#parte]], ![[foto.png]] y [otra](carpeta/otra%20nota.md).\n\
             Enlace web [x](https://a.com). #proyecto/dockly #123 #idea\n\
             `#nocode [[no]]`\n```\n#tampoco [[tampoco]]\n```\n",
        );
        assert_eq!(p.links, vec!["Docker/web", "Ideas", "foto.png", "carpeta/otra nota.md"]);
        assert_eq!(p.tags, vec!["chat", "claude-code", "proyecto/dockly", "idea"]);
        assert_eq!(p.props.get("fuente").map(String::as_str), Some("claude-code"));
        assert_eq!(p.props.get("tipo").map(String::as_str), Some("índice"));

        let p = parse("tags:\n---\n---\ntags:\n  - a\n  - '#b'\n---\ntexto");
        assert!(p.tags.is_empty(), "sin cabecera al principio no hay propiedades");
        let p = parse("---\ntags:\n  - a\n  - '#b'\n---\ntexto");
        assert_eq!(p.tags, vec!["a", "b"]);
    }

    #[test]
    fn builds_the_graph() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("Docker")).unwrap();
        std::fs::write(root.join("Inicio.md"), "[[web]] [[Docker/web]] [[No existe]] ![[foto.png]] #idea").unwrap();
        std::fs::write(root.join("Docker/web.md"), "vuelta a [[Inicio]] #idea").unwrap();
        std::fs::write(root.join("Docker/foto.png"), "png").unwrap();
        std::fs::write(root.join("suelta.png"), "png").unwrap();
        let tree = crate::fs::tree(root).unwrap();
        let g = build(root, &tree).unwrap();

        let ids: HashSet<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("Inicio.md") && ids.contains("Docker/web.md"));
        assert!(ids.contains("#idea") && ids.contains("?no existe") && ids.contains("Docker/foto.png"));
        assert!(!ids.contains("suelta.png"), "un adjunto sin enlaces no aparece");
        let from_inicio: Vec<&str> =
            g.links.iter().filter(|l| l.source == "Inicio.md" && !l.tag).map(|l| l.target.as_str()).collect();
        assert_eq!(from_inicio, vec!["Docker/web.md", "?no existe", "Docker/foto.png"], "sin duplicados");
        assert_eq!(g.links.iter().filter(|l| l.tag).count(), 2);
    }

    #[test]
    fn hex_colors_are_not_tags() {
        let mut t = Vec::new();
        for x in ["#94a3b8", "#0f766e", "#fff0", "#cafe", "#idea", "#2026"] {
            add_tag(&mut t, x);
        }
        assert_eq!(t, ["cafe", "idea"]);
    }

    #[test]
    fn backlinks_and_resolution() {
        let d = tempfile::tempdir().unwrap();
        let w = |p: &str, t: &str| {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, t).unwrap();
        };
        w("Docker/Redes.md", "# Redes");
        w("Diario.md", "Hoy:\n- leí sobre [[Redes|las redes]] y más\n- otra [[Redes]]");
        w("Otra.md", "Ver [aquí](Docker/Redes.md).");
        w("Nada.md", "Sin enlaces [ni] nada");
        let tree = crate::fs::tree(d.path()).unwrap();
        let b = backlinks(d.path(), &tree, "Docker/Redes.md");
        assert_eq!(b.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["Diario.md", "Otra.md"]);
        assert_eq!(b[0].context, "- leí sobre [[Redes|las redes]] y más");
        assert_eq!(resolve_link(&tree, "Diario.md", "redes").as_deref(), Some("Docker/Redes.md"));
        assert_eq!(resolve_link(&tree, "Diario.md", "No existe"), None);
    }
}
