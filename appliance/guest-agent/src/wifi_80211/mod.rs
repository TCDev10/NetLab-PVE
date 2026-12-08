//! Wi-Fi 6E / Wi-Fi 7 (802.11ax/be) driver for NetLab guest nodes.
//!
//! Supports Access Point mode (`hostapd` EHT/MLO/WPA3/OWE) and STA mode
//! (`iw` scan + `wpa_supplicant` SAE/MLO) with honest `RadioPending` when
//! mac80211 interfaces have not yet been injected by the Host Agent.

mod ap;
mod client;
mod hostapd;
mod iw_parse;
mod sys;
mod telemetry;
mod types;
mod validation;
mod wpa_supplicant;

pub use ap::{configure_access_point, ConfigureAccessPointResult};
pub use client::{
    connect_wireless, disconnect_wireless, scan_wireless_networks, ConnectWirelessResult,
};
pub use hostapd::{generate_hostapd_bundle, HostapdBundle};
pub use iw_parse::{parse_iw_link, parse_iw_scan, radio_pending_telemetry};
pub use sys::{RealWifiHost, WifiHost};
pub use telemetry::{collect_all_radios, collect_radio_telemetry};
pub use types::*;
pub use validation::{
    channel_to_freq_mhz, freq_to_channel, validate_6ghz_security, validate_access_point,
    validate_channel, validate_width,
};
pub use wpa_supplicant::generate_wpa_supplicant_conf;
