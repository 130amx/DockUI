//! La app NodeX instalada en el equipo.
//!
//! El apartado NodeX de Dockly solo está disponible si NodeX está instalado:
//! Dockly muestra tus notas, pero NodeX es la app dueña de ellas. Aquí se
//! detecta la instalación y se abre NodeX (en una nota concreta, si se pide).

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};

const EXE: &str = if cfg!(windows) { "nodex.exe" } else { "nodex" };

/// Estado de la app NodeX en este equipo.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NodexApp {
    pub installed: bool,
    /// Ruta del ejecutable, si está instalado.
    pub path: Option<String>,
}

/// Busca `nodex.exe` donde lo deja su instalador o junto a Dockly.
pub fn detect() -> NodexApp {
    let found = candidates().into_iter().find(|p| p.is_file());
    NodexApp { installed: found.is_some(), path: found.map(|p| p.display().to_string()) }
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    // 1. Lo que apuntó el instalador (HKCU o HKLM\Software\NodeX\NodeX).
    #[cfg(windows)]
    for root in ["HKCU", "HKLM"] {
        if let Some(dir) = registry_default(&format!(r"{root}\Software\NodeX\NodeX")) {
            out.push(PathBuf::from(dir).join(EXE));
        }
    }
    // 2. Carpetas por defecto del instalador.
    for (var, sub) in [("LOCALAPPDATA", "NodeX"), ("ProgramFiles", "NodeX")] {
        if let Some(base) = std::env::var_os(var) {
            out.push(Path::new(&base).join(sub).join(EXE));
        }
    }
    // 3. Junto a Dockly (versión portable o desarrollo).
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(dir.join(EXE));
    }
    out
}

/// Valor por defecto de una clave del registro (vía `reg.exe`, sin dependencias).
#[cfg(windows)]
fn registry_default(key: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", key, "/ve"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_reg_default(&String::from_utf8_lossy(&out.stdout))
}

/// Saca el dato de la línea `(Predeterminado)    REG_SZ    C:\...` de `reg query`.
fn parse_reg_default(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (_, value) = l.split_once("REG_SZ")?;
        let v = value.trim().trim_matches('"');
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// Abre NodeX; con `note`, en esa nota (ruta dentro del vault). Si NodeX ya
/// está abierto, la petición le llega a esa ventana en vez de abrir otra.
pub fn open(note: Option<&str>) -> AppResult<()> {
    let app = detect();
    let Some(path) = app.path else {
        return Err(AppError::NotFound("NodeX no está instalado".into()));
    };
    let mut cmd = std::process::Command::new(&path);
    if let Some(n) = note.map(str::trim).filter(|n| !n.is_empty()) {
        if n.starts_with('-') || n.contains("..") {
            return Err(AppError::InvalidInput("Ruta de nota no válida".into()));
        }
        cmd.args(["--open", n]);
    }
    if let Some(dir) = Path::new(&path).parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(|e| AppError::Internal(format!("No se pudo abrir NodeX: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reg_output() {
        let es = "\r\nHKEY_CURRENT_USER\\Software\\NodeX\\NodeX\r\n    (Predeterminado)    REG_SZ    C:\\Users\\x\\AppData\\Local\\NodeX\r\n\r\n";
        assert_eq!(parse_reg_default(es).as_deref(), Some("C:\\Users\\x\\AppData\\Local\\NodeX"));
        let quoted = "    (Default)    REG_SZ    \"C:\\Program Files\\NodeX\"";
        assert_eq!(parse_reg_default(quoted).as_deref(), Some("C:\\Program Files\\NodeX"));
        assert_eq!(parse_reg_default("    (Default)    REG_SZ    "), None);
        assert_eq!(parse_reg_default("ERROR"), None);
    }
}
