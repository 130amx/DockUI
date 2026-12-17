//! Importación automática de la exportación de claude.ai.
//!
//! Cuando pides tus datos en claude.ai (Ajustes → Privacidad → Exportar
//! datos), descargas un ZIP con `conversations.json` (o varios: uno por
//! categoría). NodeX los busca en la carpeta Descargas y los importa solos,
//! una vez por archivo. Lo ya importado se apunta en `.nodex/claude-exports.json`
//! (junto con la versión del formato de las notas: si cambia, se reimporta).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use ts_rs::TS;

use super::SyncReport;
use crate::error::AppResult;
use crate::paths::META_DIR;

/// Solo se miran las descargas recientes (las viejas ya se habrían importado).
const MAX_AGE: Duration = Duration::from_secs(60 * 24 * 3600);
/// Una exportación de miles de chats pesa decenas de MB; más de esto no lo es.
const MAX_SIZE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct ExportImport {
    /// Nombre del archivo importado.
    pub file: String,
    pub report: SyncReport,
}

/// Carpeta Descargas del usuario.
pub fn downloads_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let dir = PathBuf::from(home).join("Downloads");
    dir.is_dir().then_some(dir)
}

/// Importa las exportaciones de claude.ai nuevas que haya en `dir`.
pub fn import_new(root: &Path, dir: &Path) -> AppResult<Vec<ExportImport>> {
    let mut done = load(root);
    let mut out = Vec::new();
    for (path, stamp) in candidates(dir) {
        if done.contains(&stamp) || !is_claude_export(&path) {
            continue;
        }
        let report = super::claude_ai::import(root, &path)?;
        done.insert(stamp);
        save(root, &done);
        out.push(ExportImport { file: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), report });
    }
    Ok(out)
}

/// ZIPs recientes de la carpeta, con su huella (nombre, tamaño y fecha).
fn candidates(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let now = SystemTime::now();
    let mut out: Vec<(PathBuf, String, SystemTime)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            if !meta.is_file() || meta.len() > MAX_SIZE || now.duration_since(modified).unwrap_or_default() > MAX_AGE {
                return None;
            }
            let stamp = format!(
                "{}|{}|{}|{}",
                super::FORMAT,
                e.file_name().to_string_lossy(),
                meta.len(),
                crate::fs::millis(Ok(modified))
            );
            Some((path, stamp, modified))
        })
        .collect();
    // Las más antiguas primero: así la más nueva es la que queda al final.
    out.sort_by_key(|(_, _, m)| *m);
    out.into_iter().map(|(p, s, _)| (p, s)).collect()
}

/// ¿Es una exportación de claude.ai? Sin abrir los archivos grandes:
/// - formato clásico: un ZIP con `conversations.json` y `users.json`;
/// - formato por partes (desde diciembre de 2026 claude.ai manda varios ZIP:
///   `conversations-000.zip`, `light_metadata-000.zip`, `projects-000.zip`…):
///   cada `conversations-NNN.zip` trae los chats, sin `users.json`; y
///   `projects-`, `memories-` y `frames-NNN.zip`, los proyectos, la memoria y
///   los artefactos.
fn is_claude_export(path: &Path) -> bool {
    let Ok(f) = std::fs::File::open(path) else { return false };
    let Ok(zip) = zip::ZipArchive::new(f) else { return false };
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let has = |n: &str| names.iter().any(|x| x == n || x.ends_with(&format!("/{n}")));
    let part = part_category(path);
    match part.as_deref() {
        Some("conversations") => has("conversations.json"),
        Some("projects" | "memories" | "frames") => super::claude_extras::present(&names),
        _ => has("conversations.json") && has("users.json"),
    }
}

/// Categoría de una parte de la exportación nueva (`projects-000.zip` →
/// `projects`), o `None` si el nombre no tiene esa forma.
pub(crate) fn part_category(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    // Quita el « (1)» que añade el navegador a las descargas repetidas.
    let stem = match stem.rsplit_once(" (") {
        Some((base, n)) if n.strip_suffix(')').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) => base,
        _ => stem,
    };
    let (cat, num) = stem.rsplit_once('-')?;
    let ok = !cat.is_empty()
        && cat.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        && num.len() >= 3
        && num.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| cat.to_string())
}

fn state_file(root: &Path) -> PathBuf {
    root.join(META_DIR).join("claude-exports.json")
}

