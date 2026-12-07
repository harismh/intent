//! Workspace path containment, symlink-escape protection, and file SHA-256 helpers.

use intent_model::{Digest, IntentError, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Canonicalize the workspace root directory.
pub fn canonical_root(root: &Path) -> Result<PathBuf> {
    let canon = fs::canonicalize(root).map_err(|e| {
        IntentError::NotFound(format!(
            "Workspace root '{}' is not accessible: {}",
            root.display(),
            e
        ))
    })?;
    if !canon.is_dir() {
        return Err(IntentError::InvalidInput(format!(
            "Workspace root '{}' is not a directory",
            root.display()
        )));
    }
    Ok(canon)
}

/// Validate that `rel` is a clean relative path without `..`, prefixes, or root components.
pub fn validate_relative_path(rel: &str) -> Result<PathBuf> {
    if rel.trim().is_empty() || rel.contains('\0') {
        return Err(IntentError::InvalidInput(
            "Workspace path must not be empty or contain NUL".into(),
        ));
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(IntentError::InvalidInput(format!(
            "Path '{}' must be relative to workspace root",
            rel
        )));
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => clean.push(seg),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(IntentError::InvalidInput(format!(
                    "Path '{}' escapes workspace root",
                    rel
                )));
            }
        }
    }
    Ok(clean)
}

/// Verify no existing prefix of `root.join(clean)` is a symlink pointing outside `canon_root`.
fn check_no_symlink_escape(root: &Path, canon_root: &Path, clean: &Path) -> Result<PathBuf> {
    let mut current = root.to_path_buf();
    for comp in clean.components() {
        current.push(comp);
        if fs::symlink_metadata(&current).is_ok() {
            let resolved = fs::canonicalize(&current).map_err(|e| {
                IntentError::InvalidInput(format!(
                    "Path component '{}' could not be resolved: {}",
                    current.display(),
                    e
                ))
            })?;
            if !resolved.starts_with(canon_root) {
                return Err(IntentError::InvalidInput(format!(
                    "Path '{}' escapes workspace root via symlink",
                    clean.display()
                )));
            }
        }
    }
    Ok(current)
}

/// Resolve an existing directory inside `canon_root` without symlink escape.
pub fn resolve_existing_dir(root: &Path, canon_root: &Path, rel: &str) -> Result<PathBuf> {
    let clean = validate_relative_path(rel)?;
    if clean.as_os_str().is_empty() {
        return Ok(canon_root.to_path_buf());
    }
    let candidate = check_no_symlink_escape(root, canon_root, &clean)?;
    let canon = fs::canonicalize(&candidate).map_err(|e| {
        IntentError::NotFound(format!("Directory '{}' not found: {}", rel, e))
    })?;
    if !canon.starts_with(canon_root) {
        return Err(IntentError::InvalidInput(format!(
            "Directory '{}' escapes workspace root",
            rel
        )));
    }
    if !canon.is_dir() {
        return Err(IntentError::InvalidInput(format!(
            "Path '{}' is not a directory",
            rel
        )));
    }
    Ok(canon)
}

/// Resolve an existing regular file inside `canon_root` without symlink escape.
pub fn resolve_existing_file(root: &Path, canon_root: &Path, rel: &str) -> Result<PathBuf> {
    let clean = validate_relative_path(rel)?;
    if clean.as_os_str().is_empty() {
        return Err(IntentError::InvalidInput(
            "File path must not resolve to workspace root".into(),
        ));
    }
    let candidate = check_no_symlink_escape(root, canon_root, &clean)?;
    let canon = fs::canonicalize(&candidate).map_err(|e| {
        IntentError::NotFound(format!("File '{}' not found: {}", rel, e))
    })?;
    if !canon.starts_with(canon_root) {
        return Err(IntentError::InvalidInput(format!(
            "File '{}' escapes workspace root",
            rel
        )));
    }
    if !canon.is_file() {
        return Err(IntentError::InvalidInput(format!(
            "Path '{}' is not a regular file",
            rel
        )));
    }
    Ok(canon)
}

/// Resolve a file path that may or may not yet exist inside `canon_root` (e.g. a JUnit XML output).
pub fn resolve_contained_path(root: &Path, canon_root: &Path, rel: &str) -> Result<PathBuf> {
    let clean = validate_relative_path(rel)?;
    if clean.as_os_str().is_empty() {
        return Err(IntentError::InvalidInput(
            "File path must not resolve to workspace root".into(),
        ));
    }
    let mut current = root.to_path_buf();
    for comp in clean.components() {
        current.push(comp);
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                // Reject symlinks on potentially non-existent or output paths to prevent traversal.
                if let Ok(resolved) = fs::canonicalize(&current) {
                    if !resolved.starts_with(canon_root) {
                        return Err(IntentError::InvalidInput(format!(
                            "Path '{}' escapes workspace root via symlink",
                            rel
                        )));
                    }
                } else {
                    return Err(IntentError::InvalidInput(format!(
                        "Path '{}' uses an unresolvable symlink",
                        rel
                    )));
                }
            }
        }
    }
    // Also verify deepest existing ancestor resolves within canon_root.
    let mut probe = current.parent();
    while let Some(p) = probe {
        if p.exists() {
            let resolved = fs::canonicalize(p)?;
            if !resolved.starts_with(canon_root) {
                return Err(IntentError::InvalidInput(format!(
                    "Path '{}' escapes workspace root",
                    rel
                )));
            }
            break;
        }
        probe = p.parent();
    }
    Ok(current)
}

/// Compute SHA-256 digest of a regular file on disk.
pub fn hash_file(path: &Path) -> Result<Digest> {
    let bytes = fs::read(path)?;
    Ok(Digest::from_bytes(&bytes))
}
