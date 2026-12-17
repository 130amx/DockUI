//! Chats como notas: conversaciones de Claude Code, claude.ai y DockUI
//! convertidas en Markdown dentro del vault, para buscarlas, enlazarlas y que
//! Claude pueda consultarlas.
//!
//! ```text
//! Chats/
//! ├─ Chats.md                      índice general
//! ├─ DockUI.md, DockUI/…           Chat de DockUI (Ollama)
//! └─ Claude/
//!    ├─ Claude Code.md             índice → un índice por proyecto
//!    ├─ Claude Code/<Proyecto>.md, Claude Code/<Proyecto>/<fecha> <título>.md
//!    ├─ claude.ai.md, claude.ai/<fecha> <título>.md
//!    └─ claude.ai/Proyectos, Memoria, Artefactos.md, Archivos/<chat>/…
//! Temas.md, Temas/<tema>.md        chats agrupados por tema (ver `topics`)
//! ```
//!
//! Las notas de chats son **generadas**: se reescriben cuando la conversación
//! original cambia. Qué conversación vive en qué nota se guarda en
//! `.nodex/chats.json`, así renombrar el título no duplica nada.

pub mod claude_ai;
pub mod claude_code;
pub mod claude_extras;
pub mod dockly;
pub mod exports;
pub mod topics;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::fs::write_atomic;
use crate::paths::META_DIR;

pub const CHATS_DIR: &str = "Chats";
/// Índice de temas (ver `topics`).
const TOPICS_INDEX: &str = "Chats/Temas";

/// Versión del formato de las notas. Al cambiarla, las notas ya importadas se
/// regeneran en la siguiente sincronización aunque el original no cambie.
/// f4: temas y archivos creados en cada chat.
pub(crate) const FORMAT: &str = "f4";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    ClaudeCode,
    ClaudeAi,
    DockUI,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::ClaudeCode, Source::ClaudeAi, Source::DockUI];

    pub fn key(self) -> &'static str {
        match self {
            Source::ClaudeCode => "claude-code",
            Source::ClaudeAi => "claude-ai",
            Source::DockUI => "dockly",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Source::ClaudeCode => "Claude Code",
            Source::ClaudeAi => "claude.ai",
            Source::DockUI => "DockUI",
        }
    }
    /// Carpeta de las notas de esta fuente (relativa al vault).
    pub fn dir(self) -> &'static str {
        match self {
            Source::ClaudeCode => "Chats/Claude/Claude Code",
            Source::ClaudeAi => "Chats/Claude/claude.ai",
            Source::DockUI => "Chats/DockUI",
        }
    }
    fn assistant(self) -> &'static str {
        match self {
            Source::DockUI => "Asistente",
            _ => "Claude",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Msg {
    pub user: bool,
    /// Milisegundos desde 1970, si la fuente lo da.
    pub at: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Conversation {
    pub source: Source,
    pub id: String,
    pub title: String,
    /// Proyecto (solo Claude Code): agrupa las notas en subcarpetas.
    pub project: Option<String>,
    pub cwd: Option<String>,
    pub model: Option<String>,
    pub started: i64,
    pub ended: i64,
    pub messages: Vec<Msg>,
    /// Archivos que el asistente creó en la conversación: (nombre, contenido).
    pub files: Vec<(String, String)>,
}

/// Resultado de una sincronización o importación.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct SyncReport {
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    /// Conversaciones que no se pudieron leer (formato inesperado).
    pub failed: u32,
}

/// Resultado de la sincronización automática.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct AutoSyncReport {
    /// Claude Code (solo si ya se había conectado alguna vez).
    pub claude_code: Option<SyncReport>,
    /// Exportaciones de claude.ai importadas desde Descargas.
    pub exports: Vec<exports::ExportImport>,
}

/// Estado de los chats importados, por fuente.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct ChatsStatus {
    /// Hay conversaciones de Claude Code en este PC.
    pub claude_code_available: bool,
    /// Conversaciones de Claude Code encontradas en el PC.
    pub claude_code_found: u32,
    pub claude_code: u32,
    pub claude_ai: u32,
    pub dockly: u32,
    /// Última sincronización de Claude Code (ms).
    #[ts(type = "number | null")]
    pub claude_code_synced: Option<i64>,
}

