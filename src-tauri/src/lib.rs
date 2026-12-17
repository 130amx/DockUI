//! Dockly — backend.
//!
//! Capas: `commands` (frontera IPC) → `docker` (dominio sobre bollard) → Docker Engine.

mod commands;
mod docker;
mod error;
mod extensions;
mod tasks;
mod models;
mod settings;

use docker::{stats::StatsHub, supervisor};
use settings::SettingsStore;
use nodex_core::{commands as nodex, Nodex};
use tauri::Manager;

/// NodeX con la configuración común (`%APPDATA%\NodeX`). Si Dockly tenía un
/// vault de antes de separar NodeX y la configuración común aún no tiene
/// ninguno, se traslada para que el usuario no tenga que elegirlo otra vez.
fn nodex_vault(settings: &SettingsStore) -> std::sync::Arc<Nodex> {
    let nodex = Nodex::with_default_config();
    let mut cfg = nodex.config().get();
    if cfg.vault.is_none() {
        if let Some(old) = settings.get().nodex_vault {
            cfg.vault = Some(old);
            let _ = nodex.config().set(&cfg);
        }
    }
    nodex
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings = SettingsStore::load(app.path().app_config_dir().ok());
            let engine = supervisor::Engine::new();
            app.manage(settings.clone());
            app.manage(engine.clone());
            app.manage(StatsHub::new());
            app.manage(docker::ai::AiService::new());
            app.manage(extensions::huggingface::HuggingFace::new());
            app.manage(tasks::Tasks::new());
            app.manage(docker::shell::Shells::new());
            nodex::setup(app.handle(), nodex_vault(&settings));
            supervisor::spawn(app.handle().clone(), engine, settings);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::get_engine_status,
            commands::system::retry_connection,
            commands::system::launch_docker_desktop,
            commands::system::get_dashboard_summary,
            commands::system::get_gpu_status,
            commands::system::get_docker_desktop_info,
            commands::system::get_local_ai_report,
            commands::system::install_docker_desktop,
            commands::system::enable_container_gpu,
            commands::system::subscribe_resource_stats,
            commands::system::unsubscribe_resource_stats,
            commands::system::get_settings,
            commands::system::set_settings,
            commands::chat::discover_ai_models,
            commands::chat::chat_start,
            commands::chat::chat_cancel,
            commands::containers::list_containers,
            commands::containers::container_action,
            commands::containers::remove_container,
            commands::containers::inspect_container,
            commands::containers::create_container,
            commands::containers::list_local_image_tags,
            commands::huggingface::hf_search,
            commands::huggingface::hf_repo,
            commands::huggingface::hf_targets,
            commands::huggingface::hf_pull,
            commands::huggingface::hf_downloads,
            commands::huggingface::hf_cancel_pull,
            commands::huggingface::delete_ai_model,
            commands::nodex_app::nodex_app_status,
            commands::nodex_app::nodex_app_open,
            nodex::nodex_status,
            nodex::nodex_open_vault,
            nodex::nodex_tree,
            nodex::nodex_home,
            nodex::nodex_read_note,
            nodex::nodex_create_note,
            nodex::nodex_create_folder,
            nodex::nodex_rename,
            nodex::nodex_move,
            nodex::nodex_delete,
            nodex::nodex_favorites,
            nodex::nodex_set_favorite,
            nodex::nodex_reveal,
            nodex::nodex_graph,
            nodex::nodex_chats_status,
            nodex::nodex_sync_claude_code,
            nodex::nodex_import_claude_ai,
            nodex::nodex_save_dockly_chats,
            nodex::nodex_search,
            nodex::nodex_related,
            nodex::nodex_auto_sync,
            nodex::nodex_claude_status,
            nodex::nodex_claude_install,
            nodex::nodex_claude_uninstall,
            nodex::nodex_save_note,
            nodex::nodex_backlinks,
            nodex::nodex_resolve_link,
            nodex::nodex_open_url,
            nodex::nodex_settings,
            nodex::nodex_set_settings,
            nodex::nodex_templates,
            nodex::nodex_create_from_template,
            nodex::nodex_daily_note,
            commands::images::list_images,
            commands::images::inspect_image,
            commands::images::remove_image,
            commands::images::prune_images,
            commands::images::search_hub,
            commands::images::pull_image,
            commands::images::cancel_task,
            commands::storage::list_volumes,
            commands::storage::volume_sizes,
            commands::storage::create_volume,
            commands::storage::remove_volume,
            commands::storage::prune_volumes,
            commands::storage::list_networks,
            commands::storage::create_network,
            commands::storage::remove_network,
            commands::storage::connect_network,
            commands::storage::disconnect_network,
            commands::terminal::logs_follow,
            commands::terminal::shell_open,
            commands::terminal::shell_write,
            commands::terminal::shell_resize,
            commands::terminal::shell_close,
            commands::terminal::cli_check,
            commands::terminal::cli_run,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Dockly");
}
