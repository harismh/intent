//! Shared build/bootstrap verification for the reviewed upstream patch series.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}
fn relative(name: &str) -> Result<&Path> {
    let p = Path::new(name);
    if name.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("Invalid patch/source path".into());
    }
    Ok(p)
}
pub struct Stage(pub PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn copy_source(source: &Path, receipt: &Value) -> Result<Stage> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let stage = Stage(std::env::temp_dir().join(format!(
        "intent-allium-source-{}-{nonce}",
        std::process::id()
    )));
    fs::create_dir(&stage.0)?;
    for file in receipt["files"]
        .as_array()
        .ok_or("Missing source inventory")?
    {
        let p = relative(file["path"].as_str().ok_or("Invalid source path")?)?;
        fs::create_dir_all(stage.0.join(p).parent().unwrap())?;
        fs::copy(source.join(p), stage.0.join(p))?;
    }
    Ok(stage)
}
pub fn patches(root: &Path, receipt: &Value, lock: &Value) -> Result<Vec<PathBuf>> {
    let empty = serde_json::json!([]);
    let expected = lock.get("patches").unwrap_or(&empty);
    if &receipt["modifications"] != expected {
        return Err("Source modifications differ from locked patch series".into());
    }
    let mut paths = Vec::new();
    for patch in expected.as_array().ok_or("Patch series must be an array")? {
        let p = relative(patch["path"].as_str().ok_or("Missing patch path")?)?;
        if !p.starts_with("patches/allium-tools") {
            return Err("Patch must be under patches/allium-tools".into());
        }
        let full = root.join(p);
        if fs::symlink_metadata(&full)?.file_type().is_symlink() {
            return Err("Patch must not be a symlink".into());
        }
        if patch["sha256"].as_str() != Some(hash(&fs::read(&full)?).as_str()) {
            return Err(format!("Patch checksum mismatch: {}", p.display()).into());
        }
        if paths.contains(&full) {
            return Err("Duplicate patch".into());
        }
        paths.push(full);
    }
    Ok(paths)
}
pub fn apply(source: &Path, patches: &[PathBuf], reverse: bool) -> Result<()> {
    let order: Vec<_> = if reverse {
        patches.iter().rev().collect()
    } else {
        patches.iter().collect()
    };
    for patch in order {
        let mut cmd = Command::new("git");
        cmd.arg("apply").arg("--whitespace=error");
        if reverse {
            cmd.arg("--reverse");
        }
        let output = cmd.arg(patch).current_dir(source).output()?;
        if !output.status.success() {
            return Err(format!(
                "Patch application failed: {}: {}",
                patch.display(),
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
    }
    Ok(())
}
pub fn verify(root: &Path, source: &Path, receipt: &Value, lock: &Value) -> Result<()> {
    let patches = patches(root, receipt, lock)?;
    if patches.is_empty() {
        if receipt["files"]
            .as_array()
            .ok_or("Missing source inventory")?
            .iter()
            .any(|f| f.get("upstream_sha256").is_some())
        {
            return Err("Upstream differences require a locked patch".into());
        }
        return Ok(());
    }
    let original = copy_source(source, receipt)?;
    apply(&original.0, &patches, true)?;
    for file in receipt["files"].as_array().unwrap() {
        let p = relative(file["path"].as_str().ok_or("Invalid source path")?)?;
        let expected = file.get("upstream_sha256").unwrap_or(&file["sha256"]);
        if expected.as_str() != Some(hash(&fs::read(original.0.join(p))?).as_str()) {
            return Err(format!(
                "Patch does not reproduce pinned upstream source: {}",
                p.display()
            )
            .into());
        }
    }
    Ok(())
}
