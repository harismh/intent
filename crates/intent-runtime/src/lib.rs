//! Native test runners, three-boundary readiness gates, `.allium-loop` ingestion, and Git CAS adoption.

mod path_util;

pub mod gate;
pub mod git_adopt;
pub mod ingest;
pub mod runners;

pub use gate::{assess_workspace, build_test_baseline};
pub use git_adopt::{
    determine_adoption_kind, materialize_commit, publish_accepted, read_accepted, resolve_commit,
};
pub use ingest::{ingest_loop_artifacts, verify_workflow_lock};
pub use runners::{
    compute_runner_digest, execute_target, verify_external_claim, CapturedRun, ExternalClaimSpec,
};
