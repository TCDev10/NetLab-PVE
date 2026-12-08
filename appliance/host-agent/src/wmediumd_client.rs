//! wmediumd client: Log-Distance Path Loss attenuation + control socket protocol.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{HostError, HostResult};
use crate::exec::{format_cli_command, run_allow_failure};

/// Default control socket used by the NetLab wmediumd wrapper.
pub const DEFAULT_WMEDIUMD_SOCK: &str = "/run/netlab/wmediumd.sock";

/// RF band used when selecting path-loss parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RfBand {
    Band2_4,
    Band5,
    Band6,
}

impl RfBand {
    pub fn freq_mhz(self) -> f64 {
        match self {
            Self::Band2_4 => 2412.0,
            Self::Band5 => 5180.0,
            Self::Band6 => 5955.0,
        }
    }

    /// Environment path-loss exponent *n* (log-distance model).
    pub fn path_loss_exponent(self) -> f64 {
        match self {
            Self::Band2_4 => 2.2,
            Self::Band5 => 2.5,
            Self::Band6 => 2.8,
        }
    }
}

/// Free-space path loss at reference distance d0=1 m (Friis, dB).
pub fn free_space_pl0_db(freq_mhz: f64) -> f64 {
    // FSPL @ 1 m: 20·log10(f_MHz) − 27.55  (ITU / Friis calibrated)
    20.0 * freq_mhz.log10() - 27.55
}

/// Log-distance path loss: PL(d) = PL0(f) + 10·n·log10(d/d0), d0 = 1 m.
pub fn path_loss_db(distance_m: f64, band: RfBand) -> f64 {
    let d = distance_m.max(0.1);
    let d0 = 1.0;
    let pl0 = free_space_pl0_db(band.freq_mhz());
    let n = band.path_loss_exponent();
    pl0 + 10.0 * n * (d / d0).log10()
}

/// Estimated RSSI at the receiver (dBm).
pub fn rssi_dbm(tx_power_dbm: f64, distance_m: f64, band: RfBand) -> f64 {
    tx_power_dbm - path_loss_db(distance_m, band)
}

/// Euclidean distance between two map coordinates (lab units ≈ meters).
pub fn euclidean_distance(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = ax - bx;
    let dy = ay - by;
    (dx * dx + dy * dy).sqrt()
}

