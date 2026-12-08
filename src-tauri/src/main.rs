// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--smoke-test-headless") {
        match netlab_pve_lib::run_smoke_test_headless() {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("[smoke] FAIL: {e}");
                std::process::exit(1);
            }
        }
    }
    netlab_pve_lib::run()
}
