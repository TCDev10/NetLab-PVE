//! Async watcher that re-injects hwsim phys after LXC guest reboot (PID change).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex;

use crate::error::HostResult;
use crate::hwsim_driver::{
    inject_phy_into_netns, phy_in_netns, phy_in_root_namespace, resolve_lxc_init_pid,
};
use crate::state::SharedState;
use crate::wmediumd_client::{PositionUpdate, RfBand};

/// Per-node injection lock to avoid duplicate reinjections (race-free).
#[derive(Default)]
pub struct NodeInjectionLocks {
    inner: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl NodeInjectionLocks {
    pub async fn lock_for(&self, node_id: &str) -> Arc<Mutex<()>> {
        let mut guard = self.inner.lock().await;
        guard
            .entry(node_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatcherState {
    Healthy,
    PidChanged,
    PhyReturnedToRoot,
    Reinjecting,
    Reinjected,
    SkippedAlreadyInNetns,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatcherTransition {
    pub node_id: String,
    pub from_pid: Option<u32>,
    pub to_pid: Option<u32>,
    pub state: WatcherState,
}

/// Pure decision helper used by unit tests (no shell).
pub fn decide_reinject(
    last_pid: Option<u32>,
    current_pid: Option<u32>,
    phy_in_root: bool,
    phy_already_in_guest: bool,
) -> WatcherState {
    let Some(cur) = current_pid else {
        return WatcherState::Healthy;
    };
    if phy_already_in_guest {
        return WatcherState::SkippedAlreadyInNetns;
    }
    if phy_in_root {
        return WatcherState::PhyReturnedToRoot;
    }
    match last_pid {
        Some(prev) if prev != cur => WatcherState::PidChanged,
        _ => WatcherState::Healthy,
    }
}

pub async fn poll_once(
    state: &SharedState,
    locks: &NodeInjectionLocks,
) -> HostResult<Vec<WatcherTransition>> {
    let snapshot: Vec<(String, u32, String, Option<u32>, f64, f64)> = {
        let guard = state.lock().await;
        guard
            .radios
            .values()
            .map(|r| {
                (
                    r.node_id.clone(),
                    r.vmid,
                    r.phy.clone(),
                    r.last_pid,
                    r.x,
                    r.y,
                )
            })
            .collect()
    };

    let mut transitions = Vec::new();

    for (node_id, vmid, phy, last_pid, x, y) in snapshot {
        let current_pid = resolve_lxc_init_pid(vmid).ok();
        let in_root = phy_in_root_namespace(&phy).unwrap_or(false);
        let in_guest = match current_pid {
            Some(pid) => phy_in_netns(&phy, pid).unwrap_or(false),
            None => false,
        };

        let decision = decide_reinject(last_pid, current_pid, in_root, in_guest);
        if matches!(
            decision,
            WatcherState::Healthy | WatcherState::SkippedAlreadyInNetns
        ) {
            if decision == WatcherState::SkippedAlreadyInNetns {
                if let Some(pid) = current_pid {
                    let mut guard = state.lock().await;
                    if let Some(radio) = guard.radios.get_mut(&node_id) {
                        radio.last_pid = Some(pid);
                    }
                }
                transitions.push(WatcherTransition {
                    node_id,
                    from_pid: last_pid,
                    to_pid: current_pid,
                    state: decision,
                });
            }
            continue;
        }

        let node_lock = locks.lock_for(&node_id).await;
        let _inj = node_lock.lock().await;

        // Re-check under lock to avoid duplicate work.
        let current_pid = resolve_lxc_init_pid(vmid).ok();
        let Some(pid) = current_pid else {
            continue;
        };
        if phy_in_netns(&phy, pid).unwrap_or(false) {
            let mut guard = state.lock().await;
            if let Some(radio) = guard.radios.get_mut(&node_id) {
                radio.last_pid = Some(pid);
            }
            transitions.push(WatcherTransition {
                node_id,
                from_pid: last_pid,
                to_pid: Some(pid),
                state: WatcherState::SkippedAlreadyInNetns,
            });
            continue;
        }

        transitions.push(WatcherTransition {
            node_id: node_id.clone(),
            from_pid: last_pid,
            to_pid: Some(pid),
            state: WatcherState::Reinjecting,
        });

        match inject_phy_into_netns(&phy, pid) {
            Ok(cmds) => {
                let mut guard = state.lock().await;
                if let Some(radio) = guard.radios.get_mut(&node_id) {
                    radio.last_pid = Some(pid);
                    radio.equivalent_cli_commands.extend(cmds);
                }
                // Restore position on wmediumd after reinjection.
                let _ = guard.wmediumd.update_positions(
                    &[PositionUpdate {
                        node_id: node_id.clone(),
                        x,
                        y,
                    }],
                    RfBand::Band6,
                );
                transitions.push(WatcherTransition {
                    node_id,
                    from_pid: last_pid,
                    to_pid: Some(pid),
                    state: WatcherState::Reinjected,
                });
            }
            Err(e) => {
                tracing::warn!("reinjection fallita per {node_id}: {e}");
            }
        }
    }

    Ok(transitions)
}

/// Background task: poll LXC PIDs every 500 ms.
pub fn spawn_reboot_watcher(state: SharedState) -> tokio::task::JoinHandle<()> {
    let locks = Arc::new(NodeInjectionLocks::default());
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        loop {
            ticker.tick().await;
            if let Err(e) = poll_once(&state, &locks).await {
                tracing::debug!("lxc_reboot_watcher: {e}");
            }
        }
    })
}

/// Test helper exposing FSM without async runtime shelling.
pub fn fsm_scenarios() -> Vec<(WatcherState, WatcherState)> {
    vec![
        (
            decide_reinject(Some(10), Some(10), false, true),
            WatcherState::SkippedAlreadyInNetns,
        ),
        (
            decide_reinject(Some(10), Some(20), false, false),
            WatcherState::PidChanged,
        ),
        (
            decide_reinject(Some(10), Some(20), true, false),
            WatcherState::PhyReturnedToRoot,
        ),
        (
            decide_reinject(Some(10), Some(10), false, false),
            WatcherState::Healthy,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reboot_fsm_states() {
        for (got, expected) in fsm_scenarios() {
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn pid_change_without_root_phy_still_triggers() {
        assert_eq!(
            decide_reinject(Some(1), Some(2), false, false),
            WatcherState::PidChanged
        );
    }

    #[test]
    fn already_in_guest_wins_over_pid_change() {
        assert_eq!(
            decide_reinject(Some(1), Some(2), true, true),
            WatcherState::SkippedAlreadyInNetns
        );
    }
}
