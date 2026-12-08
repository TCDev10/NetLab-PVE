//! Canonical topology and engine data model for NetLab PVE.
//!
//! Structures are serialized with `serde` for JSON (`.netlab.json`) and YAML
//! (`.netlab.yaml`) topology files, and mirrored by TypeScript types in `src/types/`.
//!
//! Public constructors and IPC-facing types are part of the stable surface even
//! when Prompt 1 runtime paths do not exercise every variant yet.
#![allow(dead_code, unused_imports)]

mod cellular;
mod engine;
mod ftth;
mod grading;
mod iot;
mod link;
mod multiuser;
mod node;
mod packet;
mod physical;
mod service;
mod topology;
mod voip;
mod wireless;
mod wlc;

pub use cellular::{CellTowerProfile, CellularTech, CentralOfficeProfile};
pub use engine::{EngineMode, EngineState, EngineStatus, EngineTarget};
pub use ftth::{FtthPonStandard, FtthProfile};
pub use grading::{GradingRule, GradingRuleType};
pub use iot::{DeviceAttributes, IotDeviceKind, IotProfile, IotTelemetryEvent};
pub use link::{Link, LinkDegradation, LinkType};
pub use multiuser::{MultiuserPeerConfig, MultiuserRole, MultiuserTunnelStatus};
pub use node::{Interface, MediaType, Node, NodeType, Position};
pub use packet::{LayerDirection, OsiLayer, PacketHop, SimulationPacket};
pub use physical::{
    default_cage_slots, default_chassis_slots, default_pcie_nic_slots, default_slots_for_node_type,
    module_for_interface, negotiate_link, HardwareModuleType, HardwareSlot, LinkNegotiation,
    NicModuleSpec, PhysicalMedium, PhysicalPlacement, SlotFormFactor,
};
pub use service::{ServiceConfig, ServiceType};
pub use topology::{Topology, TopologyMetadata};
pub use voip::IpPhoneProfile;
pub use wireless::{MloLink, WirelessBand, WirelessParams, WirelessSecurity, WirelessStandard};
pub use wlc::{
    lap_wireless_from_wlan, mobility_domain_from_wlc_id, validate_mobility_domain, ApGroup,
    ManagedApEntry, WlanProfile, WlcControllerConfig, WlcProfile, WlcRole,
};
