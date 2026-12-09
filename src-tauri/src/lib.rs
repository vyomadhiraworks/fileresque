#![deny(clippy::all, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

mod commands;
mod disk_watch;
mod panic_log;

/// Run the Tauri application event loop.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to initialise. This is intentional and
/// unrecoverable — if the application cannot start, the process must exit.
/// The `expect` call is covered by the `// JUSTIFIED:` comment in the source.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Record any panic to a log file before the process unwinds (P5-T03).
    panic_log::install_hook();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::image::VolumeState::default())
        .manage(commands::scan::ScanState::new())
        .manage(commands::recovery::RecoveryState::new())
        .invoke_handler(tauri::generate_handler![
            commands::get_disks,
            commands::check_disk_access,
            commands::image::open_disk_image,
            commands::scan::start_scan,
            commands::scan::cancel_scan,
            commands::recovery::check_probability,
            commands::recovery::rate_files,
            commands::recovery::pick_destination_folder,
            commands::recovery::preflight_recovery,
            commands::recovery::recover_files,
            commands::recovery::cancel_recovery,
            commands::recovery::open_destination,
        ])
        .run(tauri::generate_context!())
        // JUSTIFIED: unrecoverable — Tauri runtime failure means the process cannot continue
        .expect("error while running tauri application");
}
