//! Advisory navigation and explicit scaffolding around canonical Allium documents.
use crate::{
    allium, frontend,
    util::{self, a, argument, digest, path_arg, read_json, resolve, s, sha256, strings, text},
    IntentError, Result,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

pub const CONFIG: &str = "allium-workspace.json";

/// Resolve an omitted --root to the closest configured Intent workspace.
/// With no configured ancestor, a new project starts in the current directory
/// instead of guessing that an unrelated repository should own its files.
pub fn default_root(start: &Path) -> Result<PathBuf> {
    let start = resolve(start)?;
    check(start.is_dir(), "Workspace root must be a directory")?;
    for directory in start.ancestors() {
        if directory.join(CONFIG).is_file() {
            return Ok(directory.to_path_buf());
        }
        let project = directory.join("project.json");
        if project.is_file()
            && read_json(&project)
                .is_ok_and(|value| value["schema"] == "intent-allium-project/1")
        {
            return Ok(directory.to_path_buf());
        }
    }
    Ok(start)
}

const IGNORED: &[&str] = &[
    ".git",
    ".tools",
    ".intent",
    "intent-records",
    ".allium-loop",
    ".venv",
    "venv",
    "__pycache__",
    "node_modules",
    "vendor",
    "archive",
    "reports",
    "dist",
    "build",
    "target",
];

fn check(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(IntentError::new("invalid_workspace", message))
    }
}

fn lexical(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .collect()
}

pub fn relative(root: &Path, name: &str, exists: bool) -> Result<PathBuf> {
    let relative = Path::new(name);
    check(
        !name.trim().is_empty()
            && !relative.is_absolute()
            && !relative
                .components()
                .any(|part| matches!(part, Component::ParentDir) || part.as_os_str() == ".git"),
        format!("Expected a workspace-relative path: {name}"),
    )?;
    let path = root.join(lexical(relative));
    for ancestor in path
        .ancestors()
        .take_while(|path| *path != root && path.starts_with(root))
    {
        check(
            !fs::symlink_metadata(ancestor).is_ok_and(|metadata| metadata.file_type().is_symlink()),
            format!("Workspace inputs cannot be symlinks: {name}"),
        )?;
    }
    check(
        resolve(&path)?.starts_with(root),
        format!("Path leaves workspace: {name}"),
    )?;
    check(
        !exists || path.exists(),
        format!("Missing workspace input: {name}"),
    )?;
    Ok(path)
}

