//! Embedded / remote hypervisor supervisor for the NetLab appliance VM.

pub mod image_manager;
pub mod onboarding;
pub mod platform_probe;
pub mod qmp_client;
#[allow(clippy::module_inception)]
pub mod supervisor;

pub use image_manager::DownloadProgress;
pub use onboarding::{
    check_system_readiness, download_and_install_qemu, download_qemu_installer, mark_completed,
    mark_skipped, open_accel_instructions, run_onboarding_smoke, try_install_qemu, SmokeTestResult,
    SystemReadiness, QEMU_WIN64_SETUP_URL,
};
pub use platform_probe::PlatformProbe;
pub use supervisor::{
    progress_event_name, set_dry_run, state_event_name, EngineStateEvent, HypervisorSupervisor,
    SupervisorPhase,
};
