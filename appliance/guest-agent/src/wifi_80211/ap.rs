use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

use super::hostapd::{generate_hostapd_bundle, HostapdBundle};
use super::sys::WifiHost;
use super::types::AccessPointConfig;
use super::validation::validate_access_point;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureAccessPointResult {
    pub applied: bool,
    pub hostapd_path: String,
    pub uci_path: String,
    pub radio_pending: bool,
    pub message: String,
}

/// Apply AP configuration: validate RF, write hostapd.conf + UCI, optionally restart hostapd.
pub fn configure_access_point(
    host: Arc<dyn WifiHost>,
    config: &AccessPointConfig,
    runtime_dir: &Path,
) -> AgentResult<ConfigureAccessPointResult> {
    validate_access_point(config)?;

    if !host.interface_exists(&config.interface) {
        // Persist desired config anyway so Host Agent injection can pick it up later,
        // but report RadioPending without crashing the daemon.
        let bundle = generate_hostapd_bundle(config)?;
        let paths = write_bundle(host.as_ref(), &bundle, runtime_dir)?;
        return Ok(ConfigureAccessPointResult {
            applied: false,
            hostapd_path: paths.0,
            uci_path: paths.1,
            radio_pending: true,
            message: format!(
                "RadioPending: interfaccia '{}' assente — configurazione salvata in attesa dell'iniezione Host Agent",
                config.interface
            ),
        });
    }

    let bundle = generate_hostapd_bundle(config)?;
    let (hostapd_path, uci_path) = write_bundle(host.as_ref(), &bundle, runtime_dir)?;

    // Best-effort process control; failures become structured errors, never panics.
    let _ = host.run_command("killall", &["-q", "hostapd"]);
    match host.run_command("hostapd", &["-B", &hostapd_path]) {
        Ok(_) => Ok(ConfigureAccessPointResult {
            applied: true,
            hostapd_path,
            uci_path,
            radio_pending: false,
            message: "Access Point configurato e hostapd avviato".into(),
        }),
        Err(e) => {
            // Config files are still valid artifacts for OpenWrt procd / manual start.
            Err(AgentError::Command(format!(
                "hostapd non avviato ({e}); file scritti in {hostapd_path}"
            )))
        }
    }
}

fn write_bundle(
    host: &dyn WifiHost,
    bundle: &HostapdBundle,
    runtime_dir: &Path,
) -> AgentResult<(String, String)> {
    let hostapd_path = runtime_dir.join("hostapd-netlab.conf");
    let uci_path = runtime_dir.join("uci-wireless-netlab");
    host.write_file(&hostapd_path, &bundle.hostapd_conf)?;
    host.write_file(&uci_path, &bundle.uci_wireless)?;
    Ok((
        path_string(&hostapd_path),
        path_string(&uci_path),
    ))
}

fn path_string(path: &PathBuf) -> String {
    path.display().to_string()
}
