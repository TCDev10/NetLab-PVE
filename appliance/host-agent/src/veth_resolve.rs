//! Resolve host-side veth for an LXC `(vmid, iface)` pair.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::error::{HostError, HostResult};
use crate::exec::{run_allow_failure, validate_iface_name};

/// Pluggable resolver so unit tests do not need a live Proxmox host.
pub trait VethResolver: Send + Sync {
    fn resolve(&self, vmid: u32, iface: &str) -> HostResult<String>;
    fn register(&self, vmid: u32, iface: &str, host_veth: &str) -> HostResult<()>;
}

/// Production resolver: registry file + ifalias + OVS external_ids + sysfs peer.
#[derive(Debug, Clone)]
pub struct HostVethResolver {
    map_dir: PathBuf,
    memory: Arc<Mutex<HashMap<(u32, String), String>>>,
}

impl HostVethResolver {
    pub fn new(map_dir: impl Into<PathBuf>) -> Self {
        Self {
            map_dir: map_dir.into(),
            memory: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn map_path(&self, vmid: u32, iface: &str) -> PathBuf {
        self.map_dir.join(format!("{vmid}")).join(iface)
    }
}

impl Default for HostVethResolver {
    fn default() -> Self {
        Self::new("/run/netlab/veth-map")
    }
}

impl VethResolver for HostVethResolver {
    fn resolve(&self, vmid: u32, iface: &str) -> HostResult<String> {
        validate_iface_name(iface)?;

        if let Some(v) = self
            .memory
            .lock()
            .map_err(|_| HostError::Message("veth map lock".into()))?
            .get(&(vmid, iface.to_string()))
        {
            return Ok(v.clone());
        }

        let path = self.map_path(vmid, iface);
        if path.is_file() {
            let name = std::fs::read_to_string(&path)?.trim().to_string();
            validate_iface_name(&name)?;
            return Ok(name);
        }

        if let Some(name) = find_by_ifalias(vmid, iface)? {
            return Ok(name);
        }

        if let Some(name) = find_by_ovs_external_ids(vmid, iface)? {
            return Ok(name);
        }

        if let Some(name) = find_by_netns_peer(vmid, iface)? {
            return Ok(name);
        }

        Err(HostError::VethNotFound(vmid, iface.to_string()))
    }

    fn register(&self, vmid: u32, iface: &str, host_veth: &str) -> HostResult<()> {
        validate_iface_name(iface)?;
        validate_iface_name(host_veth)?;
        self.memory
            .lock()
            .map_err(|_| HostError::Message("veth map lock".into()))?
            .insert((vmid, iface.to_string()), host_veth.to_string());

        let path = self.map_path(vmid, iface);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, format!("{host_veth}\n"))?;
        Ok(())
    }
}

fn find_by_ifalias(vmid: u32, iface: &str) -> HostResult<Option<String>> {
    let needle = format!("netlab:{vmid}:{iface}");
    let sys = Path::new("/sys/class/net");
    if !sys.exists() {
        return Ok(None);
    }
    for entry in std::fs::read_dir(sys)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let alias_path = entry.path().join("ifalias");
        if alias_path.is_file() {
            let alias = std::fs::read_to_string(alias_path).unwrap_or_default();
            if alias.trim() == needle {
                validate_iface_name(&name)?;
                return Ok(Some(name));
            }
        }
    }
    Ok(None)
}

fn find_by_ovs_external_ids(vmid: u32, iface: &str) -> HostResult<Option<String>> {
    let out = run_allow_failure(
        "ovs-vsctl",
        &[
            "--format=json",
            "--columns=name,external_ids",
            "list",
            "Interface",
        ],
    )?;
    if !out.success {
        return Ok(None);
    }
    let marker_vmid = format!("netlab-vmid={vmid}");
    let marker_iface = format!("netlab-iface={iface}");
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&out.stdout) {
        if let Some(data) = v.get("data").and_then(|d| d.as_array()) {
            for row in data {
                let name = row
                    .get(0)
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                let ext = row.get(1).map(|e| e.to_string()).unwrap_or_default();
                if ext.contains(&marker_vmid)
                    && ext.contains(&marker_iface)
                    && validate_iface_name(&name).is_ok()
                {
                    return Ok(Some(name));
                }
            }
        }
    }
    // Raw fallback search
    if out.stdout.contains(&marker_vmid) && out.stdout.contains(&marker_iface) {
        // cannot safely parse name — skip
    }
    Ok(None)
}

