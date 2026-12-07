//! Non-mutating Git blob snapshotter and atomic `refs/heads/intent-accepted` CAS publisher.

use intent_model::{AcceptedBasis, AdoptionKind, Digest, IntentError, Result, SubjectId};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

const ZERO_OID: &str = "0000000000000000000000000000000000000000";

fn run_git(repo: &Path, args: &[&str], stdin_data: Option<&[u8]>) -> Result<std::process::Output> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).args(args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| IntentError::Git(format!("Failed to execute git: {}", e)))?;
    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(data)?;
        }
    }
    let output = child.wait_with_output()?;
    Ok(output)
}

fn validate_accepted_ref(repo: &Path, accepted_ref: &str) -> Result<()> {
    if !accepted_ref.starts_with("refs/heads/") {
        return Err(IntentError::InvalidInput(format!(
            "Accepted ref '{}' must start with 'refs/heads/'",
            accepted_ref
        )));
    }
    let out = run_git(repo, &["check-ref-format", accepted_ref], None)?;
    if !out.status.success() {
        return Err(IntentError::InvalidInput(format!(
            "Invalid Git ref name '{}'",
            accepted_ref
        )));
    }
    Ok(())
}

/// Resolve a Git revision to an exact commit object ID without mutating the working tree or index.
pub fn resolve_commit(repo: &Path, rev: &str) -> Result<String> {
    if rev.trim().is_empty() || rev.contains('\0') {
        return Err(IntentError::InvalidInput(
            "Git revision must not be empty".into(),
        ));
    }
    let target = format!("{}^{{commit}}", rev);
    let out = run_git(repo, &["rev-parse", "--verify", "--end-of-options", &target], None)?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(IntentError::Git(format!(
            "Failed to resolve commit '{}': {}",
            rev, stderr
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn validate_tree_entry_path(rel: &str) -> Result<PathBuf> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(IntentError::Git("Empty path in git tree".into()));
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(IntentError::Git(format!(
            "Absolute path '{}' in git tree",
            rel
        )));
    }
    let mut clean = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(IntentError::Git(format!(
                        "Forbidden '.git' component in tree path '{}'",
                        rel
                    )));
                }
                clean.push(seg);
            }
            Component::ParentDir | Component::CurDir | Component::RootDir | Component::Prefix(_) => {
                return Err(IntentError::Git(format!(
                    "Unsafe path component in git tree path '{}'",
                    rel
                )));
            }
        }
    }
    Ok(clean)
}

/// Materialize all regular blobs of `commit_oid` into an isolated `TempDir`,
/// rejecting symlinks (`120000`), submodules (`160000`), and unsafe paths,
/// leaving the user's working tree, branch, and `.git/index` completely untouched.
pub fn materialize_commit(repo: &Path, commit_oid: &str) -> Result<TempDir> {
    let oid = resolve_commit(repo, commit_oid)?;
    let out = run_git(repo, &["ls-tree", "-rz", &oid], None)?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(IntentError::Git(format!(
            "git ls-tree failed for '{}': {}",
            oid, stderr
        )));
    }

    let tmp = TempDir::new()?;
    for entry in out.stdout.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let Some(tab_pos) = entry.iter().position(|&b| b == b'\t') else {
            return Err(IntentError::Git("Malformed git ls-tree entry".into()));
        };
        let meta = std::str::from_utf8(&entry[..tab_pos])
            .map_err(|_| IntentError::Git("Non-UTF8 ls-tree metadata".into()))?;
        let rel_path = std::str::from_utf8(&entry[tab_pos + 1..])
            .map_err(|_| IntentError::Git("Non-UTF8 path in git tree".into()))?;

        let mut parts = meta.split_whitespace();
        let mode = parts
            .next()
            .ok_or_else(|| IntentError::Git("Missing mode in ls-tree".into()))?;
        let obj_type = parts
            .next()
            .ok_or_else(|| IntentError::Git("Missing object type in ls-tree".into()))?;
        let obj_oid = parts
            .next()
            .ok_or_else(|| IntentError::Git("Missing object oid in ls-tree".into()))?;

        if mode == "120000" {
            return Err(IntentError::InvalidInput(format!(
                "Symlink '{}' in commit '{}' is rejected for snapshot isolation",
                rel_path, oid
            )));
        }
        if mode == "160000" {
            return Err(IntentError::InvalidInput(format!(
                "Submodule '{}' in commit '{}' is rejected",
                rel_path, oid
            )));
        }
        if obj_type != "blob" || (mode != "100644" && mode != "100755") {
            return Err(IntentError::InvalidInput(format!(
                "Unsupported git tree entry '{}' ({} {})",
                rel_path, mode, obj_type
            )));
        }

        let clean_rel = validate_tree_entry_path(rel_path)?;
        let dest = tmp.path().join(&clean_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        let blob_out = run_git(repo, &["cat-file", "blob", obj_oid], None)?;
        if !blob_out.status.success() {
            let stderr = String::from_utf8_lossy(&blob_out.stderr).trim().to_string();
            return Err(IntentError::Git(format!(
                "git cat-file blob '{}' failed: {}",
                obj_oid, stderr
            )));
        }
        fs::write(&dest, &blob_out.stdout)?;

        #[cfg(unix)]
        if mode == "100755" {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dest, fs::Permissions::from_mode(0o755))?;
        }
    }

    Ok(tmp)
}

