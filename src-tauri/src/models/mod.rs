//! Canonical topology and engine data model for NetLab PVE.
//!
//! Structures are serialized with `serde` for JSON (`.netlab.json`) and YAML
//! (`.netlab.yaml`) topology files, and mirrored by TypeScript types in `src/types/`.
//!
//! Public constructors and IPC-facing types are part of the stable surface even
//! when Prompt 1 runtime paths do not exercise every variant yet.
#![allow(dead_code, unused_imports)]

mod engine;
mod grading;
mod link;
mod node;
mod packet;
mod service;
mod topology;
mod wireless;

pub use engine::{EngineMode, EngineState, EngineStatus};
pub use grading::{GradingRule, GradingRuleType};
pub use link::{Link, LinkDegradation, LinkType};
pub use node::{Interface, MediaType, Node, NodeType, Position};
pub use packet::SimulationPacket;
pub use service::{ServiceConfig, ServiceType};
pub use topology::{Topology, TopologyMetadata};
pub use wireless::{
    MloLink, WirelessBand, WirelessParams, WirelessSecurity, WirelessStandard,
};
