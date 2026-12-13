//! Conexión de NodeX con Claude Code y con la app de Claude de escritorio.
//!
//! Instalar = copiar `nodex-mcp` a `~/.nodex/bin` y registrar, en la
//! configuración de usuario de Claude Code:
//! - el servidor MCP `nodex` en `~/.claude.json` (`mcpServers.nodex`), y
//! - el hook `UserPromptSubmit` en `~/.claude/settings.json`, que busca en el
//!   vault antes de cada pregunta, y
//! - si está instalada la app de Claude, el mismo servidor en su
//!   `claude_desktop_config.json` (puede leer notas y guardar resúmenes).
//!
//! Antes de tocar nada se guarda una copia (`*.nodex-backup`, solo la
//! primera vez: es el estado original). Solo se añaden o quitan las entradas
//! de NodeX; el resto de la configuración queda igual.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};
use ts_rs::TS;

use crate::error::{AppError, AppResult};

pub const SERVER_NAME: &str = "nodex";
const BIN_NAME: &str = if cfg!(windows) { "nodex-mcp.exe" } else { "nodex-mcp" };
/// Lo que identifica nuestras entradas en la configuración de Claude.
const MARK: &str = "nodex-mcp";

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct ClaudeStatus {
    /// Existe `~/.claude` (Claude Code se ha usado en este PC).
    pub claude_found: bool,
    pub mcp_installed: bool,
    pub hook_installed: bool,
    /// Ruta del ejecutable instalado.
    pub binary: String,
    /// La app trae `nodex-mcp` para poder instalarlo.
    pub source_available: bool,
    /// La app de Claude de escritorio está instalada.
    pub desktop_found: bool,
    /// NodeX está registrado en la app de Claude.
    pub desktop_installed: bool,
}

/// Rutas de la configuración de Claude Code (se pueden cambiar en pruebas).
#[derive(Debug, Clone)]
pub struct ClaudePaths {
    /// `~/.claude.json`
    pub state: PathBuf,
    /// `~/.claude/settings.json`
    pub settings: PathBuf,
    /// Carpeta donde se copia `nodex-mcp`.
    pub bin_dir: PathBuf,
    /// `claude_desktop_config.json` de la app de Claude (vacío si no está).
    /// La versión de la Microsoft Store lo guarda en su carpeta de paquete;
    /// se escribe en todas las que existan.
    pub desktop: Vec<PathBuf>,
}