/// Read the currently adopted `AcceptedBasis` from `accepted_ref`, if the ref exists.
pub fn read_accepted(
    repo: &Path,
    accepted_ref: &str,
) -> Result<Option<(String, Digest, AcceptedBasis)>> {
    validate_accepted_ref(repo, accepted_ref)?;
    let target = format!("{}^{{commit}}", accepted_ref);
    let rev_out = run_git(
        repo,
        &["rev-parse", "--verify", "--quiet", "--end-of-options", &target],
        None,
    )?;
    if !rev_out.status.success() {
        return Ok(None);
    }
    let commit_oid = String::from_utf8_lossy(&rev_out.stdout).trim().to_string();
    let spec = format!("{}:intent-accepted.json", commit_oid);
    let show_out = run_git(repo, &["show", &spec], None)?;
    if !show_out.status.success() {
        let stderr = String::from_utf8_lossy(&show_out.stderr).trim().to_string();
        return Err(IntentError::Git(format!(
            "Failed to read '{}': {}",
            spec, stderr
        )));
    }
    let basis: AcceptedBasis = serde_json::from_slice(&show_out.stdout)?;
    let basis_digest = intent_jcs::digest_of(&basis)?;
    Ok(Some((commit_oid, basis_digest, basis)))
}

/// Classify an adoption as `Implementation` only when selections and subject closures are unchanged.
pub fn determine_adoption_kind(
    previous: Option<&AcceptedBasis>,
    new_selections: &BTreeMap<SubjectId, SubjectId>,
    new_closures: &BTreeMap<SubjectId, Digest>,
) -> AdoptionKind {
    match previous {
        Some(prev)
            if &prev.selections == new_selections && &prev.subject_closures == new_closures =>
        {
            AdoptionKind::Implementation
        }
        _ => AdoptionKind::Policy,
    }
}

