mod commands;
mod error;
mod models;
mod state;
mod storage;

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_engine_status,
            commands::create_empty_topology,
            commands::save_topology_file,
            commands::load_topology_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NetLab PVE");
}
