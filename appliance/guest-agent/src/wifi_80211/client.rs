use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

use super::iw_parse::{ensure_not_pending_error, parse_iw_scan};
use super::sys::WifiHost;
use super::types::{ScanNetwork, WirelessConnectRequest};
use super::wpa_supplicant::generate_wpa_supplicant_conf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectWirelessResult {
    pub connected: bool,
    pub radio_pending: bool,
    pub wpa_conf_path: String,
    pub message: String,
}

/// Run `iw dev <iface> scan` and return structured JSON-ready networks.
pub fn scan_wireless_networks(
    host: Arc<dyn WifiHost>,
    interface: &str,
) -> AgentResult<Vec<ScanNetwork>> {
    if !host.interface_exists(interface) {
        return Err(AgentError::RadioPending(interface.to_string()));
    }

    // Trigger a scan then dump cached results (works with mac80211_hwsim and real radios).
    let _ = host.run_iw(&["dev", interface, "scan", "trigger"]);
    let output = host.run_iw(&["dev", interface, "scan", "dump"]).or_else(|_| {
        host.run_iw(&["dev", interface, "scan"])
    })?;

    parse_iw_scan(&output)
}

pub fn connect_wireless(
    host: Arc<dyn WifiHost>,
    req: &WirelessConnectRequest,
    runtime_dir: &Path,
) -> AgentResult<ConnectWirelessResult> {
    let conf = generate_wpa_supplicant_conf(req)?;
    let conf_path = runtime_dir.join(format!("wpa_supplicant-{}.conf", req.interface));
    host.write_file(&conf_path, &conf)?;
    let conf_path_str = conf_path.display().to_string();

    if !host.interface_exists(&req.interface) {
        return Ok(ConnectWirelessResult {
            connected: false,
            radio_pending: true,
            wpa_conf_path: conf_path_str,
            message: format!(
                "RadioPending: interfaccia '{}' assente — profilo wpa_supplicant salvato",
                req.interface
            ),
        });
    }

    ensure_not_pending_error(&req.interface, false)?;

    let _ = host.run_command("killall", &["-q", "wpa_supplicant"]);
    host.run_command(
        "wpa_supplicant",
        &["-B", "-i", &req.interface, "-c", &conf_path_str],
    )?;

    Ok(ConnectWirelessResult {
        connected: true,
        radio_pending: false,
        wpa_conf_path: conf_path_str,
        message: format!("Associazione avviata verso SSID '{}'", req.ssid),
    })
}

pub fn disconnect_wireless(
    host: Arc<dyn WifiHost>,
    interface: &str,
) -> AgentResult<()> {
    if !host.interface_exists(interface) {
        return Err(AgentError::RadioPending(interface.to_string()));
    }

    // Prefer graceful disconnect via wpa_cli when available.
    match host.run_command("wpa_cli", &["-i", interface, "disconnect"]) {
        Ok(_) => Ok(()),
        Err(_) => {
            let _ = host.run_command("killall", &["-q", "wpa_supplicant"]);
            let _ = host.run_iw(&["dev", interface, "disconnect"]);
            Ok(())
        }
    }
}
