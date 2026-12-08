//! In-memory activity session (teacher wizard / student mode).

use serde::{Deserialize, Serialize};

use crate::grading::package::{ActivityPackage, UiLockFlags};
use crate::grading::rules::EvaluationReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActivityMode {
    #[default]
    None,
    Teacher,
    Student,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivitySessionView {
    pub mode: ActivityMode,
    pub package: Option<ActivityPackage>,
    pub teacher_unlocked: bool,
    /// Unix ms when student mode started (for timer).
    pub started_at_unix_ms: Option<u64>,
    pub last_report: Option<EvaluationReport>,
    pub ui_locks: UiLockFlags,
}

#[derive(Debug, Default)]
pub struct ActivitySession {
    pub mode: ActivityMode,
    pub package: Option<ActivityPackage>,
    pub teacher_unlocked: bool,
    pub started_at_unix_ms: Option<u64>,
    pub last_report: Option<EvaluationReport>,
}

impl ActivitySession {
    pub fn view(&self) -> ActivitySessionView {
        let ui_locks = if self.mode == ActivityMode::Student && !self.teacher_unlocked {
            self.package
                .as_ref()
                .map(|p| p.ui_locks.clone())
                .unwrap_or_default()
        } else {
            UiLockFlags::default()
        };
        ActivitySessionView {
            mode: self.mode,
            package: self.package.clone(),
            teacher_unlocked: self.teacher_unlocked,
            started_at_unix_ms: self.started_at_unix_ms,
            last_report: self.last_report.clone(),
            ui_locks,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
