//! Native implementation of the Allium-driven intent harness.
pub mod allium;
pub mod catalog;
pub mod cli;
pub mod codex_host;
pub mod context_graph;
pub mod explorer;
pub mod frontend;
pub mod git_registry;
pub mod linked;
pub mod query;
pub mod registry;
pub mod retrieval;
pub mod review;
pub mod rpc;
pub mod service;
pub mod util;
pub mod verification;
pub mod work_execution;
pub mod workflow;
pub mod workspace;
pub use util::{IntentError, Result};

pub mod authority;
pub mod core;

pub mod context_cache;

mod target_runner;

mod dependencies;

mod execution_context;

pub mod authoring;
mod authoring_journey;
mod authoring_prepare;

pub mod traceability;

pub mod cli_presentation;
pub mod cli_runtime;
