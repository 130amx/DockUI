//! Comandos IPC de NodeX, compartidos por la app NodeX y por DockUI: las dos
//! llaman a [`setup`] y añaden estos comandos a su `generate_handler!`.
//! Las operaciones de archivos van a un hilo de bloqueo para no frenar la interfaz.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::error::{AppError, AppResult};
use crate::chats::dockly::DocklyChat;
use crate::chats::{ChatsStatus, SyncReport};
use crate::claude::{ClaudePaths, ClaudeStatus};
use crate::graph::{Backlink, GraphData};
use crate::index::{Index, SearchHit};
use crate::models::{NodexHome, NodexStatus, NoteContent, TreeEntry, VaultInfo};
use crate::{fs, watch, Nodex};

/// Evento con las rutas que cambiaron en el vault (vacío = todo).
pub const CHANGED_EVENT: &str = "nodex://changed";

/// Registra el estado de NodeX y arranca la vigilancia del vault.
pub fn setup<R: Runtime>(app: &AppHandle<R>, nodex: Arc<Nodex>) {
    app.manage(nodex.clone());
    let handle = app.clone();
    watch::spawn(nodex, move |paths| {
        let _ = handle.emit(CHANGED_EVENT, paths);
    });
}

/// Ejecuta trabajo de disco fuera del hilo de la interfaz.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub fn nodex_status<R: Runtime>(app: AppHandle<R>, nodex: State<'_, Arc<Nodex>>) -> NodexStatus {
    let default_path = app
        .path()
        .document_dir()
        .map(|d| d.join("NodeX").display().to_string())
        .unwrap_or_default();
    nodex.status(default_path)
}

#[tauri::command]
pub async fn nodex_open_vault(nodex: State<'_, Arc<Nodex>>, path: String) -> AppResult<VaultInfo> {
    let n = nodex.inner().clone();
    blocking(move || n.open(&path)).await
}

#[tauri::command]
pub async fn nodex_tree(nodex: State<'_, Arc<Nodex>>) -> AppResult<Vec<TreeEntry>> {
    let n = nodex.inner().clone();
    blocking(move || n.tree()).await
}

#[tauri::command]
pub async fn nodex_home(nodex: State<'_, Arc<Nodex>>) -> AppResult<NodexHome> {
    let n = nodex.inner().clone();
    blocking(move || n.home()).await
}

#[tauri::command]
pub async fn nodex_read_note(nodex: State<'_, Arc<Nodex>>, path: String) -> AppResult<NoteContent> {
    let n = nodex.inner().clone();
    blocking(move || fs::read_note(&n.root()?, &path)).await
}

#[tauri::command]
pub async fn nodex_create_note(nodex: State<'_, Arc<Nodex>>, dir: String, name: Option<String>) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.create_note(&dir, name.as_deref())).await
}

#[tauri::command]
pub async fn nodex_create_folder(nodex: State<'_, Arc<Nodex>>, dir: String, name: String) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.create_folder(&dir, &name)).await
}

#[tauri::command]
pub async fn nodex_rename(nodex: State<'_, Arc<Nodex>>, path: String, name: String) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.rename(&path, &name)).await
}

#[tauri::command]
pub async fn nodex_move(nodex: State<'_, Arc<Nodex>>, path: String, target: String) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.move_entry(&path, &target)).await
}

#[tauri::command]
pub async fn nodex_delete(nodex: State<'_, Arc<Nodex>>, path: String) -> AppResult<()> {
    let n = nodex.inner().clone();
    blocking(move || n.delete(&path)).await
}

#[tauri::command]
pub async fn nodex_favorites(nodex: State<'_, Arc<Nodex>>) -> AppResult<Vec<String>> {
    let n = nodex.inner().clone();
    blocking(move || n.favorites()).await
}

#[tauri::command]
pub async fn nodex_set_favorite(nodex: State<'_, Arc<Nodex>>, path: String, on: bool) -> AppResult<Vec<String>> {
    let n = nodex.inner().clone();
    blocking(move || n.set_favorite(&path, on)).await
}

#[tauri::command]
pub fn nodex_reveal(nodex: State<'_, Arc<Nodex>>, path: String) -> AppResult<()> {
    fs::reveal(&nodex.root()?, &path)
}

#[tauri::command]
pub async fn nodex_graph(nodex: State<'_, Arc<Nodex>>) -> AppResult<GraphData> {
    let n = nodex.inner().clone();
    blocking(move || n.graph()).await
}

#[tauri::command]
pub async fn nodex_chats_status(nodex: State<'_, Arc<Nodex>>) -> AppResult<ChatsStatus> {
    let n = nodex.inner().clone();
    blocking(move || n.chats_status()).await
}

#[tauri::command]
pub async fn nodex_sync_claude_code(nodex: State<'_, Arc<Nodex>>) -> AppResult<SyncReport> {
    let n = nodex.inner().clone();
    blocking(move || n.sync_claude_code()).await
}

/// Sincronización automática (la app la llama cada minuto).
#[tauri::command]
pub async fn nodex_auto_sync(nodex: State<'_, Arc<Nodex>>) -> AppResult<crate::chats::AutoSyncReport> {
    let n = nodex.inner().clone();
    blocking(move || n.auto_sync()).await
}

#[tauri::command]
pub async fn nodex_import_claude_ai(nodex: State<'_, Arc<Nodex>>, file: String) -> AppResult<SyncReport> {
    let n = nodex.inner().clone();
    blocking(move || n.import_claude_ai(&file)).await
}

