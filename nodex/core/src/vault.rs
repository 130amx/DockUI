//! El vault: notas Markdown en una carpeta del usuario. Los archivos son la
//! verdad y NodeX nunca usa formatos propios. Ver docs/nodex/PLAN-v2.md.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::ConfigStore;
use crate::error::{AppError, AppResult};
use crate::fs;
use crate::models::{EntryBrief, EntryKind, FolderBrief, NodexHome, NodexStatus, TreeEntry, VaultInfo};
use crate::paths::{self, META_DIR};

const WELCOME: &str = include_str!("welcome.md");

#[derive(Default, Serialize, Deserialize)]
struct Favorites {
    paths: Vec<String>,
}

pub struct Nodex {
    config: ConfigStore,
    /// Serializa las escrituras de `.nodex/*.json` dentro de este proceso.
    config_lock: Mutex<()>,
}

impl Nodex {
    pub fn new(config: ConfigStore) -> Arc<Self> {
        Arc::new(Self { config, config_lock: Mutex::new(()) })
    }

    /// Con la configuración estándar (`%APPDATA%\NodeX`).
    pub fn with_default_config() -> Arc<Self> {
        let dir = ConfigStore::default_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::new(ConfigStore::new(&dir))
    }

    pub fn config(&self) -> &ConfigStore {
        &self.config
    }

    /// Vault configurado que existe en disco.
    fn current(&self) -> Option<PathBuf> {
        self.config.get().vault.map(PathBuf::from).filter(|p| p.is_dir())
    }

    pub fn status(&self, default_path: String) -> NodexStatus {
        let configured = self.config.get().vault;
        let root = self.current();
        NodexStatus {
            missing: configured.is_some() && root.is_none(),
            vault: root.map(|p| p.display().to_string()),
            default_path,
        }
    }

    /// Vault abierto o error claro si no hay ninguno.
    pub fn root(&self) -> AppResult<PathBuf> {
        match self.config.get().vault.map(PathBuf::from) {
            None => Err(AppError::NotFound("No hay ningún vault abierto".into())),
            Some(root) if !root.is_dir() => {
                Err(AppError::NotFound(format!("La carpeta del vault ya no existe: {}", root.display())))
            }
            Some(root) => Ok(root),
        }
    }

    /// Abre una carpeta como vault (creándola si hace falta). Una carpeta nueva o
    /// vacía recibe una nota de bienvenida; una carpeta con contenido no se toca.
    pub fn open(&self, path: &str) -> AppResult<VaultInfo> {
        let root = PathBuf::from(path.trim());
        if !root.is_absolute() {
            return Err(AppError::InvalidInput("Elige una carpeta con ruta completa".into()));
        }
        if root.parent().is_none() {
            return Err(AppError::InvalidInput("Elige una carpeta, no la raíz de una unidad".into()));
        }
        if root.exists() && !root.is_dir() {
            return Err(AppError::InvalidInput("La ruta es un archivo, no una carpeta".into()));
        }
        std::fs::create_dir_all(&root).map_err(|e| AppError::Internal(format!("No se pudo crear la carpeta: {e}")))?;
        let root = root.canonicalize().map(strip_verbatim).unwrap_or(root);
        let empty = std::fs::read_dir(&root)
            .map(|mut d| d.all(|e| e.map(|e| e.file_name().to_string_lossy().starts_with('.')).unwrap_or(true)))
            .unwrap_or(false);
        std::fs::create_dir_all(root.join(META_DIR)).map_err(|e| AppError::Internal(format!("No se pudo preparar el vault: {e}")))?;
        hide(&root.join(META_DIR));
        if empty {
            fs::write_atomic(&root.join("Bienvenido a NodeX.md"), WELCOME.as_bytes())
                .map_err(|e| AppError::Internal(format!("No se pudo crear la nota de bienvenida: {e}")))?;
        }
        let mut cfg = self.config.get();
        cfg.vault = Some(root.display().to_string());
        self.config.set(&cfg).map_err(|e| AppError::Internal(format!("No se pudo guardar la configuración: {e}")))?;
        Ok(VaultInfo {
            name: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            path: root.display().to_string(),
            created: empty,
        })
    }

    // ---------- favoritos (.nodex/favorites.json) ----------

    fn favorites_file(root: &Path) -> PathBuf {
        root.join(META_DIR).join("favorites.json")
    }

