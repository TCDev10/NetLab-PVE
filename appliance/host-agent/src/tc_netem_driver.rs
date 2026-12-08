//! `tc netem` shaping for wired link degradation (delay/jitter/loss/rate).

use serde::{Deserialize, Serialize};

use crate::error::{HostError, HostResult};
use crate::exec::{format_cli_command, run_allow_failure, run_checked, validate_iface_name};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LinkDegradation {
    /// Latency in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f64>,
    /// Jitter in milliseconds (requires latency).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jitter_ms: Option<f64>,
    /// Packet loss percent (0–100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packet_loss_percent: Option<f64>,
    /// Bandwidth limit in Mbit/s (`tc netem rate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bandwidth_mbps: Option<f64>,
}

impl LinkDegradation {
    pub fn is_empty(&self) -> bool {
        self.latency_ms.is_none()
            && self.jitter_ms.is_none()
            && self.packet_loss_percent.is_none()
            && self.bandwidth_mbps.is_none()
    }

    pub fn validate(&self) -> HostResult<()> {
        if let Some(loss) = self.packet_loss_percent {
            if !(0.0..=100.0).contains(&loss) {
                return Err(HostError::InvalidArgument(format!(
                    "packet_loss_percent {loss} fuori range 0–100"
                )));
            }
        }
        if let Some(lat) = self.latency_ms {
            if lat < 0.0 {
                return Err(HostError::InvalidArgument(
                    "latency_ms non può essere negativo".into(),
                ));
            }
        }
        if let Some(j) = self.jitter_ms {
            if j < 0.0 {
                return Err(HostError::InvalidArgument(
                    "jitter_ms non può essere negativo".into(),
                ));
            }
            if self.latency_ms.is_none() {
                return Err(HostError::InvalidArgument(
                    "jitter_ms richiede latency_ms".into(),
                ));
            }
        }
        if let Some(bw) = self.bandwidth_mbps {
            if bw <= 0.0 {
                return Err(HostError::InvalidArgument(
                    "bandwidth_mbps deve essere > 0".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Build argv for `tc qdisc replace … netem …` (pure; unit-tested).
pub fn build_netem_argv(iface: &str, deg: &LinkDegradation) -> HostResult<Vec<String>> {
    validate_iface_name(iface)?;
    deg.validate()?;

    let mut args = vec![
        "qdisc".into(),
        "replace".into(),
        "dev".into(),
        iface.to_string(),
        "root".into(),
        "netem".into(),
    ];

    if let Some(lat) = deg.latency_ms {
        args.push("delay".into());
        args.push(format!("{lat}ms"));
        if let Some(jit) = deg.jitter_ms {
            args.push(format!("{jit}ms"));
        }
    }
    if let Some(loss) = deg.packet_loss_percent {
        args.push("loss".into());
        args.push(format!("{loss}%"));
    }
    if let Some(bw) = deg.bandwidth_mbps {
        args.push("rate".into());
        // tc accepts mbit
        args.push(format!("{bw}mbit"));
    }

    if args.len() == 6 {
        // only up to "netem" — no parameters means clear to passthrough via delete
        return Err(HostError::InvalidArgument(
            "degradation vuota: niente da applicare a netem".into(),
        ));
    }

    Ok(args)
}

pub fn format_netem_cli(iface: &str, deg: &LinkDegradation) -> HostResult<String> {
    let argv = build_netem_argv(iface, deg)?;
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    Ok(format_cli_command("tc", &refs))
}

pub fn apply_netem(iface: &str, deg: &LinkDegradation) -> HostResult<Vec<String>> {
    validate_iface_name(iface)?;
    if deg.is_empty() {
        return clear_netem(iface);
    }
    let argv = build_netem_argv(iface, deg)?;
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = run_checked("tc", &refs)?;
    Ok(vec![out.cli])
}

pub fn clear_netem(iface: &str) -> HostResult<Vec<String>> {
    validate_iface_name(iface)?;
    let args = ["qdisc", "del", "dev", iface, "root"];
    let out = run_allow_failure("tc", &args)?;
    Ok(vec![out.cli])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_full_netem_args() {
        let deg = LinkDegradation {
            latency_ms: Some(25.0),
            jitter_ms: Some(5.0),
            packet_loss_percent: Some(1.5),
            bandwidth_mbps: Some(100.0),
        };
        let argv = build_netem_argv("veth0", &deg).unwrap();
        assert_eq!(
            argv,
            vec![
                "qdisc", "replace", "dev", "veth0", "root", "netem", "delay", "25ms", "5ms",
                "loss", "1.5%", "rate", "100mbit",
            ]
        );
        let cli = format_netem_cli("veth0", &deg).unwrap();
        assert!(cli.starts_with("tc qdisc replace dev veth0 root netem"));
        assert!(cli.contains("delay 25ms 5ms"));
        assert!(cli.contains("loss 1.5%"));
        assert!(cli.contains("rate 100mbit"));
    }

    #[test]
    fn latency_only_and_bandwidth_only() {
        let lat = LinkDegradation {
            latency_ms: Some(10.0),
            ..Default::default()
        };
        let argv = build_netem_argv("vethA", &lat).unwrap();
        assert!(argv.contains(&"delay".into()));
        assert!(argv.contains(&"10ms".into()));
        assert!(!argv.iter().any(|a| a == "loss"));

        let bw = LinkDegradation {
            bandwidth_mbps: Some(10.0),
            ..Default::default()
        };
        let argv = build_netem_argv("vethB", &bw).unwrap();
        assert_eq!(argv[6], "rate");
        assert_eq!(argv[7], "10mbit");
    }

    #[test]
    fn rejects_bad_loss_and_jitter_without_latency() {
        let bad_loss = LinkDegradation {
            packet_loss_percent: Some(150.0),
            ..Default::default()
        };
        assert!(build_netem_argv("veth0", &bad_loss).is_err());

        let jit = LinkDegradation {
            jitter_ms: Some(1.0),
            ..Default::default()
        };
        assert!(build_netem_argv("veth0", &jit).is_err());
    }
}