// ---------- candado entre procesos (.nodex/chats.lock) ----------

/// Candado de escritura de chats entre procesos: un archivo que se crea en
/// exclusiva y se borra al soltarlo. Si un proceso murió con él puesto, a
/// los 2 minutos se considera abandonado.
pub struct SyncLock(PathBuf);

impl SyncLock {
    /// Espera hasta `wait`; si no lo consigue, devuelve `None` y se sigue
    /// sin candado (mejor un choque improbable que no guardar nada).
    pub fn acquire(root: &Path, wait: std::time::Duration) -> Option<Self> {
        let dir = root.join(META_DIR);
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("chats.lock");
        let start = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Some(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > std::time::Duration::from_secs(120));
                    if stale {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if start.elapsed() >= wait {
                        return None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(_) => return None,
            }
        }
    }
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ---------- estado (.nodex/chats.json) ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Entry {
    path: String,
    /// Huella del original (tamaño+fecha, o fecha de actualización): si no
    /// cambia, la nota no se reescribe.
    stamp: String,
    title: String,
    #[serde(default)]
    project: Option<String>,
    started: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    topics: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    entries: BTreeMap<String, Entry>,
    #[serde(default)]
    synced: BTreeMap<String, i64>,
    /// Notas de tema generadas (para quitar las que se queden sin chats).
    #[serde(default)]
    topic_hubs: Vec<String>,
}

fn state_file(root: &Path) -> PathBuf {
    root.join(META_DIR).join("chats.json")
}

fn load_state(root: &Path) -> State {
    std::fs::read_to_string(state_file(root)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn status(root: &Path) -> ChatsStatus {
    let st = load_state(root);
    let count = |s: Source| st.entries.keys().filter(|k| k.starts_with(&format!("{}:", s.key()))).count() as u32;
    let found = claude_code::sessions().len() as u32;
    ChatsStatus {
        claude_code_available: claude_code::projects_dir().is_some_and(|d| d.is_dir()),
        claude_code_found: found,
        claude_code: count(Source::ClaudeCode),
        claude_ai: count(Source::ClaudeAi),
        dockly: count(Source::DockUI),
        claude_code_synced: st.synced.get(Source::ClaudeCode.key()).copied(),
    }
}

/// DockUI se llamaba Dockly: nombre y carpeta antiguos de sus chats.
const OLD_NAME: &str = "Dockly";
const OLD_DOCKUI_DIR: &str = "Chats/Dockly";

/// Una sola vez: mueve `Chats/Dockly` a `Chats/DockUI` (su índice se vuelve a
/// generar) y renombra el tema «Dockly» en `.nodex/temas.json`. Devuelve si
/// hay que actualizar el estado y los enlaces.
fn migrate_old_name(root: &Path) -> bool {
    let mut renamed = false;
    let old = root.join(OLD_DOCKUI_DIR);
    let new = root.join(Source::DockUI.dir());
    if old.is_dir() && !new.exists() && std::fs::rename(&old, &new).is_ok() {
        let _ = std::fs::remove_file(root.join(format!("{OLD_DOCKUI_DIR}.md")));
        renamed = true;
    }
    if topics::rename_topic(root, OLD_NAME, Source::DockUI.label(), "dockui") {
        renamed = true;
    }
    renamed
}

/// Escribe conversaciones en el vault y mantiene los índices.
pub struct Writer {
    root: PathBuf,
    state: State,
    pub report: SyncReport,
    touched: Vec<Source>,
    topics: topics::Detector,
    /// NodeX, DockUI y nodex-mcp pueden escribir chats a la vez: el estado se
    /// lee y se guarda con el candado puesto.
    _lock: Option<SyncLock>,
}

impl Writer {
    pub fn new(root: &Path) -> Self {
        let lock = SyncLock::acquire(root, std::time::Duration::from_secs(10));
        // Con el candado puesto: los temas pueden cambiar con la migración.
        let renamed = migrate_old_name(root);
        let mut w = Self {
            root: root.to_path_buf(),
            state: load_state(root),
            report: SyncReport::default(),
            touched: Vec::new(),
            topics: topics::Detector::load(root),
            _lock: lock,
        };
        if renamed && w.migrate_entries() {
            // Índices con los nombres nuevos, aunque luego no se escriba ningún chat.
            let _ = w.write_hubs(Source::DockUI);
            let _ = w.write_topic_hubs();
            let _ = w.write_root_hub();
            let _ = w.save_state();
        }
        w
    }

    /// Rutas y temas del estado con el nombre nuevo (DockUI se llamaba Dockly),
    /// y los enlaces de las notas de chat generadas. Devuelve si cambió algo.
    fn migrate_entries(&mut self) -> bool {
        let mut changed = false;
        for e in self.state.entries.values_mut() {
            if let Some(rest) = e.path.strip_prefix(&format!("{OLD_DOCKUI_DIR}/")) {
                e.path = format!("{}/{rest}", Source::DockUI.dir());
                changed = true;
            }
            for t in e.topics.iter_mut().filter(|t| *t == OLD_NAME) {
                *t = Source::DockUI.label().to_string();
                changed = true;
            }
        }
        let renames = [
            (format!("[[{OLD_DOCKUI_DIR}|{OLD_NAME}]]"), format!("[[{}|{}]]", Source::DockUI.dir(), Source::DockUI.label())),
            (format!("[[{OLD_DOCKUI_DIR}/"), format!("[[{}/", Source::DockUI.dir())),
            (
                format!("[[{}/{OLD_NAME}|{OLD_NAME}]]", topics::TOPICS_DIR),
                format!("[[{}/{}|{}]]", topics::TOPICS_DIR, Source::DockUI.label(), Source::DockUI.label()),
            ),
        ];
        for e in self.state.entries.values() {
            let path = self.root.join(&e.path);
            let Ok(md) = std::fs::read_to_string(&path) else { continue };
            let mut new = md.clone();
            for (from, to) in &renames {
                new = new.replace(from.as_str(), to);
            }
            if new != md {
                let _ = write_atomic(&path, new.as_bytes());
                changed = true;
            }
        }
        changed
    }

    fn save_state(&self) -> AppResult<()> {
        let data = serde_json::to_vec_pretty(&self.state).map_err(|e| AppError::Internal(e.to_string()))?;
        write_atomic(&state_file(&self.root), &data)
            .map_err(|e| AppError::Internal(format!("No se pudo guardar el estado de los chats: {e}")))
    }

    /// ¿Hay que (re)escribir esta conversación?
    pub fn is_current(&self, source: Source, id: &str, stamp: &str) -> bool {
        let stamp = format!("{FORMAT}:{stamp}");
        self.state
            .entries
            .get(&format!("{}:{id}", source.key()))
            .is_some_and(|e| e.stamp == stamp && self.root.join(&e.path).is_file())
    }

    /// Inicio guardado de una conversación ya escrita.
    pub fn started(&self, source: Source, id: &str) -> Option<i64> {
        self.state.entries.get(&format!("{}:{id}", source.key())).map(|e| e.started)
    }

    /// Ruta de la nota de una conversación ya escrita.
    pub fn path_of(&self, source: Source, id: &str) -> Option<String> {
        self.state.entries.get(&format!("{}:{id}", source.key())).map(|e| e.path.clone())
    }

    pub fn skip(&mut self) {
        self.report.unchanged += 1;
    }

    /// Marca una fuente para regenerar sus índices al terminar.
    pub fn touch(&mut self, s: Source) {
        if !self.touched.contains(&s) {
            self.touched.push(s);
        }
    }

    pub fn write(&mut self, c: &Conversation, stamp: &str) -> AppResult<()> {
        if c.messages.is_empty() {
            return Ok(());
        }
        let key = format!("{}:{}", c.source.key(), c.id);
        let dir = match &c.project {
            Some(p) => format!("{}/{}", c.source.dir(), safe_name(p, 80)),
            None => c.source.dir().to_string(),
        };
        let previous = self.state.entries.get(&key).cloned();
        // Se reutiliza la nota de antes si sigue en la misma carpeta (aunque el
        // usuario la haya renombrado); si no, se busca un nombre libre.
        let path = match previous.as_ref().map(|e| e.path.clone()) {
            Some(p) if p.rsplit_once('/').map(|(d, _)| d) == Some(dir.as_str()) => p,
            _ => self.free_path(&dir, &file_stem(c)),
        };
        let user: Vec<&str> = c.messages.iter().filter(|m| m.user).map(|m| m.text.as_str()).collect();
        let asst: Vec<&str> = c.messages.iter().filter(|m| !m.user).map(|m| m.text.as_str()).collect();
        let topics = self.topics.detect(&c.title, &user, &asst);
        let files = self.write_files(c, &path)?;
        let body = render_with(c, &self.hub_link(c), &topics, &files);
        write_atomic(&self.root.join(&path), body.as_bytes())
            .map_err(|e| AppError::Internal(format!("No se pudo guardar «{path}»: {e}")))?;
        if let Some(old) = previous.as_ref().filter(|e| e.path != path) {
            // La conversación cambió de proyecto: la nota vieja sobra.
            let _ = std::fs::remove_file(self.root.join(&old.path));
        }
        if previous.is_some() {
            self.report.updated += 1;
        } else {
            self.report.created += 1;
        }
        self.state.entries.insert(
            key,
            Entry {
                path,
                stamp: format!("{FORMAT}:{stamp}"),
                title: c.title.clone(),
                project: c.project.clone(),
                started: c.started,
                topics,
            },
        );
        if !self.touched.contains(&c.source) {
            self.touched.push(c.source);
        }
        Ok(())
    }

    /// Guarda los archivos creados en el chat en `<fuente>/Archivos/<nota>/`.
    /// Devuelve (ruta para enlazar, nombre).
    fn write_files(&self, c: &Conversation, note: &str) -> AppResult<Vec<(String, String)>> {
        if c.files.is_empty() {
            return Ok(Vec::new());
        }
        let stem = note.rsplit('/').next().unwrap_or(note).trim_end_matches(".md");
        let dir = format!("{}/{}/{stem}", c.source.dir(), claude_extras::FILES);
        let mut out = Vec::new();
        for (name, content) in &c.files {
            let rel = format!("{dir}/{name}");
            let abs = self.root.join(&rel);
            if !std::fs::read_to_string(&abs).is_ok_and(|old| &old == content) {
                write_atomic(&abs, content.as_bytes())
                    .map_err(|e| AppError::Internal(format!("No se pudo guardar «{rel}»: {e}")))?;
            }
            out.push((rel, name.clone()));
        }
        Ok(out)
    }

    fn free_path(&self, dir: &str, stem: &str) -> String {
        let taken = |p: &str| {
            self.root.join(p).exists() || self.state.entries.values().any(|e| e.path.eq_ignore_ascii_case(p))
        };
        let mut n = 1;
        loop {
            let name = if n == 1 { format!("{stem}.md") } else { format!("{stem} ({n}).md") };
            let p = format!("{dir}/{name}");
            if !taken(&p) {
                return p;
            }
            n += 1;
        }
    }

    fn hub_link(&self, c: &Conversation) -> String {
        match &c.project {
            Some(p) => {
                let p = safe_name(p, 80);
                format!("[[{}/{p}|{p}]]", c.source.dir())
            }
            None => format!("[[{}|{}]]", c.source.dir(), c.source.label()),
        }
    }

    /// Guarda el estado y regenera los índices de las fuentes tocadas.
    pub fn finish(mut self, synced: Option<Source>) -> AppResult<SyncReport> {
        if let Some(s) = synced {
            self.state.synced.insert(s.key().to_string(), Local::now().timestamp_millis());
            if !self.touched.contains(&s) {
                self.touched.push(s);
            }
        }
        for s in self.touched.clone() {
            self.write_hubs(s)?;
        }
        if !self.touched.is_empty() {
            self.write_topic_hubs()?;
            self.write_root_hub()?;
        }
        self.save_state()?;
        Ok(self.report)
    }

    fn entries(&self, s: Source) -> Vec<&Entry> {
        let prefix = format!("{}:", s.key());
        let mut v: Vec<&Entry> = self
            .state
            .entries
            .iter()
            .filter(|(k, e)| k.starts_with(&prefix) && self.root.join(&e.path).is_file())
            .map(|(_, e)| e)
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.started));
        v
    }

    fn write_hubs(&self, s: Source) -> AppResult<()> {
        let entries = self.entries(s);
        let mut projects: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
        let mut loose = Vec::new();
        for e in &entries {
            match &e.project {
                Some(p) => projects.entry(safe_name(p, 80)).or_default().push(e),
                None => loose.push(*e),
            }
        }
        // Índice de cada proyecto.
        for (p, list) in &projects {
            let mut md = hub_header(s, p, &format!("Conversaciones de {} en el proyecto **{p}**.", s.label()));
            md.push_str(&format!("Fuente: [[{}|{}]]\n\n", s.dir(), s.label()));
            for e in list {
                md.push_str(&entry_line(e));
            }
            self.write_note(&format!("{}/{p}.md", s.dir()), &md)?;
        }
        // Índice de la fuente.
        let mut md = hub_header(s, s.label(), &format!("Todas las conversaciones de {}.", s.label()));
        md.push_str("Todos los chats: [[Chats/Chats|Chats]]\n\n");
        if !projects.is_empty() {
            md.push_str("## Proyectos\n\n");
            for (p, list) in &projects {
                let n = list.len();
                md.push_str(&format!("- [[{}/{p}|{p}]] · {n} {}\n", s.dir(), if n == 1 { "conversación" } else { "conversaciones" }));
            }
            md.push('\n');
        }
        if s == Source::ClaudeAi {
            md.push_str(&self.claude_ai_extras());
        }
        if !loose.is_empty() {
            md.push_str("## Conversaciones\n\n");
            for e in loose {
                md.push_str(&entry_line(e));
            }
        }
        self.write_note(&format!("{}.md", s.dir()), &md)
    }

    /// Enlaces a proyectos, memoria y artefactos de claude.ai, si se importaron.
    fn claude_ai_extras(&self) -> String {
        let d = Source::ClaudeAi.dir();
        let mut links = Vec::new();
        let projects = self.root.join(d).join(claude_extras::PROJECTS);
        let mut names: Vec<String> = std::fs::read_dir(&projects)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".md")).map(str::to_string))
            .collect();
        names.sort();
        for n in names {
            links.push(format!("- Proyecto: [[{d}/{}/{n}|{n}]]\n", claude_extras::PROJECTS));
        }
        for (note, label) in [(claude_extras::MEMORY, "Memoria de Claude"), (claude_extras::ARTIFACTS, "Artefactos")] {
            if self.root.join(format!("{d}/{note}.md")).is_file() {
                links.push(format!("- [[{d}/{note}|{label}]]\n"));
            }
        }
        if links.is_empty() {
            return String::new();
        }
        format!("## Proyectos, memoria y artefactos\n\n{}\n", links.concat())
    }

    /// Una nota por tema con sus chats (de todas las fuentes), y el índice.
    fn write_topic_hubs(&mut self) -> AppResult<()> {
        let mut by_topic: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
        for (k, e) in &self.state.entries {
            if !self.root.join(&e.path).is_file() || k.is_empty() {
                continue;
            }
            for t in &e.topics {
                by_topic.entry(t.clone()).or_default().push(e);
            }
        }
        let mut written = Vec::new();
        let mut index = String::from(
            "---\ntipo: \"índice\"\ntags: [chats, temas]\n---\n\n# Temas\n\n> De qué hablan tus chats. Índice generado por NodeX: se actualiza solo al sincronizar.\n> Los temas y sus palabras clave están en `.nodex/temas.json`: puedes editarlos.\n\n",
        );
        let mut counts: Vec<(usize, &String)> = by_topic.iter().map(|(t, v)| (v.len(), t)).collect();
        counts.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        for (n, t) in &counts {
            index.push_str(&format!(
                "- [[{}|{t}]] · {n} {}\n",
                topics::hub_path(t),
                if *n == 1 { "conversación" } else { "conversaciones" }
            ));
        }
        for (t, list) in &mut by_topic {
            list.sort_by_key(|e| std::cmp::Reverse(e.started));
            let mut md = format!(
                "---\ntipo: \"tema\"\ntags: [chats, tema]\n---\n\n# {t}\n\n> Conversaciones que tratan de **{t}**. Nota generada por NodeX: se actualiza sola al sincronizar.\n\nTodos los temas: [[{TOPICS_INDEX}|Temas]]\n\n",
            );
            for e in list.iter() {
                md.push_str(&entry_line(e));
            }
            let rel = format!("{}.md", topics::hub_path(t));
            self.write_note(&rel, &md)?;
            written.push(rel);
        }
        // Temas que se han quedado sin chats: su nota generada sobra.
        for old in &self.state.topic_hubs {
            if !written.contains(old) {
                let _ = std::fs::remove_file(self.root.join(old));
            }
        }
        if !written.is_empty() || !self.state.topic_hubs.is_empty() {
            self.write_note(&format!("{TOPICS_INDEX}.md"), &index)?;
        }
        self.state.topic_hubs = written;
        Ok(())
    }

    fn write_root_hub(&self) -> AppResult<()> {
        let mut md = String::from(
            "---\ntipo: \"índice\"\ntags: [chats]\n---\n\n# Chats\n\n> Índice generado por NodeX. Se actualiza solo al sincronizar.\n\n",
        );
        for s in Source::ALL {
            let n = self.entries(s).len();
            if n > 0 {
                md.push_str(&format!(
                    "- [[{}|{}]] · {n} {}\n",
                    s.dir(),
                    s.label(),
                    if n == 1 { "conversación" } else { "conversaciones" }
                ));
            }
        }
        if !self.state.topic_hubs.is_empty() {
            md.push_str(&format!("\nPor tema: [[{TOPICS_INDEX}|Temas]]\n"));
        }
        self.write_note(&format!("{CHATS_DIR}/Chats.md"), &md)
    }

    fn write_note(&self, rel: &str, md: &str) -> AppResult<()> {
        let abs = self.root.join(rel);
        if std::fs::read_to_string(&abs).is_ok_and(|old| old == md) {
            return Ok(());
        }
        write_atomic(&abs, md.as_bytes()).map_err(|e| AppError::Internal(format!("No se pudo guardar «{rel}»: {e}")))
    }
}