impl ClaudePaths {
    pub fn user() -> Option<Self> {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)?;
        Some(Self {
            state: home.join(".claude.json"),
            settings: home.join(".claude").join("settings.json"),
            bin_dir: home.join(".nodex").join("bin"),
            desktop: desktop_configs(),
        })
    }

    pub fn binary(&self) -> PathBuf {
        self.bin_dir.join(BIN_NAME)
    }

    /// Ruta con barras normales: vale igual en cmd, PowerShell y Git Bash.
    fn command(&self) -> String {
        self.binary().to_string_lossy().replace('\\', "/")
    }

    pub fn status(&self, source: Option<&Path>) -> ClaudeStatus {
        let state = read_json(&self.state).unwrap_or_default();
        let settings = read_json(&self.settings).unwrap_or_default();
        ClaudeStatus {
            claude_found: self.settings.parent().is_some_and(Path::is_dir) || self.state.is_file(),
            mcp_installed: state.pointer(&format!("/mcpServers/{SERVER_NAME}")).is_some() && self.binary().is_file(),
            hook_installed: hook_entries(&settings).iter().any(is_ours) && self.binary().is_file(),
            binary: self.binary().to_string_lossy().into_owned(),
            source_available: source.is_some_and(Path::is_file),
            desktop_found: !self.desktop.is_empty(),
            desktop_installed: !self.desktop.is_empty()
                && self.binary().is_file()
                && self.desktop.iter().all(|p| {
                    read_json(p).unwrap_or_default().pointer(&format!("/mcpServers/{SERVER_NAME}")).is_some()
                }),
        }
    }

    pub fn install(&self, source: &Path) -> AppResult<()> {
        if !source.is_file() {
            return Err(AppError::NotFound(format!("No se encuentra {}", source.display())));
        }
        self.copy_binary(source)?;
        let command = self.command();

        // Servidor MCP.
        let mut state = read_json(&self.state)?;
        backup(&self.state)?;
        let obj = as_object(&mut state, &self.state)?;
        let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
        let Some(servers) = servers.as_object_mut() else {
            return Err(AppError::Conflict("mcpServers en ~/.claude.json no es un objeto".into()));
        };
        servers.insert(
            SERVER_NAME.into(),
            json!({ "type": "stdio", "command": command, "args": ["serve"], "env": {} }),
        );
        write_json(&self.state, &state)?;

        // Hook antes de cada pregunta.
        let mut settings = read_json(&self.settings)?;
        backup(&self.settings)?;
        let obj = as_object(&mut settings, &self.settings)?;
        let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
        let Some(hooks) = hooks.as_object_mut() else {
            return Err(AppError::Conflict("hooks en settings.json no es un objeto".into()));
        };
        let list = hooks.entry("UserPromptSubmit").or_insert_with(|| json!([]));
        let Some(list) = list.as_array_mut() else {
            return Err(AppError::Conflict("hooks.UserPromptSubmit no es una lista".into()));
        };
        list.retain(|e| !is_ours(e));
        list.push(json!({ "hooks": [{ "type": "command", "command": format!("\"{command}\" hook"), "timeout": 10 }] }));
        write_json(&self.settings, &settings)?;

        // App de Claude de escritorio (lee la configuración al arrancar).
        for path in &self.desktop {
            let mut cfg = read_json(path)?;
            backup(path)?;
            let obj = as_object(&mut cfg, path)?;
            let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
            let Some(servers) = servers.as_object_mut() else {
                return Err(AppError::Conflict("mcpServers en la configuración de la app de Claude no es un objeto".into()));
            };
            // La app no pasa por una consola: ruta de Windows normal.
            servers.insert(SERVER_NAME.into(), json!({ "command": self.binary().to_string_lossy(), "args": ["serve", "--app"] }));
            write_json(path, &cfg)?;
        }
        Ok(())
    }

    pub fn uninstall(&self) -> AppResult<()> {
        if self.state.is_file() {
            let mut state = read_json(&self.state)?;
            let removed = state
                .get_mut("mcpServers")
                .and_then(Value::as_object_mut)
                .and_then(|m| m.shift_remove(SERVER_NAME))
                .is_some();
            if removed {
                write_json(&self.state, &state)?;
            }
        }
        if self.settings.is_file() {
            let mut settings = read_json(&self.settings)?;
            let mut changed = false;
            if let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) {
                if let Some(list) = hooks.get_mut("UserPromptSubmit").and_then(Value::as_array_mut) {
                    let before = list.len();
                    list.retain(|e| !is_ours(e));
                    changed = list.len() != before;
                    if list.is_empty() {
                        hooks.shift_remove("UserPromptSubmit");
                    }
                }
                if hooks.is_empty() {
                    settings.as_object_mut().map(|o| o.shift_remove("hooks"));
                }
            }
            if changed {
                write_json(&self.settings, &settings)?;
            }
        }
        for path in self.desktop.iter().filter(|p| p.is_file()) {
            let mut cfg = read_json(path)?;
            let removed = cfg
                .get_mut("mcpServers")
                .and_then(Value::as_object_mut)
                .and_then(|m| m.shift_remove(SERVER_NAME))
                .is_some();
            if removed {
                write_json(path, &cfg)?;
            }
        }
        // Si Claude Code lo tiene abierto no se puede borrar: no pasa nada,
        // ya no está registrado.
        let _ = std::fs::remove_file(self.binary());
        Ok(())
    }

    /// Copia el ejecutable. Si el actual está en uso (Claude Code lo tiene
    /// abierto), se aparta con otro nombre: Windows deja renombrarlo.
    fn copy_binary(&self, source: &Path) -> AppResult<()> {
        let dest = self.binary();
        std::fs::create_dir_all(&self.bin_dir).map_err(|e| io("crear la carpeta de nodex-mcp", e))?;
        if dest.exists() && std::fs::remove_file(&dest).is_err() {
            let old = self.bin_dir.join(format!("{BIN_NAME}.old-{}", std::process::id()));
            std::fs::rename(&dest, &old).map_err(|e| io("reemplazar nodex-mcp", e))?;
        }
        std::fs::copy(source, &dest).map_err(|e| io("copiar nodex-mcp", e))?;
        // Restos de versiones anteriores que ya no estén en uso.
        if let Ok(entries) = std::fs::read_dir(&self.bin_dir) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().contains(".old-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(())
    }
}

