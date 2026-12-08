//! Lab orchestrator: Proxmox LXC + host-agent + guest-agent coordination.

pub mod container_http_proxy;
pub mod custom_images;
pub mod ftth_manager;
pub mod guest_proxy_client;
pub mod host_agent_client;
pub mod iot_bridge;
pub mod lab_orchestrator;
pub mod lab_snapshots;
pub mod multiuser;
pub mod physical_manager;
pub mod proxmox_client;
pub mod pty_bridge;
pub mod runtime;
pub mod wlc_manager;

pub use custom_images::{
    import_oci_image, import_qemu_disk, list_custom_devices, remove_custom_device,
    CustomDeviceSpec, ImportOciRequest, ImportQemuRequest,
};

pub use container_http_proxy::{ContainerHttpFetchRequest, ContainerHttpFetchResponse};
pub use iot_bridge::{IotBridgeHandle, IOT_TELEMETRY_EVENT};
pub use lab_orchestrator::{LabOrchestrator, MAX_PARALLEL_PROVISION, NODE_STATUS_EVENT};
pub use lab_snapshots::{
    create_lab_snapshot, delete_lab_snapshot, list_lab_snapshots, load_lab_snapshot,
    CreateLabSnapshotRequest, LabSnapshot, LabSnapshotMeta,
};
pub use physical_manager::{
    ensure_default_physical, InstallModuleRequest, ModuleMutationResult, RemoveModuleRequest,
    MODULE_POWER_MSG,
};
pub use pty_bridge::{PtyBridge, TerminalSessionInfo, TERMINAL_CLOSED_EVENT};
pub use runtime::{
    ConnectNodesRequest, GuestActionRequest, NodeRuntimeStatus, NodeStatusEvent, RuntimeTopology,
    WirelessPositionUpdate,
};
pub use wlc_manager::{ApplyWlcConfigRequest, RegisterLapRequest, WlcSyncResult};
