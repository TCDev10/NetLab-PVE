//! mac80211_hwsim radio create/destroy and netns injection for LXC guests.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{HostError, HostResult};
use crate::exec::{
    format_cli_command, run_allow_failure, run_checked, validate_iface_name, validate_link_id,
};

static NEXT_STA_ID: AtomicU32 = AtomicU32::new(1);
static NEXT_PHY_IDX: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRadioRequest {
    pub node_id: String,
    pub vmid: u32,
    #[serde(default)]
    pub radio_index: u32,
    pub initial_x: f64,
    pub initial_y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioInfo {
    pub node_id: String,
    pub vmid: u32,
    pub radio_index: u32,
    pub phy: String,
    pub sta_id: u32,
    pub x: f64,
    pub y: f64,
    pub last_pid: Option<u32>,
    pub equivalent_cli_commands: Vec<String>,
}

/// Ensure regulatory domain IT so 6 GHz channels are usable.
pub fn ensure_regdomain_it() -> HostResult<Vec<String>> {
    let mut cmds = Vec::new();
    let set = run_checked("iw", &["reg", "set", "IT"])?;
    cmds.push(set.cli);

    let get = run_allow_failure("iw", &["reg", "get"])?;
    cmds.push(get.cli.clone());
    if crate::exec::is_dry_run() {
        return Ok(cmds);
    }
    let out = get.stdout.to_ascii_uppercase();
    if !out.contains("COUNTRY IT") && !out.contains("COUNTRY: IT") && !out.contains("IT:") {
        // Some iw versions print "country IT: DFS-..."
        if !get.stdout.contains("IT") {
            return Err(HostError::RegulatoryDomain(format!(
                "iw reg get non riporta IT: {}",
                get.stdout.trim()
            )));
        }
    }
    Ok(cmds)
}

fn ensure_hwsim_module() -> HostResult<Vec<String>> {
    let mut cmds = Vec::new();
    // radios=0 lets us create radios dynamically via hwsim_mgmt / HWSIM_CMD_CREATE_RADIO
    let modprobe = run_allow_failure("modprobe", &["mac80211_hwsim", "radios=0", "channels=2"])?;
    cmds.push(modprobe.cli);
    Ok(cmds)
}

/// Create a new hwsim phy with multi-band / MLO-capable channels (best-effort flags).
pub fn create_hwsim_radio(radio_index: u32) -> HostResult<(String, u32, Vec<String>)> {
    let mut cmds = ensure_hwsim_module()?;
    cmds.extend(ensure_regdomain_it()?);

    if crate::exec::is_dry_run() {
        let idx = NEXT_PHY_IDX.fetch_add(1, Ordering::SeqCst);
        let phy = format!("phy{idx}");
        let sta = NEXT_STA_ID.fetch_add(1, Ordering::SeqCst);
        cmds.push(format_cli_command(
            "hwsim_mgmt",
            &["create", &format!("radio_index={radio_index}"), "mlo=1"],
        ));
        return Ok((phy, sta, cmds));
    }

    // Prefer hwsim_mgmt if available.
    let create = run_allow_failure(
        "hwsim_mgmt",
        &[
            "create",
            "--p2p-device",
            "--use-chanctx",
            &format!("--name=netlab{radio_index}"),
        ],
    )?;
    cmds.push(create.cli.clone());

    let phy = if create.success {
        parse_phy_from_hwsim_output(&create.stdout)
            .or_else(newest_phy_name)
            .ok_or_else(|| HostError::Command("hwsim_mgmt create: phy non trovato".into()))?
    } else {
        // Fallback: detect a newly appeared phy after module reload attempt.
        let before = list_phy_names();
        let _ = run_allow_failure("modprobe", &["-r", "mac80211_hwsim"]);
        let _ = ensure_hwsim_module()?;
        let after = list_phy_names();
        after
            .into_iter()
            .find(|p| !before.contains(p))
            .or_else(newest_phy_name)
            .ok_or_else(|| {
                HostError::Command(
                    "impossibile creare radio mac80211_hwsim (hwsim_mgmt assente)".into(),
                )
            })?
    };

    validate_phy_name(&phy)?;
    let sta = NEXT_STA_ID.fetch_add(1, Ordering::SeqCst);
    Ok((phy, sta, cmds))
}

pub fn destroy_hwsim_radio(phy: &str) -> HostResult<Vec<String>> {
    validate_phy_name(phy)?;
    let mut cmds = Vec::new();
    if crate::exec::is_dry_run() {
        cmds.push(format_cli_command("hwsim_mgmt", &["destroy", phy]));
        return Ok(cmds);
    }
    let destroy = run_allow_failure("hwsim_mgmt", &["destroy", phy])?;
    cmds.push(destroy.cli);
    if !destroy.success {
        // Fallback: delete wlan interfaces belonging to phy then ignore.
        let _ = run_allow_failure("iw", &["dev", phy, "del"]);
    }
    Ok(cmds)
}

pub fn resolve_lxc_init_pid(vmid: u32) -> HostResult<u32> {
    if crate::exec::is_dry_run() {
        return Ok(1000 + vmid);
    }

    let out = run_allow_failure("lxc-info", &["-n", &vmid.to_string(), "-p", "-H"])?;
    if out.success {
        if let Ok(pid) = out.stdout.trim().parse::<u32>() {
            if pid > 1 {
                return Ok(pid);
            }
        }
    }

    let pct = run_allow_failure("pct", &["list"])?;
    let _ = pct;
    let path = format!("/run/lxc/{vmid}/init.scope");
    if Path::new(&path).is_file() {
        let s = std::fs::read_to_string(&path)?;
        if let Ok(pid) = s.trim().parse::<u32>() {
            return Ok(pid);
        }
    }

    Err(HostError::Command(format!(
        "PID init non trovato per LXC vmid={vmid}"
    )))
}

/// Move phy into container netns. Idempotent if already there.
pub fn inject_phy_into_netns(phy: &str, pid: u32) -> HostResult<Vec<String>> {
    validate_phy_name(phy)?;
    if pid <= 1 {
        return Err(HostError::InvalidArgument(
            "PID container non valido".into(),
        ));
    }

    let mut cmds = Vec::new();
    if phy_in_netns(phy, pid)? {
        cmds.push(format!(
            "# phy {phy} già nel netns pid={pid} — skip reinjection"
        ));
        return Ok(cmds);
    }

    let args = ["phy", phy, "set", "netns", &pid.to_string()];
    // Need owned string for pid
    let pid_s = pid.to_string();
    let out = run_checked("iw", &["phy", phy, "set", "netns", &pid_s])?;
    let _ = args;
    cmds.push(out.cli);
    Ok(cmds)
}

pub fn phy_in_root_namespace(phy: &str) -> HostResult<bool> {
    validate_phy_name(phy)?;
    if crate::exec::is_dry_run() {
        return Ok(false);
    }
    let out = run_allow_failure("iw", &["phy", phy, "info"])?;
    Ok(out.success)
}

pub fn phy_in_netns(phy: &str, pid: u32) -> HostResult<bool> {
    validate_phy_name(phy)?;
    if crate::exec::is_dry_run() {
        return Ok(false);
    }
    let pid_s = pid.to_string();
    let out = run_allow_failure(
        "nsenter",
        &["-t", &pid_s, "-n", "--", "iw", "phy", phy, "info"],
    )?;
    Ok(out.success)
}

pub fn create_and_inject(req: &CreateRadioRequest) -> HostResult<RadioInfo> {
    validate_link_id(&req.node_id)?;
    if req.vmid == 0 {
        return Err(HostError::InvalidArgument("vmid non valido".into()));
    }

    let (phy, sta_id, mut cmds) = create_hwsim_radio(req.radio_index)?;
    let pid = resolve_lxc_init_pid(req.vmid)?;
    cmds.extend(inject_phy_into_netns(&phy, pid)?);

    Ok(RadioInfo {
        node_id: req.node_id.clone(),
        vmid: req.vmid,
        radio_index: req.radio_index,
        phy,
        sta_id,
        x: req.initial_x,
        y: req.initial_y,
        last_pid: Some(pid),
        equivalent_cli_commands: cmds,
    })
}

fn validate_phy_name(phy: &str) -> HostResult<()> {
    if !phy.starts_with("phy") {
        return Err(HostError::InvalidArgument(format!(
            "nome phy non valido: {phy}"
        )));
    }
    validate_iface_name(phy)
}

fn parse_phy_from_hwsim_output(stdout: &str) -> Option<String> {
    for token in stdout.split_whitespace() {
        if token.starts_with("phy") {
            let name = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if name.starts_with("phy") {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn list_phy_names() -> Vec<String> {
    let out = run_allow_failure("iw", &["phy"]).ok();
    let Some(out) = out else {
        return vec![];
    };
    out.stdout
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix("Wiphy ")
                .map(|rest| format!("phy{}", rest.trim()))
        })
        .collect()
}

fn newest_phy_name() -> Option<String> {
    let mut phys = list_phy_names();
    phys.sort();
    phys.pop()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::set_dry_run;

    #[test]
    fn create_radio_dry_run_sets_regdomain_and_phy() {
        set_dry_run(true);
        let req = CreateRadioRequest {
            node_id: "ap-1".into(),
            vmid: 201,
            radio_index: 0,
            initial_x: 1.0,
            initial_y: 2.0,
        };
        let info = create_and_inject(&req).unwrap();
        assert!(info.phy.starts_with("phy"));
        assert!(info
            .equivalent_cli_commands
            .iter()
            .any(|c| c.contains("iw reg set IT")));
        assert!(info
            .equivalent_cli_commands
            .iter()
            .any(|c| c.contains("set netns")));
        set_dry_run(false);
    }
}
