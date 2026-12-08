//! Wireless LAN Controller → Lightweight AP synchronization.
//!
//! When a WLAN profile changes on the WLC (or a LAP is registered), the
//! orchestrator pushes a shared `hostapd` config with a common 802.11r
//! `mobility_domain` to every managed LAP so Fast BSS Transition works.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::models::{
    lap_wireless_from_wlan, mobility_domain_from_wlc_id, validate_mobility_domain, ManagedApEntry,
    Node, NodeType, WlanProfile, WlcControllerConfig, WlcProfile, WlcRole,
};
use crate::orchestrator::LabOrchestrator;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyWlcConfigRequest {
    pub wlc_node_id: String,
    pub config: WlcControllerConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterLapRequest {
    pub wlc_node_id: String,
    pub lap_node_id: String,
    #[serde(default = "default_group")]
    pub ap_group: String,
    #[serde(default)]
    pub channel_5: Option<u16>,
    #[serde(default)]
    pub channel_6: Option<u16>,
    #[serde(default)]
    pub tx_power_dbm: Option<f64>,
}

fn default_group() -> String {
    "default".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WlcSyncResult {
    pub wlc: Node,
    pub updated_laps: Vec<String>,
    pub mobility_domain: String,
    pub message: String,
    #[serde(default)]
    pub equivalent_cli: Vec<String>,
}

/// Build the guest `configure_access_point` payload for one LAP.
pub fn build_lap_access_point_action(
    wlan: &WlanProfile,
    ap: &ManagedApEntry,
    mobility_domain: &str,
    country_code: &str,
) -> AppResult<Value> {
    validate_mobility_domain(mobility_domain).map_err(AppError::Message)?;
    let wireless = lap_wireless_from_wlan(wlan, ap, mobility_domain);
    let iface = "wlan0";
    let mut mlo_links = Vec::new();
    for (idx, link) in wireless.mlo_links.iter().enumerate() {
        mlo_links.push(json!({
            "band": link.band,
            "channel": if link.band == crate::models::WirelessBand::Band5 && ap.channel_5 > 0 {
                ap.channel_5
            } else if link.band == crate::models::WirelessBand::Band6 && ap.channel_6 > 0 {
                ap.channel_6
            } else {
                link.channel
            },
            "widthMhz": link.width_mhz,
            "interface": format!("wlan{idx}"),
        }));
    }
    // Prefer named interfaces for MLO members.
    if wireless.mlo_enabled && mlo_links.len() >= 2 {
        if let Some(first) = mlo_links.get_mut(0) {
            first["interface"] = json!("wlan0");
        }
        if let Some(second) = mlo_links.get_mut(1) {
            second["interface"] = json!("wlan1");
        }
    }

    Ok(json!({
        "type": "configure_access_point",
        "interface": iface,
        "bridge": "br0",
        "ssid": wireless.ssid,
        "band": wireless.band,
        "channel": wireless.channel,
        "widthMhz": wireless.width_mhz,
        "standard": wireless.standard,
        "security": wireless.security,
        "passphrase": wlan.passphrase,
        "mloEnabled": wireless.mlo_enabled,
        "mloLinks": mlo_links,
        "countryCode": country_code,
        "txPowerDbm": ap.tx_power_dbm,
        "fastTransition": wlan.fast_transition,
        "mobilityDomain": mobility_domain,
        "ftOverDs": wlan.ft_over_ds,
        "vlanId": wlan.vlan_id,
        "nasIdentifier": ap.name,
    }))
}

/// Ensure every managed LAP of a WLC shares the same mobility domain string.
pub fn ensure_shared_mobility_domain(cfg: &mut WlcControllerConfig, wlc_id: &str) -> String {
    if validate_mobility_domain(&cfg.mobility_domain).is_err() || cfg.mobility_domain.is_empty() {
        cfg.mobility_domain = mobility_domain_from_wlc_id(wlc_id);
    }
    cfg.mobility_domain.clone()
}

impl LabOrchestrator {
    /// Persist WLC config and push radio profiles to all registered LAPs.
    pub async fn apply_wlc_config(&self, req: ApplyWlcConfigRequest) -> AppResult<WlcSyncResult> {
        let mut cfg = req.config;
        let domain = ensure_shared_mobility_domain(&mut cfg, &req.wlc_node_id);
        validate_mobility_domain(&domain).map_err(AppError::Message)?;

        let (wlc_name, managed) = {
            let mut rt = self.runtime.write().await;
            let rn = rt.nodes.get_mut(&req.wlc_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("WLC sconosciuto: {}", req.wlc_node_id))
            })?;
            if rn.node.node_type != NodeType::Wlc {
                return Err(AppError::Orchestrator(format!(
                    "nodo {} non è un WLC",
                    req.wlc_node_id
                )));
            }
            rn.node.wlc = Some(WlcProfile::controller(cfg.clone()));
            (rn.node.name.clone(), cfg.managed_aps.clone())
        };

        let primary = cfg
            .wlans
            .iter()
            .find(|w| w.enabled)
            .cloned()
            .or_else(|| cfg.wlans.first().cloned());

        let mut updated = Vec::new();
        let mut cli = Vec::new();
        cli.push(format!(
            "# WLC {wlc_name}: mobility_domain={domain} → {} LAP",
            managed.len()
        ));

        if let Some(wlan) = primary {
            for ap in &managed {
                let action = build_lap_access_point_action(&wlan, ap, &domain, "IT")?;
                // Best-effort push; mock / offline LAPs still update topology state.
                let _ = self.execute_guest_action(&ap.node_id, action.clone()).await;
                {
                    let mut rt = self.runtime.write().await;
                    if let Some(lap) = rt.nodes.get_mut(&ap.node_id) {
                        lap.node.wireless = Some(lap_wireless_from_wlan(&wlan, ap, &domain));
                        lap.node.wlc = Some(WlcProfile {
                            role: WlcRole::LightweightAp,
                            controller: None,
                            controller_id: Some(req.wlc_node_id.clone()),
                            controller_name: Some(wlc_name.clone()),
                            ap_group: Some(ap.ap_group.clone()),
                            management_ip: ap.management_ip.clone(),
                        });
                    }
                }
                updated.push(ap.node_id.clone());
                cli.push(format!(
                    "# hostapd mobility_domain={domain} ssid={} nas={} ch5={} ch6={}",
                    wlan.ssid, ap.name, ap.channel_5, ap.channel_6
                ));
            }
        }

        let wlc = {
            let rt = self.runtime.read().await;
            rt.nodes
                .get(&req.wlc_node_id)
                .map(|n| n.node.clone())
                .ok_or_else(|| AppError::Orchestrator("WLC sparito".into()))?
        };

        Ok(WlcSyncResult {
            message: format!(
                "WLC sincronizzato — mobility_domain={domain}, {} WLAN, {} LAP aggiornati",
                cfg.wlans.len(),
                updated.len()
            ),
            wlc,
            updated_laps: updated,
            mobility_domain: domain,
            equivalent_cli: cli,
        })
    }

    /// Register a LAP under a WLC and immediately push the active WLAN profile.
    pub async fn register_lap(&self, req: RegisterLapRequest) -> AppResult<WlcSyncResult> {
        let cfg = {
            let rt = self.runtime.read().await;
            let wlc = rt.nodes.get(&req.wlc_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("WLC sconosciuto: {}", req.wlc_node_id))
            })?;
            if wlc.node.node_type != NodeType::Wlc {
                return Err(AppError::Orchestrator("nodo non è un WLC".into()));
            }
            let lap = rt.nodes.get(&req.lap_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("LAP sconosciuto: {}", req.lap_node_id))
            })?;
            if lap.node.node_type != NodeType::AccessPoint {
                return Err(AppError::Orchestrator(
                    "solo Access Point / LAP possono essere registrati sul WLC".into(),
                ));
            }
            let mut cfg = wlc
                .node
                .wlc
                .as_ref()
                .and_then(|p| p.controller.clone())
                .unwrap_or_else(|| WlcControllerConfig {
                    mobility_domain: mobility_domain_from_wlc_id(&req.wlc_node_id),
                    ..Default::default()
                });
            cfg.managed_aps.retain(|a| a.node_id != req.lap_node_id);
            let mgmt_ip = lap
                .node
                .interfaces
                .iter()
                .find(|i| i.name == "eth0")
                .and_then(|i| i.ipv4.clone());
            cfg.managed_aps.push(ManagedApEntry {
                node_id: req.lap_node_id.clone(),
                name: lap.node.name.clone(),
                management_ip: mgmt_ip,
                ap_group: req.ap_group.clone(),
                channel_5: req.channel_5.unwrap_or(36),
                channel_6: req.channel_6.unwrap_or(37),
                tx_power_dbm: req.tx_power_dbm.unwrap_or(20.0),
                client_count: 0,
                status: "UP".into(),
            });
            cfg
        };

        self.apply_wlc_config(ApplyWlcConfigRequest {
            wlc_node_id: req.wlc_node_id,
            config: cfg,
        })
        .await
    }

    /// Snapshot for the WLC management UI (dashboard counters).
    pub async fn wlc_dashboard(&self, wlc_node_id: &str) -> AppResult<Value> {
        let rt = self.runtime.read().await;
        let wlc = rt
            .nodes
            .get(wlc_node_id)
            .ok_or_else(|| AppError::Orchestrator(format!("WLC sconosciuto: {wlc_node_id}")))?;
        let cfg = wlc
            .node
            .wlc
            .as_ref()
            .and_then(|p| p.controller.clone())
            .unwrap_or_default();
        let clients: u32 = cfg.managed_aps.iter().map(|a| a.client_count).sum();
        let bands: Vec<&str> = cfg
            .wlans
            .iter()
            .filter(|w| w.enabled)
            .map(|w| match w.band {
                crate::models::WirelessBand::Band2_4 => "2.4 GHz",
                crate::models::WirelessBand::Band5 => "5 GHz",
                crate::models::WirelessBand::Band6 => "6 GHz",
            })
            .collect();
        Ok(json!({
            "wlcNodeId": wlc_node_id,
            "name": wlc.node.name,
            "mobilityDomain": cfg.mobility_domain,
            "apCount": cfg.managed_aps.len(),
            "clientCount": clients,
            "activeWlans": cfg.wlans.iter().filter(|w| w.enabled).count(),
            "bands": bands,
            "managedAps": cfg.managed_aps,
            "wlans": cfg.wlans,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MloLink, WirelessBand, WirelessSecurity, WirelessStandard};

    fn sample_wlan() -> WlanProfile {
        WlanProfile {
            id: "wlan-1".into(),
            name: "Corp-WiFi7".into(),
            ssid: "Corp-WiFi7".into(),
            vlan_id: Some(10),
            band: WirelessBand::Band6,
            width_mhz: 160,
            standard: WirelessStandard::Wifi7,
            security: WirelessSecurity::Wpa3Sae,
            passphrase: Some("corp-secret".into()),
            mlo_enabled: true,
            mlo_links: vec![
                MloLink {
                    band: WirelessBand::Band5,
                    channel: 36,
                    width_mhz: 80,
                },
                MloLink {
                    band: WirelessBand::Band6,
                    channel: 37,
                    width_mhz: 160,
                },
            ],
            fast_transition: true,
            ft_over_ds: true,
            enabled: true,
        }
    }

    #[test]
    fn multi_ap_actions_share_mobility_domain() {
        let domain = mobility_domain_from_wlc_id("wlc-main");
        let wlan = sample_wlan();
        let ap1 = ManagedApEntry {
            node_id: "lap-1".into(),
            name: "LAP-01".into(),
            management_ip: Some("192.168.1.11".into()),
            ap_group: "default".into(),
            channel_5: 36,
            channel_6: 37,
            tx_power_dbm: 20.0,
            client_count: 3,
            status: "UP".into(),
        };
        let ap2 = ManagedApEntry {
            node_id: "lap-2".into(),
            name: "LAP-02".into(),
            management_ip: Some("192.168.1.12".into()),
            ap_group: "default".into(),
            channel_5: 44,
            channel_6: 53,
            tx_power_dbm: 17.0,
            client_count: 1,
            status: "UP".into(),
        };
        let a1 = build_lap_access_point_action(&wlan, &ap1, &domain, "IT").unwrap();
        let a2 = build_lap_access_point_action(&wlan, &ap2, &domain, "IT").unwrap();
        assert_eq!(a1["mobilityDomain"], a2["mobilityDomain"]);
        assert_eq!(a1["mobilityDomain"], domain);
        assert_eq!(a1["ssid"], "Corp-WiFi7");
        assert_eq!(a1["fastTransition"], true);
        assert_eq!(a1["ftOverDs"], true);
        assert_eq!(a1["channel"], 37); // band6 primary → channel_6 of AP
        assert_eq!(a2["channel"], 53);
        assert_eq!(a1["nasIdentifier"], "LAP-01");
        assert_eq!(a2["nasIdentifier"], "LAP-02");
        assert_eq!(a1["vlanId"], 10);
    }

    #[test]
    fn ensure_shared_domain_fills_invalid() {
        let mut cfg = WlcControllerConfig {
            mobility_domain: "xx".into(),
            ..Default::default()
        };
        let d = ensure_shared_mobility_domain(&mut cfg, "wlc-x");
        assert_eq!(d.len(), 4);
        validate_mobility_domain(&d).unwrap();
    }
}
