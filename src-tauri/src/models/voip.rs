//! IP Phone + SIP PBX topology profiles.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpPhoneProfile {
    #[serde(default)]
    pub extension: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pbx_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pbx_address: Option<String>,
    #[serde(default = "default_voice_vlan")]
    pub voice_vlan: u16,
    #[serde(default = "default_data_vlan")]
    pub data_vlan: u16,
    #[serde(default)]
    pub registered: bool,
    #[serde(default = "default_idle")]
    pub call_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_extension: Option<String>,
}

fn default_voice_vlan() -> u16 {
    100
}
fn default_data_vlan() -> u16 {
    10
}
fn default_idle() -> String {
    "idle".into()
}

impl Default for IpPhoneProfile {
    fn default() -> Self {
        Self {
            extension: "1001".into(),
            display_name: None,
            pbx_node_id: None,
            pbx_address: None,
            voice_vlan: default_voice_vlan(),
            data_vlan: default_data_vlan(),
            registered: false,
            call_state: default_idle(),
            peer_extension: None,
        }
    }
}
