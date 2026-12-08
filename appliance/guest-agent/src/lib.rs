//! NetLab guest micro-agent library.
//!
//! Core (this prompt): Unix Domain Socket HTTP API, live `GET /state`,
//! `netlink_ip` and `firewall_nft` drivers for IPv4/IPv6/DNS/routes/nftables.
//!
//! Optional: `wifi_80211` remains available for later prompts / AP templates.

pub mod actions;
pub mod api;
pub mod error;
pub mod exec;
pub mod firewall_nft;
pub mod live_state;
pub mod netlink_ip;
pub mod state;
pub mod wifi_80211;

pub use actions::{dispatch_action, GuestAction, GuestActionResult};
pub use error::{AgentError, AgentResult, ErrorBody};
pub use firewall_nft::{FirewallRule, NftAction, NftChain, NftFamily};
pub use live_state::{collect_live_state, LiveGuestState};
pub use netlink_ip::{CidrAddress, DiagnosticKind};
pub use state::{AppState, GuestAgentMeta};