fn hub_header(s: Source, title: &str, what: &str) -> String {
    format!(
        "---\nfuente: {}\ntipo: \"índice\"\ntags: [chats, {}]\n---\n\n# {title}\n\n> {what} Índice generado por NodeX: se actualiza solo al sincronizar.\n\n",
        s.key(),
        s.key()
    )
}

fn entry_line(e: &Entry) -> String {
    let link = e.path.trim_end_matches(".md");
    format!("- [[{link}|{}]] · {}\n", e.title.replace(['[', ']', '|'], ""), date_label(e.started))
}

// ---------- Markdown ----------

/// Nombre de archivo: `2026-12-11 Título`.
pub fn file_stem(c: &Conversation) -> String {
    let day = local(c.started).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
    format!("{day} {}", safe_name(&c.title, 90)).trim().to_string()
}

pub fn render(c: &Conversation, hub: &str) -> String {
    render_with(c, hub, &[], &[])
}

/// Nota de la conversación, con sus temas y los archivos que se crearon en
/// ella (ruta para enlazar, nombre).
pub fn render_with(c: &Conversation, hub: &str, topics: &[String], files: &[(String, String)]) -> String {
    let mut md = String::from("---\n");
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    md.push_str(&format!("fuente: {}\n", c.source.key()));
    md.push_str(&format!("id: {}\n", q(&c.id)));
    if let Some(p) = &c.project {
        md.push_str(&format!("proyecto: {}\n", q(p)));
    }
    if let Some(cwd) = &c.cwd {
        md.push_str(&format!("carpeta: {}\n", q(cwd)));
    }
    if let Some(m) = &c.model {
        md.push_str(&format!("modelo: {}\n", q(m)));
    }
    if let Some(d) = local(c.started) {
        md.push_str(&format!("inicio: {}\n", d.format("%Y-%m-%d %H:%M")));
    }
    if let Some(d) = local(c.ended) {
        md.push_str(&format!("fin: {}\n", d.format("%Y-%m-%d %H:%M")));
    }
    md.push_str(&format!("mensajes: {}\n", c.messages.len()));
    if !topics.is_empty() {
        md.push_str(&format!("temas: [{}]\n", topics.iter().map(|t| q(t)).collect::<Vec<_>>().join(", ")));
    }
    if !files.is_empty() {
        md.push_str(&format!("archivos: {}\n", files.len()));
    }
    md.push_str(&format!("tags: [chat, {}]\n---\n\n", c.source.key()));
    md.push_str(&format!("# {}\n\n", c.title));
    md.push_str(&format!(
        "> Conversación de {} importada por NodeX · {hub}\n> Se actualiza al sincronizar: si quieres editar algo, cópialo a otra nota.\n\n",
        c.source.label()
    ));
    if !topics.is_empty() {
        md.push_str(&format!("**Temas:** {}\n\n", topics::links(topics)));
    }
    if !files.is_empty() {
        let list: Vec<String> = files.iter().map(|(p, n)| format!("[[{p}|{}]]", n.replace(['[', ']', '|'], ""))).collect();
        md.push_str(&format!("**Archivos creados:** {}\n\n", list.join(" · ")));
    }

    let mut last_day = None;
    for m in &c.messages {
        let who = if m.user { "Tú" } else { c.source.assistant() };
        let when = m.at.and_then(local).map(|d| {
            let day = d.date_naive();
            let s = if last_day == Some(day) { d.format("%H:%M").to_string() } else { format!("{}, {}", date_label(d.timestamp_millis()), d.format("%H:%M")) };
            last_day = Some(day);
            s
        });
        match when {
            Some(w) => md.push_str(&format!("## {who} · {w}\n\n")),
            None => md.push_str(&format!("## {who}\n\n")),
        }
        md.push_str(m.text.trim());
        md.push_str("\n\n");
    }
    md
}

