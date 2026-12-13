//! Operaciones sobre archivos del vault: árbol, crear, renombrar, mover, borrar.
//! Todas reciben rutas relativas y las validan con [`paths::resolve`].

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::error::{AppError, AppResult};
use crate::models::{EntryKind, NoteContent, TreeEntry};

use super::paths::{self, is_note, join, valid_name};

fn io_err(action: &str, e: std::io::Error) -> AppError {
    match e.kind() {
        std::io::ErrorKind::NotFound => AppError::NotFound(format!("No se pudo {action}: el archivo ya no existe")),
        std::io::ErrorKind::AlreadyExists => AppError::Conflict(format!("No se pudo {action}: ya existe")),
        std::io::ErrorKind::PermissionDenied => {
            AppError::Internal(format!("No se pudo {action}: sin permiso (¿está abierto en otro programa?)"))
        }
        _ => AppError::Internal(format!("No se pudo {action}: {e}")),
    }
}

pub fn millis(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Escritura atómica: archivo temporal + volcado a disco + renombrado.
/// Un corte a mitad deja el archivo anterior intacto, nunca uno a medias.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::other("ruta sin carpeta"))?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
        std::process::id()
    ));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    // OneDrive/antivirus pueden bloquear el destino un instante: reintentos breves.
    let mut last = None;
    for _ in 0..5 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last.unwrap())
}

/// Árbol completo del vault (sin carpetas ni archivos ocultos ni enlaces simbólicos).
pub fn tree(root: &Path) -> AppResult<Vec<TreeEntry>> {
    read_dir(root, root)
}

