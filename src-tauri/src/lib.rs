mod commands;
mod error;
pub mod grading;
pub mod models;
pub mod orchestrator;
pub mod simulation;
mod smoke_test;
mod state;
mod storage;
pub mod supervisor;

use state::AppState;
use tauri::{Manager, RunEvent};

/// Headless smoke path used by the `--smoke-test-headless` CLI flag.
pub use smoke_test::run_smoke_test_headless;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            // Engine / supervisor
            commands::get_engine_status,
            commands::create_empty_topology,
            commands::save_topology_file,
            commands::load_topology_file,
            commands::start_engine,
            commands::stop_engine,
            commands::import_appliance_image,
            commands::set_engine_target,
            commands::probe_platform,
            commands::check_system_readiness,
            commands::complete_onboarding,
            commands::skip_onboarding,
            commands::open_accel_instructions,
            commands::try_install_qemu,
            commands::download_and_install_qemu,
            commands::run_onboarding_smoke,
            commands::download_appliance_image,
            commands::list_custom_devices,
            commands::import_custom_qemu_device,
            commands::import_custom_oci_device,
            commands::remove_custom_device,
            // Lab orchestrator
            commands::add_node,
            commands::remove_node,
            commands::set_node_power,
            commands::connect_nodes,
            commands::disconnect_nodes,
            commands::update_link_degradation,
            commands::update_wireless_positions,
            commands::update_wireless_coordinates,
            commands::install_hardware_module,
            commands::remove_hardware_module,
            commands::ensure_physical_placement,
            commands::poll_iot_telemetry,
            commands::publish_iot_sensor,
            commands::apply_ftth_profile,
            commands::apply_wlc_config,
            commands::register_lap_to_wlc,
            commands::wlc_dashboard,
            commands::execute_guest_action,
            commands::fetch_guest_state,
            commands::fetch_node_tables,
            commands::fast_forward_time,
            commands::get_runtime_topology,
            commands::provision_topology,
            commands::container_http_fetch,
            // PTY / CLI terminal
            commands::open_node_terminal,
            commands::write_terminal_input,
            commands::resize_terminal,
            commands::close_terminal,
            // Simulation Mode
            commands::set_simulation_mode,
            commands::send_simple_pdu,
            commands::send_complex_pdu,
            commands::get_captured_packets,
            commands::ingest_capture_line,
            // Activity Wizard / Grading
            commands::capture_answer_network,
            commands::export_activity_package,
            commands::load_activity_package_cmd,
            commands::evaluate_current_activity,
            commands::unlock_activity_wizard,
            commands::get_activity_session,
            commands::set_activity_draft,
            commands::clear_activity_session,
            commands::get_effective_ui_locks,
            // YAML IaC + Multiuser
            commands::export_yaml_iac_file,
            commands::import_yaml_iac_file,
            commands::replace_lab_topology,
            commands::host_multiuser_session,
            commands::join_multiuser_session,
            commands::disconnect_multiuser_peer,
            commands::multiuser_peer_status,
            // Lab snapshots + builtin gallery
            commands::list_lab_snapshots,
            commands::create_lab_snapshot,
            commands::restore_lab_snapshot,
            commands::delete_lab_snapshot,
            commands::list_builtin_labs,
            commands::load_builtin_lab,
        ])
        .build(tauri::generate_context!())
        .expect("error while building NetLab PVE")
        .run(|app_handle, event| {
            if let RunEvent::ExitRequested { .. } = event {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.pty.close_all();
                    state.simulation.disable();
                    let host = std::sync::Arc::clone(&state.orchestrator.host);
                    tauri::async_runtime::spawn(async move {
                        let _ = host.stop_capture().await;
                    });
                    if let Ok(mut sup) = state.supervisor.lock() {
                        sup.on_exit_requested();
                    }
                }
            }
        });
}

#[cfg(test)]
mod integration_tests {
    use crate::models::EngineTarget;
    use crate::supervisor::{set_dry_run, HypervisorSupervisor, SupervisorPhase};
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn supervisor_integration_loadvm_invalidation_and_exit() {
        set_dry_run(true);
        let dir = tempdir().unwrap();
        let mut sup = HypervisorSupervisor::new(dir.path());

        let src = dir.path().join("appliance.qcow2");
        fs::write(&src, b"qcow-v1").unwrap();
        sup.import_appliance_image(&src).unwrap();

        let ev1 = sup.start().unwrap();
        assert_eq!(ev1.state, crate::models::EngineState::Ready);
        assert!(ev1.session_token_present);
        let token1 = sup.session_token.clone();
        sup.stop().unwrap();

        let ev2 = sup.start().unwrap();
        assert!(ev2.warm_boot || matches!(ev2.phase, SupervisorPhase::Ready));
        assert_ne!(sup.session_token, token1);
        assert_eq!(sup.session_token.as_ref().map(|t| t.len()), Some(64));
        sup.on_exit_requested();
        assert_eq!(sup.engine_state, crate::models::EngineState::NotInitialized);

        fs::write(&src, b"qcow-v2").unwrap();
        sup.import_appliance_image(&src).unwrap();
        let ev3 = sup.start().unwrap();
        assert!(!ev3.warm_boot);
        set_dry_run(false);
    }

    #[test]
    fn dual_engine_switch() {
        set_dry_run(true);
        let dir = tempdir().unwrap();
        let mut sup = HypervisorSupervisor::new(dir.path());
        let ev = sup
            .set_target(EngineTarget::RemoteProxmox {
                endpoint: "https://pve:8006".into(),
                node_name: "node1".into(),
                api_token_id: "id".into(),
                api_token_secret: "sec".into(),
                host_agent_port: 9090,
            })
            .unwrap();
        assert!(matches!(ev.target, EngineTarget::RemoteProxmox { .. }));
        let started = sup.start().unwrap();
        assert_eq!(started.phase, SupervisorPhase::RemoteConnected);
        set_dry_run(false);
    }
}