fn load(root: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(state_file(root)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(root: &Path, done: &BTreeSet<String>) {
    if let Ok(s) = serde_json::to_string_pretty(done) {
        let _ = std::fs::create_dir_all(root.join(META_DIR));
        let _ = crate::fs::write_atomic(&state_file(root), s.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(path: &Path, files: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, body) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn imports_each_export_once_and_ignores_other_zips() {
        let vault = tempfile::tempdir().unwrap();
        let downloads = tempfile::tempdir().unwrap();
        let conv = r#"[{"uuid":"c1","name":"Receta de pan","created_at":"2026-12-01T10:00:00Z","updated_at":"2026-12-01T10:05:00Z",
            "chat_messages":[{"sender":"human","text":"¿Cómo hago pan?","created_at":"2026-12-01T10:00:00Z"},
                             {"sender":"assistant","text":"Harina, agua y sal.","created_at":"2026-12-01T10:01:00Z"}]}]"#;
        zip(&downloads.path().join("data-2026-12-13.zip"), &[("conversations.json", conv), ("users.json", "[]")]);
        zip(&downloads.path().join("fotos.zip"), &[("a.txt", "hola")]);
        zip(&downloads.path().join("otro.zip"), &[("conversations.json", "[]")]);

        let first = import_new(vault.path(), downloads.path()).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].file, "data-2026-12-13.zip");
        assert_eq!(first[0].report.created, 1);
        assert!(vault.path().join("Chats/Claude/claude.ai").is_dir());

        // La segunda vez no hay nada nuevo.
        assert!(import_new(vault.path(), downloads.path()).unwrap().is_empty());
    }

    #[test]
    fn imports_the_export_split_in_parts() {
        let vault = tempfile::tempdir().unwrap();
        let downloads = tempfile::tempdir().unwrap();
        let chat = |id: &str, title: &str| {
            format!(
                r#"[{{"uuid":"{id}","name":"{title}","created_at":"2026-12-01T10:00:00Z","updated_at":"2026-12-01T10:05:00Z",
                "chat_messages":[{{"sender":"human","text":"Hola","created_at":"2026-12-01T10:00:00Z"}}]}}]"#
            )
        };
        // Así llega ahora la exportación de claude.ai: un ZIP por categoría.
        zip(&downloads.path().join("conversations-000.zip"), &[("conversations.json", &chat("p1", "Primera parte"))]);
        zip(&downloads.path().join("conversations-001.zip"), &[("conversations.json", &chat("p2", "Segunda parte"))]);
        zip(&downloads.path().join("light_metadata-000.zip"), &[("users.json", "[]"), ("login_history.json", "[]")]);
        zip(
            &downloads.path().join("projects-000.zip"),
            &[("projects/x.json", r#"{"uuid":"x","name":"Mi proyecto","prompt_template":"Sé breve","docs":[]}"#)],
        );
        zip(&downloads.path().join("memories-000.zip"), &[("memories/u.json", r#"{"memory_files":[{"path":"/a.md","content":"Me llamo Alex"}]}"#)]);
        // Un ZIP cualquiera con ese nombre pero sin datos de claude.ai no cuenta.
        zip(&downloads.path().join("fotos-001.zip"), &[("a.txt", "hola")]);
        zip(&downloads.path().join("projects-001.zip"), &[("a.txt", "hola")]);

        let done = import_new(vault.path(), downloads.path()).unwrap();
        let mut files: Vec<&str> = done.iter().map(|d| d.file.as_str()).collect();
        files.sort();
        assert_eq!(files, ["conversations-000.zip", "conversations-001.zip", "memories-000.zip", "projects-000.zip"]);
        // 2 chats + la nota del proyecto + la memoria (archivo e índice).
        assert_eq!(done.iter().map(|d| d.report.created).sum::<u32>(), 5);
        let ai = vault.path().join("Chats/Claude/claude.ai");
        assert!(ai.join("Proyectos/Mi proyecto.md").is_file() && ai.join("Memoria/a.md").is_file());
        let hub = std::fs::read_to_string(vault.path().join("Chats/Claude/claude.ai.md")).unwrap();
        assert!(hub.contains("Proyectos/Mi proyecto|Mi proyecto]]") && hub.contains("Memoria|Memoria de Claude]]"), "{hub}");
        assert!(import_new(vault.path(), downloads.path()).unwrap().is_empty());

        // Repetir la descarga desde el navegador («(1)») actualiza sin duplicar.
        zip(&downloads.path().join("conversations-000 (1).zip"), &[("conversations.json", &chat("p1", "Primera parte"))]);
        let again = import_new(vault.path(), downloads.path()).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!((again[0].report.created, again[0].report.unchanged), (0, 1));
    }

    #[test]
    fn recognises_part_names() {
        let cat = |n: &str| part_category(Path::new(n));
        assert_eq!(cat("conversations-000.zip").as_deref(), Some("conversations"));
        assert_eq!(cat("light_metadata-012.zip").as_deref(), Some("light_metadata"));
        assert_eq!(cat("conversations-000 (3).zip").as_deref(), Some("conversations"));
        assert_eq!(cat("data-2026-12-13.zip"), None);
        assert_eq!(cat("conversations-1.zip"), None);
        assert_eq!(cat("Conversations-000.zip"), None);
    }
}
