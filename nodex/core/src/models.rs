//! NodeX: espacio de conocimiento (notas Markdown en una carpeta del usuario).
//!
//! Las rutas que cruzan el IPC son **relativas al vault**, con `/` como separador
//! (p. ej. `Docker/web.md`). La raíz del vault es la cadena vacía.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct NodexStatus {
    /// Ruta absoluta del vault abierto, si hay uno.
    pub vault: Option<String>,
    /// Ubicación propuesta para un vault nuevo (Documentos\NodeX).
    pub default_path: String,
    /// El vault configurado ya no existe (carpeta movida o borrada).
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct VaultInfo {
    pub path: String,
    pub name: String,
    /// Se acaba de crear (con nota de bienvenida).
    pub created: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub enum EntryKind {
    Folder,
    Note,
    /// Adjunto u otro archivo (imagen, PDF…).
    File,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct TreeEntry {
    pub path: String,
    /// Nombre visible: sin `.md` en las notas.
    pub name: String,
    pub kind: EntryKind,
    /// Milisegundos desde 1970.
    #[ts(type = "number")]
    pub modified: i64,
    #[ts(type = "number")]
    pub size: u64,
    /// Solo carpetas: contenido ordenado (carpetas primero, luego por nombre).
    pub children: Vec<TreeEntry>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct NoteContent {
    pub path: String,
    pub title: String,
    pub content: String,
    #[ts(type = "number")]
    pub created: i64,
    #[ts(type = "number")]
    pub modified: i64,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct EntryBrief {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    /// Carpeta que lo contiene ("" = raíz).
    pub folder: String,
    #[ts(type = "number")]
    pub modified: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct FolderBrief {
    pub path: String,
    pub name: String,
    /// Notas dentro (incluidas subcarpetas).
    pub notes: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../nodex/ui/src/types/generated/")]
pub struct NodexHome {
    pub vault_name: String,
    pub vault_path: String,
    pub notes: u32,
    pub folders: u32,
    pub files: u32,
    #[ts(type = "number")]
    pub total_size: u64,
    /// Modificadas recientemente (máx. 8).
    pub recent: Vec<EntryBrief>,
    /// Favoritos que siguen existiendo (notas y carpetas).
    pub favorites: Vec<EntryBrief>,
    /// Carpetas de primer nivel con su número de notas.
    pub top_folders: Vec<FolderBrief>,
}
