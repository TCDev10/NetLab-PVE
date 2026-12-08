//! Activity packages (`.nlpka`) and automated grading against live guest state.

pub mod engine;
pub mod package;
pub mod password;
pub mod rules;
pub mod session;

pub use engine::{suggest_rules_from_topology, GradingEngine, NodeSnapshots};
pub use package::{
    load_activity_package, save_activity_package, ActivityMetadata, ActivityPackage, UiLockFlags,
};
pub use rules::{
    ActivityRule, ActivityRuleKind, ConnectivityMethod, EvaluationReport, RuleEvaluation,
};
pub use session::{ActivityMode, ActivitySession, ActivitySessionView};
