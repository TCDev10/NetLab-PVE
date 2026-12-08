use std::sync::Arc;

use crate::error::AgentResult;

use super::iw_parse::{enrich_from_station_dump, parse_iw_link, radio_pending_telemetry};
use super::sys::WifiHost;
use super::types::RadioTelemetry;

/// Collect live radio telemetry for GET /state.
pub fn collect_radio_telemetry(
    host: Arc<dyn WifiHost>,
    interface: &str,
) -> AgentResult<RadioTelemetry> {
    if !host.interface_exists(interface) {
        return Ok(radio_pending_telemetry(interface));
    }

    let link_out = host
        .run_iw(&["dev", interface, "link"])
        .unwrap_or_else(|_| "Not connected.".into());
    let mut telemetry = parse_iw_link(interface, &link_out)?;

    if let Ok(dump) = host.run_iw(&["dev", interface, "station", "dump"]) {
        enrich_from_station_dump(&mut telemetry, &dump);
    }

    Ok(telemetry)
}

pub fn collect_all_radios(
    host: Arc<dyn WifiHost>,
    interfaces: &[String],
) -> Vec<RadioTelemetry> {
    interfaces
        .iter()
        .filter_map(|iface| collect_radio_telemetry(Arc::clone(&host), iface).ok())
        .collect()
}