    fn load_favorites(root: &Path) -> Favorites {
        std::fs::read_to_string(Self::favorites_file(root))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_favorites(&self, root: &Path, f: &Favorites) -> AppResult<()> {
        let data = serde_json::to_vec_pretty(f).map_err(|e| AppError::Internal(e.to_string()))?;
        fs::write_atomic(&Self::favorites_file(root), &data)
            .map_err(|e| AppError::Internal(format!("No se pudieron guardar los favoritos: {e}")))
    }

    /// Favoritos que siguen existiendo. Si el usuario borró o renombró algo
    /// fuera de NodeX (o hubo una carrera), las entradas huérfanas se limpian.
    pub fn favorites(&self) -> AppResult<Vec<String>> {
        let root = self.root()?;
        let _g = self.config_lock.lock().unwrap();
        let mut f = Self::load_favorites(&root);
        let before = f.paths.len();
        f.paths.retain(|p| paths::resolve(&root, p).map(|abs| abs.exists()).unwrap_or(false));
        if f.paths.len() != before {
            self.save_favorites(&root, &f)?;
        }
        Ok(f.paths)
    }

    pub fn set_favorite(&self, rel: &str, on: bool) -> AppResult<Vec<String>> {
        let root = self.root()?;
        let abs = paths::resolve(&root, rel)?;
        if on && !abs.exists() {
            return Err(AppError::NotFound(format!("«{rel}» ya no existe")));
        }
        let rel = rel.trim_matches('/').to_string();
        let _g = self.config_lock.lock().unwrap();
        let mut f = Self::load_favorites(&root);
        f.paths.retain(|p| p != &rel);
        if on {
            f.paths.push(rel);
        }
        self.save_favorites(&root, &f)?;
        Ok(f.paths)
    }

    /// Tras renombrar o mover: actualiza los favoritos afectados (el propio
    /// elemento y, si es carpeta, todo lo que contiene).
    fn relocate_favorites(&self, root: &Path, from: &str, to: Option<&str>) {
        let _g = self.config_lock.lock().unwrap();
        let mut f = Self::load_favorites(root);
        let before = f.paths.len();
        let prefix = format!("{from}/");
        let mut changed = false;
        f.paths = f
            .paths
            .into_iter()
            .filter_map(|p| {
                let hit = p == from || p.starts_with(&prefix);
                if !hit {
                    return Some(p);
                }
                changed = true;
                to.map(|to| format!("{to}{}", &p[from.len()..]))
            })
            .collect();
        if changed || f.paths.len() != before {
            let _ = self.save_favorites(root, &f);
        }
    }

    // ---------- operaciones de archivos ----------

    pub fn tree(&self) -> AppResult<Vec<TreeEntry>> {
        fs::tree(&self.root()?)
    }

    pub fn create_note(&self, dir: &str, name: Option<&str>) -> AppResult<String> {
        fs::create_note(&self.root()?, dir, name, "")
    }

    pub fn create_folder(&self, dir: &str, name: &str) -> AppResult<String> {
        fs::create_folder(&self.root()?, dir, name)
    }

    pub fn rename(&self, rel: &str, new_name: &str) -> AppResult<String> {
        let root = self.root()?;
        let to = fs::rename(&root, rel, new_name)?;
        self.relocate_favorites(&root, rel.trim_matches('/'), Some(&to));
        Ok(to)
    }

    pub fn move_entry(&self, rel: &str, target_dir: &str) -> AppResult<String> {
        let root = self.root()?;
        let to = fs::move_entry(&root, rel, target_dir)?;
        self.relocate_favorites(&root, rel.trim_matches('/'), Some(&to));
        Ok(to)
    }

    pub fn delete(&self, rel: &str) -> AppResult<()> {
        let root = self.root()?;
        fs::delete(&root, rel)?;
        self.relocate_favorites(&root, rel.trim_matches('/'), None);
        Ok(())
    }

    // ---------- ajustes, plantillas y diario ----------

    pub fn settings(&self) -> crate::templates::NodexSettings {
        crate::templates::NodexSettings::from_config(&self.config.get())
    }

    pub fn set_settings(&self, s: &crate::templates::NodexSettings) -> AppResult<crate::templates::NodexSettings> {
        let _guard = self.config_lock.lock().unwrap();
        let mut cfg = self.config.get();
        s.apply(&mut cfg)?;
        self.config.set(&cfg).map_err(|e| AppError::Internal(format!("No se pudo guardar la configuración: {e}")))?;
        Ok(crate::templates::NodexSettings::from_config(&cfg))
    }

    pub fn templates(&self) -> AppResult<Vec<crate::templates::Template>> {
        Ok(crate::templates::list(&self.root()?, &self.settings().templates_dir))
    }

    pub fn create_from_template(&self, dir: &str, name: Option<&str>, template: Option<&str>) -> AppResult<String> {
        crate::templates::create(&self.root()?, dir, name, template)
    }

    pub fn daily_note(&self) -> AppResult<String> {
        crate::templates::daily(&self.root()?, &self.settings())
    }

    pub fn save_note(&self, rel: &str, content: &str, expected_modified: Option<i64>) -> AppResult<crate::models::NoteContent> {
        fs::save_note(&self.root()?, rel, content, expected_modified)
    }

    pub fn backlinks(&self, rel: &str) -> AppResult<Vec<crate::graph::Backlink>> {
        let root = self.root()?;
        let tree = fs::tree(&root)?;
        Ok(crate::graph::backlinks(&root, &tree, rel))
    }

    pub fn resolve_link(&self, from: &str, link: &str) -> AppResult<Option<String>> {
        let tree = fs::tree(&self.root()?)?;
        Ok(crate::graph::resolve_link(&tree, from, link))
    }

    pub fn graph(&self) -> AppResult<crate::graph::GraphData> {
        let root = self.root()?;
        let tree = fs::tree(&root)?;
        crate::graph::build(&root, &tree)
    }

    // ---------- chats ----------

    pub fn chats_status(&self) -> AppResult<crate::chats::ChatsStatus> {
        Ok(crate::chats::status(&self.root()?))
    }

    pub fn sync_claude_code(&self) -> AppResult<crate::chats::SyncReport> {
        crate::chats::claude_code::sync(&self.root()?)
    }

    /// Lo que se hace solo mientras NodeX (o DockUI con NodeX) está abierto:
    /// traer las conversaciones nuevas de Claude Code (si ya se conectó alguna
    /// vez) e importar las exportaciones de claude.ai que aparezcan en Descargas.
    pub fn auto_sync(&self) -> AppResult<crate::chats::AutoSyncReport> {
        let root = self.root()?;
        let st = crate::chats::status(&root);
        let claude_code = if st.claude_code_synced.is_some() && st.claude_code_available {
            Some(crate::chats::claude_code::sync(&root)?)
        } else {
            None
        };
        let exports = match crate::chats::exports::downloads_dir() {
            Some(dir) => crate::chats::exports::import_new(&root, &dir)?,
            None => Vec::new(),
        };
        Ok(crate::chats::AutoSyncReport { claude_code, exports })
    }

    pub fn import_claude_ai(&self, file: &str) -> AppResult<crate::chats::SyncReport> {
        crate::chats::claude_ai::import(&self.root()?, Path::new(file))
    }

    pub fn save_dockly_chats(&self, chats: &[crate::chats::dockly::DocklyChat]) -> AppResult<crate::chats::SyncReport> {
        crate::chats::dockly::save(&self.root()?, chats)
    }

    pub fn home(&self) -> AppResult<NodexHome> {
        let root = self.root()?;
        let tree = fs::tree(&root)?;
        let mut stats = (0u32, 0u32, 0u32, 0u64);
        let mut all: Vec<EntryBrief> = Vec::new();
        walk(&tree, &mut |e| {
            match e.kind {
                EntryKind::Folder => stats.1 += 1,
                EntryKind::Note => stats.0 += 1,
                EntryKind::File => stats.2 += 1,
            }
            stats.3 += e.size;
            all.push(brief(e));
        });
        let mut recent: Vec<EntryBrief> = all.iter().filter(|e| e.kind == EntryKind::Note).cloned().collect();
        recent.sort_by_key(|e| std::cmp::Reverse(e.modified));
        recent.truncate(8);

        let favs = Self::load_favorites(&root).paths;
        let favorites = favs.iter().filter_map(|p| all.iter().find(|e| &e.path == p).cloned()).collect();

        let top_folders = tree
            .iter()
            .filter(|e| e.kind == EntryKind::Folder)
            .map(|f| {
                let mut notes = 0;
                walk(&f.children, &mut |e| notes += (e.kind == EntryKind::Note) as u32);
                FolderBrief { path: f.path.clone(), name: f.name.clone(), notes }
            })
            .collect();

        Ok(NodexHome {
            vault_name: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            vault_path: root.display().to_string(),
            notes: stats.0,
            folders: stats.1,
            files: stats.2,
            total_size: stats.3,
            recent,
            favorites,
            top_folders,
        })
    }
}

fn walk(entries: &[TreeEntry], f: &mut impl FnMut(&TreeEntry)) {
    for e in entries {
        f(e);
        walk(&e.children, f);
    }
}

fn brief(e: &TreeEntry) -> EntryBrief {
    EntryBrief {
        path: e.path.clone(),
        name: e.name.clone(),
        kind: e.kind,
        folder: paths::parent(&e.path).to_string(),
        modified: e.modified,
    }
}

/// `\\?\C:\…` → `C:\…` (canonicalize en Windows devuelve rutas "verbatim").
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.display().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Marca la carpeta interna como oculta en Windows (como .git).
fn hide(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // FILE_ATTRIBUTE_HIDDEN = 0x2
        unsafe {
            SetFileAttributesW(wide.as_ptr(), 0x2);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetFileAttributesW(name: *const u16, attrs: u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodex(dir: &Path) -> Arc<Nodex> {
        Nodex::new(ConfigStore::new(&dir.join("config")))
    }

    #[test]
    fn opens_a_new_vault_with_a_welcome_note() {
        let tmp = tempfile::tempdir().unwrap();
        let nodex = nodex(tmp.path());
        assert!(nodex.root().is_err());

        let target = tmp.path().join("Mi vault");
        let info = nodex.open(&target.display().to_string()).unwrap();
        assert!(info.created);
        assert_eq!(info.name, "Mi vault");
        assert!(target.join("Bienvenido a NodeX.md").exists());
        assert!(target.join(".nodex").is_dir());
        // Persistido: una nueva instancia lo recuerda.
        let again = super::tests::nodex(tmp.path());
        assert!(again.root().is_ok());

        // Una carpeta con contenido no recibe la nota de bienvenida.
        let existing = tmp.path().join("existente");
        std::fs::create_dir_all(&existing).unwrap();
        std::fs::write(existing.join("mia.md"), "hola").unwrap();
        let info = nodex.open(&existing.display().to_string()).unwrap();
        assert!(!info.created);
        assert!(!existing.join("Bienvenido a NodeX.md").exists());

        assert!(nodex.open("relativa").is_err());
    }

    #[test]
    fn favorites_follow_renames_moves_and_deletes() {
        let tmp = tempfile::tempdir().unwrap();
        let nodex = nodex(tmp.path());
        let vault = tmp.path().join("v");
        nodex.open(&vault.display().to_string()).unwrap();

        let docker = nodex.create_folder("", "Docker").unwrap();
        let web = nodex.create_note(&docker, Some("web")).unwrap();
        nodex.set_favorite(&docker, true).unwrap();
        nodex.set_favorite(&web, true).unwrap();
        assert_eq!(nodex.favorites().unwrap(), vec!["Docker", "Docker/web.md"]);

        nodex.rename("Docker", "Infra").unwrap();
        assert_eq!(nodex.favorites().unwrap(), vec!["Infra", "Infra/web.md"]);
        let archive = nodex.create_folder("", "Archivo").unwrap();
        nodex.move_entry("Infra/web.md", &archive).unwrap();
        assert_eq!(nodex.favorites().unwrap(), vec!["Infra", "Archivo/web.md"]);
        nodex.set_favorite("Infra", false).unwrap();
        assert_eq!(nodex.favorites().unwrap(), vec!["Archivo/web.md"]);

        // Una ruta que ya no existe no se puede marcar, y las huérfanas se limpian.
        assert!(nodex.set_favorite("no-existe.md", true).is_err());
        let ghost = nodex.create_note("", Some("fantasma")).unwrap();
        nodex.set_favorite(&ghost, true).unwrap();
        std::fs::remove_file(vault.join(&ghost)).unwrap();
        assert_eq!(nodex.favorites().unwrap(), vec!["Archivo/web.md"]);

        let home = nodex.home().unwrap();
        assert_eq!(home.notes, 2, "bienvenida + web");
        assert_eq!(home.folders, 2);
        assert_eq!(home.favorites.len(), 1);
        assert_eq!(home.top_folders.iter().find(|f| f.name == "Archivo").unwrap().notes, 1);
        assert!(home.recent.len() == 2);
    }
}
