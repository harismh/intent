use crate::store::{STORE_DIR, Store, atomic_write};
use intent_model::{IntentError, Result, WorkspaceConfig, WorkspacePolicy};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

pub const CONFIG_FILE: &str = "intent.toml";

const STARTER_ALLIUM_CONTENT: &str =
    "-- allium: 3\n\nopen question \"Which domain behavior should this workspace specify?\"\n";

const SKIP_DISCOVERY_DIRS: &[&str] = &[
    ".git",
    ".intent",
    ".tools",
    ".allium-loop",
    "target",
    "vendor",
    "node_modules",
    STORE_DIR,
];

/// Canonicalizes `start` and walks ancestors looking for `intent.toml` or `intent-records/HEAD`,
/// returning the first match or falling back to the canonicalized `start`.
pub fn find_workspace_root(start: &Path) -> Result<PathBuf> {
    let canon = fs::canonicalize(start).map_err(|e| match e.kind() {
        ErrorKind::NotFound => {
            IntentError::NotFound(format!("Path does not exist: {}", start.display()))
        }
        _ => IntentError::Io(e),
    })?;

    for ancestor in canon.ancestors() {
        let config_file = ancestor.join(CONFIG_FILE);
        let head_file = ancestor.join(STORE_DIR).join("HEAD");
        if config_file.is_file() || head_file.is_file() {
            return Ok(ancestor.to_path_buf());
        }
    }

    Ok(canon)
}

/// Validates that `rel` is a non-empty relative path with no `..` or `.git` components,
/// and does not traverse any symlinks under `root`. Allows `"."` (for `cwd`).
pub fn validate_safe_rel_path(root: &Path, rel: &str) -> Result<PathBuf> {
    validate_rel_path_inner(root, rel, true)
}

fn validate_safe_rel_file_path(root: &Path, rel: &str) -> Result<PathBuf> {
    validate_rel_path_inner(root, rel, false)
}

fn validate_rel_path_inner(root: &Path, rel: &str, allow_dot: bool) -> Result<PathBuf> {
    if rel.trim().is_empty() || rel.contains('\0') || rel.contains('\\') {
        return Err(IntentError::InvalidInput(format!(
            "Invalid relative path: '{rel}'"
        )));
    }

    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(IntentError::InvalidInput(format!(
            "Path must be relative, got absolute path: '{rel}'"
        )));
    }

    let mut cur = root.to_path_buf();
    let mut has_normal = false;
    let mut check_fs = true;

    for component in rel_path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(IntentError::InvalidInput(format!(
                        "Path must not contain '.git': '{rel}'"
                    )));
                }
                has_normal = true;
                cur.push(seg);
                if check_fs {
                    match fs::symlink_metadata(&cur) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() {
                                return Err(IntentError::InvalidInput(format!(
                                    "Path '{rel}' traverses symlink at {}",
                                    cur.display()
                                )));
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::NotFound => {
                            check_fs = false;
                        }
                        Err(e) => return Err(IntentError::Io(e)),
                    }
                }
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(IntentError::InvalidInput(format!(
                    "Path contains forbidden component: '{rel}'"
                )));
            }
        }
    }

    if !has_normal && !allow_dot {
        return Err(IntentError::InvalidInput(format!(
            "File path must not be '.': '{rel}'"
        )));
    }

    Ok(cur)
}

pub(crate) fn reject_if_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                Err(IntentError::InvalidInput(format!(
                    "Refusing symlink path: {}",
                    path.display()
                )))
            } else {
                Ok(())
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(IntentError::Io(e)),
    }
}

fn validate_config(root: &Path, config: &WorkspaceConfig) -> Result<()> {
    if config.schema != "intent-config/2" {
        return Err(IntentError::InvalidInput(format!(
            "Unsupported config schema '{}', expected 'intent-config/2'",
            config.schema
        )));
    }
    if config.namespace.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Workspace config 'namespace' must not be empty".into(),
        ));
    }
    if config.policy.accepted_ref.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Workspace policy 'accepted_ref' must not be empty".into(),
        ));
    }

    for spec in &config.specs {
        validate_safe_rel_file_path(root, spec)?;
    }

    for (target_id, target) in &config.targets {
        if target.command.is_empty() || target.command[0].trim().is_empty() {
            return Err(IntentError::InvalidInput(format!(
                "Target '{target_id}' must have a non-empty command argv"
            )));
        }
        if target.timeout_ms == 0 {
            return Err(IntentError::InvalidInput(format!(
                "Target '{target_id}' must have timeout_ms > 0"
            )));
        }
        validate_safe_rel_path(root, &target.cwd)?;
        if let Some(junit_path) = &target.junit_path {
            validate_safe_rel_file_path(root, junit_path)?;
        }
        for artifact in &target.artifacts {
            validate_safe_rel_file_path(root, artifact)?;
        }
        for link in &target.links {
            validate_safe_rel_file_path(root, &link.path)?;
        }
    }

    Ok(())
}

