//! Thin service wrapper — SIP PBX lives in `crate::voip_sip`.

use crate::actions::GuestActionResult;
use crate::error::AgentResult;
use crate::voip_sip::{self, SipPbxConfig};

pub fn configure(cfg: &SipPbxConfig) -> AgentResult<GuestActionResult> {
    voip_sip::configure_sip_pbx(cfg)
}

pub fn start() -> AgentResult<GuestActionResult> {
    voip_sip::start_sip_pbx()
}

pub fn stop() -> AgentResult<GuestActionResult> {
    voip_sip::stop_sip_pbx()
}
