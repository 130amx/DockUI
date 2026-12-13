//! Preferencias de la aplicación que necesita el backend (p. ej. al arrancar,
//! antes de que exista la interfaz). Se guardan en JSON en la carpeta de
//! configuración del usuario. No contienen datos sensibles.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    /// Abrir Docker Desktop automáticamente si el Engine no está en ejecución al iniciar Dockly.
    pub auto_start_docker: bool,
    /// Solo para migrar: el vault de NodeX vive ahora en `%APPDATA%\NodeX\config.json`.
    #[ts(skip)]
    pub nodex_vault: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { auto_start_docker: true, nodex_vault: None }
    }
}

pub struct SettingsStore {
    path: Option<PathBuf>,
    value: RwLock<Settings>,
}

impl SettingsStore {
    /// Carga desde `dir/settings.json`; si no existe o es inválido, valores por defecto.
    pub fn load(dir: Option<PathBuf>) -> Arc<Self> {
        let path = dir.map(|d| d.join("settings.json"));
        let value = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Arc::new(Self { path, value: RwLock::new(value) })
    }

    pub fn get(&self) -> Settings {
        self.value.read().unwrap().clone()
    }

    pub fn set(&self, settings: Settings) -> std::io::Result<()> {
        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, serde_json::to_vec_pretty(&settings)?)?;
        }
        *self.value.write().unwrap() = settings;
        Ok(())
    }
}
