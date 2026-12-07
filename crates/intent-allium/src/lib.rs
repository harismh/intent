//! In-process Allium compiler, cross-module analyzer, symbol-level DAG, and obligation planner.

#[allow(dead_code, clippy::too_many_arguments)]
mod test_plan {
    include!(concat!(env!("OUT_DIR"), "/test_plan.rs"));
}

mod cache;
mod cross_module;
mod dag;
mod discovery;
mod normalize;
#[cfg(test)]
mod tests;

use intent_model::{AlliumSnapshot, Digest, Result, ToolchainProvenance, WorkspaceConfig};
use std::path::Path;

/// Returns compile-time pinned Allium toolchain provenance embedded by `build.rs`.
pub fn toolchain_provenance() -> ToolchainProvenance {
    ToolchainProvenance {
        parser_version: env!("INTENT_ALLIUM_PARSER_VERSION").to_string(),
        parser_revision: env!("INTENT_ALLIUM_PARSER_REVISION").to_string(),
        lock_sha256: Digest::parse(env!("INTENT_ALLIUM_LOCK_SHA256"))
            .expect("valid INTENT_ALLIUM_LOCK_SHA256 from build.rs"),
        vendor_sha256: Digest::parse(env!("INTENT_ALLIUM_VENDOR_SHA256"))
            .expect("valid INTENT_ALLIUM_VENDOR_SHA256 from build.rs"),
    }
}

/// Discovers, parses, cross-module analyses, and builds the directional symbol DAG
/// and obligation plan for an Allium workspace.
pub fn analyze_workspace(root: &Path, config: &WorkspaceConfig) -> Result<AlliumSnapshot> {
    let provenance = toolchain_provenance();
    let discovery = discovery::discover_workspace(root, config)?;

    let cache_key = cache::cache_key(
        &provenance,
        config,
        &discovery.file_hashes,
        &discovery.unlinked_spec_files,
    )?;

    if let Some(cached) = cache::try_load(
        &discovery.canonical_root,
        &cache_key,
        &provenance,
        &discovery.file_hashes,
    ) {
        return Ok(cached);
    }

    let analyses = cross_module::run_cross_module_analysis(&discovery.files);
    let snapshot = dag::build_snapshot(provenance, config, &discovery, &analyses)?;

    cache::write_best_effort(&discovery.canonical_root, &cache_key, &snapshot);
    Ok(snapshot)
}
