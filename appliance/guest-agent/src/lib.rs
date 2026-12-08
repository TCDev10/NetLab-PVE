//! NetLab guest micro-agent library.
//!
//! - UDS HTTP API, live `GET /state` / `GET /tables`
//! - `netlink_ip`, `firewall_nft`, `perimeter_firewall`, `switch_vlan`, `l2_switching`, `frr_vtysh`
//! - optional `wifi_80211`

pub mod actions;
pub mod api;
pub mod cellular_modem;
pub mod desktop_cmd;
pub mod error;
pub mod exec;
pub mod firewall_nft;
pub mod frr_vtysh;
pub mod http_fetch;
pub mod l2_switching;
pub mod live_state;
pub mod mqtt_worker;
pub mod netlink_ip;
pub mod perimeter_firewall;
pub mod services_manager;
pub mod snmp_agent;
pub mod state;
pub mod switch_vlan;
pub mod voip_sip;
pub mod wifi_80211;

pub use actions::{dispatch_action, GuestAction, GuestActionResult};
pub use error::{AgentError, AgentResult, ErrorBody};
pub use firewall_nft::{FirewallRule, NftAction, NftChain, NftFamily};
pub use frr_vtysh::{collect_forwarding_tables, ForwardingTables};
pub use live_state::{collect_live_state, LiveGuestState};
pub use netlink_ip::{CidrAddress, DiagnosticKind};
pub use state::{ActionContext, AppState, GuestAgentMeta};
