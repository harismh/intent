use allium_parser::ast::Decl;
use allium_parser::{ParseResult, Span};
use intent_jcs::Digest;
use intent_model::{IntentError, Result, WorkspaceConfig};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

const UNLINKED_SKIP_DIRS: &[&str] = &[
    ".git",
    ".intent",
    ".tools",
    ".allium-loop",
    "target",
    "vendor",
    "node_modules",
];

#[derive(Debug, Clone)]
pub enum UseTarget {
    Resolved {
        rel_path: String,
        canon_path: PathBuf,
    },
    MissingLocal {
        reason: String,
    },
    EscapesRoot {
        reason: String,
    },
    ExternalRegistry,
}

#[derive(Debug, Clone)]
pub struct UseResolution {
    pub path_text: String,
    pub alias: Option<String>,
    pub span: Span,
    pub path_span: Span,
    pub target: UseTarget,
}

pub struct DiscoveredFile {
    pub canon_path: PathBuf,
    pub source: String,
    pub parse_result: ParseResult,
    pub use_resolutions: Vec<UseResolution>,
}

pub struct DiscoveryOutput {
    pub canonical_root: PathBuf,
    pub files: BTreeMap<String, DiscoveredFile>,
    pub file_hashes: BTreeMap<String, Digest>,
    pub unlinked_spec_files: Vec<String>,
}

/// Discovers entry `.allium` specs, follows local `.allium` `use` imports safely
/// inside `root`, and collects unlinked `.allium` files in the workspace.
pub fn discover_workspace(root: &Path, config: &WorkspaceConfig) -> Result<DiscoveryOutput> {
    let canonical_root = fs::canonicalize(root).map_err(|e| {
        IntentError::InvalidInput(format!(
            "Cannot canonicalize workspace root '{}': {e}",
            root.display()
        ))
    })?;
    if !canonical_root.is_dir() {
        return Err(IntentError::InvalidInput(format!(
            "Workspace root '{}' is not a directory",
            canonical_root.display()
        )));
    }

    let mut queue: VecDeque<PathBuf> = VecDeque::new();
    for entry in &config.specs {
        let resolved = validate_config_spec_entry(&canonical_root, entry)?;
        collect_entry_files(&canonical_root, &resolved, &mut queue)?;
    }

    let mut visited_canon: BTreeSet<PathBuf> = BTreeSet::new();
    let mut files: BTreeMap<String, DiscoveredFile> = BTreeMap::new();
    let mut file_hashes: BTreeMap<String, Digest> = BTreeMap::new();

    while let Some(canon_path) = queue.pop_front() {
        if !visited_canon.insert(canon_path.clone()) {
            continue;
        }
        let rel_path = to_rel_forward_slash(&canonical_root, &canon_path)?;
        let bytes = fs::read(&canon_path)?;
        let sha256 = Digest::from_bytes(&bytes);
        let source = String::from_utf8(bytes).map_err(|e| {
            IntentError::InvalidInput(format!("Spec '{rel_path}' is not valid UTF-8: {e}"))
        })?;
        let parse_result = allium_parser::parse(&source);

        let parent_dir = canon_path.parent().unwrap_or(&canonical_root);
        let mut use_resolutions = Vec::new();
        for decl in &parse_result.module.declarations {
            if let Decl::Use(u) = decl {
                let path_text = u.path.text();
                let target = resolve_use_target(&canonical_root, parent_dir, &path_text);
                if let UseTarget::Resolved {
                    canon_path: ref target_canon,
                    ..
                } = target
                {
                    if !visited_canon.contains(target_canon) {
                        queue.push_back(target_canon.clone());
                    }
                }
                use_resolutions.push(UseResolution {
                    path_text,
                    alias: u.alias.as_ref().map(|a| a.name.clone()),
                    span: u.span,
                    path_span: u.path.span,
                    target,
                });
            }
        }

        file_hashes.insert(rel_path.clone(), sha256);
        files.insert(
            rel_path,
            DiscoveredFile {
                canon_path,
                source,
                parse_result,
                use_resolutions,
            },
        );
    }

    let unlinked_spec_files = find_unlinked_spec_files(&canonical_root, &files)?;

    Ok(DiscoveryOutput {
        canonical_root,
        files,
        file_hashes,
        unlinked_spec_files,
    })
}

fn validate_config_spec_entry(canonical_root: &Path, entry: &str) -> Result<PathBuf> {
    if entry.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Spec entry in config.specs must not be empty".into(),
        ));
    }
    let rel = Path::new(entry);
    if rel.is_absolute() {
        return Err(IntentError::InvalidInput(format!(
            "Spec entry '{entry}' must be relative to workspace root"
        )));
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(IntentError::InvalidInput(format!(
                        "Spec entry '{entry}' must not reference '.git'"
                    )));
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(IntentError::InvalidInput(format!(
                    "Spec entry '{entry}' must not traverse outside workspace root"
                )));
            }
        }
    }

    let candidate = canonical_root.join(rel);
    if fs::symlink_metadata(&candidate).is_err() {
        return Err(IntentError::NotFound(format!(
            "Configured spec path not found: {entry}"
        )));
    }
    let canon = fs::canonicalize(&candidate).map_err(|e| {
        IntentError::InvalidInput(format!("Cannot resolve spec path '{entry}': {e}"))
    })?;
    if !canon.starts_with(canonical_root) {
        return Err(IntentError::InvalidInput(format!(
            "Spec path '{entry}' escapes workspace root via symlink"
        )));
    }
    Ok(canon)
}