fn local(ms: i64) -> Option<DateTime<Local>> {
    if ms <= 0 {
        return None;
    }
    Local.timestamp_millis_opt(ms).single()
}

const MONTHS: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];

/// `11 dic 2026`.
pub fn date_label(ms: i64) -> String {
    use chrono::Datelike;
    match local(ms) {
        Some(d) => format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year()),
        None => String::new(),
    }
}

pub fn parse_time(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp_millis())
}

/// Nombre válido en Windows a partir de un texto libre (título, proyecto).
pub fn safe_name(s: &str, max: usize) -> String {
    let mut out: String = s
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| if r#"<>:"/\|?*#^[]"#.contains(c) || c.is_control() { ' ' } else { c })
        .collect();
    out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().count() > max {
        out = out.chars().take(max).collect::<String>().trim_end().to_string() + "…";
    }
    let out = out.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if out.is_empty() || crate::paths::valid_name(&out).is_err() {
        "Conversación".to_string()
    } else {
        out
    }
}

/// Título a partir del primer mensaje del usuario.
pub fn title_from(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let t: String = line.chars().take(70).collect();
    if t.is_empty() {
        "Conversación".into()
    } else if line.chars().count() > 70 {
        format!("{}…", t.trim_end())
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(id: &str, project: Option<&str>, title: &str) -> Conversation {
        Conversation {
            source: Source::ClaudeCode,
            id: id.into(),
            title: title.into(),
            project: project.map(Into::into),
            cwd: Some(r"C:\x\DockUI".into()),
            model: Some("claude".into()),
            started: 1_796_000_000_000,
            ended: 1_796_000_100_000,
            messages: vec![
                Msg { user: true, at: Some(1_796_000_000_000), text: "Hola".into() },
                Msg { user: false, at: Some(1_796_000_050_000), text: "¿Qué tal?".into() },
            ],
            files: Vec::new(),
        }
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(safe_name("a/b: c?", 50), "a b c");
        assert_eq!(safe_name("   ", 50), "Conversación");
        assert_eq!(safe_name("CON", 50), "Conversación");
        assert!(safe_name(&"x".repeat(200), 20).chars().count() <= 21);
    }

    #[test]
    fn writes_notes_and_hubs_without_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut w = Writer::new(root);
        w.write(&conv("a", Some("DockUI"), "Primera"), "1").unwrap();
        w.write(&conv("b", None, "Suelta"), "1").unwrap();
        let r = w.finish(Some(Source::ClaudeCode)).unwrap();
        assert_eq!((r.created, r.updated), (2, 0));

        let dockly_dir = root.join("Chats/Claude/Claude Code/DockUI");
        let files: Vec<_> = std::fs::read_dir(&dockly_dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let hub = std::fs::read_to_string(root.join("Chats/Claude/Claude Code/DockUI.md")).unwrap();
        assert!(hub.contains("Primera"));
        let top = std::fs::read_to_string(root.join("Chats/Claude/Claude Code.md")).unwrap();
        assert!(top.contains("[[Chats/Claude/Claude Code/DockUI|DockUI]]"));
        assert!(top.contains("Suelta"));
        assert!(root.join("Chats/Chats.md").is_file());

        // Misma huella: no se reescribe. Huella nueva: se actualiza en la misma nota.
        let w = Writer::new(root);
        assert!(w.is_current(Source::ClaudeCode, "a", "1"));
        drop(w); // suelta el candado
        let mut w = Writer::new(root);
        w.write(&conv("a", Some("DockUI"), "Primera (cambiada)"), "2").unwrap();
        let r = w.finish(None).unwrap();
        assert_eq!((r.created, r.updated), (0, 1));
        assert_eq!(std::fs::read_dir(&dockly_dir).unwrap().count(), 1);

        let st = status(root);
        assert_eq!(st.claude_code, 2);
    }

    #[test]
    fn notes_get_topics_files_and_topic_hubs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut c = conv("t", None, "Montar Docker en Ubuntu");
        c.source = Source::ClaudeAi;
        c.files = vec![("web.html".into(), "<h1>Hola</h1>".into())];
        let mut w = Writer::new(root);
        w.write(&c, "1").unwrap();
        w.finish(None).unwrap();

        let dir = root.join("Chats/Claude/claude.ai");
        let note_name = std::fs::read_dir(&dir).unwrap().flatten().find(|e| e.path().is_file()).unwrap().file_name();
        let stem = note_name.to_string_lossy().trim_end_matches(".md").to_string();
        let note = std::fs::read_to_string(dir.join(&note_name)).unwrap();
        assert!(note.contains("temas: [\"Docker\", \"Linux\"]"), "{note}");
        assert!(note.contains("**Temas:** [[Chats/Temas/Docker|Docker]] · [[Chats/Temas/Linux|Linux]]"), "{note}");
        assert!(note.contains(&format!("[[Chats/Claude/claude.ai/Archivos/{stem}/web.html|web.html]]")), "{note}");
        assert_eq!(std::fs::read_to_string(dir.join(format!("Archivos/{stem}/web.html"))).unwrap(), "<h1>Hola</h1>");
        let hub = std::fs::read_to_string(root.join("Chats/Temas/Docker.md")).unwrap();
        assert!(hub.contains("Montar Docker en Ubuntu"), "{hub}");
        assert!(std::fs::read_to_string(root.join("Chats/Temas.md")).unwrap().contains("[[Chats/Temas/Docker|Docker]] · 1 conversación"));
        assert!(std::fs::read_to_string(root.join("Chats/Chats.md")).unwrap().contains("[[Chats/Temas|Temas]]"));

        // Si el chat deja de tratar un tema, su nota de tema (generada) se va.
        let mut w = Writer::new(root);
        let mut c2 = c.clone();
        c2.title = "Montar Docker".into();
        w.write(&c2, "2").unwrap();
        w.finish(None).unwrap();
        assert!(root.join("Chats/Temas/Docker.md").is_file());
        assert!(!root.join("Chats/Temas/Linux.md").exists());
    }

    #[test]
    fn lock_is_exclusive_and_released() {
        let tmp = tempfile::tempdir().unwrap();
        let wait = std::time::Duration::from_millis(200);
        let a = SyncLock::acquire(tmp.path(), wait).expect("primero");
        assert!(SyncLock::acquire(tmp.path(), wait).is_none(), "ocupado");
        drop(a);
        assert!(SyncLock::acquire(tmp.path(), wait).is_some(), "liberado");
    }

}