/// Reads and validates `<root>/intent.toml`.
pub fn load_config(root: &Path) -> Result<WorkspaceConfig> {
    let config_path = root.join(CONFIG_FILE);
    reject_if_symlink(&config_path)?;

    let raw = match fs::read_to_string(&config_path) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(IntentError::NotFound(format!(
                "Missing workspace config at {}",
                config_path.display()
            )));
        }
        Err(e) => return Err(IntentError::Io(e)),
    };

    let config: WorkspaceConfig = toml::from_str(&raw)
        .map_err(|e| IntentError::InvalidInput(format!("Invalid {}: {e}", CONFIG_FILE)))?;
    validate_config(root, &config)?;
    Ok(config)
}

/// Validates and atomically writes `<root>/intent.toml`.
pub fn save_config(root: &Path, config: &WorkspaceConfig) -> Result<()> {
    validate_config(root, config)?;
    let config_path = root.join(CONFIG_FILE);
    reject_if_symlink(&config_path)?;

    let serialized = toml::to_string_pretty(config)
        .map_err(|e| IntentError::InvalidInput(format!("Failed to serialize {}: {e}", CONFIG_FILE)))?;

    atomic_write(root, &config_path, serialized.as_bytes())?;
    Ok(())
}

/// Walks `root` returning sorted workspace-relative forward-slash paths of all `*.allium` files,
/// skipping `.git`, `.intent`, `.tools`, `.allium-loop`, `target`, `vendor`, `node_modules`, and symlinks.
pub fn discover_allium_files(root: &Path) -> Result<Vec<String>> {
    reject_if_symlink(root)?;
    match fs::metadata(root) {
        Ok(meta) if !meta.is_dir() => {
            return Err(IntentError::InvalidInput(format!(
                "Workspace root is not a directory: {}",
                root.display()
            )));
        }
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(IntentError::NotFound(format!(
                "Workspace root not found: {}",
                root.display()
            )));
        }
        Err(e) => return Err(IntentError::Io(e)),
    }

    let mut files = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.file_type().is_symlink() {
                return false;
            }
            if entry.depth() > 0 && entry.file_type().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    if SKIP_DISCOVERY_DIRS.contains(&name) {
                        return false;
                    }
                }
            }
            true
        });

    for entry in walker {
        let entry = entry.map_err(|e| {
            if let Some(io_err) = e.into_io_error() {
                IntentError::Io(io_err)
            } else {
                IntentError::InvalidInput("Directory walk error".into())
            }
        })?;

        if entry.file_type().is_file()
            && entry.path().extension().and_then(|s| s.to_str()) == Some("allium")
        {
            let rel = entry.path().strip_prefix(root).map_err(|e| {
                IntentError::InvalidInput(format!("Failed to strip workspace prefix: {e}"))
            })?;
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            files.push(rel_str);
        }
    }

    files.sort();
    Ok(files)
}

/// Initializes a workspace at `root` with `namespace`, optional `explicit_specs`,
/// `intent.toml`, and `intent-records/`.
pub fn init_workspace(
    root: &Path,
    namespace: &str,
    explicit_specs: Vec<String>,
) -> Result<WorkspaceConfig> {
    if namespace.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Workspace namespace must not be empty".into(),
        ));
    }

    match fs::symlink_metadata(root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(IntentError::InvalidInput(format!(
                    "Refusing symlink workspace root: {}",
                    root.display()
                )));
            }
            if !meta.is_dir() {
                return Err(IntentError::InvalidInput(format!(
                    "Workspace root is not a directory: {}",
                    root.display()
                )));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(root)?;
        }
        Err(e) => return Err(IntentError::Io(e)),
    }

    let specs = if !explicit_specs.is_empty() {
        for spec in &explicit_specs {
            validate_safe_rel_file_path(root, spec)?;
        }
        explicit_specs
    } else {
        let discovered = discover_allium_files(root)?;
        if discovered.is_empty() {
            let specs_dir = root.join("specs");
            reject_if_symlink(&specs_dir)?;
            fs::create_dir_all(&specs_dir)?;
            let main_spec = specs_dir.join("main.allium");
            atomic_write(&specs_dir, &main_spec, STARTER_ALLIUM_CONTENT.as_bytes())?;
            vec!["specs/main.allium".to_string()]
        } else {
            discovered
        }
    };

    let config_path = root.join(CONFIG_FILE);
    reject_if_symlink(&config_path)?;

    let config = if config_path.exists() {
        let existing = load_config(root)?;
        if existing.namespace != namespace {
            return Err(IntentError::Conflict(format!(
                "Existing {} has namespace '{}', expected '{}'",
                CONFIG_FILE, existing.namespace, namespace
            )));
        }
        WorkspaceConfig {
            schema: "intent-config/2".to_string(),
            namespace: namespace.to_string(),
            specs,
            aliases: existing.aliases,
            policy: existing.policy,
            targets: existing.targets,
        }
    } else {
        WorkspaceConfig {
            schema: "intent-config/2".to_string(),
            namespace: namespace.to_string(),
            specs,
            aliases: BTreeMap::new(),
            policy: WorkspacePolicy::default(),
            targets: BTreeMap::new(),
        }
    };

    save_config(root, &config)?;
    Store::init(root)?;
    Ok(config)
}