fn read_dir(root: &Path, dir: &Path) -> AppResult<Vec<TreeEntry>> {
    let mut out = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| io_err("leer la carpeta", e))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.starts_with('~') {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue; // nunca seguir enlaces: podrían salir del vault
        }
        let path = entry.path();
        let meta = entry.metadata().ok();
        let modified = millis(meta.as_ref().map(|m| m.modified()).unwrap_or(Err(std::io::ErrorKind::Other.into())));
        if ft.is_dir() {
            let children = read_dir(root, &path).unwrap_or_default();
            out.push(TreeEntry {
                path: paths::relative(root, &path),
                name,
                kind: EntryKind::Folder,
                modified,
                size: 0,
                children,
            });
        } else if ft.is_file() {
            let note = is_note(&path);
            out.push(TreeEntry {
                path: paths::relative(root, &path),
                name: if note { name[..name.len() - 3].to_string() } else { name },
                kind: if note { EntryKind::Note } else { EntryKind::File },
                modified,
                size: meta.map(|m| m.len()).unwrap_or(0),
                children: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| {
        (a.kind != EntryKind::Folder)
            .cmp(&(b.kind != EntryKind::Folder))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

fn ensure_folder(root: &Path, dir: &str) -> AppResult<PathBuf> {
    let abs = paths::resolve(root, dir)?;
    if !abs.is_dir() {
        return Err(AppError::NotFound("La carpeta ya no existe".into()));
    }
    Ok(abs)
}

/// Crea una nota vacía. Sin nombre: «Sin título», «Sin título 1»…
pub fn create_note(root: &Path, dir: &str, name: Option<&str>, content: &str) -> AppResult<String> {
    let folder = ensure_folder(root, dir)?;
    let file = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => {
            let n = valid_name(n.strip_suffix(".md").unwrap_or(n))?;
            let f = format!("{n}.md");
            if folder.join(&f).exists() {
                return Err(AppError::Conflict(format!("Ya existe una nota «{n}» en esta carpeta")));
            }
            f
        }
        None => (0..)
            .map(|i| if i == 0 { "Sin título.md".to_string() } else { format!("Sin título {i}.md") })
            .find(|f| !folder.join(f).exists())
            .unwrap(),
    };
    // create_new: nunca sobrescribe si otro proceso la creó justo ahora.
    let path = folder.join(&file);
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| io_err("crear la nota", e))?;
    f.write_all(content.as_bytes()).map_err(|e| io_err("crear la nota", e))?;
    Ok(join(dir.trim_matches('/'), &file))
}

pub fn create_folder(root: &Path, dir: &str, name: &str) -> AppResult<String> {
    let folder = ensure_folder(root, dir)?;
    let name = valid_name(name)?;
    let path = folder.join(&name);
    if path.exists() {
        return Err(AppError::Conflict(format!("Ya existe «{name}» en esta carpeta")));
    }
    fs::create_dir(&path).map_err(|e| io_err("crear la carpeta", e))?;
    Ok(join(dir.trim_matches('/'), &name))
}

/// Renombra una nota (sin `.md`), carpeta o archivo. Devuelve la nueva ruta.
pub fn rename(root: &Path, rel: &str, new_name: &str) -> AppResult<String> {
    let from = paths::resolve(root, rel)?;
    if rel.trim_matches('/').is_empty() {
        return Err(AppError::InvalidInput("No se puede renombrar la raíz del vault".into()));
    }
    if !from.exists() {
        return Err(AppError::NotFound("El elemento ya no existe".into()));
    }
    let name = valid_name(new_name)?;
    let file = if from.is_file() && is_note(&from) { format!("{}.md", name.strip_suffix(".md").unwrap_or(&name)) } else { name };
    let to = from.with_file_name(&file);
    if to == from {
        return Ok(rel.trim_matches('/').to_string());
    }
    // Windows no distingue mayúsculas: «nota» → «Nota» es el mismo archivo.
    let same_file = to.exists() && to.canonicalize().ok() == from.canonicalize().ok();
    if to.exists() && !same_file {
        return Err(AppError::Conflict(format!("Ya existe «{file}» en esta carpeta")));
    }
    if same_file {
        let tmp = from.with_file_name(format!(".rename-{}", std::process::id()));
        fs::rename(&from, &tmp).map_err(|e| io_err("renombrar", e))?;
        fs::rename(&tmp, &to).map_err(|e| io_err("renombrar", e))?;
    } else {
        fs::rename(&from, &to).map_err(|e| io_err("renombrar", e))?;
    }
    Ok(join(paths::parent(rel.trim_matches('/')), &file))
}

/// Mueve una nota, archivo o carpeta a otra carpeta del vault.
pub fn move_entry(root: &Path, rel: &str, target_dir: &str) -> AppResult<String> {
    let rel = rel.trim_matches('/');
    let target_dir = target_dir.trim_matches('/');
    if rel.is_empty() {
        return Err(AppError::InvalidInput("No se puede mover la raíz del vault".into()));
    }
    if target_dir == rel || target_dir.starts_with(&format!("{rel}/")) {
        return Err(AppError::InvalidInput("No se puede mover una carpeta dentro de sí misma".into()));
    }
    if paths::parent(rel) == target_dir {
        return Ok(rel.to_string());
    }
    let from = paths::resolve(root, rel)?;
    if !from.exists() {
        return Err(AppError::NotFound("El elemento ya no existe".into()));
    }
    let dest_dir = ensure_folder(root, target_dir)?;
    let file = from.file_name().unwrap().to_owned();
    let to = dest_dir.join(&file);
    if to.exists() {
        return Err(AppError::Conflict(format!("Ya existe «{}» en la carpeta de destino", file.to_string_lossy())));
    }
    fs::rename(&from, &to).map_err(|e| io_err("mover", e))?;
    Ok(join(target_dir, &file.to_string_lossy()))
}

/// Envía a la Papelera de reciclaje (recuperable).
pub fn delete(root: &Path, rel: &str) -> AppResult<()> {
    if rel.trim_matches('/').is_empty() {
        return Err(AppError::InvalidInput("No se puede eliminar la raíz del vault".into()));
    }
    let abs = paths::resolve(root, rel)?;
    if !abs.exists() {
        return Err(AppError::NotFound("El elemento ya no existe".into()));
    }
    trash::delete(&abs).map_err(|e| AppError::Internal(format!("No se pudo enviar a la Papelera: {e}")))
}

pub fn read_note(root: &Path, rel: &str) -> AppResult<NoteContent> {
    let abs = paths::resolve(root, rel)?;
    if !is_note(&abs) {
        return Err(AppError::InvalidInput("No es una nota (.md)".into()));
    }
    let meta = fs::metadata(&abs).map_err(|e| io_err("abrir la nota", e))?;
    let bytes = fs::read(&abs).map_err(|e| io_err("abrir la nota", e))?;
    let name = abs.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(NoteContent {
        path: rel.trim_matches('/').to_string(),
        title: name,
        content: String::from_utf8_lossy(&bytes).into_owned(),
        created: millis(meta.created()),
        modified: millis(meta.modified()),
        size: meta.len(),
    })
}

/// Guarda el contenido de una nota existente. Con `expected_modified`, falla
/// con `Conflict` si la nota cambió en disco desde que se abrió (otra app, un
/// editor externo, una sincronización), para no pisar esos cambios.
pub fn save_note(root: &Path, rel: &str, content: &str, expected_modified: Option<i64>) -> AppResult<NoteContent> {
    let abs = paths::resolve(root, rel)?;
    if !is_note(&abs) {
        return Err(AppError::InvalidInput("No es una nota (.md)".into()));
    }
    let meta = fs::metadata(&abs).map_err(|e| io_err("guardar la nota", e))?;
    if let Some(expected) = expected_modified {
        if millis(meta.modified()) != expected {
            return Err(AppError::Conflict("La nota ha cambiado fuera del editor desde que la abriste".into()));
        }
    }
    write_atomic(&abs, content.as_bytes()).map_err(|e| io_err("guardar la nota", e))?;
    read_note(root, rel)
}

/// Muestra el elemento seleccionado en el Explorador de Windows.
pub fn reveal(root: &Path, rel: &str) -> AppResult<()> {
    let abs = paths::resolve(root, rel)?;
    let mut cmd = std::process::Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if rel.trim_matches('/').is_empty() {
            cmd.raw_arg(format!("\"{}\"", abs.display()));
        } else {
            cmd.raw_arg(format!("/select,\"{}\"", abs.display()));
        }
    }
    #[cfg(not(windows))]
    cmd.arg(&abs);
    cmd.spawn().map_err(|e| AppError::Internal(format!("No se pudo abrir el Explorador: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn creates_lists_renames_and_moves() {
        let v = vault();
        let root = v.path();
        let a = create_note(root, "", None, "").unwrap();
        let b = create_note(root, "", None, "").unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("Sin título.md", "Sin título 1.md"));
        assert!(create_note(root, "", Some("Sin título"), "").is_err(), "duplicado");

        let docker = create_folder(root, "", "Docker").unwrap();
        let web = create_note(root, &docker, Some("web"), "# Web\n").unwrap();
        assert_eq!(web, "Docker/web.md");
        fs::create_dir(root.join(".nodex")).unwrap();
        fs::write(root.join("Docker").join("logo.png"), b"png").unwrap();

        let t = tree(root).unwrap();
        assert_eq!(t[0].name, "Docker", "carpetas primero");
        assert_eq!(t[0].children.len(), 2);
        assert!(t.iter().all(|e| e.name != ".nodex"), "la carpeta interna no se lista");
        let png = t[0].children.iter().find(|e| e.kind == EntryKind::File).unwrap();
        assert_eq!(png.name, "logo.png");

        // Renombrar: la nota conserva .md; cambiar solo mayúsculas funciona en Windows.
        assert_eq!(rename(root, &web, "Servidor web").unwrap(), "Docker/Servidor web.md");
        assert_eq!(rename(root, "Docker/Servidor web.md", "servidor web").unwrap(), "Docker/servidor web.md");
        assert!(root.join("Docker").join("servidor web.md").exists());
        assert!(rename(root, "Docker/servidor web.md", "logo.png").is_ok(), "nota y archivo no chocan (.md)");

        // Mover.
        let moved = move_entry(root, "Sin título.md", "Docker").unwrap();
        assert_eq!(moved, "Docker/Sin título.md");
        assert!(move_entry(root, "Docker", "Docker").is_err());
        let sub = create_folder(root, "Docker", "Sub").unwrap();
        assert!(move_entry(root, "Docker", &sub).is_err(), "dentro de sí misma");
        create_note(root, "", Some("Sin título"), "").unwrap();
        assert!(move_entry(root, "Sin título.md", "Docker").is_err(), "conflicto en destino");

        let note = read_note(root, "Docker/logo.png.md").unwrap();
        assert_eq!(note.title, "logo.png");
        assert!(note.modified > 0);
    }

    #[test]
    fn atomic_write_replaces_content() {
        let v = vault();
        let p = v.path().join("a.md");
        write_atomic(&p, "uno".as_bytes()).unwrap();
        write_atomic(&p, "dos ñ".as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "dos ñ");
        let leftovers: Vec<_> = fs::read_dir(v.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
        assert!(leftovers.is_empty(), "no deben quedar temporales");
    }

    #[test]
    fn refuses_root_operations() {
        let v = vault();
        assert!(rename(v.path(), "", "x").is_err());
        assert!(move_entry(v.path(), "", "a").is_err());
        assert!(delete(v.path(), "").is_err());
        assert!(read_note(v.path(), "../x.md").is_err());
    }

    #[test]
    fn save_detects_external_changes() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.md"), "uno").unwrap();
        let n = read_note(d.path(), "a.md").unwrap();
        let saved = save_note(d.path(), "a.md", "dos", Some(n.modified)).unwrap();
        assert_eq!(saved.content, "dos");
        // Con la fecha vieja: conflicto y no se toca.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.path().join("a.md"), "externo").unwrap();
        assert!(matches!(save_note(d.path(), "a.md", "tres", Some(saved.modified)), Err(AppError::Conflict(_))));
        assert_eq!(std::fs::read_to_string(d.path().join("a.md")).unwrap(), "externo");
        // Sin fecha: sobrescribe.
        assert_eq!(save_note(d.path(), "a.md", "cuatro", None).unwrap().content, "cuatro");
        assert!(save_note(d.path(), "../fuera.md", "x", None).is_err());
    }
}