fn collect_entry_files(
    canonical_root: &Path,
    entry_canon: &Path,
    queue: &mut VecDeque<PathBuf>,
) -> Result<()> {
    if entry_canon.is_file() {
        if entry_canon.extension().is_some_and(|e| e == "allium") {
            queue.push_back(entry_canon.to_path_buf());
            return Ok(());
        }
        return Err(IntentError::InvalidInput(format!(
            "Configured spec file '{}' must have .allium extension",
            entry_canon.display()
        )));
    }

    if entry_canon.is_dir() {
        let mut it = WalkDir::new(entry_canon)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter();
        while let Some(res) = it.next() {
            let entry = res.map_err(|e| IntentError::InvalidInput(e.to_string()))?;
            let path = entry.path();
            if entry.file_name() == ".git" {
                if entry.file_type().is_dir() {
                    it.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_symlink() {
                let target = fs::canonicalize(path).map_err(|e| {
                    IntentError::InvalidInput(format!(
                        "Symlink '{}' in specs directory could not be resolved: {e}",
                        path.display()
                    ))
                })?;
                if !target.starts_with(canonical_root) {
                    return Err(IntentError::InvalidInput(format!(
                        "Symlink '{}' escapes workspace root",
                        path.display()
                    )));
                }
                if target.is_dir() {
                    collect_entry_files(canonical_root, &target, queue)?;
                } else if target.is_file() && target.extension().is_some_and(|e| e == "allium") {
                    queue.push_back(target);
                }
                continue;
            }
            if entry.file_type().is_file() && path.extension().is_some_and(|e| e == "allium") {
                let canon = fs::canonicalize(path)?;
                if !canon.starts_with(canonical_root) {
                    return Err(IntentError::InvalidInput(format!(
                        "Spec '{}' escapes workspace root",
                        path.display()
                    )));
                }
                queue.push_back(canon);
            }
        }
    }
    Ok(())
}

fn resolve_use_target(canonical_root: &Path, importing_dir: &Path, path_text: &str) -> UseTarget {
    if !path_text.ends_with(".allium") {
        return UseTarget::ExternalRegistry;
    }
    let req = Path::new(path_text);
    if req.is_absolute() {
        return UseTarget::EscapesRoot {
            reason: format!("Local import '{path_text}' must be relative inside workspace root"),
        };
    }

    let candidate = importing_dir.join(req);
    if let Ok(target_canon) = fs::canonicalize(&candidate) {
        if !target_canon.starts_with(canonical_root) {
            return UseTarget::EscapesRoot {
                reason: format!("Local import '{path_text}' escapes workspace root"),
            };
        }
        if !target_canon.is_file() {
            return UseTarget::MissingLocal {
                reason: format!("Local import '{path_text}' does not resolve to a file"),
            };
        }
        match to_rel_forward_slash(canonical_root, &target_canon) {
            Ok(rel_path) => UseTarget::Resolved {
                rel_path,
                canon_path: target_canon,
            },
            Err(e) => UseTarget::EscapesRoot {
                reason: e.to_string(),
            },
        }
    } else if lexical_escapes_root(canonical_root, importing_dir, req) {
        UseTarget::EscapesRoot {
            reason: format!("Local import '{path_text}' escapes workspace root"),
        }
    } else {
        UseTarget::MissingLocal {
            reason: format!("Local import '{path_text}' does not exist on disk"),
        }
    }
}

fn lexical_escapes_root(canonical_root: &Path, importing_dir: &Path, rel: &Path) -> bool {
    let Ok(rel_dir) = importing_dir.strip_prefix(canonical_root) else {
        return true;
    };
    let mut depth: isize = rel_dir
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count() as isize;
    for comp in rel.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            Component::RootDir | Component::Prefix(_) => return true,
        }
    }
    false
}

fn find_unlinked_spec_files(
    canonical_root: &Path,
    linked: &BTreeMap<String, DiscoveredFile>,
) -> Result<Vec<String>> {
    let mut unlinked = Vec::new();
    let mut it = WalkDir::new(canonical_root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter();
    while let Some(res) = it.next() {
        let entry = res.map_err(|e| IntentError::InvalidInput(e.to_string()))?;
        if entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy();
            if entry.depth() > 0 && UNLINKED_SKIP_DIRS.contains(&name.as_ref()) {
                it.skip_current_dir();
            }
            continue;
        }
        if entry.file_type().is_symlink() {
            continue;
        }
        let path = entry.path();
        if entry.file_type().is_file() && path.extension().is_some_and(|e| e == "allium") {
            let rel = to_rel_forward_slash(canonical_root, path)?;
            if !linked.contains_key(&rel) {
                unlinked.push(rel);
            }
        }
    }
    unlinked.sort();
    unlinked.dedup();
    Ok(unlinked)
}

pub fn to_rel_forward_slash(canonical_root: &Path, path: &Path) -> Result<String> {
    let rel = path.strip_prefix(canonical_root).map_err(|_| {
        IntentError::InvalidInput(format!(
            "Path '{}' is outside workspace root '{}'",
            path.display(),
            canonical_root.display()
        ))
    })?;
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    Ok(parts.join("/"))
}
