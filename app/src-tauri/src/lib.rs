//! Tauri shell for Spacerise. All real work lives in `spacerise-core`;
//! this crate only exposes it to the frontend through commands.

mod commands;
mod state;

use commands::{apps, changes, clean, finders, memory, restore, scan, settings, system, verify};

/// Builds and runs the desktop application.
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            system::engine_info,
            system::list_disks,
            system::disk_history,
            system::user_folders,
            system::full_disk_access,
            system::open_full_disk_access_settings,
            system::reveal_path,
            system::open_trash,
            scan::start_scan,
            scan::cancel_operation,
            scan::current_scan,
            scan::list_children,
            scan::node_path,
            scan::treemap,
            scan::search_scan,
            scan::find_node,
            scan::export_scan,
            clean::analyze_clean,
            clean::preview_clean,
            clean::preview_paths,
            clean::force_plan,
            clean::plan_files,
            clean::execute_clean,
            clean::clean_history,
            restore::restore_clean,
            restore::purge_clean,
            apps::list_apps,
            apps::preview_uninstall,
            apps::start_uninstall,
            apps::app_installed,
            apps::left_behind,
            apps::preview_left_behind,
            finders::large_files,
            finders::old_files,
            finders::screenshots,
            finders::duplicates,
            finders::file_types,
            verify::inspect_library,
            verify::empty_folders,
            changes::recent_changes,
            memory::memory_status,
            memory::quit_application,
            memory::stop_application,
            memory::startup_items,
            memory::set_startup_enabled,
            memory::stop_startup_item,
            settings::get_settings,
            settings::protect_folder,
            settings::unprotect_folder,
            settings::set_force_without_asking,
            settings::set_keep_scan_history,
            settings::forget_scan_history,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        // Nothing to recover at this point: report and exit with a failure code.
        eprintln!("Spacerise failed to start: {err}");
        std::process::exit(1);
    }
}
