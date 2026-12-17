//! Configuración común de NodeX: `%APPDATA%\NodeX\config.json`.
//!
//! La comparten la app NodeX, DockUI y `nodex-mcp`, así todas abren el mismo
//! vault. Cada lectura comprueba la fecha del archivo: si otra app cambió el
//! vault, se nota en la siguiente operación sin reiniciar nada.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::fs::write_atomic;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Ruta absoluta del vault.
    pub vault: Option<String>,
    /// Carpeta de plantillas dentro del vault (por defecto «Plantillas»).
    pub templates_dir: Option<String>,
    /// Carpeta de las notas diarias (por defecto «Diario»).
    pub daily_dir: Option<String>,
    /// Plantilla de la nota diaria (ruta dentro del vault).
    pub daily_template: Option<String>,
}

pub struct ConfigStore {
    path: PathBuf,
    cache: Mutex<(Option<SystemTime>, Config)>,
}

impl ConfigStore {
    /// Carpeta estándar: `%APPDATA%\NodeX` (o `~/.config/nodex` fuera de Windows).
    pub fn default_dir() -> Option<PathBuf> {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(appdata).join("NodeX"));
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("nodex"))
    }

    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join("config.json"), cache: Mutex::new((None, Config::default())) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Configuración actual (relee el archivo solo si cambió).
    pub fn get(&self) -> Config {
        let mtime = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        let mut cache = self.cache.lock().unwrap();
        if mtime.is_some() && cache.0 != mtime {
            let cfg = std::fs::read_to_string(&self.path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            *cache = (mtime, cfg);
        } else if mtime.is_none() {
            *cache = (None, Config::default());
        }
        cache.1.clone()
    }

    pub fn set(&self, cfg: &Config) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(cfg).map_err(std::io::Error::other)?;
        write_atomic(&self.path, &data)?;
        let mtime = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        *self.cache.lock().unwrap() = (mtime, cfg.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_changes_made_by_another_process() {
        let tmp = tempfile::tempdir().unwrap();
        let a = ConfigStore::new(tmp.path());
        let b = ConfigStore::new(tmp.path());
        assert_eq!(a.get(), Config::default());
        a.set(&Config { vault: Some("C:\\uno".into()), ..Default::default() }).unwrap();
        assert_eq!(b.get().vault.as_deref(), Some("C:\\uno"));
        // Otra escritura (la fecha cambia) se ve en la otra instancia.
        std::thread::sleep(std::time::Duration::from_millis(20));
        b.set(&Config { vault: Some("C:\\dos".into()), ..Default::default() }).unwrap();
        assert_eq!(a.get().vault.as_deref(), Some("C:\\dos"));
    }
}