#[tauri::command]
pub async fn nodex_save_dockly_chats(nodex: State<'_, Arc<Nodex>>, chats: Vec<DocklyChat>) -> AppResult<SyncReport> {
    let n = nodex.inner().clone();
    blocking(move || n.save_dockly_chats(&chats)).await
}

/// Búsqueda de texto completo en el vault (pone el índice al día antes).
#[tauri::command]
pub async fn nodex_search(nodex: State<'_, Arc<Nodex>>, query: String, limit: Option<usize>) -> AppResult<Vec<SearchHit>> {
    let n = nodex.inner().clone();
    blocking(move || {
        let mut ix = Index::open(&n.root()?, std::time::Duration::from_secs(5))?;
        ix.refresh()?;
        ix.search(&query, limit.unwrap_or(30))
    })
    .await
}

/// Notas relacionadas con una pregunta, con su fragmento relevante: el Chat
/// de DockUI se las pasa al modelo local antes de responder. `exclude_chat`
/// es el id de la conversación actual (para no citarse a sí misma).
#[tauri::command]
pub async fn nodex_related(
    nodex: State<'_, Arc<Nodex>>,
    text: String,
    exclude_chat: Option<String>,
    limit: Option<usize>,
) -> AppResult<Vec<crate::index::NoteContext>> {
    let n = nodex.inner().clone();
    blocking(move || {
        let root = n.root()?;
        let mut ix = Index::open(&root, std::time::Duration::from_secs(2))?;
        ix.refresh()?;
        ix.context(&root, &text, limit.unwrap_or(3).min(6), exclude_chat.as_deref(), 1500)
    })
    .await
}

fn claude_paths() -> AppResult<ClaudePaths> {
    ClaudePaths::user().ok_or_else(|| AppError::NotFound("No se encuentra la carpeta de usuario".into()))
}

/// `nodex-mcp` va junto al ejecutable de la app (NodeX o DockUI).
fn mcp_source() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { "nodex-mcp.exe" } else { "nodex-mcp" };
    Some(exe.parent()?.join(name))
}

#[tauri::command]
pub fn nodex_claude_status() -> AppResult<ClaudeStatus> {
    Ok(claude_paths()?.status(mcp_source().as_deref()))
}

/// Conecta NodeX con Claude Code (servidor MCP + consulta antes de cada pregunta).
#[tauri::command]
pub async fn nodex_claude_install() -> AppResult<ClaudeStatus> {
    blocking(|| {
        let p = claude_paths()?;
        let src = mcp_source().ok_or_else(|| AppError::NotFound("No se encuentra nodex-mcp".into()))?;
        p.install(&src)?;
        Ok(p.status(Some(&src)))
    })
    .await
}

#[tauri::command]
pub async fn nodex_claude_uninstall() -> AppResult<ClaudeStatus> {
    blocking(|| {
        let p = claude_paths()?;
        p.uninstall()?;
        Ok(p.status(mcp_source().as_deref()))
    })
    .await
}

/// Guarda una nota. `expected_modified`: fecha con la que se abrió (detecta
/// cambios externos); sin ella, sobrescribe.
#[tauri::command]
pub async fn nodex_save_note(
    nodex: State<'_, Arc<Nodex>>,
    path: String,
    content: String,
    expected_modified: Option<i64>,
) -> AppResult<NoteContent> {
    let n = nodex.inner().clone();
    blocking(move || n.save_note(&path, &content, expected_modified)).await
}

#[tauri::command]
pub async fn nodex_backlinks(nodex: State<'_, Arc<Nodex>>, path: String) -> AppResult<Vec<Backlink>> {
    let n = nodex.inner().clone();
    blocking(move || n.backlinks(&path)).await
}

#[tauri::command]
pub async fn nodex_resolve_link(nodex: State<'_, Arc<Nodex>>, from: String, link: String) -> AppResult<Option<String>> {
    let n = nodex.inner().clone();
    blocking(move || n.resolve_link(&from, &link)).await
}

/// Abre un enlace web de una nota en el navegador predeterminado. Solo
/// http(s) y mailto: nada de rutas ni programas.
#[tauri::command]
pub fn nodex_open_url(url: String) -> AppResult<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) || url.chars().any(char::is_control) {
        return Err(AppError::InvalidInput("Solo se abren enlaces http, https o mailto".into()));
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", &url]).creation_flags(0x0800_0000);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(&url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&url);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| AppError::Internal(format!("No se pudo abrir el enlace: {e}")))
}

#[tauri::command]
pub fn nodex_settings(nodex: State<'_, Arc<Nodex>>) -> crate::templates::NodexSettings {
    nodex.settings()
}

#[tauri::command]
pub fn nodex_set_settings(
    nodex: State<'_, Arc<Nodex>>,
    settings: crate::templates::NodexSettings,
) -> AppResult<crate::templates::NodexSettings> {
    nodex.set_settings(&settings)
}

#[tauri::command]
pub async fn nodex_templates(nodex: State<'_, Arc<Nodex>>) -> AppResult<Vec<crate::templates::Template>> {
    let n = nodex.inner().clone();
    blocking(move || n.templates()).await
}

/// Crea una nota, opcionalmente desde una plantilla.
#[tauri::command]
pub async fn nodex_create_from_template(
    nodex: State<'_, Arc<Nodex>>,
    dir: String,
    name: Option<String>,
    template: Option<String>,
) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.create_from_template(&dir, name.as_deref(), template.as_deref())).await
}

#[tauri::command]
pub async fn nodex_daily_note(nodex: State<'_, Arc<Nodex>>) -> AppResult<String> {
    let n = nodex.inner().clone();
    blocking(move || n.daily_note()).await
}
