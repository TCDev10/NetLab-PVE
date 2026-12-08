//! Wireless radio lifecycle orchestration (hwsim + wmediumd).

use crate::error::{HostError, HostResult};
use crate::exec::validate_link_id;
use crate::hwsim_driver::{create_and_inject, destroy_hwsim_radio, CreateRadioRequest, RadioInfo};
use crate::state::HostResourceState;
use crate::wmediumd_client::{PositionUpdate, RfBand};

pub fn create_radio(
    state: &mut HostResourceState,
    req: CreateRadioRequest,
) -> HostResult<RadioInfo> {
    validate_link_id(&req.node_id)?;
    if let Some(existing) = state.radios.get(&req.node_id) {
        // Idempotent: return existing registration.
        return Ok(existing.clone());
    }

    let mut info = create_and_inject(&req)?;
    let mut wcmds = state
        .wmediumd
        .register_node(&info.node_id, info.sta_id, info.x, info.y)?;
    info.equivalent_cli_commands.append(&mut wcmds);
    state.radios.insert(info.node_id.clone(), info.clone());
    Ok(info)
}

pub fn delete_radio(state: &mut HostResourceState, node_id: &str) -> HostResult<RadioInfo> {
    validate_link_id(node_id)?;
    let mut info = state
        .radios
        .remove(node_id)
        .ok_or_else(|| HostError::RadioNotFound(node_id.to_string()))?;

    let mut cmds = state.wmediumd.unregister_node(node_id)?;
    cmds.extend(destroy_hwsim_radio(&info.phy)?);
    info.equivalent_cli_commands = cmds;
    Ok(info)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionsResult {
    pub updated: usize,
    pub attenuation_matrix_db: Vec<Vec<f64>>,
    pub equivalent_cli_commands: Vec<String>,
}

pub fn update_positions(
    state: &mut HostResourceState,
    updates: Vec<PositionUpdate>,
    band: RfBand,
) -> HostResult<PositionsResult> {
    for u in &updates {
        validate_link_id(&u.node_id)?;
        if let Some(radio) = state.radios.get_mut(&u.node_id) {
            radio.x = u.x;
            radio.y = u.y;
        } else {
            return Err(HostError::RadioNotFound(u.node_id.clone()));
        }
    }
    let (cmds, matrix) = state.wmediumd.update_positions(&updates, band)?;
    Ok(PositionsResult {
        updated: updates.len(),
        attenuation_matrix_db: matrix,
        equivalent_cli_commands: cmds,
    })
}

pub fn cleanup_radios(state: &mut HostResourceState) -> HostResult<Vec<String>> {
    let ids: Vec<String> = state.radios.keys().cloned().collect();
    let mut cmds = Vec::new();
    for id in ids {
        match delete_radio(state, &id) {
            Ok(info) => cmds.extend(info.equivalent_cli_commands),
            Err(e) => tracing::warn!("cleanup radio {id}: {e}"),
        }
    }
    state.radios.clear();
    Ok(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::set_dry_run;
    use crate::hwsim_driver::CreateRadioRequest;
    use crate::wmediumd_client::{PositionUpdate, RfBand};

    #[test]
    fn create_update_positions_and_cleanup_dry_run() {
        set_dry_run(true);
        let mut state = HostResourceState::default();
        let info = create_radio(
            &mut state,
            CreateRadioRequest {
                node_id: "sta-1".into(),
                vmid: 110,
                radio_index: 0,
                initial_x: 0.0,
                initial_y: 0.0,
            },
        )
        .unwrap();
        assert_eq!(info.node_id, "sta-1");
        assert!(state.radios.contains_key("sta-1"));

        let _ = create_radio(
            &mut state,
            CreateRadioRequest {
                node_id: "ap-1".into(),
                vmid: 111,
                radio_index: 1,
                initial_x: 5.0,
                initial_y: 0.0,
            },
        )
        .unwrap();

        let pos = update_positions(
            &mut state,
            vec![
                PositionUpdate {
                    node_id: "sta-1".into(),
                    x: 0.0,
                    y: 0.0,
                },
                PositionUpdate {
                    node_id: "ap-1".into(),
                    x: 30.0,
                    y: 0.0,
                },
            ],
            RfBand::Band6,
        )
        .unwrap();
        assert_eq!(pos.updated, 2);
        assert!(pos.attenuation_matrix_db[0][1] > 0.0);

        let cmds = cleanup_radios(&mut state).unwrap();
        assert!(state.radios.is_empty());
        assert!(!cmds.is_empty());
        set_dry_run(false);
    }
}