/// Configuraciones de la app de Claude de escritorio que están en uso.
///
/// Las versiones actuales guardan sus datos en
/// `%LOCALAPPDATA%\Claude-Data\claude_<paquete>\`; si existe, es la buena
/// (`%APPDATA%\Claude` queda con restos de versiones antiguas). Si no, se usa
/// la clásica `%APPDATA%\Claude` o la de la versión de la Store
/// (`%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude`).
fn desktop_configs() -> Vec<PathBuf> {
    const FILE: &str = "claude_desktop_config.json";
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let subdirs = |dir: PathBuf, prefix: &str| -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(prefix) && e.path().is_dir())
            .map(|e| e.path())
            .collect();
        out.sort();
        out
    };

    if let Some(local) = &local {
        let current: Vec<PathBuf> =
            subdirs(local.join("Claude-Data"), "claude_").into_iter().map(|d| d.join(FILE)).collect();
        if !current.is_empty() {
            return current;
        }
    }
    let mut out = Vec::new();
    if let Some(dir) = appdata.map(|a| a.join("Claude")).filter(|d| d.is_dir()) {
        out.push(dir.join(FILE));
    }
    if let Some(local) = &local {
        for pkg in subdirs(local.join("Packages"), "claude_") {
            let dir = pkg.join("LocalCache").join("Roaming").join("Claude");
            if dir.is_dir() {
                out.push(dir.join(FILE));
            }
        }
    }
    out
}

fn io(action: &str, e: std::io::Error) -> AppError {
    AppError::Internal(format!("No se pudo {action}: {e}"))
}

fn hook_entries(settings: &Value) -> Vec<Value> {
    settings
        .pointer("/hooks/UserPromptSubmit")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn is_ours(entry: &Value) -> bool {
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(MARK))))
}

fn read_json(path: &Path) -> AppResult<Value> {
    match std::fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s)
            .map_err(|e| AppError::Conflict(format!("{} no es JSON válido ({e}); no se ha tocado", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(io("leer la configuración de Claude", e)),
    }
}

fn as_object<'a>(v: &'a mut Value, path: &Path) -> AppResult<&'a mut Map<String, Value>> {
    v.as_object_mut()
        .ok_or_else(|| AppError::Conflict(format!("{} no contiene un objeto JSON", path.display())))
}

fn write_json(path: &Path, v: &Value) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io("crear la carpeta de Claude", e))?;
    }
    let mut s = serde_json::to_string_pretty(v).map_err(|e| AppError::Internal(e.to_string()))?;
    s.push('\n');
    crate::fs::write_atomic(path, s.as_bytes()).map_err(|e| io("guardar la configuración de Claude", e))
}

