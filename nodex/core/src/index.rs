//! Índice de búsqueda de texto completo del vault (SQLite FTS5).
//!
//! Vive en `.nodex/index.db` y es solo una caché: los `.md` son la verdad y
//! el índice se pone al día comparando fecha y tamaño de cada nota, así que
//! se puede borrar sin perder nada. Varios procesos (NodeX, DockUI, el hook
//! de Claude) pueden usarlo a la vez gracias al modo WAL.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::paths;

const SCHEMA: i64 = 2;
/// Notas más grandes se indexan solo hasta aquí (chats enormes).
const MAX_BODY: usize = 2 * 1024 * 1024;

/// Un resultado de búsqueda.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct SearchHit {
    pub path: String,
    pub title: String,
    /// Fragmento con las coincidencias entre «».
    pub snippet: String,
    /// `claude-code`, `claude-ai`, `dockly` si es un chat.
    pub source: Option<String>,
    #[ts(type = "number")]
    pub modified: i64,
    pub score: f64,
    /// Nota índice generada (lista de enlaces): no aporta contexto por sí misma.
    #[serde(skip)]
    #[ts(skip)]
    pub is_index: bool,
}

pub struct Index {
    root: PathBuf,
    db: Connection,
}

impl Index {
    /// Abre (o crea) el índice del vault. `wait` es lo que espera si otro
    /// proceso lo está escribiendo.
    pub fn open(root: &Path, wait: Duration) -> AppResult<Self> {
        let dir = root.join(".nodex");
        std::fs::create_dir_all(&dir).map_err(|e| AppError::Internal(format!("índice: {e}")))?;
        let db = Connection::open(dir.join("index.db")).map_err(sql)?;
        db.busy_timeout(wait).map_err(sql)?;
        db.pragma_update(None, "journal_mode", "WAL").map_err(sql)?;
        db.pragma_update(None, "synchronous", "NORMAL").map_err(sql)?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(sql)?;
        if version != SCHEMA {
            db.execute_batch(
                "DROP TABLE IF EXISTS notes; DROP TABLE IF EXISTS notes_fts;
                 CREATE TABLE notes(
                   id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, mtime INTEGER, size INTEGER,
                   title TEXT, source TEXT, chat_id TEXT, kind TEXT);
                 CREATE VIRTUAL TABLE notes_fts USING fts5(
                   title, path, body, tokenize = 'unicode61 remove_diacritics 2');",
            )
            .map_err(sql)?;
            db.pragma_update(None, "user_version", SCHEMA).map_err(sql)?;
        }
        Ok(Self { root: root.to_path_buf(), db })
    }