fn find_by_netns_peer(vmid: u32, iface: &str) -> HostResult<Option<String>> {
    // Proxmox LXC PID file conventions (best-effort).
    let candidates = [
        format!("/run/lxc/{vmid}/init.scope"),
        format!("/run/containerd/runc/moby/{vmid}/pid"),
    ];
    let mut pid: Option<u32> = None;
    for c in candidates {
        let p = Path::new(&c);
        if p.is_file() {
            if let Ok(s) = std::fs::read_to_string(p) {
                if let Ok(n) = s.trim().parse::<u32>() {
                    pid = Some(n);
                    break;
                }
            }
        }
    }
    // `pct list` / `lxc-info` fallback
    if pid.is_none() {
        let out = run_allow_failure("pct", &["list"])?;
        for line in out.stdout.lines() {
            let cols: Vec<_> = line.split_whitespace().collect();
            if cols.first().copied() == Some(&vmid.to_string()) {
                // status running — try lxc-info
                break;
            }
        }
        let out = run_allow_failure("lxc-info", &["-n", &vmid.to_string(), "-pH"])?;
        if out.success {
            if let Ok(n) = out.stdout.trim().parse::<u32>() {
                pid = Some(n);
            }
        }
    }

    let Some(pid) = pid else {
        return Ok(None);
    };

    // Inside netns: read ifindex of guest iface, then find host iface with iflink == that index.
    let out = run_allow_failure(
        "nsenter",
        &[
            "-t",
            &pid.to_string(),
            "-n",
            "--",
            "cat",
            &format!("/sys/class/net/{iface}/ifindex"),
        ],
    )?;
    if !out.success {
        return Ok(None);
    }
    let guest_ifindex = out.stdout.trim().to_string();
    if guest_ifindex.is_empty() {
        return Ok(None);
    }

    let sys = Path::new("/sys/class/net");
    if !sys.exists() {
        return Ok(None);
    }
    for entry in std::fs::read_dir(sys)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("veth") && !name.starts_with("fwpr") && !name.starts_with("tap") {
            continue;
        }
        let iflink = entry.path().join("iflink");
        if iflink.is_file() {
            let link = std::fs::read_to_string(iflink).unwrap_or_default();
            if link.trim() == guest_ifindex {
                validate_iface_name(&name)?;
                return Ok(Some(name));
            }
        }
    }
    Ok(None)
}

/// In-memory resolver for tests.
#[derive(Debug, Default)]
pub struct MapVethResolver {
    inner: Mutex<HashMap<(u32, String), String>>,
}

impl VethResolver for MapVethResolver {
    fn resolve(&self, vmid: u32, iface: &str) -> HostResult<String> {
        self.inner
            .lock()
            .map_err(|_| HostError::Message("lock".into()))?
            .get(&(vmid, iface.to_string()))
            .cloned()
            .ok_or_else(|| HostError::VethNotFound(vmid, iface.to_string()))
    }

    fn register(&self, vmid: u32, iface: &str, host_veth: &str) -> HostResult<()> {
        validate_iface_name(host_veth)?;
        self.inner
            .lock()
            .map_err(|_| HostError::Message("lock".into()))?
            .insert((vmid, iface.to_string()), host_veth.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_resolver_roundtrip() {
        let r = MapVethResolver::default();
        r.register(101, "eth0", "veth101a").unwrap();
        assert_eq!(r.resolve(101, "eth0").unwrap(), "veth101a");
        assert!(r.resolve(101, "eth1").is_err());
    }
}