/// Atomically publish an `AcceptedBasis` commit onto `accepted_ref` via Git plumbing CAS,
/// without touching `HEAD` or `.git/index`.
pub fn publish_accepted(
    repo: &Path,
    accepted_ref: &str,
    expected_ref_oid: Option<&str>,
    basis: &AcceptedBasis,
) -> Result<(String, Digest)> {
    validate_accepted_ref(repo, accepted_ref)?;

    let canonical_bytes = intent_jcs::canonical_bytes(basis)?;
    let basis_digest = Digest::from_bytes(&canonical_bytes);

    let hash_out = run_git(repo, &["hash-object", "-w", "--stdin"], Some(&canonical_bytes))?;
    if !hash_out.status.success() {
        let stderr = String::from_utf8_lossy(&hash_out.stderr).trim().to_string();
        return Err(IntentError::Git(format!("git hash-object failed: {}", stderr)));
    }
    let blob_oid = String::from_utf8_lossy(&hash_out.stdout).trim().to_string();

    let tree_entry = format!("100644 blob {}\tintent-accepted.json\n", blob_oid);
    let tree_out = run_git(repo, &["mktree"], Some(tree_entry.as_bytes()))?;
    if !tree_out.status.success() {
        let stderr = String::from_utf8_lossy(&tree_out.stderr).trim().to_string();
        return Err(IntentError::Git(format!("git mktree failed: {}", stderr)));
    }
    let tree_oid = String::from_utf8_lossy(&tree_out.stdout).trim().to_string();

    let commit_msg = format!("Adopt intent revision {}", basis.revision);
    let mut commit_cmd = Command::new("git");
    commit_cmd.arg("-C").arg(repo).arg("commit-tree").arg(&tree_oid);
    if let Some(parent) = expected_ref_oid {
        commit_cmd.arg("-p").arg(parent);
    }
    commit_cmd.arg("-m").arg(&commit_msg);
    commit_cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());

    // Ensure clean test repos without global user.name/email still allow plumbing commit-tree.
    let has_name = run_git(repo, &["config", "--get", "user.name"], None)
        .is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
    let has_email = run_git(repo, &["config", "--get", "user.email"], None)
        .is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
    if !has_name {
        commit_cmd
            .env("GIT_AUTHOR_NAME", &basis.adopted_by.id)
            .env("GIT_COMMITTER_NAME", &basis.adopted_by.id);
    }
    if !has_email {
        let email = format!("{}@intent.local", basis.adopted_by.id);
        commit_cmd
            .env("GIT_AUTHOR_EMAIL", &email)
            .env("GIT_COMMITTER_EMAIL", &email);
    }

    let commit_out = commit_cmd.output()?;
    if !commit_out.status.success() {
        let stderr = String::from_utf8_lossy(&commit_out.stderr).trim().to_string();
        return Err(IntentError::Git(format!("git commit-tree failed: {}", stderr)));
    }
    let new_commit_oid = String::from_utf8_lossy(&commit_out.stdout).trim().to_string();

    let expected_arg = expected_ref_oid.unwrap_or(ZERO_OID);
    let update_out = run_git(
        repo,
        &["update-ref", accepted_ref, &new_commit_oid, expected_arg],
        None,
    )?;
    if !update_out.status.success() {
        let stderr = String::from_utf8_lossy(&update_out.stderr).trim().to_string();
        return Err(IntentError::Conflict(format!(
            "Compare-and-swap update failed on '{}' (expected {}): {}",
            accepted_ref, expected_arg, stderr
        )));
    }

    Ok((new_commit_oid, basis_digest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use intent_model::{Contributor, ContributorKind, TargetId};

    fn contributor(id: &str) -> Contributor {
        Contributor {
            id: id.into(),
            kind: ContributorKind::Human,
        }
    }

    fn sample_basis(rev: u64, sel_val: &str, closure_seed: &[u8]) -> AcceptedBasis {
        let mut selections = BTreeMap::new();
        selections.insert(
            SubjectId::new("billing.intent").unwrap(),
            SubjectId::new(sel_val).unwrap(),
        );
        let mut closures = BTreeMap::new();
        closures.insert(
            SubjectId::new(sel_val).unwrap(),
            Digest::from_bytes(closure_seed),
        );
        AcceptedBasis {
            schema: "intent-accepted/2".into(),
            revision: rev,
            parent_basis: None,
            source_commit: "0123456789abcdef0123456789abcdef01234567".into(),
            kind: AdoptionKind::Policy,
            selections,
            subject_closures: closures,
            targets: vec![TargetId::new("python").unwrap()],
            store_head: Digest::from_bytes(b"store"),
            loop_receipt: None,
            reason: "Adopt".into(),
            adopted_by: contributor("alice"),
            adopted_at: "2026-11-29T00:00:00Z".into(),
        }
    }

    fn init_git_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        dir
    }

    #[test]
    fn materialize_commit_is_non_mutating_and_rejects_symlinks() {
        let dir = init_git_repo();
        fs::write(dir.path().join("a.txt"), "committed-v1\n").unwrap();
        fs::write(dir.path().join("run.sh"), "#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.path().join("run.sh"), fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        assert!(Command::new("git")
            .args(["add", "a.txt", "run.sh"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());
        assert!(Command::new("git")
            .args(["commit", "-q", "-m", "initial"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());

        let head_oid = resolve_commit(dir.path(), "HEAD").unwrap();

        // Dirty working tree AND staged index change must survive untouched!
        fs::write(dir.path().join("a.txt"), "dirty-working-tree\n").unwrap();
        fs::write(dir.path().join("staged.txt"), "staged-only\n").unwrap();
        assert!(Command::new("git")
            .args(["add", "staged.txt"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success());

        let snap = materialize_commit(dir.path(), &head_oid).unwrap();
        assert_eq!(
            fs::read_to_string(snap.path().join("a.txt")).unwrap(),
            "committed-v1\n"
        );
        assert!(!snap.path().join("staged.txt").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(snap.path().join("run.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111);
        }

        // Verify working tree and staged index were untouched.
        assert_eq!(
            fs::read_to_string(dir.path().join("a.txt")).unwrap(),
            "dirty-working-tree\n"
        );
        let status_out = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let status_str = String::from_utf8_lossy(&status_out.stdout);
        assert!(status_str.contains(" M a.txt"));
        assert!(status_str.contains("A  staged.txt"));

        // Commit containing a symlink must be rejected.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", dir.path().join("escape_link")).unwrap();
            assert!(Command::new("git")
                .args(["add", "escape_link"])
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success());
            assert!(Command::new("git")
                .args(["commit", "-q", "-m", "add symlink"])
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success());
            let sym_oid = resolve_commit(dir.path(), "HEAD").unwrap();
            let err = materialize_commit(dir.path(), &sym_oid).unwrap_err();
            assert!(matches!(err, IntentError::InvalidInput(_)));
        }
    }

    #[test]
    fn publish_and_read_accepted_enforces_cas_without_touching_head() {
        let dir = init_git_repo();
        fs::write(dir.path().join("spec.allium"), "-- spec\n").unwrap();
        Command::new("git")
            .args(["add", "spec.allium"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-q", "-m", "init"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        let head_before = resolve_commit(dir.path(), "HEAD").unwrap();

        let ref_name = "refs/heads/intent-accepted";
        assert!(read_accepted(dir.path(), ref_name).unwrap().is_none());

        let basis1 = sample_basis(1, "billing.issue", b"v1");
        let (oid1, dig1) = publish_accepted(dir.path(), ref_name, None, &basis1).unwrap();

        let (read_oid, read_dig, read_basis) =
            read_accepted(dir.path(), ref_name).unwrap().unwrap();
        assert_eq!(read_oid, oid1);
        assert_eq!(read_dig, dig1);
        assert_eq!(read_basis, basis1);

        // HEAD and working tree remain completely unchanged.
        assert_eq!(resolve_commit(dir.path(), "HEAD").unwrap(), head_before);
        assert!(!dir.path().join("intent-accepted.json").exists());

        // Stale CAS (expecting None or wrong OID) fails with Conflict.
        let mut basis2 = sample_basis(2, "billing.issue", b"v1");
        basis2.parent_basis = Some(dig1.clone());
        let conflict = publish_accepted(dir.path(), ref_name, None, &basis2).unwrap_err();
        assert!(matches!(conflict, IntentError::Conflict(_)));

        let wrong_oid = head_before.as_str();
        let conflict2 =
            publish_accepted(dir.path(), ref_name, Some(wrong_oid), &basis2).unwrap_err();
        assert!(matches!(conflict2, IntentError::Conflict(_)));

        // Valid CAS advances ref.
        let (oid2, _) = publish_accepted(dir.path(), ref_name, Some(&oid1), &basis2).unwrap();
        assert_ne!(oid2, oid1);

        // determine_adoption_kind: same selections + closures => Implementation; changed => Policy.
        assert_eq!(
            determine_adoption_kind(
                Some(&basis1),
                &basis2.selections,
                &basis2.subject_closures
            ),
            AdoptionKind::Implementation
        );
        let basis3 = sample_basis(3, "billing.issue", b"v2");
        assert_eq!(
            determine_adoption_kind(
                Some(&basis1),
                &basis3.selections,
                &basis3.subject_closures
            ),
            AdoptionKind::Policy
        );
        assert_eq!(
            determine_adoption_kind(None, &basis1.selections, &basis1.subject_closures),
            AdoptionKind::Policy
        );
    }
}