    /// Pone el índice al día: añade, actualiza y quita notas. Devuelve
    /// cuántas notas cambiaron.
    pub fn refresh(&mut self) -> AppResult<usize> {
        let mut on_disk = Vec::new();
        walk(&self.root, &self.root, &mut on_disk);

        let known: HashMap<String, (i64, i64, i64)> = {
            let mut st = self.db.prepare("SELECT path, id, mtime, size FROM notes").map_err(sql)?;
            let rows = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))
                .map_err(sql)?;
            rows.filter_map(Result::ok).collect()
        };

        let tx = self.db.transaction().map_err(sql)?;
        let mut changed = 0;
        let mut seen = HashSet::new();
        for (rel, abs, mtime, size) in &on_disk {
            seen.insert(rel.as_str());
            let old = known.get(rel);
            if old.is_some_and(|&(_, m, s)| m == *mtime && s == *size) {
                continue;
            }
            let Ok(bytes) = std::fs::read(abs) else { continue };
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if text.len() > MAX_BODY {
                let mut cut = MAX_BODY;
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                text.truncate(cut);
            }
            let doc = Doc::parse(rel, &text);
            if let Some(&(id, _, _)) = old {
                tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [id]).map_err(sql)?;
                tx.execute(
                    "UPDATE notes SET mtime=?2, size=?3, title=?4, source=?5, chat_id=?6, kind=?7 WHERE id=?1",
                    params![id, mtime, size, doc.title, doc.source, doc.chat_id, doc.kind],
                )
                .map_err(sql)?;
                tx.execute(
                    "INSERT INTO notes_fts(rowid, title, path, body) VALUES (?1, ?2, ?3, ?4)",
                    params![id, doc.title, rel, doc.body],
                )
                .map_err(sql)?;
            } else {
                tx.execute(
                    "INSERT INTO notes(path, mtime, size, title, source, chat_id, kind) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![rel, mtime, size, doc.title, doc.source, doc.chat_id, doc.kind],
                )
                .map_err(sql)?;
                let id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO notes_fts(rowid, title, path, body) VALUES (?1, ?2, ?3, ?4)",
                    params![id, doc.title, rel, doc.body],
                )
                .map_err(sql)?;
            }
            changed += 1;
        }
        for (rel, &(id, _, _)) in &known {
            if !seen.contains(rel.as_str()) {
                tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [id]).map_err(sql)?;
                tx.execute("DELETE FROM notes WHERE id = ?1", [id]).map_err(sql)?;
                changed += 1;
            }
        }
        tx.commit().map_err(sql)?;
        Ok(changed)
    }

    /// Búsqueda normal: notas que contienen todas las palabras (o, si no hay
    /// ninguna, alguna de ellas), las mejores primero.
    pub fn search(&self, query: &str, limit: usize) -> AppResult<Vec<SearchHit>> {
        let terms = terms(query, false);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let all = self.query(&terms.join(" AND "), limit, None)?;
        if !all.is_empty() || terms.len() == 1 {
            return Ok(all);
        }
        self.query(&terms.join(" OR "), limit, None)
    }

    /// Notas relacionadas con un texto libre (una pregunta): se descartan las
    /// palabras vacías y se exige que la nota contenga buena parte de las
    /// demás, para no añadir ruido. `exclude_chat` evita devolver la propia
    /// conversación en curso.
    pub fn related(&self, text: &str, limit: usize, exclude_chat: Option<&str>) -> AppResult<Vec<SearchHit>> {
        let terms = terms(text, true);
        // Hace falta alguna palabra con contenido (≥ 5 letras): con solo
        // palabras cortas, lo que salga es casi siempre ruido.
        if !terms.iter().any(|t| t.chars().filter(|c| c.is_alphanumeric()).count() >= 5) {
            return Ok(Vec::new());
        }
        let need = match terms.len() {
            1 => 1,
            2..=3 => 2,
            n => n.div_ceil(2),
        };
        let candidates = self.query(&terms.join(" OR "), 40, exclude_chat)?;
        let mut out = Vec::new();
        for hit in candidates.into_iter().filter(|h| !h.is_index) {
            let id: i64 = self
                .db
                .query_row("SELECT id FROM notes WHERE path = ?1", [&hit.path], |r| r.get(0))
                .map_err(sql)?;
            let mut found = 0;
            for t in &terms {
                let n: Option<i64> = self
                    .db
                    .query_row("SELECT rowid FROM notes_fts WHERE rowid = ?1 AND notes_fts MATCH ?2", params![id, t], |r| {
                        r.get(0)
                    })
                    .optional()
                    .unwrap_or(None);
                found += usize::from(n.is_some());
            }
            if found >= need {
                out.push(hit);
                if out.len() == limit {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Notas relacionadas con `text` y un fragmento de cada una, listas para
    /// dárselas a un modelo que no puede leerlas por su cuenta (el Chat de
    /// DockUI con modelos locales). El fragmento empieza cerca de la primera
    /// palabra de la pregunta que aparece en la nota.
    pub fn context(
        &self,
        root: &Path,
        text: &str,
        limit: usize,
        exclude_chat: Option<&str>,
        max_chars: usize,
    ) -> AppResult<Vec<NoteContext>> {
        let words: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 5)
            .map(|w| fold(&w.to_lowercase()))
            .filter(|w| !STOP.contains(&w.as_str()))
            .collect();
        let mut out = Vec::new();
        for hit in self.related(text, limit, exclude_chat)? {
            let Ok(raw) = std::fs::read_to_string(root.join(&hit.path)) else { continue };
            let doc = Doc::parse(&hit.path, &raw);
            out.push(NoteContext {
                excerpt: excerpt(&doc.body, &words, max_chars),
                path: hit.path,
                title: hit.title,
                source: hit.source,
            });
        }
        Ok(out)
    }

    fn query(&self, fts: &str, limit: usize, exclude_chat: Option<&str>) -> AppResult<Vec<SearchHit>> {
        // bm25: más negativo = mejor. Pesos: título 8, ruta 2, cuerpo 1. Los
        // chats y las notas índice cuentan algo menos que tus notas.
        let mut st = self
            .db
            .prepare(
                "SELECT n.path, n.title, snippet(notes_fts, 2, '«', '»', '…', 18), n.source, n.mtime,
                        bm25(notes_fts, 8.0, 2.0, 1.0)
                          * CASE WHEN n.kind = 'índice' THEN 0.3 WHEN n.source IS NOT NULL THEN 0.7 ELSE 1.0 END AS score,
                        n.kind
                 FROM notes_fts JOIN notes n ON n.id = notes_fts.rowid
                 WHERE notes_fts MATCH ?1 AND (?2 IS NULL OR n.chat_id IS NULL OR n.chat_id <> ?2)
                 ORDER BY score LIMIT ?3",
            )
            .map_err(sql)?;
        let rows = st
            .query_map(params![fts, exclude_chat, limit as i64], |r| {
                Ok(SearchHit {
                    path: r.get(0)?,
                    title: r.get(1)?,
                    snippet: clean_snippet(&r.get::<_, String>(2)?),
                    source: r.get(3)?,
                    modified: r.get(4)?,
                    score: -r.get::<_, f64>(5)?,
                    is_index: r.get::<_, Option<String>>(6)?.as_deref() == Some("índice"),
                })
            })
            .map_err(sql)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Chats guardados (de una fuente o de todas), los más recientes primero:
    /// (ruta, título, fuente, fecha).
    pub fn chats(&self, source: Option<&str>, limit: usize) -> AppResult<Vec<(String, String, String, i64)>> {
        let mut st = self
            .db
            .prepare(
                "SELECT path, title, source, mtime FROM notes
                 WHERE source IS NOT NULL AND (?1 IS NULL OR source = ?1) AND (kind IS NULL OR kind <> 'índice')
                 ORDER BY mtime DESC LIMIT ?2",
            )
            .map_err(sql)?;
        let rows = st
            .query_map(params![source, limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(sql)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Notas modificadas más recientemente.
    pub fn recent(&self, limit: usize) -> AppResult<Vec<(String, String, i64)>> {
        let mut st = self
            .db
            .prepare("SELECT path, title, mtime FROM notes ORDER BY mtime DESC LIMIT ?1")
            .map_err(sql)?;
        let rows = st.query_map([limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(sql)?;
        Ok(rows.filter_map(Result::ok).collect())
    }
}

fn sql(e: rusqlite::Error) -> AppError {
    AppError::Internal(format!("índice: {e}"))
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, i64, i64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            walk(root, &path, out);
        } else if paths::is_note(&path) {
            let mtime = crate::fs::millis(meta.modified());
            out.push((paths::relative(root, &path), path, mtime, meta.len() as i64));
        }
    }
}

/// Una nota relacionada con su fragmento relevante (ver [`Index::context`]).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct NoteContext {
    pub path: String,
    pub title: String,
    /// "claude-code", "claude-ai", "dockly" si es un chat guardado.
    pub source: Option<String>,
    pub excerpt: String,
}

/// Hasta `max` caracteres de `body`, empezando un poco antes de la primera
/// de `words` que aparezca (o desde el principio si no aparece ninguna).
fn excerpt(body: &str, words: &[String], max: usize) -> String {
    let chars: Vec<char> = body.chars().collect();
    let folded: String = chars.iter().map(|c| fold(&c.to_lowercase().next().unwrap_or(*c).to_string())).collect();
    let folded: Vec<char> = folded.chars().collect();
    let hay: String = folded.iter().collect();
    let first = words
        .iter()
        .filter_map(|w| hay.find(w.as_str()).map(|b| hay[..b].chars().count()))
        .min()
        .unwrap_or(0);
    let mut start = first.saturating_sub(max / 4);
    // Empieza al principio de una línea si hay una cerca.
    if let Some(nl) = chars[start..first].iter().position(|c| *c == '\n') {
        start += nl + 1;
    }
    let end = (start + max).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    s = s.trim().to_string();
    if start > 0 {
        s.insert_str(0, "… ");
    }
    if end < chars.len() {
        s.push_str(" …");
    }
    s
}

struct Doc {
    title: String,
    body: String,
    source: Option<String>,
    chat_id: Option<String>,
    kind: Option<String>,
}

impl Doc {
    fn parse(rel: &str, text: &str) -> Self {
        let mut front = HashMap::new();
        let mut body = text;
        if let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) {
            if let Some(end) = rest.find("\n---") {
                for line in rest[..end].lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let v = v.trim().trim_matches('"').trim_matches('\'');
                        front.insert(k.trim().to_lowercase(), v.to_string());
                    }
                }
                body = rest[end + 4..].trim_start_matches(['-', '\r', '\n']);
            }
        }
        let stem = rel.rsplit('/').next().unwrap_or(rel).trim_end_matches(".md");
        let title = body
            .lines()
            .find_map(|l| l.strip_prefix("# "))
            .map(|t| t.trim().to_string())
            .or_else(|| front.get("title").cloned())
            .unwrap_or_else(|| stem.to_string());
        // El título ya va en su columna; los avisos de NodeX en los chats
        // («Conversación … importada por NodeX») no son contenido.
        let mut clean = String::with_capacity(body.len());
        let mut skipped_title = false;
        for line in body.lines() {
            if !skipped_title && line.starts_with("# ") {
                skipped_title = true;
                continue;
            }
            if line.starts_with("> ") && (line.contains("por NodeX") || line.contains("Se actualiza al sincronizar")) {
                continue;
            }
            clean.push_str(line);
            clean.push('\n');
        }
        Self {
            title,
            body: clean,
            source: front.get("fuente").cloned(),
            chat_id: front.get("id").cloned(),
            kind: front.get("tipo").cloned(),
        }
    }
}

fn clean_snippet(s: &str) -> String {
    s.split_whitespace()
        .filter(|w| !w.chars().all(|c| matches!(c, '#' | '>' | '-' | '*' | '|' | '`')))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Palabras de búsqueda como términos FTS5 seguros (entre comillas). Con
/// `loose`, se quitan las palabras vacías y se buscan también variantes
/// (contenedores → contened*).
fn terms(text: &str, loose: bool) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for w in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        let w = w.to_lowercase();
        if w.is_empty() || (loose && (w.chars().count() < 3 || STOP.contains(&fold(&w).as_str()))) {
            continue;
        }
        let term = if loose { format!("\"{}\"*", stem(&w)) } else { format!("\"{w}\"*") };
        if seen.insert(term.clone()) {
            out.push(term);
        }
        if out.len() == 12 {
            break;
        }
    }
    out
}

/// Minúsculas sin acentos (para comparar con las palabras vacías).
fn fold(w: &str) -> String {
    w.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c => c,
        })
        .collect()
}

