//! FTTH OLT/ONT pairing + GPON/XGS-PON bandwidth via tc netem.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::{FtthPonStandard, LinkDegradation, Node};
use crate::orchestrator::LabOrchestrator;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyFtthProfileRequest {
    pub olt_node_id: String,
    pub ont_node_id: String,
    pub link_id: String,
    pub standard: FtthPonStandard,
    #[serde(default)]
    pub ont_serial: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FtthApplyResult {
    pub olt: Node,
    pub ont: Node,
    pub message: String,
}

impl LabOrchestrator {
    /// Authenticate ONT serial against OLT and shape the optical link bandwidth.
    pub async fn apply_ftth_profile(
        &self,
        req: ApplyFtthProfileRequest,
    ) -> AppResult<FtthApplyResult> {
        if req.ont_serial.trim().is_empty() {
            return Err(AppError::Message(
                "Numero seriale ONT richiesto per l'autenticazione".into(),
            ));
        }

        let down = req.standard.downstream_mbps();
        let up = req.standard.upstream_mbps();
        // tc netem uses a single bandwidth; use downstream as the shaped rate.
        let deg = LinkDegradation {
            latency_ms: 1.0,
            jitter_ms: 0.2,
            packet_loss_percent: 0.0,
            bandwidth_mbps: Some(down as f64),
            corruption_percent: 0.0,
        };
        self.update_link_degradation(&req.link_id, deg).await?;

        let olt;
        let ont;
        {
            let mut rt = self.runtime.write().await;
            let olt_n = rt.nodes.get_mut(&req.olt_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("OLT sconosciuto: {}", req.olt_node_id))
            })?;
            let mut profile = olt_n.node.ftth.clone().unwrap_or_default();
            profile.standard = req.standard;
            profile.authenticated = true;
            profile.paired_peer_id = Some(req.ont_node_id.clone());
            profile.serial_number = format!("OLT-{}", req.olt_node_id);
            olt_n.node.ftth = Some(profile);
            olt = olt_n.node.clone();

            let ont_n = rt.nodes.get_mut(&req.ont_node_id).ok_or_else(|| {
                AppError::Orchestrator(format!("ONT sconosciuto: {}", req.ont_node_id))
            })?;
            let mut profile = ont_n.node.ftth.clone().unwrap_or_default();
            profile.standard = req.standard;
            profile.serial_number = req.ont_serial.trim().to_string();
            profile.authenticated = true;
            profile.paired_peer_id = Some(req.olt_node_id.clone());
            ont_n.node.ftth = Some(profile);
            ont = ont_n.node.clone();
        }

        Ok(FtthApplyResult {
            message: format!(
                "FTTH {} autenticato — shaping {}/{} Mbps su {}",
                req.standard.label(),
                down,
                up,
                req.link_id
            ),
            olt,
            ont,
        })
    }
}