/// Attenuation matrix in dB (positive = loss). Diagonal is 0.
pub fn attenuation_matrix_db(positions: &[(String, f64, f64)], band: RfBand) -> Vec<Vec<f64>> {
    let n = positions.len();
    let mut m = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            let d = euclidean_distance(
                positions[i].1,
                positions[i].2,
                positions[j].1,
                positions[j].2,
            );
            m[i][j] = path_loss_db(d, band);
        }
    }
    m
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum WmediumdCommand {
    Register {
        node_id: String,
        sta_id: u32,
        x: f64,
        y: f64,
    },
    Unregister {
        node_id: String,
    },
    SetPositions {
        nodes: Vec<PositionUpdate>,
    },
    SetMatrix {
        /// Row-major attenuation (dB loss) aligned with registered sta order.
        gains_db: Vec<Vec<f64>>,
        band: RfBand,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionUpdate {
    pub node_id: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct WmediumdClient {
    sock_path: PathBuf,
    /// Ordered station ids for matrix alignment.
    pub registry: HashMap<String, WmediumdStation>,
}

#[derive(Debug, Clone)]
pub struct WmediumdStation {
    pub sta_id: u32,
    pub x: f64,
    pub y: f64,
}

impl WmediumdClient {
    pub fn new(sock_path: impl Into<PathBuf>) -> Self {
        Self {
            sock_path: sock_path.into(),
            registry: HashMap::new(),
        }
    }

    pub fn default_client() -> Self {
        Self::new(DEFAULT_WMEDIUMD_SOCK)
    }

    pub fn register_node(
        &mut self,
        node_id: &str,
        sta_id: u32,
        x: f64,
        y: f64,
    ) -> HostResult<Vec<String>> {
        self.registry
            .insert(node_id.to_string(), WmediumdStation { sta_id, x, y });
        let cmd = WmediumdCommand::Register {
            node_id: node_id.to_string(),
            sta_id,
            x,
            y,
        };
        self.send(&cmd)
    }

    pub fn unregister_node(&mut self, node_id: &str) -> HostResult<Vec<String>> {
        self.registry.remove(node_id);
        let cmd = WmediumdCommand::Unregister {
            node_id: node_id.to_string(),
        };
        self.send(&cmd)
    }

    pub fn update_positions(
        &mut self,
        updates: &[PositionUpdate],
        band: RfBand,
    ) -> HostResult<(Vec<String>, Vec<Vec<f64>>)> {
        for u in updates {
            if let Some(st) = self.registry.get_mut(&u.node_id) {
                st.x = u.x;
                st.y = u.y;
            }
        }
        let mut cmds = self.send(&WmediumdCommand::SetPositions {
            nodes: updates.to_vec(),
        })?;

        let mut ordered: Vec<(String, f64, f64)> = self
            .registry
            .iter()
            .map(|(id, st)| (id.clone(), st.x, st.y))
            .collect();
        ordered.sort_by_key(|(id, _, _)| id.clone());

        let matrix = attenuation_matrix_db(&ordered, band);
        let mut matrix_cmds = self.send(&WmediumdCommand::SetMatrix {
            gains_db: matrix.clone(),
            band,
        })?;
        cmds.append(&mut matrix_cmds);
        Ok((cmds, matrix))
    }

    fn send(&self, cmd: &WmediumdCommand) -> HostResult<Vec<String>> {
        let payload = serde_json::to_string(cmd)
            .map_err(|e| HostError::Message(format!("serialize wmediumd: {e}")))?;
        let cli = format!(
            "wmediumd-ctl send {}",
            format_cli_command("json", &[&payload])
        );

        if crate::exec::is_dry_run() {
            return Ok(vec![cli]);
        }

        if !self.sock_path.exists() {
            // Best-effort: also try invoking wmediumd CLI if socket missing.
            let _ = run_allow_failure("wmediumd-cli", &["--json", &payload]);
            return Ok(vec![cli]);
        }

        send_unix_datagram_or_stream(&self.sock_path, &payload)?;
        Ok(vec![cli])
    }
}

fn send_unix_datagram_or_stream(path: &Path, payload: &str) -> HostResult<()> {
    #[cfg(unix)]
    {
        use std::io::{Read, Write};
        use std::net::Shutdown;
        use std::os::unix::net::{UnixDatagram, UnixStream};
        // Prefer stream JSON-line protocol.
        match UnixStream::connect(path) {
            Ok(mut stream) => {
                stream.write_all(payload.as_bytes())?;
                stream.write_all(b"\n")?;
                let _ = stream.shutdown(Shutdown::Write);
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
                return Ok(());
            }
            Err(_) => {
                let sock = UnixDatagram::unbound()?;
                sock.send_to(payload.as_bytes(), path)?;
                return Ok(());
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (path, payload);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rssi_decreases_with_distance() {
        let near = rssi_dbm(20.0, 1.0, RfBand::Band2_4);
        let far = rssi_dbm(20.0, 50.0, RfBand::Band2_4);
        assert!(near > far, "near={near} far={far}");
    }

    #[test]
    fn band6_attenuates_more_than_band24_at_same_distance() {
        let d = 20.0;
        let pl24 = path_loss_db(d, RfBand::Band2_4);
        let pl6 = path_loss_db(d, RfBand::Band6);
        assert!(
            pl6 > pl24,
            "6 GHz path loss ({pl6}) should exceed 2.4 GHz ({pl24})"
        );
        let rssi24 = rssi_dbm(20.0, d, RfBand::Band2_4);
        let rssi6 = rssi_dbm(20.0, d, RfBand::Band6);
        assert!(rssi6 < rssi24);
    }

    #[test]
    fn matrix_symmetric_and_zero_diagonal() {
        let positions = vec![
            ("a".into(), 0.0, 0.0),
            ("b".into(), 10.0, 0.0),
            ("c".into(), 0.0, 10.0),
        ];
        let m = attenuation_matrix_db(&positions, RfBand::Band5);
        assert_eq!(m[0][0], 0.0);
        assert_eq!(m[1][1], 0.0);
        assert!((m[0][1] - m[1][0]).abs() < 1e-9);
        assert!(m[0][1] > 0.0);
    }
}