/// Raíz aproximada: quita terminaciones frecuentes en español e inglés.
fn stem(w: &str) -> String {
    let n = w.chars().count();
    if n <= 4 {
        return w.to_string();
    }
    for suf in ["aciones", "ciones", "mente", "ando", "endo", "ados", "idas", "ing", "es", "os", "as", "s", "a", "o", "e"] {
        if let Some(base) = w.strip_suffix(suf) {
            if base.chars().count() >= 4 {
                return base.to_string();
            }
        }
    }
    w.to_string()
}

/// Palabras vacías, sin acentos (se comparan con [`fold`]).
const STOP: &[&str] = &[
    // español
    "que", "como", "para", "por", "con", "sin", "los", "las", "una", "uno", "unos", "unas", "del", "este", "esta",
    "esto", "estos", "estas", "ese", "esa", "eso", "esos", "esas", "aqui", "ahi", "alli", "muy", "mas", "menos", "pero",
    "porque", "cuando", "donde", "quien", "cual", "cuales", "sus", "son", "era", "fue", "ser", "estar", "estas",
    "estan", "estoy", "estaba", "estuvo", "hay", "habia", "tiene", "tengo", "tienes", "tenia", "hace", "hacer", "haz",
    "hecho", "puedes", "puedo", "puede", "podria", "quiero", "quieres", "queria", "necesito", "tambien", "todo",
    "toda", "todos", "todas", "algo", "nada", "mis", "tus", "nos", "les", "otra", "otro", "otros", "vez", "veces",
    "bien", "mal", "asi", "entonces", "ahora", "luego", "antes", "despues", "dame", "dime", "mira", "vale", "pues",
    "favor", "gracias", "hola", "tal", "hoy", "ayer", "manana", "bueno", "buena", "mucho", "mucha", "poco", "cosa",
    "cosas", "sobre", "entre", "desde", "hasta", "cada", "aun", "todavia", "solo", "sola", "mismo", "misma", "ella",
    "ellos", "usted", "vosotros", "nosotros", "tambien", "tampoco", "siempre", "nunca", "algun", "alguna", "ningun",
    "ninguna", "verdad", "claro", "creo", "parece", "sabes", "saber", "decir", "dices", "digo", "ver", "veo", "vamos",
    "va", "van", "voy", "sigue", "seguir", "haber", "has", "han", "hemos", "he", "sea", "sean", "fuera", "otravez",
    // inglés
    "the", "and", "for", "with", "that", "this", "what", "how", "why", "are", "was", "you", "your", "can", "could",
    "would", "should", "have", "has", "from", "not", "but", "all", "any", "please", "into", "about", "there", "then",
    "hello", "thanks", "just", "like", "some", "want", "need", "make", "does", "did", "doing",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("Docker/Redes.md", "# Redes en Docker\n\nUn contenedor se conecta a la red bridge por defecto.\n");
        w("Recetas/Tortilla.md", "# Tortilla de patatas\n\nHuevos, patatas y cebolla.\n");
        w(
            "Chats/Claude/x.md",
            "---\nfuente: claude-code\nid: \"abc\"\n---\n\n# Chat sobre redes\n\nhablamos de la red bridge de docker\n",
        );
        w(".nodex/ignorado.md", "# no\nred bridge docker");
        d
    }

    #[test]
    fn indexes_and_searches() {
        let v = vault();
        let mut ix = Index::open(v.path(), Duration::from_secs(1)).unwrap();
        assert_eq!(ix.refresh().unwrap(), 3);
        assert_eq!(ix.refresh().unwrap(), 0, "sin cambios no reindexa");

        let hits = ix.search("contenedor red", 10).unwrap();
        assert_eq!(hits[0].path, "Docker/Redes.md");
        assert!(hits[0].snippet.contains('«'));
        // Sin acentos ni mayúsculas.
        assert_eq!(ix.search("TORTILLA patatás", 10).unwrap()[0].title, "Tortilla de patatas");

        // Cambios y borrados.
        std::fs::write(v.path().join("Recetas/Tortilla.md"), "# Tortilla\n\ncon chorizo").unwrap();
        std::fs::remove_file(v.path().join("Docker/Redes.md")).unwrap();
        assert_eq!(ix.refresh().unwrap(), 2);
        assert!(ix.search("chorizo", 5).unwrap().len() == 1);
        assert!(ix.search("contenedor", 5).unwrap().is_empty());
    }

    #[test]
    fn related_filters_noise_and_current_chat() {
        let v = vault();
        let mut ix = Index::open(v.path(), Duration::from_secs(1)).unwrap();
        ix.refresh().unwrap();
        let r = ix.related("¿cómo conecto un contenedor a la red bridge de Docker?", 5, None).unwrap();
        let paths: Vec<_> = r.iter().map(|h| h.path.as_str()).collect();
        assert!(paths.contains(&"Docker/Redes.md") && paths.contains(&"Chats/Claude/x.md"));
        assert!(!paths.contains(&"Recetas/Tortilla.md"));
        // La conversación actual no se sugiere a sí misma.
        let r = ix.related("red bridge docker", 5, Some("abc")).unwrap();
        assert!(r.iter().all(|h| h.path != "Chats/Claude/x.md"));
        // Solo palabras vacías: nada.
        assert!(ix.related("hola, ¿qué tal estás?", 5, None).unwrap().is_empty());
    }

    #[test]
    fn context_gives_relevant_excerpts() {
        let d = tempfile::tempdir().unwrap();
        let filler = "Texto de relleno sin nada especial. ".repeat(80);
        std::fs::write(
            d.path().join("Servidor.md"),
            format!("# Servidor casero\n\n{filler}\n\nEl contenedor de Postgres escucha en el puerto 5433 por la configuración de backups."),
        )
        .unwrap();
        std::fs::write(d.path().join("Otra.md"), "# Recetas\n\nTortilla de patatas.").unwrap();
        let mut ix = Index::open(d.path(), Duration::from_secs(1)).unwrap();
        ix.refresh().unwrap();
        let ctx = ix.context(d.path(), "¿En qué puerto está mi contenedor de Postgres?", 3, None, 300).unwrap();
        assert_eq!(ctx.len(), 1);
        assert_eq!(ctx[0].title, "Servidor casero");
        assert!(ctx[0].excerpt.contains("5433"), "{}", ctx[0].excerpt);
        assert!(ctx[0].excerpt.chars().count() <= 306);
        assert!(ix.context(d.path(), "hola qué tal", 3, None, 300).unwrap().is_empty());
    }

}