pub fn inventory(root: &Path, explicit_roots: &[String]) -> Result<Vec<String>> {
    fn walk(
        root: &Path,
        directory: &Path,
        explicit: &[PathBuf],
        files: &mut Vec<String>,
    ) -> Result<()> {
        if !directory.is_dir() {
            return Ok(());
        }
        let mut entries = fs::read_dir(directory)?.collect::<std::result::Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = path.strip_prefix(root).unwrap();
            if kind.is_dir() {
                let chosen = explicit.iter().any(|p| p == rel || p.starts_with(rel));
                if name != ".git"
                    && (chosen || (!IGNORED.contains(&name.as_str()) && !name.starts_with('.')))
                {
                    walk(root, &path, explicit, files)?;
                }
            } else if name != ".DS_Store" {
                files.push(
                    rel.to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
        Ok(())
    }
    let explicit: Vec<_> = explicit_roots
        .iter()
        .filter(|p| p.as_str() != ".")
        .map(|p| lexical(Path::new(p)))
        .collect();
    let mut files = Vec::new();
    walk(root, root, &explicit, &mut files)?;
    files.sort();
    Ok(files)
}

fn inside(name: &str, roots: &Value) -> bool {
    a(roots)
        .iter()
        .any(|root| lexical(Path::new(name)).starts_with(lexical(Path::new(s(root)))))
}

pub fn discover(root: &Path, project: Option<&str>, manifest: Option<&str>) -> Result<Value> {
    let root = resolve(root)?;
    check(root.is_dir(), "Workspace root must be a directory")?;
    let config = if root.join(CONFIG).exists() {
        read_json(&relative(&root, CONFIG, true)?)?
    } else {
        json!({})
    };
    let allowed = [
        "schema",
        "namespace",
        "spec_roots",
        "implementation_roots",
        "decision_roots",
        "project",
        "manifest",
    ];
    check(
        config.as_object().is_some_and(|object| {
            object.keys().all(|key| allowed.contains(&key.as_str()))
                && (object.is_empty() || config["schema"] == "intent-workspace-config/1")
        }),
        "Invalid workspace configuration",
    )?;
    let namespace = config
        .get("namespace")
        .cloned()
        .unwrap_or_else(|| json!(root.file_name().unwrap_or_default().to_string_lossy()));
    check(text(&namespace), "Workspace namespace must be nonempty")?;
    let mut roots = Map::new();
    let mut explicit_roots = Vec::new();
    for (key, directory) in [
        ("spec_roots", "specs"),
        ("implementation_roots", "implementations"),
        ("decision_roots", "decisions"),
    ] {
        let defaults = if root.join(directory).is_dir() {
            json!([directory])
        } else if key == "decision_roots" {
            json!([])
        } else {
            json!(["."])
        };
        let selected = config.get(key).cloned().unwrap_or(defaults);
        check(strings(&selected, false), format!("Invalid {key}"))?;
        for name in a(&selected) {
            check(
                relative(&root, s(name), true)?.is_dir(),
                format!("Expected directory: {}", s(name)),
            )?;
            if config.get(key).is_some() {
                explicit_roots.push(s(name).to_string());
            }
        }
        roots.insert(key.to_string(), selected);
    }
    let names = inventory(&root, &explicit_roots)?;
    let projects: Vec<_> = names
        .iter()
        .filter(|p| {
            Path::new(p)
                .file_name()
                .is_some_and(|name| name == "project.json")
        })
        .cloned()
        .collect();
    let manifests: Vec<_> = names
        .iter()
        .filter(|p| {
            Path::new(p)
                .file_name()
                .is_some_and(|name| name == "targets.json")
        })
        .cloned()
        .collect();
    let select = |requested: Option<&str>, key: &str, standard: &str, candidates: &[String]| {
        requested
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| {
                config[key]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            })
            .or_else(|| {
                if candidates.iter().any(|p| p == standard) {
                    Some(standard.to_string())
                } else if candidates.len() == 1 {
                    Some(candidates[0].clone())
                } else {
                    None
                }
            })
    };
    let selected = select(project, "project", "project.json", &projects);
    let target = select(manifest, "manifest", "targets.json", &manifests);
    for name in [&selected, &target].into_iter().flatten() {
        check(
            relative(&root, name, true)?.is_file(),
            format!("Expected file: {name}"),
        )?;
    }
    let specs: Vec<_> = names
        .iter()
        .filter(|p| p.ends_with(".allium") && inside(p, &roots["spec_roots"]))
        .cloned()
        .collect();
    let mut entries = Vec::new();
    if let Some(selected) = &selected {
        let config = read_json(&root.join(selected))?;
        check(
            config.is_object()
                && config["schema"] == "intent-allium-project/1"
                && strings(&config["files"], true),
            "Invalid selected Allium project",
        )?;
        for name in a(&config["files"]) {
            let rel = Path::new(selected)
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .join(s(name));
            let path = relative(&root, &rel.to_string_lossy(), true)?;
            entries.push(
                path.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
            );
        }
    }
    entries.sort();
    let guides: Vec<_> = names
        .iter()
        .filter(|p| {
            Path::new(p)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                == "readme.md"
        })
        .cloned()
        .collect();
    let decisions: Vec<_> = names
        .iter()
        .filter(|p| {
            p.ends_with(".md") && inside(p, &roots["decision_roots"]) && !guides.contains(p)
        })
        .cloned()
        .collect();
    let mut hints = Vec::new();
    for name in &names {
        if !inside(name, &roots["implementation_roots"]) {
            continue;
        }
        let basename = Path::new(name)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        if [
            "pyproject.toml",
            "pytest.ini",
            "package.json",
            "Cargo.toml",
            "go.mod",
        ]
        .contains(&basename.as_ref())
        {
            hints.push(json!({"path": name, "kind": basename, "claim": "candidate tool configuration; not an executable binding"}));
        }
    }
    let mut warnings = Vec::new();
    if selected.is_none() {
        warnings.push(json!({"code": if projects.is_empty() { "project-configuration-required" } else { "project-selection-required" }, "candidates": projects}));
    }
    if target.is_none() {
        warnings.push(json!({"code": if manifests.is_empty() { "target-mappings-required" } else { "target-selection-required" }, "candidates": manifests}));
    }
    let mut tracked: BTreeSet<_> = specs
        .iter()
        .chain(&guides)
        .chain(&decisions)
        .cloned()
        .collect();
    tracked.extend(hints.iter().map(|hint| s(&hint["path"]).to_string()));
    tracked.extend(selected.iter().chain(target.iter()).cloned());
    if !config.as_object().unwrap().is_empty() {
        tracked.insert(CONFIG.into());
    }
    let mut files = Vec::new();
    for name in tracked {
        let bytes = fs::read(relative(&root, &name, true)?)?;
        let role = if specs.contains(&name) {
            "spec"
        } else if decisions.contains(&name) {
            "decision"
        } else if guides.contains(&name) {
            "guide"
        } else {
            "configuration"
        };
        let context = if role == "spec" {
            let base = a(&roots["spec_roots"])
                .iter()
                .filter(|p| lexical(Path::new(&name)).starts_with(lexical(Path::new(s(p)))))
                .max_by_key(|p| lexical(Path::new(s(p))).components().count())
                .unwrap();
            let tail = lexical(Path::new(&name))
                .strip_prefix(lexical(Path::new(s(base))))
                .unwrap()
                .to_path_buf();
            if tail.components().count() > 1 {
                json!(tail
                    .components()
                    .next()
                    .unwrap()
                    .as_os_str()
                    .to_string_lossy())
            } else {
                json!("root")
            }
        } else {
            Value::Null
        };
        files.push(
            json!({"path": name, "sha256": sha256(&bytes), "role": role, "context": context}),
        );
    }
    let draft = if selected.is_some() {
        Value::Null
    } else {
        json!({"schema": "intent-allium-project/1", "namespace": namespace, "files": specs, "identities": {}, "catalogs": []})
    };
    let mut value = json!({"schema": "intent-workspace/1", "namespace": namespace, "project": selected, "manifest": target,
        "files": files, "entry_files": entries, "implementation_hints": hints, "warnings": warnings, "project_draft": draft,
        "authority": "advisory-discovery; names and locations do not establish semantic identity or adoption"});
    value.as_object_mut().unwrap().extend(roots);
    value["fingerprint"] = json!(digest(&value));
    Ok(value)
}

pub fn load(
    root: &Path,
    project: Option<&str>,
    manifest: Option<&str>,
    binary: Option<&Path>,
) -> Result<(Value, Value, Value, Value)> {
    let root = resolve(root)?;
    let mut workspace = discover(&root, project, manifest)?;
    check(
        !workspace["project"].is_null(),
        "Choose a project or review and save discovery.project_draft as project.json",
    )?;
    let project_path = root.join(s(&workspace["project"]));
    let module = allium::lower(&project_path, binary)?;
    let prefix = lexical(project_path.parent().unwrap().strip_prefix(&root).unwrap());
    let mut linked = frontend::to_linked(&module)?;
    let rebase = |file: &Value| {
        json!(prefix
            .join(s(file))
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/"))
    };
    for node in linked["nodes"].as_array_mut().unwrap() {
        node["source"]["file"] = rebase(&node["source"]["file"]);
        node["document"] = rebase(&node["document"]);
    }
    // Frontend-generated diagnostics share their owning source anchor in the
    // reference object model. Reproduce that relationship for JSON-owned values.
    for diagnostic in linked["diagnostics"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .skip(a(&module["diagnostics"]).len())
    {
        diagnostic["source"]["file"] = rebase(&diagnostic["source"]["file"]);
    }
    let diagnostics = linked["diagnostics"].clone();
    for node in linked["nodes"].as_array_mut().unwrap() {
        node["diagnostics"] = json!(a(&diagnostics)
            .iter()
            .filter(|d| d["intent_id"].is_null() || d["intent_id"] == node["id"])
            .collect::<Vec<_>>());
    }
    let loaded: BTreeSet<_> = a(&module["snapshot"]["files"])
        .iter()
        .filter(|f| s(&f["path"]).ends_with(".allium"))
        .map(|file| {
            prefix
                .join(s(&file["path"]))
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/")
        })
        .collect();
    let discovered: BTreeSet<_> = a(&workspace["files"])
        .iter()
        .filter(|f| f["role"] == "spec")
        .map(|f| s(&f["path"]).to_string())
        .collect();
    let warnings = workspace["warnings"].as_array_mut().unwrap();
    for path in discovered.difference(&loaded) {
        warnings.push(json!({"code": "spec-not-in-project", "path": path}));
    }
    for path in loaded.difference(&discovered) {
        warnings.push(json!({"code": "import-outside-discovery-roots", "path": path}));
    }
    workspace.as_object_mut().unwrap().remove("fingerprint");
    workspace["fingerprint"] = json!(digest(&workspace));
    let targets = if workspace["manifest"].is_null() {
        json!([])
    } else {
        crate::verification::load_manifest(&root.join(s(&workspace["manifest"])), &linked)?
    };
    Ok((workspace, module, linked, targets))
}

fn contains_invariant(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.contains_key("Invariant")
                || map.contains_key("InvariantBlock")
                || value["kind"] == "Invariant"
                || map.values().any(contains_invariant)
        }
        Value::Array(items) => items.iter().any(contains_invariant),
        _ => false,
    }
}

pub fn views(workspace: &Value, linked: &Value, targets: &Value) -> Result<Value> {
    let mut result = json!({"context": {}, "lifecycle": {}, "actor": {}, "surface": {}, "contract": {}, "quality": {}, "process": {}, "questions": {}, "target": {}});
    let files: BTreeMap<_, _> = a(&workspace["files"])
        .iter()
        .map(|f| (s(&f["path"]), f))
        .collect();
    let insert = |result: &mut Value, axis: &str, key: &str, item: &Value| {
        result[axis]
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .unwrap()
            .push(item.clone());
    };
    for node in a(&linked["nodes"]) {
        let path = s(&node["source"]["file"]);
        let item = json!({"id": node["id"], "name": node["name"], "kind": node["kind"], "path": path, "line": node["source"]["line"], "meaning": node["meaning"]});
        let folder = files
            .get(path)
            .and_then(|f| f["context"].as_str())
            .filter(|f| !f.is_empty())
            .unwrap_or("external");
        insert(&mut result, "context", folder, &item);
        let axis = match s(&node["kind"]) {
            "entity" => Some("lifecycle"),
            "actor" => Some("actor"),
            "surface" => Some("surface"),
            "contract" => Some("contract"),
            "invariant" => Some("quality"),
            "question" => Some("questions"),
            _ => None,
        };
        if let Some(axis) = axis {
            insert(&mut result, axis, s(&node["id"]), &item);
        }
        if folder == "processes" {
            insert(&mut result, "process", path, &item);
        }
        if node["kind"] == "entity" && contains_invariant(&node["semantic_body"]["allium_ast"]) {
            insert(&mut result, "quality", s(&node["id"]), &item);
        }
        if !a(&node["questions"]).is_empty() && axis != Some("questions") {
            insert(&mut result, "questions", s(&node["id"]), &item);
        }
        for target in a(targets) {
            if target["bindings"].get(s(&node["id"])).is_some() {
                insert(&mut result, "target", s(&target["id"]), &item);
            }
        }
    }
    result["decision"] = json!({"records": a(&workspace["files"]).iter().filter(|f| f["role"] == "decision").collect::<Vec<_>>()});
    Ok(
        json!({"schema": "intent-workspace-views/1", "workspace_fingerprint": workspace["fingerprint"], "views": result,
        "warnings": workspace["warnings"], "authority": "navigation; no adoption authority"}),
    )
}

pub fn decorate(
    builder: &mut crate::context_graph::Builder,
    candidate: &str,
    workspace: &Value,
    linked: &Value,
    root: &Path,
) -> Result<()> {
    let root = resolve(root)?;
    let container = builder.node(
        "workspace",
        json!({"namespace": workspace["namespace"], "fingerprint": workspace["fingerprint"],
        "project": workspace["project"], "manifest": workspace["manifest"]}),
    )?;
    builder.edge(candidate, &container, "has-workspace", candidate);
    let definitions = builder.definitions.get(candidate).cloned().ok_or_else(|| {
        IntentError::new("invalid_graph", "Missing workspace candidate definitions")
    })?;
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for node in a(&linked["nodes"]) {
        by_file
            .entry(s(&node["source"]["file"]).to_string())
            .or_default()
            .push(s(&node["id"]).to_string());
    }
    let links = regex_lite::Regex::new(r"\]\(([^\s)]+)\)").unwrap();
    for info in a(&workspace["files"]) {
        let file_node = builder.node("workspace_file", info.clone())?;
        builder.edge(&container, &file_node, "contains-file", candidate);
        for identity in by_file.get(s(&info["path"])).into_iter().flatten() {
            builder.edge(&file_node, &definitions[identity], "documents", candidate);
        }
        if !matches!(s(&info["role"]), "decision" | "guide") {
            continue;
        }
        let data = fs::read(relative(&root, s(&info["path"]), true)?)?;
        check(
            sha256(&data) == info["sha256"],
            "Navigation changed during export",
        )?;
        let markdown = std::str::from_utf8(&data)
            .map_err(|error| IntentError::new("invalid_workspace", error.to_string()))?;
        for captures in links.captures_iter(markdown) {
            let destination = &captures[1];
            let (path, identity) = destination.split_once('#').unwrap_or((destination, ""));
            if path.contains("://") || path.starts_with('/') {
                continue;
            }
            let resolved = resolve(
                &root
                    .join(
                        Path::new(s(&info["path"]))
                            .parent()
                            .unwrap_or_else(|| Path::new("")),
                    )
                    .join(path),
            )?;
            if !resolved.starts_with(&root) {
                continue;
            }
            let relative = resolved
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            if let Some(choices) = by_file.get(&relative) {
                for subject in choices
                    .iter()
                    .filter(|subject| identity.is_empty() || subject.as_str() == identity)
                {
                    builder.edge(&file_node, &definitions[subject], "explains", candidate);
                }
            }
        }
    }
    Ok(())
}

pub fn scaffold(root: &Path, namespace: &str) -> Result<Value> {
    let root = resolve(root)?;
    check(
        namespace
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
            && namespace.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
            }),
        "Use a lowercase namespace",
    )?;
    check(
        !root.exists() || (root.is_dir() && fs::read_dir(&root)?.next().is_none()),
        "Scaffolding requires a new or empty directory",
    )?;
    fs::create_dir_all(&root)?;
    for directory in ["specs", "decisions", "implementations"] {
        fs::create_dir(root.join(directory))?;
    }
    fs::write(
        root.join("README.md"),
        format!(
            "# {namespace} Allium workspace\n\nStart with [specs/main.allium](specs/main.allium): replace its starter question with one concrete behavior and keep any unresolved questions explicit. The [specification map](specs/README.md) explains where later contexts belong.\n\nThen use the routine CLI from this directory:\n\n```sh\nintent setup\nintent status\nintent prepare --goal \"Implement the first behavior\" --output handoff.json\n```\n\nThe agent host follows the pinned Allium skill from the saved handoff. Review real native tests, observe each target, assess the evidence, and explicitly adopt a committed result. `intent --help` lists daily actions; `intent advanced --help` groups host and graph interfaces.\n\nKeep implementation code and ordinary tests in their native layout under [implementations/](implementations/README.md), and record significant decisions under [decisions/](decisions/README.md). `project.json` records source entry points. Add a reviewed `targets.json` when there is an executable implementation target. Local `.allium-loop/` and `.intent/` outputs are ignored.\n"
        ),
    )?;
    fs::write(root.join("specs/README.md"), "# Specification map\n\nOrganize by bounded context. Each context owns its vocabulary and behavior.\nKeep lifecycles, rules, invariants and surfaces together until a real boundary emerges.\n\nStart with [main.allium](./main.allium) and replace its starter question with concrete behavior. Readiness and adoption do not determine folders.\n")?;
    fs::write(
        root.join("specs/main.allium"),
        "-- allium: 3\n\nopen question \"Which domain behavior should this workspace specify?\"\n",
    )?;
    fs::write(root.join("decisions/README.md"), "# Decisions\n\nOne Markdown file per significant decision: title, status, context, decision, consequences.\nLink to canonical Allium declarations and retain superseded records. ADR status is not Git adoption.\n")?;
    fs::write(root.join("implementations/README.md"), "# Implementations\n\nUse each target language's normal project and test layout.\nDeclare reviewed bindings and test commands in targets.json once implementations exist.\n")?;
    fs::write(
        root.join(".gitignore"),
        ".allium-loop/\n.intent/\n__pycache__/\n",
    )?;
    util::write_json(
        &root.join(CONFIG),
        &json!({"schema": "intent-workspace-config/1", "namespace": namespace, "project": "project.json"}),
    )?;
    util::write_json(
        &root.join("project.json"),
        &json!({"schema": "intent-allium-project/1", "namespace": namespace,
        "files": ["specs/main.allium"], "identities": {}, "catalogs": []}),
    )?;
    discover(&root, None, None)
}

pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let arg = |index, key, default| argument(args, kwargs, index, key, default);
    match function {
        "discover" => discover(
            &path_arg(&arg(0, "root", Value::Null))?,
            arg(1, "project", Value::Null).as_str(),
            arg(2, "manifest", Value::Null).as_str(),
        ),
        "load" => {
            let binary = util::optional_path(&arg(3, "binary", Value::Null))?;
            let (workspace, module, linked, targets) = load(
                &path_arg(&arg(0, "root", Value::Null))?,
                arg(1, "project", Value::Null).as_str(),
                arg(2, "manifest", Value::Null).as_str(),
                binary.as_deref(),
            )?;
            Ok(json!([workspace, module, linked, targets]))
        }
        "views" => views(
            &arg(0, "workspace", Value::Null),
            &arg(1, "linked", Value::Null),
            &arg(2, "targets", json!([])),
        ),
        "scaffold" => scaffold(
            &path_arg(&arg(0, "root", Value::Null))?,
            s(&arg(1, "namespace", Value::Null)),
        ),
        _ => Err(IntentError::new(
            "not_implemented",
            format!("Native workspace.{function} awaits its migration gate"),
        )),
    }
}
