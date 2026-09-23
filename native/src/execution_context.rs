//! Stable execution identities; ephemeral Git extraction directories are not authorities.
use crate::{util::*, Result};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    marker::PhantomData,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

thread_local! { static SNAPSHOTS: RefCell<BTreeMap<PathBuf,PathBuf>> = const {RefCell::new(BTreeMap::new())}; }

fn git_root(path: &Path) -> Option<PathBuf> {
    let result = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(path)
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    fs::canonicalize(String::from_utf8(result.stdout).ok()?.trim()).ok()
}

/// A materialized snapshot owns this trusted, thread-local location mapping for
/// its lifetime. It never comes from candidate JSON or a caller-controlled env var.
pub(crate) struct SnapshotAnchor {
    root: PathBuf,
    _thread: PhantomData<Rc<()>>,
}
impl SnapshotAnchor {
    pub(crate) fn new(root: &Path, authority: &Path) -> Result<Self> {
        let root = resolve(root)?;
        let authority = git_root(authority).unwrap_or(resolve(authority)?);
        SNAPSHOTS.with(|entries| entries.borrow_mut().insert(root.clone(), authority));
        Ok(Self {
            root,
            _thread: PhantomData,
        })
    }
}
impl Drop for SnapshotAnchor {
    fn drop(&mut self) {
        SNAPSHOTS.with(|entries| entries.borrow_mut().remove(&self.root));
    }
}

fn authority(cwd: &Path) -> Option<(PathBuf, PathBuf)> {
    if let Some(pair) = SNAPSHOTS.with(|entries| {
        entries
            .borrow()
            .iter()
            .filter(|(root, _)| cwd.starts_with(root))
            .max_by_key(|(root, _)| root.as_os_str().len())
            .map(|(root, authority)| (root.clone(), authority.clone()))
    }) {
        return Some(pair);
    }
    git_root(cwd).map(|root| {
        let owner = crate::work_execution::Authority::open(&root)
            .map(|authority| authority.repo)
            .unwrap_or(root.clone());
        (root, owner)
    })
}

/// Resolve object provenance through the owning Git authority when the caller
/// is reading a trusted materialized snapshot. Candidate file reads still use
/// the snapshot itself; this is not a substitute for its revision or contents.
pub(crate) fn git_authority(cwd: &Path) -> Result<PathBuf> {
    let cwd = resolve(cwd)?;
    Ok(authority(&cwd).map(|(_, owner)| owner).unwrap_or(cwd))
}

pub(crate) fn executable(argv0: &str, cwd: &Path) -> Option<PathBuf> {
    let path = Path::new(argv0);
    let candidates: Vec<_> = if path.is_absolute() {
        vec![path.to_path_buf()]
    } else if argv0.contains('/') {
        vec![cwd.join(path)]
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|part| {
                if part.is_absolute() {
                    part.join(path)
                } else {
                    cwd.join(part).join(path)
                }
            })
            .collect()
    };
    candidates
        .into_iter()
        .filter(|p| p.is_file())
        .find_map(|p| {
            use std::os::unix::ffi::OsStrExt;
            let path = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
            if unsafe { libc::access(path.as_ptr(), libc::X_OK) } != 0 {
                return None;
            }
            fs::canonicalize(p).ok()
        })
}

pub(crate) fn capture(
    cwd: &Path,
    command: &Value,
    anchor: Option<(&Path, &Path)>,
) -> Result<Value> {
    let cwd = resolve(cwd)?;
    let inferred = authority(&cwd);
    let explicit = anchor
        .map(|(root, repo)| {
            Ok::<_, IntentError>((resolve(root)?, git_root(repo).unwrap_or(resolve(repo)?)))
        })
        .transpose()?;
    let selected = explicit.or(inferred);
    let anchor = selected
        .as_ref()
        .map(|(root, repo)| (root.as_path(), repo.as_path()));
    let normalize = |path: &Path| -> Result<Value> {
        if let Some((snapshot, authority)) = anchor {
            if let Ok(relative) = path.strip_prefix(resolve(snapshot)?) {
                return Ok(json!({"authority":resolve(authority)?,"relative":relative}));
            }
        }
        Ok(json!({"absolute":path}))
    };
    let tool = executable(s(&command[0]), &cwd)
        .map(|path| {
            Ok::<_, IntentError>(
                json!({"location":normalize(&path)?,"sha256":sha256(&fs::read(&path)?)}),
            )
        })
        .transpose()?;
    Ok(json!({"cwd":normalize(&cwd)?,"executable":tool}))
}

pub(crate) fn current(target: &Value) -> Result<Value> {
    let anchor = &target["execution_anchor"];
    let anchor = match (anchor["snapshot"].as_str(), anchor["authority"].as_str()) {
        (Some(snapshot), Some(authority)) => Some((Path::new(snapshot), Path::new(authority))),
        _ => None,
    };
    capture(Path::new(s(&target["cwd"])), &target["command"], anchor)
}

pub(crate) fn tool_path(target: &Value) -> Option<PathBuf> {
    executable(s(&target["command"][0]), Path::new(s(&target["cwd"])))
}
