use intent_jcs::Digest;
use intent_model::{AlliumSnapshot, Result, ToolchainProvenance, WorkspaceConfig};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Computes the content-addressed snapshot cache key for the workspace inputs.
pub fn cache_key(
    provenance: &ToolchainProvenance,
    config: &WorkspaceConfig,
    file_sha256_map: &BTreeMap<String, Digest>,
    unlinked_spec_files: &[String],
) -> Result<Digest> {
    Ok(intent_jcs::digest_of(&(
        provenance,
        &config.namespace,
        &config.specs,
        &config.aliases,
        file_sha256_map,
        unlinked_spec_files,
    ))?)
}

fn cache_file_path(root: &Path, key: &Digest) -> PathBuf {
    root.join(".intent")
        .join("cache")
        .join("allium")
        .join(format!("{}.json", key.as_str()))
}

/// Attempts to load a matching cached `AlliumSnapshot` from `.intent/cache/allium/<key>.json`.
pub fn try_load(
    root: &Path,
    key: &Digest,
    provenance: &ToolchainProvenance,
    file_sha256_map: &BTreeMap<String, Digest>,
) -> Option<AlliumSnapshot> {
    let path = cache_file_path(root, key);
    let bytes = fs::read(path).ok()?;
    let snapshot: AlliumSnapshot = serde_json::from_slice(&bytes).ok()?;
    if &snapshot.toolchain == provenance && &snapshot.files == file_sha256_map {
        Some(snapshot)
    } else {
        None
    }
}

/// Atomically writes `snapshot` to `.intent/cache/allium/<key>.json` on a best-effort basis.
pub fn write_best_effort(root: &Path, key: &Digest, snapshot: &AlliumSnapshot) {
    let target = cache_file_path(root, key);
    let Some(dir) = target.parent() else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(snapshot) else {
        return;
    };
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(
        "{}.json.tmp.{}.{}",
        key.as_str(),
        std::process::id(),
        seq
    ));
    if fs::write(&tmp, &bytes).is_ok() {
        let _ = fs::rename(&tmp, &target);
    }
    let _ = fs::remove_file(&tmp);
}
