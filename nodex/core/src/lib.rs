//! NodeX — Connect your knowledge.
//!
//! Núcleo compartido por la app NodeX, el apartado NodeX de DockUI y
//! `nodex-mcp`. Todo trabaja sobre la misma carpeta de notas (el *vault*),
//! configurada en `%APPDATA%\NodeX\config.json`.

pub mod chats;
pub mod claude;
pub mod config;
pub mod error;
pub mod fs;
pub mod graph;
pub mod index;
pub mod models;
pub mod paths;
pub mod templates;
pub mod vault;
pub mod watch;

#[cfg(feature = "tauri")]
pub mod commands;

pub use config::{Config, ConfigStore};
pub use error::{AppError, AppResult};
pub use vault::Nodex;
