//! NetLab host agent — OVS wired links, tc netem, mac80211_hwsim + wmediumd.

pub mod api;
pub mod auth;
pub mod capture;
pub mod error;
pub mod exec;
pub mod hwsim_driver;
pub mod links;
pub mod lxc_reboot_watcher;
pub mod multiuser;
pub mod ovs_driver;
pub mod state;
pub mod tc_netem_driver;
pub mod veth_resolve;
pub mod vlan_pool;
pub mod wireless;
pub mod wmediumd_client;

pub use api::{app_state, router, AppState};
pub use auth::AuthState;
pub use error::{HostError, HostResult};
pub use hwsim_driver::{CreateRadioRequest, RadioInfo};
pub use state::{new_shared_state, NodeEndpoint, WiredLinkInfo, WiredLinkRequest};
pub use tc_netem_driver::LinkDegradation;
pub use vlan_pool::{VlanPool, VLAN_MAX, VLAN_MIN};
pub use wmediumd_client::{PositionUpdate, RfBand};
