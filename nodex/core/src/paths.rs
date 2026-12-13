//! Rutas seguras dentro del vault y nombres válidos en Windows.

use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Carpeta interna del vault (configuración e índice). Nunca se muestra ni se toca desde la UI.
pub const META_DIR: &str = ".nodex";

/// Convierte una ruta relativa del IPC (`a/b.md`) en absoluta, garantizando
/// que queda **dentro** del vault: sin `..`, sin rutas absolutas, sin unidades
/// y sin entrar en carpetas ocultas (`.nodex`, `.git`…).
pub fn resolve(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let rel = rel.trim().trim_matches('/');
    let mut out = root.to_path_buf();
    if rel.is_empty() {
        return Ok(out);
    }
    for part in rel.split(['/', '\\']) {
        let mut comps = Path::new(part).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(c)), None) if !part.starts_with('.') && !part.is_empty() => out.push(c),
            _ => return Err(AppError::InvalidInput(format!("Ruta no válida: {rel}"))),
        }
    }
    // Si existe, se comprueba también tras resolver enlaces simbólicos/junctions.
    if let (Ok(real), Ok(real_root)) = (out.canonicalize(), root.canonicalize()) {
        if !real.starts_with(&real_root) {
            return Err(AppError::InvalidInput(format!("La ruta sale del vault: {rel}")));
        }
    }
    Ok(out)
}

/// Ruta absoluta → relativa con `/` (para el IPC).
pub fn relative(root: &Path, abs: &Path) -> String {
    abs.strip_prefix(root)
        .map(|p| p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
        .unwrap_or_default()
}

/// Carpeta que contiene una ruta relativa ("" = raíz).
pub fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
    "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Valida un nombre de nota o carpeta (sin extensión) para Windows.
pub fn valid_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::InvalidInput("Escribe un nombre".into()));
    }
    if name.chars().count() > 180 {
        return Err(AppError::InvalidInput("El nombre es demasiado largo".into()));
    }
    if let Some(c) = name.chars().find(|c| r#"<>:"/\|?*"#.contains(*c) || c.is_control()) {
        return Err(AppError::InvalidInput(format!("El nombre no puede contener «{c}»")));
    }
    if name.starts_with('.') {
        return Err(AppError::InvalidInput("El nombre no puede empezar por un punto".into()));
    }
    if name.ends_with('.') {
        return Err(AppError::InvalidInput("El nombre no puede terminar en punto".into()));
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(AppError::InvalidInput(format!("«{name}» es un nombre reservado de Windows")));
    }
    Ok(name.to_string())
}

pub fn is_note(path: &Path) -> bool {
    path.extension().map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_paths_inside_the_vault() {
        let root = Path::new(r"C:\vault");
        assert_eq!(resolve(root, "").unwrap(), root);
        assert_eq!(resolve(root, "a/b.md").unwrap(), root.join("a").join("b.md"));
        assert_eq!(resolve(root, "/a/").unwrap(), root.join("a"));
        for bad in ["../x.md", "a/../../x", r"C:\Windows", "a/./b", ".nodex/index.db", "a/.git", "a//b", r"\\server\share"] {
            assert!(resolve(root, bad).is_err(), "{bad} debería rechazarse");
        }
    }

    #[test]
    fn validates_windows_names() {
        assert_eq!(valid_name("  Mi nota ").unwrap(), "Mi nota");
        assert!(valid_name("Configuración Docker (prod)").is_ok());
        for bad in ["", "a/b", "a:b", "que?", "CON", "com1.txt", ".oculta", "fin."] {
            assert!(valid_name(bad).is_err(), "{bad:?} debería rechazarse");
        }
    }

    #[test]
    fn relative_paths_use_forward_slashes() {
        let root = Path::new(r"C:\vault");
        assert_eq!(relative(root, &root.join("a").join("b.md")), "a/b.md");
        assert_eq!(parent("a/b/c.md"), "a/b");
        assert_eq!(parent("c.md"), "");
        assert_eq!(join("", "x"), "x");
        assert_eq!(join("a", "x"), "a/x");
    }
}