/// Copia del estado original, solo si aún no existe.
fn backup(path: &Path) -> AppResult<()> {
    let name = format!("{}.nodex-backup", path.file_name().unwrap_or_default().to_string_lossy());
    let dest = path.with_file_name(name);
    if path.is_file() && !dest.exists() {
        std::fs::copy(path, &dest).map_err(|e| io("hacer la copia de seguridad", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_and_uninstall_keep_other_settings() {
        let d = tempfile::tempdir().unwrap();
        let p = ClaudePaths {
            state: d.path().join(".claude.json"),
            settings: d.path().join(".claude/settings.json"),
            bin_dir: d.path().join(".nodex/bin"),
            desktop: vec![d.path().join("Claude/claude_desktop_config.json")],
        };
        std::fs::create_dir_all(d.path().join(".claude")).unwrap();
        std::fs::create_dir_all(d.path().join("Claude")).unwrap();
        std::fs::write(&p.desktop[0], r#"{"mcpServers":{"otro":{"command":"b"}},"globalShortcut":"x"}"#).unwrap();
        let state0 = r#"{"userID":"x","mcpServers":{"otro":{"command":"a"}},"projects":{}}"#;
        let settings0 = r#"{"theme":"auto","hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"mio.sh"}]}]}}"#;
        std::fs::write(&p.state, state0).unwrap();
        std::fs::write(&p.settings, settings0).unwrap();
        let src = d.path().join("nodex-mcp-src");
        std::fs::write(&src, b"bin").unwrap();

        assert!(!p.status(Some(&src)).mcp_installed);
        p.install(&src).unwrap();
        p.install(&src).unwrap(); // dos veces: no duplica
        let st = p.status(Some(&src));
        assert!(st.claude_found && st.mcp_installed && st.hook_installed && st.desktop_installed);
        let desk: Value = serde_json::from_str(&std::fs::read_to_string(&p.desktop[0]).unwrap()).unwrap();
        assert_eq!(desk["mcpServers"]["nodex"]["args"][0], "serve");
        assert!(desk["mcpServers"]["otro"].is_object() && desk["globalShortcut"] == "x");

        let state: Value = serde_json::from_str(&std::fs::read_to_string(&p.state).unwrap()).unwrap();
        assert_eq!(state["userID"], "x");
        assert!(state["mcpServers"]["otro"].is_object());
        assert_eq!(state["mcpServers"]["nodex"]["args"][0], "serve");
        // El orden de las claves se conserva.
        let keys: Vec<_> = state.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["userID", "mcpServers", "projects"]);
        let settings: Value = serde_json::from_str(&std::fs::read_to_string(&p.settings).unwrap()).unwrap();
        let list = settings["hooks"]["UserPromptSubmit"].as_array().unwrap();
        assert_eq!(list.len(), 2, "el hook del usuario sigue y el nuestro no se duplica");
        // Copias de seguridad del estado original.
        assert_eq!(std::fs::read_to_string(d.path().join(".claude.json.nodex-backup")).unwrap(), state0);
        assert_eq!(std::fs::read_to_string(d.path().join(".claude/settings.json.nodex-backup")).unwrap(), settings0);

        p.uninstall().unwrap();
        let st = p.status(Some(&src));
        assert!(!st.mcp_installed && !st.hook_installed && !st.desktop_installed && !p.binary().exists());
        let desk: Value = serde_json::from_str(&std::fs::read_to_string(&p.desktop[0]).unwrap()).unwrap();
        assert!(desk["mcpServers"].get("nodex").is_none() && desk["mcpServers"]["otro"].is_object());
        let state: Value = serde_json::from_str(&std::fs::read_to_string(&p.state).unwrap()).unwrap();
        assert!(state["mcpServers"].get("nodex").is_none() && state["mcpServers"]["otro"].is_object());
        let settings: Value = serde_json::from_str(&std::fs::read_to_string(&p.settings).unwrap()).unwrap();
        assert_eq!(settings["hooks"]["UserPromptSubmit"].as_array().unwrap().len(), 1);
        assert_eq!(settings["theme"], "auto");
    }

    #[test]
    fn invalid_json_is_not_touched() {
        let d = tempfile::tempdir().unwrap();
        let p = ClaudePaths {
            state: d.path().join(".claude.json"),
            settings: d.path().join("settings.json"),
            bin_dir: d.path().join("bin"),
            desktop: Vec::new(),
        };
        std::fs::write(&p.state, "{ roto").unwrap();
        let src = d.path().join("src");
        std::fs::write(&src, b"bin").unwrap();
        assert!(p.install(&src).is_err());
        assert_eq!(std::fs::read_to_string(&p.state).unwrap(), "{ roto");
    }
}
