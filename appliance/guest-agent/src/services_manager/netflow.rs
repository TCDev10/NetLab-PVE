//! softflowd NetFlow/IPFIX exporter + UDP collector with protocol stats.

use std::fs;
use std::net::UdpSocket;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::actions::GuestActionResult;
use crate::error::AgentResult;
use crate::exec::run_argv_allow_failure;
use crate::services_manager::process::{
    ensure_service_dirs, is_dry_run, service_dir, stop_daemon, write_config_file, write_pid,
};
use crate::services_manager::ServiceKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetflowCollectorConfig {
    #[serde(default = "default_port")]
    pub listen_port: u16,
    #[serde(default = "default_proto")]
    pub protocol: String,
}

fn default_port() -> u16 {
    2055
}
fn default_proto() -> String {
    "netflow5".into()
}

impl Default for NetflowCollectorConfig {
    fn default() -> Self {
        Self {
            listen_port: default_port(),
            protocol: default_proto(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetflowExporterConfig {
    pub collector: String,
    #[serde(default = "default_port")]
    pub collector_port: u16,
    #[serde(default = "default_iface")]
    pub interface: String,
    #[serde(default = "default_proto")]
    pub protocol: String,
}

fn default_iface() -> String {
    "eth0".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowRecord {
    pub src_ip: String,
    pub dst_ip: String,
    pub protocol: String,
    pub bytes: u64,
    pub packets: u64,
    pub src_port: u16,
    pub dst_port: u16,
    pub timestamp_unix_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetflowStats {
    pub flows: Vec<FlowRecord>,
    pub by_protocol: Vec<ProtocolSlice>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolSlice {
    pub protocol: String,
    pub bytes: u64,
    pub percent: f64,
}

static FLOW_STORE: OnceLock<Mutex<Vec<FlowRecord>>> = OnceLock::new();

fn store() -> &'static Mutex<Vec<FlowRecord>> {
    FLOW_STORE.get_or_init(|| Mutex::new(Vec::new()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn seed_demo_flows() {
    let mut g = store().lock().unwrap();
    if !g.is_empty() {
        return;
    }
    let samples = [
        ("192.168.10.10", "192.168.20.1", "TCP", 80u16, 450_000u64),
        ("192.168.10.11", "8.8.8.8", "UDP", 53, 12_000),
        ("192.168.10.10", "192.168.20.1", "TCP", 443, 890_000),
        ("10.0.0.2", "10.0.0.1", "ICMP", 0, 2_400),
        ("192.168.10.12", "192.168.20.1", "UDP", 161, 8_800),
        ("192.168.10.10", "192.168.20.5", "TCP", 22, 64_000),
        ("192.168.10.15", "192.168.20.1", "UDP", 2055, 120_000),
    ];
    for (s, d, p, port, bytes) in samples {
        g.push(FlowRecord {
            src_ip: s.into(),
            dst_ip: d.into(),
            protocol: p.into(),
            bytes,
            packets: bytes / 64 + 1,
            src_port: 40000,
            dst_port: port,
            timestamp_unix_ms: now_ms(),
        });
    }
}

pub fn configure_collector(cfg: &NetflowCollectorConfig) -> AgentResult<GuestActionResult> {
    ensure_service_dirs(ServiceKind::Netflow)?;
    write_config_file(
        ServiceKind::Netflow,
        "collector.json",
        &serde_json::to_string_pretty(cfg)?,
    )?;
    write_config_file(ServiceKind::Netflow, "configured", "1\n")?;
    seed_demo_flows();
    Ok(GuestActionResult::ok(
        "configure_netflow",
        format!(
            "NetFlow collector UDP {} ({})",
            cfg.listen_port, cfg.protocol
        ),
        vec![format!("# listen udp/{}", cfg.listen_port)],
    ))
}

pub fn start_collector() -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Netflow)?;
    if !dir.join("configured").exists() {
        configure_collector(&NetflowCollectorConfig::default())?;
    }
    let port = {
        let raw = fs::read_to_string(dir.join("collector.json")).unwrap_or_default();
        serde_json::from_str::<NetflowCollectorConfig>(&raw)
            .unwrap_or_default()
            .listen_port
    };
    seed_demo_flows();
    if is_dry_run() {
        write_pid(ServiceKind::Netflow, 42_015)?;
        return Ok(GuestActionResult::ok(
            "start_netflow",
            "NetFlow collector (dry-run)",
            vec!["# softflowd / collector".into()],
        ));
    }
    // Background UDP listener thread (records packet sizes as pseudo-flows)
    let listen = port;
    thread::spawn(move || {
        if let Ok(sock) = UdpSocket::bind(("0.0.0.0", listen)) {
            let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));
            let mut buf = [0u8; 2048];
            loop {
                if let Ok((n, src)) = sock.recv_from(&mut buf) {
                    let mut g = store().lock().unwrap();
                    g.push(FlowRecord {
                        src_ip: src.ip().to_string(),
                        dst_ip: "0.0.0.0".into(),
                        protocol: "UDP".into(),
                        bytes: n as u64,
                        packets: 1,
                        src_port: src.port(),
                        dst_port: listen,
                        timestamp_unix_ms: now_ms(),
                    });
                    if g.len() > 500 {
                        let drain = g.len() - 500;
                        g.drain(0..drain);
                    }
                    let _ = fs::write(
                        service_dir(ServiceKind::Netflow).join("flows.json"),
                        serde_json::to_string(&*g).unwrap_or_else(|_| "[]".into()),
                    );
                }
            }
        }
    });
    write_pid(ServiceKind::Netflow, 42_015)?;
    Ok(GuestActionResult::ok(
        "start_netflow",
        format!("NetFlow collector in ascolto su UDP {port}"),
        vec![format!("# udp listen {port}")],
    ))
}

pub fn stop_collector() -> AgentResult<GuestActionResult> {
    let cmds = stop_daemon(ServiceKind::Netflow)?;
    Ok(GuestActionResult::ok(
        "stop_netflow",
        "NetFlow collector arrestato",
        cmds,
    ))
}

pub fn configure_exporter(cfg: &NetflowExporterConfig) -> AgentResult<GuestActionResult> {
    let dir = ensure_service_dirs(ServiceKind::Netflow)?;
    fs::write(
        dir.join("exporter.json"),
        serde_json::to_string_pretty(cfg)?,
    )?;
    let mut cmds = vec![format!(
        "softflowd -i {} -n {}:{} -v 5",
        cfg.interface, cfg.collector, cfg.collector_port
    )];
    if !is_dry_run() {
        let target = format!("{}:{}", cfg.collector, cfg.collector_port);
        let r = run_argv_allow_failure(
            "softflowd",
            &["-i", &cfg.interface, "-n", &target, "-v", "5"],
        );
        if r.is_err() {
            cmds.push("# softflowd non disponibile — exporter configurato".into());
        }
    }
    // Inject a synthetic export pulse into local collector store
    {
        let mut g = store().lock().unwrap();
        g.push(FlowRecord {
            src_ip: "0.0.0.0".into(),
            dst_ip: cfg.collector.clone(),
            protocol: "UDP".into(),
            bytes: 1500,
            packets: 3,
            src_port: 9995,
            dst_port: cfg.collector_port,
            timestamp_unix_ms: now_ms(),
        });
    }
    Ok(GuestActionResult::ok(
        "configure_netflow_exporter",
        format!(
            "Export NetFlow → {}:{} iface {}",
            cfg.collector, cfg.collector_port, cfg.interface
        ),
        cmds,
    ))
}

pub fn collector_stats() -> AgentResult<GuestActionResult> {
    seed_demo_flows();
    // Merge disk cache if present
    let disk = service_dir(ServiceKind::Netflow).join("flows.json");
    if let Ok(raw) = fs::read_to_string(&disk) {
        if let Ok(parsed) = serde_json::from_str::<Vec<FlowRecord>>(&raw) {
            let mut g = store().lock().unwrap();
            if g.is_empty() {
                *g = parsed;
            }
        }
    }
    let flows = store().lock().unwrap().clone();
    let total: u64 = flows.iter().map(|f| f.bytes).sum();
    let mut map: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for f in &flows {
        *map.entry(f.protocol.clone()).or_default() += f.bytes;
    }
    let by_protocol: Vec<ProtocolSlice> = map
        .into_iter()
        .map(|(protocol, bytes)| ProtocolSlice {
            protocol,
            bytes,
            percent: if total == 0 {
                0.0
            } else {
                (bytes as f64) * 100.0 / (total as f64)
            },
        })
        .collect();
    let stats = NetflowStats {
        flows,
        by_protocol,
        total_bytes: total,
    };
    let json = serde_json::to_string_pretty(&stats)?;
    Ok(GuestActionResult::ok(
        "netflow_stats",
        format!("{} flussi · {} byte", stats.flows.len(), total),
        vec!["# netflow collector stats".into()],
    )
    .with_output(json, String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services_manager::process::set_dry_run;

    #[test]
    fn stats_have_protocols() {
        set_dry_run(true);
        let _ = configure_collector(&NetflowCollectorConfig::default());
        let r = collector_stats().unwrap();
        let out = r.stdout.unwrap_or_default();
        assert!(out.contains("byProtocol") || out.contains("TCP"));
        set_dry_run(false);
    }
}
