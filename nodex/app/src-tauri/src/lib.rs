//! NodeX — app de escritorio. Toda la lógica está en `nodex-core`; aquí solo
//! se monta la ventana y se registran los comandos.

use std::sync::Mutex;

use nodex_core::{commands as nx, Nodex};
use tauri::{Emitter, Manager, State};

/// Nota pedida al arrancar (`nodex.exe --open "Carpeta/Nota.md"`), p. ej.
/// desde el botón «Abrir en NodeX» de Dockly. La interfaz la recoge una vez.
struct LaunchNote(Mutex<Option<String>>);

/// Evento con la nota que pide abrir otra instancia de NodeX.
const OPEN_EVENT: &str = "nodex://open";

fn open_arg(args: &[String]) -> Option<String> {
    args.windows(2).find(|w| w[0] == "--open").map(|w| w[1].clone()).filter(|p| !p.is_empty())
}

#[tauri::command]
fn nodex_launch_note(state: State<'_, LaunchNote>) -> Option<String> {
    state.0.lock().unwrap().take()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launch = open_arg(&std::env::args().collect::<Vec<_>>());
    tauri::Builder::default()
        // Primero: si NodeX ya está abierto, esta segunda instancia le pasa
        // sus argumentos a la ventana existente y se cierra.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if let Some(note) = open_arg(&argv) {
                let _ = app.emit(OPEN_EVENT, note);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(LaunchNote(Mutex::new(launch)))
        .setup(|app| {
            nx::setup(app.handle(), Nodex::with_default_config());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            nodex_launch_note,
            nx::nodex_status,
            nx::nodex_open_vault,
            nx::nodex_tree,
            nx::nodex_home,
            nx::nodex_read_note,
            nx::nodex_create_note,
            nx::nodex_create_folder,
            nx::nodex_rename,
            nx::nodex_move,
            nx::nodex_delete,
            nx::nodex_favorites,
            nx::nodex_set_favorite,
            nx::nodex_reveal,
            nx::nodex_graph,
            nx::nodex_chats_status,
            nx::nodex_sync_claude_code,
            nx::nodex_import_claude_ai,
            nx::nodex_save_dockly_chats,
            nx::nodex_search,
            nx::nodex_related,
            nx::nodex_auto_sync,
            nx::nodex_claude_status,
            nx::nodex_claude_install,
            nx::nodex_claude_uninstall,
            nx::nodex_save_note,
            nx::nodex_backlinks,
            nx::nodex_resolve_link,
            nx::nodex_open_url,
            nx::nodex_settings,
            nx::nodex_set_settings,
            nx::nodex_templates,
            nx::nodex_create_from_template,
            nx::nodex_daily_note,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar NodeX");
}
