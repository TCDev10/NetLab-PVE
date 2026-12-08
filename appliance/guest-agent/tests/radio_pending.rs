//! Integration-style tests for RadioPending behaviour without real nl80211.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use netlab_guest_agent::wifi_80211::{
    collect_radio_telemetry, configure_access_point, AccessPointConfig, RadioPresence, WifiHost,
    WirelessBand, WirelessSecurity, WirelessStandard,
};
use netlab_guest_agent::AgentError;

#[derive(Default)]
struct FakeHost {
    interfaces: Mutex<Vec<String>>,
    files: Mutex<HashMap<PathBuf, String>>,
}

impl WifiHost for FakeHost {
    fn interface_exists(&self, iface: &str) -> bool {
        self.interfaces.lock().unwrap().iter().any(|i| i == iface)
    }

    fn run_iw(&self, _args: &[&str]) -> Result<String, AgentError> {
        Err(AgentError::Command(
            "iw non disponibile nel fake host".into(),
        ))
    }

    fn write_file(&self, path: &Path, contents: &str) -> Result<(), AgentError> {
        self.files
            .lock()
            .unwrap()
            .insert(path.to_path_buf(), contents.to_string());
        Ok(())
    }

    fn run_command(&self, program: &str, _args: &[&str]) -> Result<String, AgentError> {
        Err(AgentError::Command(format!("{program} non disponibile")))
    }
}

fn ap_config() -> AccessPointConfig {
    AccessPointConfig {
        interface: "wlan0".into(),
        bridge: Some("br-lan".into()),
        ssid: "PendingAP".into(),
        band: WirelessBand::Band6,
        channel: 37,
        width_mhz: 160,
        standard: WirelessStandard::Wifi7,
        security: WirelessSecurity::Wpa3Sae,
        passphrase: Some("pending-secret".into()),
        radius: None,
        mlo_enabled: false,
        mlo_links: vec![],
        country_code: "IT".into(),
        tx_power_dbm: 20.0,
        fast_transition: false,
        mobility_domain: None,
        ft_over_ds: true,
        vlan_id: None,
        nas_identifier: None,
    }
}

#[test]
fn configure_ap_returns_radio_pending_without_panic() {
    let host = Arc::new(FakeHost::default());
    let dir = tempfile::tempdir().expect("tempdir");
    let result = configure_access_point(host.clone(), &ap_config(), dir.path()).expect("ok");
    assert!(result.radio_pending);
    assert!(!result.applied);
    assert!(result.message.contains("RadioPending"));

    let files = host.files.lock().unwrap();
    assert!(files.values().any(|c| c.contains("ieee80211be=1")));
    assert!(files.values().any(|c| c.contains("sae_pwe=2")));
}

#[test]
fn telemetry_reports_radio_pending_when_iface_missing() {
    let host = Arc::new(FakeHost::default());
    let tel = collect_radio_telemetry(host, "wlan0").expect("telemetry");
    assert_eq!(tel.presence, RadioPresence::RadioPending);
    assert!(tel.message.unwrap().contains("non ancora presente"));
}
