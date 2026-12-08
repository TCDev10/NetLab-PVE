//! Daemon lifecycle helpers: config dirs, PID files, listen-port checks.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure};
use crate::services_manager::ServiceKind;

pub const SERVICES_ROOT: &str = "/etc/netlab/services";
pub const RUN_ROOT: &str = "/run/netlab/services";
pub const WEBROOT: &str = "/var/www/html";

static DRY_RUN: AtomicBool = AtomicBool::new(false);

#[allow(dead_code)]
pub fn set_dry_run(enabled: bool) {
    DRY_RUN.store(enabled, Ordering::SeqCst);
}

pub fn is_dry_run() -> bool {
    DRY_RUN.load(Ordering::SeqCst)
        || std::env::var("NETLAB_GUEST_DRY_RUN").ok().as_deref() == Some("1")
}

thread_local! {
    static LOCAL_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[allow(dead_code)]
pub fn set_test_root(path: Option<PathBuf>) {
    LOCAL_ROOT.with(|c| *c.borrow_mut() = path);
}

pub fn services_root() -> PathBuf {
    LOCAL_ROOT.with(|c| {
        c.borrow()
            .clone()
            .unwrap_or_else(|| PathBuf::from(SERVICES_ROOT))
    })
}

pub fn run_root() -> PathBuf {
    LOCAL_ROOT.with(|c| {
        if let Some(base) = c.borrow().as_ref() {
            base.join("run")
        } else {
            PathBuf::from(RUN_ROOT)
        }
    })
}

pub fn webroot_path() -> PathBuf {
    LOCAL_ROOT.with(|c| {
        if let Some(base) = c.borrow().as_ref() {
            base.join("www")
        } else {
            PathBuf::from(WEBROOT)
        }
    })
}

pub fn service_dir(kind: ServiceKind) -> PathBuf {
    services_root().join(kind.config_subdir())
}

pub fn ensure_service_dirs(kind: ServiceKind) -> AgentResult<PathBuf> {
    let dir = service_dir(kind);
    fs::create_dir_all(&dir)?;
    fs::create_dir_all(run_root())?;
    let marker = dir.join("configured");
    if !marker.exists() {
        fs::write(&marker, b"1")?;
    }
    Ok(dir)
}

pub fn write_config_file(
    kind: ServiceKind,
    filename: &str,
    contents: &str,
) -> AgentResult<PathBuf> {
    let dir = ensure_service_dirs(kind)?;
    let path = dir.join(filename);
    fs::write(&path, contents)?;
    Ok(path)
}

pub fn pid_path(kind: ServiceKind) -> PathBuf {
    run_root().join(format!("{}.pid", kind.as_str()))
}

pub fn read_pid(kind: ServiceKind) -> Option<u32> {
    let path = pid_path(kind);
    let s = fs::read_to_string(path).ok()?;
    s.trim().parse().ok()
}

pub fn write_pid(kind: ServiceKind, pid: u32) -> AgentResult<()> {
    fs::create_dir_all(run_root())?;
    fs::write(pid_path(kind), format!("{pid}\n"))?;
    Ok(())
}

pub fn clear_pid(kind: ServiceKind) {
    let _ = fs::remove_file(pid_path(kind));
}

pub fn pid_alive(pid: u32) -> bool {
    if is_dry_run() {
        return pid > 0;
    }
    Path::new(&format!("/proc/{pid}")).exists()
}

pub fn port_listening(port: u16) -> bool {
    if is_dry_run() {
        return true;
    }
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

fn dry_pid(kind: ServiceKind) -> u32 {
    42_000
        + match kind {
            ServiceKind::Dhcp => 1,
            ServiceKind::Dns => 2,
            ServiceKind::Ca => 3,
            ServiceKind::Http => 4,
            ServiceKind::Wireguard => 5,
            ServiceKind::Mqtt => 6,
            ServiceKind::Radius => 7,
            ServiceKind::Ntp => 8,
            ServiceKind::Syslog => 9,
            ServiceKind::SipPbx => 10,
            ServiceKind::Email => 11,
            ServiceKind::Ftp => 12,
            ServiceKind::Tftp => 13,
            ServiceKind::Netflow => 14,
        }
}

pub struct ServiceRuntime {
    pub kind: ServiceKind,
    #[allow(dead_code)]
    pub binary: &'static str,
    pub ports: Vec<u16>,
}

impl ServiceRuntime {
    pub fn for_kind(kind: ServiceKind) -> Self {
        match kind {
            ServiceKind::Dhcp => Self {
                kind,
                binary: "dnsmasq",
                ports: vec![67, 547],
            },
            ServiceKind::Dns => Self {
                kind,
                binary: "unbound",
                ports: vec![53, 853, 443],
            },
            ServiceKind::Ca => Self {
                kind,
                binary: "openssl",
                ports: vec![],
            },
            ServiceKind::Http => Self {
                kind,
                binary: "caddy",
                ports: vec![80, 443],
            },
            ServiceKind::Wireguard => Self {
                kind,
                binary: "wg",
                ports: vec![51820],
            },
            ServiceKind::Mqtt => Self {
                kind,
                binary: "mosquitto",
                ports: vec![1883],
            },
            ServiceKind::Radius => Self {
                kind,
                binary: "radiusd",
                ports: vec![1812, 1813],
            },
            ServiceKind::Ntp => Self {
                kind,
                binary: "chronyd",
                ports: vec![123],
            },
            ServiceKind::Syslog => Self {
                kind,
                binary: "rsyslogd",
                ports: vec![514],
            },
            ServiceKind::SipPbx => Self {
                kind,
                binary: "asterisk",
                ports: vec![5060],
            },
            ServiceKind::Email => Self {
                kind,
                binary: "python3",
                ports: vec![25, 110],
            },
            ServiceKind::Ftp => Self {
                kind,
                binary: "vsftpd",
                ports: vec![21],
            },
            ServiceKind::Tftp => Self {
                kind,
                binary: "dnsmasq",
                ports: vec![69],
            },
            ServiceKind::Netflow => Self {
                kind,
                binary: "softflowd",
                ports: vec![2055],
            },
        }
    }

    pub fn expected_ports(&self) -> Vec<u16> {
        self.ports.clone()
    }

    pub fn alive(&self) -> AgentResult<(bool, Option<u32>)> {
        if let Some(pid) = read_pid(self.kind) {
            if pid_alive(pid) {
                return Ok((true, Some(pid)));
            }
        }
        if self.kind == ServiceKind::Ca {
            let ca = service_dir(ServiceKind::Ca).join("ca.crt");
            return Ok((ca.exists(), None));
        }
        if self.kind == ServiceKind::Wireguard {
            if is_dry_run() {
                return Ok((read_pid(self.kind).is_some(), read_pid(self.kind)));
            }
            let out = run_argv_allow_failure("ip", &["link", "show", "wg0"])?;
            return Ok((out.success, read_pid(self.kind)));
        }
        if !is_dry_run() {
            for p in &self.ports {
                if port_listening(*p) {
                    return Ok((true, read_pid(self.kind)));
                }
            }
        }
        Ok((false, None))
    }
}

/// Start a daemon with argv; require PID file or listening port before success.
pub fn start_daemon(
    kind: ServiceKind,
    program: &str,
    args: &[&str],
    listen_port: Option<u16>,
) -> AgentResult<Vec<String>> {
    let mut cmds = Vec::new();
    ensure_service_dirs(kind)?;
    let cli = format_cli_command(program, args);
    cmds.push(cli);

    if is_dry_run() {
        write_pid(kind, dry_pid(kind))?;
        return Ok(cmds);
    }

    let _ = stop_daemon(kind);

    let out = run_argv(program, args)?;
    cmds.push(out.cli);
    if !out.success {
        return Err(AgentError::Command(format!(
            "avvio {program} fallito: {}",
            out.stderr.trim()
        )));
    }

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(50));
        if let Some(pid) = read_pid(kind) {
            if pid_alive(pid) {
                return Ok(cmds);
            }
        }
        if let Some(port) = listen_port {
            if port_listening(port) {
                return Ok(cmds);
            }
        }
        if let Ok(pg) = run_argv_allow_failure("pgrep", &["-x", program]) {
            if pg.success {
                if let Some(pid) = pg.stdout.lines().next().and_then(|l| l.trim().parse().ok()) {
                    write_pid(kind, pid)?;
                    return Ok(cmds);
                }
            }
        }
    }

    Err(AgentError::Command(format!(
        "{program} avviato ma PID/porta non verificabili (success=false)"
    )))
}

pub fn stop_daemon(kind: ServiceKind) -> AgentResult<Vec<String>> {
    let mut cmds = Vec::new();
    if let Some(pid) = read_pid(kind) {
        let pid_s = pid.to_string();
        let out = run_argv_allow_failure("kill", &[&pid_s])?;
        cmds.push(out.cli);
        if is_dry_run() {
            clear_pid(kind);
            return Ok(cmds);
        }
        thread::sleep(Duration::from_millis(100));
        let _ = run_argv_allow_failure("kill", &["-9", &pid_s]);
        cmds.push(format_cli_command("kill", &["-9", &pid_s]));
    }
    clear_pid(kind);
    Ok(cmds)
}
