//! Public command boundary. It uses the same native functions as the library.
use crate::{
    allium, frontend,
    util::{self, a, read_json, resolve, s, write_json},
    workspace, IntentError, Result,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Arguments {
    command: String,
    values: BTreeMap<String, Vec<String>>,
}

impl Arguments {
    fn get(&self, key: &str) -> Option<&str> {
        self.values
            .get(key)
            .and_then(|v| v.last())
            .map(String::as_str)
    }
    fn required(&self, key: &str) -> Result<&str> {
        self.get(key).ok_or_else(|| {
            IntentError::new(
                "invalid_input",
                format!("Missing required argument --{key}"),
            )
        })
    }
    fn many(&self, key: &str) -> Vec<String> {
        self.values.get(key).cloned().unwrap_or_default()
    }
    fn integer(&self, key: &str, default: Option<i64>) -> Result<Value> {
        self.get(key)
            .map(|raw| {
                raw.parse::<i64>().map(|n| json!(n)).map_err(|_| {
                    IntentError::new("invalid_input", format!("--{key} requires an integer"))
                })
            })
            .unwrap_or_else(|| Ok(default.map(|n| json!(n)).unwrap_or(Value::Null)))
    }
}

pub(crate) struct CommandOptions {
    pub allowed: BTreeSet<&'static str>,
    pub required: Vec<&'static str>,
    pub repeated: BTreeSet<&'static str>,
    pub flags: BTreeSet<&'static str>,
    pub defaults: Vec<(&'static str, &'static str)>,
}
pub(crate) fn command_options(name: &str) -> Result<CommandOptions> {
    let command = name.to_owned();
    let mut allowed: BTreeSet<&str> = ["output"].into_iter().collect();
    let mut required = Vec::new();
    let mut repeated = BTreeSet::new();
    let mut flags = BTreeSet::new();
    let mut defaults = Vec::new();
    match command.as_str() {
        "core" => {
            allowed.extend(["operation", "store", "input"]);
            required.extend(["operation", "store", "input"]);
        }
        "init" | "status" | "run" | "query" | "complete" => {
            allowed.extend(["root", "input", "project"]);
            defaults.push(("root", "."));
            if matches!(command.as_str(), "run" | "query" | "complete") {
                required.push("input");
            }
        }
        "authority" => {
            allowed.extend(["root", "check"]);
            defaults.push(("root", "."));
            flags.insert("check");
        }
        "work-create" | "work-show" | "work-status" | "work-launch" | "work-resume"
        | "work-cancel" | "work-hold" | "work-release" | "work-recover" | "work-candidate"
        | "work-complete" => {
            allowed.insert("repository");
            defaults.push(("repository", "."));
            if command == "work-create" {
                allowed.insert("definition");
                required.push("definition");
            } else {
                allowed.insert("work");
                required.push("work");
            }
            if !matches!(command.as_str(), "work-show" | "work-status") {
                allowed.insert("expected-revision");
                required.push("expected-revision");
            }
            if matches!(
                command.as_str(),
                "work-launch" | "work-resume" | "work-candidate" | "work-complete"
            ) {
                allowed.insert("attempt");
                required.push("attempt");
            }
            if matches!(command.as_str(), "work-launch" | "work-resume") {
                allowed.insert("host-executable");
            }
            if !matches!(
                command.as_str(),
                "work-create" | "work-show" | "work-status" | "work-launch" | "work-resume"
            ) {
                allowed.insert("fence");
                required.push("fence");
            }
            let extra = match command.as_str() {
                "work-resume" => Some("from-attempt"),
                "work-hold" => Some("hold"),
                "work-release" => Some("resolution"),
                "work-candidate" => Some("candidate"),
                "work-complete" => Some("accepted-basis"),
                _ => None,
            };
            if let Some(key) = extra {
                allowed.insert(key);
                required.push(key);
            }
            if command == "work-candidate" {
                allowed.insert("artifact");
                repeated.insert("artifact");
            }
        }
        "review-init" | "review-record" | "review-baseline" | "review-check" => {
            allowed.extend(["root", "allium"]);
            defaults.push(("root", "."));
            match command.as_str() {
                "review-record" => {
                    allowed.extend(["record", "expected"]);
                    required.extend(["record", "expected"]);
                }
                "review-baseline" | "review-check" => {
                    allowed.extend(["focus", "target"]);
                    required.extend(["focus", "target"]);
                    repeated.extend(["focus", "target"]);
                    if command == "review-baseline" {
                        allowed.extend([
                            "test",
                            "helper",
                            "reconciliation",
                            "test-author",
                            "test-author-kind",
                        ]);
                        required.extend([
                            "test",
                            "reconciliation",
                            "test-author",
                            "test-author-kind",
                        ]);
                        repeated.extend(["test", "helper"]);
                    } else {
                        allowed.insert("phase");
                        defaults.push(("phase", "implementation"));
                    }
                }
                _ => {}
            }
        }
        "workspace-init" | "discover" | "workspace-view" | "workspace-graph" | "loop-prepare"
        | "loop-read" | "loop-checkpoint" | "loop-ingest" | "loop-check" => {
            allowed.extend(["root", "allium"]);
            defaults.push(("root", "."));
            match command.as_str() {
                "workspace-init" => {
                    allowed.insert("namespace");
                    required.push("namespace");
                }
                "discover" | "workspace-view" | "workspace-graph" => {
                    allowed.extend(["project", "manifest"]);
                    if command == "workspace-view" {
                        allowed.insert("by");
                    }
                    if command == "workspace-graph" {
                        allowed.extend(["evidence", "receipt", "registry"]);
                        repeated.insert("receipt");
                    }
                }
                "loop-prepare" => {
                    allowed.extend([
                        "goal",
                        "slug",
                        "focus",
                        "target",
                        "context-format",
                        "max-bytes",
                        "phase",
                    ]);
                    required.extend(["goal", "slug", "focus"]);
                    repeated.extend(["focus", "target"]);
                    defaults.extend([("context-format", "compact"), ("max-bytes", "16384")]);
                }
                "loop-read" => {
                    allowed.extend(["request", "resource", "cursor", "max-bytes"]);
                    required.extend(["request", "resource"]);
                    defaults.push(("max-bytes", "16384"));
                }
                "loop-checkpoint" => {
                    allowed.insert("request");
                    required.push("request");
                }
                "loop-ingest" => {
                    allowed.insert("checkpoint");
                    required.push("checkpoint");
                }
                "loop-check" => {
                    allowed.insert("receipt");
                    required.push("receipt");
                }
                _ => {}
            }
        }
        "lower" | "allium-lower" | "graph" | "verify" | "check" | "plan" | "requirements" => {
            allowed.extend(["project", "allium"]);
            required.push("project");
            if matches!(command.as_str(), "lower" | "allium-lower") {
                allowed.extend(["repository", "candidate"]);
                defaults.push(("candidate", "HEAD"));
            }
            if matches!(command.as_str(), "graph" | "verify" | "check" | "plan") {
                allowed.insert("manifest");
            }
            if matches!(command.as_str(), "verify" | "check" | "plan") {
                required.push("manifest");
            }
            if command == "verify" {
                required.push("output");
            }
            if matches!(command.as_str(), "graph" | "check" | "plan") {
                allowed.extend(["evidence", "registry"]);
            }
            if command == "graph" {
                allowed.insert("attempt");
                repeated.insert("attempt");
            }
        }
        "module-check" | "module-graph" => {
            allowed.insert("module");
            required.push("module");
            if command == "module-graph" {
                allowed.extend(["manifest", "evidence"]);
            }
        }
        "graph-check" | "trace" | "context" | "context-read" | "context-check" => {
            allowed.insert("graph");
            required.push("graph");
            match command.as_str() {
                "trace" => {
                    allowed.insert("intent");
                    required.push("intent");
                }
                "context" => {
                    allowed.extend(["focus", "purpose", "max-definitions", "format", "max-bytes"]);
                    required.push("focus");
                    repeated.insert("focus");
                    defaults.extend([
                        ("purpose", "design"),
                        ("format", "compact"),
                        ("max-bytes", "16384"),
                    ]);
                }
                "context-read" => {
                    allowed.extend(["packet", "resource", "cursor", "max-bytes"]);
                    required.extend(["packet", "resource"]);
                    defaults.push(("max-bytes", "16384"));
                }
                "context-check" => {
                    allowed.insert("packet");
                    required.push("packet");
                }
                _ => {}
            }
        }
        "git-init" | "git-show" | "git-propose" | "git-verify" | "git-review" | "git-adopt"
        | "git-graph" => {
            allowed.insert("repository");
            defaults.push(("repository", "."));
            if matches!(
                command.as_str(),
                "git-init" | "git-propose" | "git-verify" | "git-graph"
            ) {
                allowed.insert("candidate");
                defaults.push(("candidate", "HEAD"));
            }
            if matches!(command.as_str(), "git-propose" | "git-verify") {
                required.push("output");
            }
            if command == "git-init" {
                allowed.extend([
                    "require-loop",
                    "require-review",
                    "project",
                    "manifest",
                    "scope",
                    "required-goal",
                    "required-target",
                    "accepted-ref",
                ]);
                flags.insert("require-loop");
                flags.insert("require-review");
                required.extend([
                    "project",
                    "manifest",
                    "scope",
                    "required-goal",
                    "required-target",
                ]);
                repeated.extend(["required-goal", "required-target"]);
                defaults.push(("accepted-ref", "refs/heads/intent-accepted"));
            }
            if command == "git-propose" {
                allowed.extend(["select", "kind"]);
                required.extend(["select", "kind"]);
                repeated.insert("select");
            }
            if matches!(command.as_str(), "git-review" | "git-adopt") {
                allowed.extend(["attempt", "evidence", "loop-receipt"]);
                required.extend(["attempt", "evidence"]);
            }
            if command == "git-adopt" {
                allowed.insert("reason");
                required.push("reason");
            }
            if command == "git-graph" {
                allowed.extend(["attempt", "evidence"]);
                repeated.insert("attempt");
            }
        }
        _ => {
            return Err(IntentError::new(
                "invalid_input",
                format!("Unknown command: {command}"),
            ))
        }
    }
    Ok(CommandOptions {
        allowed,
        required,
        repeated,
        flags,
        defaults,
    })
}
fn parse(argv: &[String]) -> Result<Arguments> {
    let command = argv
        .first()
        .ok_or_else(|| IntentError::new("invalid_input", "A command is required"))?;
    let CommandOptions {
        allowed,
        required,
        repeated,
        flags,
        defaults,
    } = command_options(command)?;
    let mut args = Arguments {
        command: command.clone(),
        ..Arguments::default()
    };
    for (key, value) in defaults {
        args.values.insert(key.to_string(), vec![value.to_string()]);
    }
    let mut index = 1;
    while index < argv.len() {
        let raw = argv[index].strip_prefix("--").ok_or_else(|| {
            IntentError::new(
                "invalid_input",
                format!("Unexpected argument: {}", argv[index]),
            )
        })?;
        let (key, attached) = raw
            .split_once('=')
            .map(|(k, v)| (k, Some(v)))
            .unwrap_or((raw, None));
        if !allowed.contains(key) {
            return Err(IntentError::new(
                "invalid_input",
                format!("Unknown argument: --{key}"),
            ));
        }
        let value = if flags.contains(key) {
            if attached.is_some() {
                return Err(IntentError::new(
                    "invalid_input",
                    format!("--{key} takes no value"),
                ));
            }
            "true".to_string()
        } else if let Some(value) = attached {
            value.to_string()
        } else {
            index += 1;
            argv.get(index)
                .filter(|v| !v.starts_with("--"))
                .cloned()
                .ok_or_else(|| {
                    IntentError::new("invalid_input", format!("--{key} requires a value"))
                })?
        };
        if repeated.contains(key) {
            args.values.entry(key.to_string()).or_default().push(value);
        } else {
            args.values.insert(key.to_string(), vec![value]);
        }
        index += 1;
    }
    for key in required {
        args.required(key)?;
    }
    for (key, choices) in [
        ("format", &["compact", "full"][..]),
        ("context-format", &["compact", "full"][..]),
        (
            "purpose",
            &["design", "implementation", "policy", "impact", "history"][..],
        ),
        (
            "by",
            &[
                "context",
                "lifecycle",
                "actor",
                "surface",
                "contract",
                "quality",
                "process",
                "questions",
                "target",
                "decision",
            ][..],
        ),
        ("kind", &["policy", "implementation"][..]),
    ] {
        if let Some(value) = args.get(key) {
            if !choices.contains(&value) {
                return Err(IntentError::new(
                    "invalid_input",
                    format!("Invalid --{key}: {value}"),
                ));
            }
        }
    }
    Ok(args)
}

fn same_file(left: &Path, right: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(left), std::fs::metadata(right)) {
            (Ok(left), Ok(right)) => left.dev() == right.dev() && left.ino() == right.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        left == right
    }
}

fn runtime_tree(path: &Path, trees: &mut BTreeSet<PathBuf>) -> Result<()> {
    trees.insert(resolve(path)?);
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if !directory.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                // Linked resources are protected at their destination as well.
                trees.insert(resolve(&entry.path())?);
            } else if kind.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

/// This preflight uses filesystem reads only, including Allium installation selection.
/// Tree containment also reserves source/resource names that do not exist yet.
pub(crate) fn protect_runtime(output: Option<&str>, binary: Option<&Path>) -> Result<()> {
    let Some(output) = output.filter(|path| !path.is_empty()) else {
        return Ok(());
    };
    let path = resolve(Path::new(output))?;
    let root = util::root_path()?;
    let mut trees = BTreeSet::new();
    for name in [
        "native/src",
        "native/vendor",
        "native/.cargo",
        ".cargo",
        "vendor/allium",
        "bin",
        "scripts",
        "intent",
        ".tools/intent",
        ".tools/allium",
    ] {
        runtime_tree(&root.join(name), &mut trees)?;
    }
    let mut files = BTreeSet::new();
    for name in [
        "allium-tools.lock.json",
        "allium-workflow.lock.json",
        "native/Cargo.toml",
        "native/Cargo.lock",
        "native/build.rs",
        "rust-toolchain",
        "rust-toolchain.toml",
        "native/rust-toolchain",
        "native/rust-toolchain.toml",
    ] {
        files.insert(resolve(&root.join(name))?);
    }
    files.insert(resolve(&std::env::current_exe()?)?);
    if let Some(selected) = std::env::var_os("INTENT_NATIVE_BINARY") {
        files.insert(resolve(Path::new(&selected))?);
    }
    if let Some(selected) = allium::selected_path(binary)? {
        files.insert(resolve(&allium::installation_path(&selected))?);
        if let Some(parent) = selected.parent() {
            files.insert(resolve(&parent.join("installation.json"))?);
        }
        files.insert(selected);
    }
    let protected = files
        .iter()
        .any(|input| path == *input || same_file(&path, input))
        || trees.iter().any(|tree| {
            path.starts_with(tree) || path.ancestors().any(|ancestor| same_file(ancestor, tree))
        });
    if protected {
        return Err(IntentError::new(
            "invalid_input",
            "Output would overwrite runtime source, resources, or tool provenance",
        ));
    }
    Ok(())
}

pub fn protect(
    output: Option<&str>,
    inputs: &BTreeSet<PathBuf>,
    repository: Option<&Path>,
) -> Result<()> {
    let Some(output) = output.filter(|path| !path.is_empty()) else {
        return Ok(());
    };
    let path = resolve(Path::new(output))?;
    if inputs
        .iter()
        .any(|input| path == *input || same_file(&path, input))
        || path.components().any(|part| part.as_os_str() == ".git")
    {
        return Err(IntentError::new(
            "invalid_input",
            "Output would overwrite an input or Git metadata",
        ));
    }
    if let Some(repository) = repository {
        let config = crate::git_registry::config_path(repository)?;
        if path.starts_with(config.parent().unwrap()) {
            return Err(IntentError::new(
                "invalid_input",
                "Output would overwrite Git metadata",
            ));
        }
    }
    Ok(())
}

fn protect_artifacts(inputs: &mut BTreeSet<PathBuf>, targets: &Value) -> Result<()> {
    for target in a(targets) {
        if let Some(executable) = crate::execution_context::tool_path(target) {
            inputs.insert(executable);
        }
        for name in a(&target["artifacts"]) {
            inputs.insert(resolve(&Path::new(s(&target["cwd"])).join(s(name)))?);
        }
    }
    Ok(())
}
fn protect_workspace_inputs(
    root: &Path,
    binary: Option<&Path>,
    inputs: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    let (workspace, module, _, targets) = workspace::load(root, None, None, binary)?;
    inputs.insert(resolve(&root.join(workspace::CONFIG))?);
    for key in ["project", "manifest"] {
        if let Some(name) = workspace[key].as_str() {
            inputs.insert(resolve(&root.join(name))?);
        }
    }
    inputs.extend(allium::protected_paths(
        &root.join(s(&workspace["project"])),
        &module,
    )?);
    protect_artifacts(inputs, &targets)
}
fn protect_snapshot_review(
    repo: &Path,
    snapshot: &Path,
    inputs: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    for path in crate::review::protected_paths(snapshot, None)? {
        let relative = path.strip_prefix(snapshot).map_err(|_| {
            IntentError::new("invalid_input", "Review input leaves committed snapshot")
        })?;
        inputs.insert(resolve(&repo.join(relative))?);
    }
    Ok(())
}

fn protect_request(root: &Path, request: &Value, inputs: &mut BTreeSet<PathBuf>) -> Result<()> {
    for key in ["ledger", "witness"] {
        inputs.insert(resolve(&root.join(s(&request[key])))?);
    }
    inputs.insert(resolve(
        &root
            .join(s(&request["ledger"]))
            .with_extension("trace.jsonl"),
    )?);
    Ok(())
}

fn protect_checkpoint(root: &Path, point: &Value, inputs: &mut BTreeSet<PathBuf>) -> Result<()> {
    for key in ["inputs", "artifacts"] {
        let paths = if key == "inputs" {
            &point[key]["files"]
        } else {
            &point[key]
        };
        for name in paths.as_object().into_iter().flat_map(|map| map.keys()) {
            inputs.insert(resolve(&root.join(name))?);
        }
    }
    inputs.insert(resolve(&root.join(s(&point["witness_path"])))?);
    Ok(())
}

fn selections(values: &[String]) -> Result<Value> {
    let mut selected = serde_json::Map::new();
    for value in values {
        let (goal, refinement) = value.split_once('=').unwrap_or(("", ""));
        if goal.is_empty() || refinement.is_empty() || selected.contains_key(goal) {
            return Err(IntentError::new(
                "invalid_attempt",
                "Use one --select GOAL=REFINEMENT per goal",
            ));
        }
        selected.insert(goal.to_string(), json!(refinement));
    }
    Ok(Value::Object(selected))
}

fn load_evidence(args: &Arguments) -> Result<Option<Value>> {
    crate::verification::load_evidence(args.get("evidence").map(Path::new))
}

fn analyze(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    basis: Option<&Value>,
) -> Result<Value> {
    if let Some(result) = util::callback(
        "__main__.analyze",
        json!([graph, targets, evidence, basis]),
        json!({}),
    ) {
        return result;
    }
    crate::service::analyze(graph, targets, evidence, basis)
}

fn build(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    registry: Option<&str>,
    attempts: &Value,
    workspace: Option<(&Value, &Path)>,
    loops: &Value,
) -> Result<Value> {
    crate::context_graph::rpc(
        "build",
        &[
            graph.clone(),
            targets.clone(),
            evidence.cloned().unwrap_or(Value::Null),
            json!(registry),
            attempts.clone(),
            workspace
                .map(|(workspace, root)| json!([workspace, root.to_string_lossy()]))
                .unwrap_or(Value::Null),
            loops.clone(),
        ],
        &json!({}),
    )
}

fn run(args: &Arguments) -> Result<(i32, Value)> {
    let command = args.command.as_str();
    let mut inputs = BTreeSet::new();
    for key in [
        "module",
        "graph",
        "packet",
        "evidence",
        "request",
        "checkpoint",
        "loop-receipt",
        "record",
        "definition",
        "input",
        "hold",
        "resolution",
    ] {
        if let Some(path) = args.get(key) {
            inputs.insert(resolve(Path::new(path))?);
        }
    }
    if !command.starts_with("work-") {
        for path in args.many("attempt") {
            inputs.insert(resolve(Path::new(&path))?);
        }
    }
    let output = args.get("output");
    let allium_binary = args.get("allium").map(Path::new);
    // Do this before loading a tool or entering any branch that can mutate state.
    protect_runtime(output, allium_binary)?;
    if command == "workspace-init" {
        protect_runtime(args.get("root"), allium_binary)?;
    }
    match command {
        "core" | "init" | "status" | "run" | "query" | "complete" => {
            let (store, operation, input) = if command == "core" {
                crate::core::store::unprotected_authority_path(Path::new(args.required("store")?))?;
                (
                    resolve(Path::new(args.required("store")?))?,
                    args.required("operation")?,
                    read_json(Path::new(args.required("input")?))?,
                )
            } else {
                crate::core::store::unprotected_authority_path(Path::new(args.required("root")?))?;
                let root = resolve(Path::new(args.required("root")?))?;
                let input = if command == "init" {
                    json!({"root":root,"project":args.get("project")})
                } else if let Some(path) = args.get("input") {
                    read_json(Path::new(path))?
                } else {
                    json!({"boundary":"discovery"})
                };
                (root.join("intent-records"), command, input)
            };
            if let Some(path) = output {
                let destination = resolve(Path::new(path))?;
                if destination.starts_with(&store) {
                    return Err(IntentError::new(
                        "invalid_input",
                        "Output cannot overwrite the record authority",
                    ));
                }
                let context = if operation == "init" {
                    let root = resolve(Path::new(input["root"].as_str().ok_or_else(|| {
                        IntentError::new("invalid_input", "Initialization needs an authority root")
                    })?))?;
                    let project = input["project"]
                        .as_str()
                        .map(|name| resolve(&root.join(name)))
                        .transpose()?;
                    crate::core::AuthorityContext { root, project }
                } else {
                    crate::core::store::Store::read_context(&store)?
                };
                let root = &context.root;
                inputs.extend(
                    workspace::inventory(root, &[])?
                        .iter()
                        .map(|p| resolve(&root.join(p)))
                        .collect::<Result<BTreeSet<_>>>()?,
                );
                inputs.extend(crate::review::protected_paths(root, None)?);
                for dependency in a(&input["inputs"]) {
                    if let Some(name) = dependency["path"].as_str() {
                        inputs.insert(resolve(&root.join(name))?);
                    }
                }
                for key in ["result_path"] {
                    if let Some(name) = input[key].as_str() {
                        inputs.insert(resolve(&root.join(name))?);
                    }
                }
                if matches!(operation, "query" | "body") {
                    let authority = crate::core::store::Store::load(&store)?;
                    let mut retained: Vec<crate::core::RetainedInput> = authority
                        .records()?
                        .into_iter()
                        .flat_map(|record| record.content.inputs)
                        .collect();
                    if let Some(snapshot) = input["snapshot"].as_str() {
                        let snapshot: Value =
                            serde_json::from_slice(&authority.snapshot_bytes(snapshot)?)?;
                        retained.extend(serde_json::from_value::<Vec<crate::core::RetainedInput>>(
                            snapshot["inputs"].clone(),
                        )?);
                    }
                    for input in retained {
                        if let Some(path) = input.path {
                            inputs.insert(resolve(&root.join(path))?);
                        }
                    }
                } else if let Some(project) = crate::core::authority::project(&context)? {
                    let (_, module, _, targets) =
                        workspace::load(root, Some(&project), None, allium_binary)?;
                    inputs.extend(allium::protected_paths(&root.join(project), &module)?);
                    protect_artifacts(&mut inputs, &targets)?;
                }
                if operation == "run" {
                    let cwd = resolve(&root.join(input["cwd"].as_str().unwrap_or(".")))?;
                    protect_artifacts(
                        &mut inputs,
                        &json!([{"cwd":cwd,"command":input["argv"],"artifacts":[]}]),
                    )?;
                    if let Some(executable) = input["argv"][0].as_str().filter(|v| v.contains('/'))
                    {
                        inputs.insert(resolve(&cwd.join(executable))?);
                    }
                }
            }
            protect(output, &inputs, None)?;
            Ok((0, crate::core::execute(&store, operation, &input)?))
        }
        "authority" => {
            let root = resolve(Path::new(args.required("root")?))?;
            inputs.extend(crate::authority::protected_paths(&root)?);
            protect(output, &inputs, None)?;
            let result = crate::authority::inspect(&root)?;
            Ok((
                i32::from(args.get("check").is_some() && result["status"] == "drift"),
                result,
            ))
        }
        command if command.starts_with("work-") => {
            crate::work_execution::execute(command, &args.values, &inputs)
        }
        "review-init" | "review-record" | "review-baseline" | "review-check" => {
            let root = resolve(Path::new(args.required("root")?))?;
            let incoming = args
                .get("record")
                .map(|file| read_json(Path::new(file)))
                .transpose()?;
            inputs.extend(crate::review::protected_paths(&root, incoming.as_ref())?);
            for file in workspace::inventory(&root, &[])? {
                inputs.insert(resolve(&root.join(file))?);
            }
            for file in args
                .many("test")
                .into_iter()
                .chain(args.many("helper"))
                .chain(args.get("reconciliation").map(str::to_owned))
            {
                inputs.insert(resolve(&root.join(file))?);
            }
            if output.is_some()
                && (command != "review-init"
                    || !workspace::discover(&root, None, None)?["project"].is_null())
            {
                protect_workspace_inputs(&root, allium_binary, &mut inputs)?;
            }
            protect(output, &inputs, None)?;
            let result = match command {
                "review-init" => crate::review::initialize(&root)?,
                "review-record" => crate::review::append(
                    &root,
                    incoming.as_ref().unwrap(),
                    args.required("expected")?,
                    allium_binary,
                )?,
                "review-baseline" => crate::review::capture(
                    &root,
                    &json!(args.many("focus")),
                    &json!(args.many("target")),
                    &json!(args.many("test")),
                    &json!(args.many("helper")),
                    args.required("reconciliation")?,
                    &json!({"id":args.required("test-author")?,"kind":args.required("test-author-kind")?}),
                    allium_binary,
                )?,
                _ => crate::review::inspect(
                    &root,
                    &json!(args.many("focus")),
                    &json!(args.many("target")),
                    args.required("phase")?,
                    allium_binary,
                )?,
            };
            Ok((i32::from(result["status"] == "blocked"), result))
        }
        "workspace-init" | "discover" | "workspace-view" | "workspace-graph" | "loop-prepare"
        | "loop-read" | "loop-checkpoint" | "loop-ingest" | "loop-check" => {
            let root = resolve(Path::new(args.required("root")?))?;
            inputs.extend(crate::review::protected_paths(&root, None)?);
            let runtime = util::root_path()?;
            inputs.extend(
                util::files(&runtime.join("vendor/allium"))?
                    .into_iter()
                    .map(|path| resolve(&path))
                    .collect::<Result<BTreeSet<_>>>()?,
            );
            for path in ["allium-workflow.lock.json", "allium-tools.lock.json"] {
                inputs.insert(resolve(&runtime.join(path))?);
            }
            if !matches!(command, "workspace-init" | "discover") {
                inputs.insert(allium::tool(allium_binary)?.0);
            }
            for path in args.many("receipt") {
                inputs.insert(resolve(Path::new(&path))?);
            }
            inputs.extend(
                workspace::inventory(&root, &[])?
                    .iter()
                    .map(|path| resolve(&root.join(path)))
                    .collect::<Result<BTreeSet<_>>>()?,
            );
            if command == "workspace-init" {
                if let Some(output) = output {
                    if resolve(Path::new(output))?.starts_with(&root) {
                        return Err(IntentError::new(
                            "invalid_input",
                            "Write scaffold command output outside the new workspace",
                        ));
                    }
                }
                protect(output, &inputs, None)?;
                return Ok((0, workspace::scaffold(&root, args.required("namespace")?)?));
            }
            if command == "discover" {
                protect(output, &inputs, None)?;
                let result = workspace::discover(&root, args.get("project"), args.get("manifest"))?;
                for file in a(&result["files"]) {
                    inputs.insert(resolve(&root.join(s(&file["path"])))?);
                }
                protect(output, &inputs, None)?;
                return Ok((0, result));
            }
            if command.starts_with("loop-") {
                if output.is_some() && command != "loop-read" {
                    protect_workspace_inputs(&root, allium_binary, &mut inputs)?;
                }
                let binary = json!(args.get("allium"));
                let root_value = json!(root.to_string_lossy());
                if command == "loop-prepare" {
                    protect(output, &inputs, None)?;
                    let result = crate::workflow::rpc(
                        "prepare",
                        &[
                            root_value,
                            json!(args.required("goal")?),
                            json!(args.required("slug")?),
                            json!(args.many("focus")),
                            json!(args.many("target")),
                            binary,
                            json!(args.get("context-format").unwrap_or("compact")),
                            args.integer("max-bytes", Some(16384))?,
                        ],
                        &json!({"phase":args.get("phase")}),
                    )?;
                    if result["schema"] == "intent-review-check/1" {
                        return Ok((1, result));
                    }
                    protect_request(&root, &result, &mut inputs)?;
                    protect(output, &inputs, None)?;
                    return Ok((0, result));
                }
                if matches!(command, "loop-checkpoint" | "loop-read") {
                    let request = read_json(Path::new(args.required("request")?))?;
                    crate::workflow::validate_request(&request)?;
                    if command == "loop-read" && output.is_some() {
                        if request.get("cache").is_some() {
                            inputs.extend(crate::context_cache::protected_paths(&root, &request)?);
                        } else {
                            protect_workspace_inputs(&root, allium_binary, &mut inputs)?;
                        }
                    }
                    protect_request(&root, &request, &mut inputs)?;
                    protect(output, &inputs, None)?;
                    let result = if command == "loop-checkpoint" {
                        crate::workflow::rpc(
                            "checkpoint",
                            &[root_value, request, binary],
                            &json!({}),
                        )?
                    } else {
                        crate::workflow::rpc(
                            "read_context",
                            &[
                                root_value,
                                request,
                                json!(args.required("resource")?),
                                json!(args.get("cursor")),
                                args.integer("max-bytes", Some(16384))?,
                                binary,
                            ],
                            &json!({}),
                        )?
                    };
                    return Ok((0, result));
                }
                if command == "loop-ingest" {
                    let point = read_json(Path::new(args.required("checkpoint")?))?;
                    crate::workflow::validate_checkpoint(&point)?;
                    protect_checkpoint(&root, &point, &mut inputs)?;
                    protect(output, &inputs, None)?;
                    let result =
                        crate::workflow::rpc("ingest", &[root_value, point, binary], &json!({}))?;
                    return Ok((i32::from(result["status"] != "witness-pass"), result));
                }
                let receipt = crate::workflow::validate_receipt(&read_json(Path::new(
                    args.required("receipt")?,
                ))?)?;
                protect_checkpoint(&root, &receipt["checkpoint"], &mut inputs)?;
                protect(output, &inputs, None)?;
                let result =
                    crate::workflow::rpc("assess", &[root_value, receipt, binary], &json!({}))?;
                return Ok((
                    i32::from(
                        result["freshness"] != "current" || result["status"] != "witness-pass",
                    ),
                    result,
                ));
            }
            let (workspace, module, linked, targets) = workspace::load(
                &root,
                args.get("project"),
                args.get("manifest"),
                allium_binary,
            )?;
            for file in a(&workspace["files"]) {
                inputs.insert(resolve(&root.join(s(&file["path"])))?);
            }
            inputs.extend(allium::protected_paths(
                &root.join(s(&workspace["project"])),
                &module,
            )?);
            protect_artifacts(&mut inputs, &targets)?;
            protect(output, &inputs, None)?;
            if command == "workspace-view" {
                let mut result = workspace::views(&workspace, &linked, &targets)?;
                if let Some(axis) = args.get("by") {
                    result["views"] = json!({axis: result["views"][axis]});
                }
                Ok((0, result))
            } else {
                let mut loops = Vec::new();
                for path in args.many("receipt") {
                    let receipt = read_json(Path::new(&path))?;
                    let status = crate::workflow::rpc(
                        "assess",
                        &[
                            json!(root.to_string_lossy()),
                            receipt.clone(),
                            json!(args.get("allium")),
                        ],
                        &json!({}),
                    )?;
                    protect_checkpoint(&root, &receipt["checkpoint"], &mut inputs)?;
                    loops.push(json!([receipt, status["freshness"]]));
                }
                protect(output, &inputs, None)?;
                Ok((
                    0,
                    build(
                        &linked,
                        &targets,
                        load_evidence(args)?.as_ref(),
                        args.get("registry"),
                        &json!([]),
                        Some((&workspace, &root)),
                        &json!(loops),
                    )?,
                ))
            }
        }
        "lower" | "allium-lower" | "graph" | "verify" | "check" | "plan" | "requirements" => {
            let binary = allium::tool(allium_binary)?.0;
            inputs.insert(binary.clone());
            let project = Path::new(args.required("project")?);
            let repository = args.get("repository").map(Path::new);
            let module = if let Some(repository) = repository {
                let module = allium::lower_commit(
                    repository,
                    args.get("candidate").unwrap_or("HEAD"),
                    args.required("project")?,
                    Some(&binary),
                )?;
                inputs.extend(allium::protected_paths(&repository.join(project), &module)?);
                module
            } else {
                if args
                    .get("candidate")
                    .is_some_and(|candidate| candidate != "HEAD")
                {
                    return Err(IntentError::new(
                        "invalid_input",
                        "--candidate requires --repository",
                    ));
                }
                let module = allium::lower(project, Some(&binary))?;
                inputs.extend(allium::protected_paths(project, &module)?);
                module
            };
            let linked = frontend::to_linked(&module)?;
            let targets = if let Some(manifest) = args.get("manifest") {
                inputs.insert(resolve(Path::new(manifest))?);
                crate::verification::load_manifest(Path::new(manifest), &linked)?
            } else {
                json!([])
            };
            protect_artifacts(&mut inputs, &targets)?;
            protect(output, &inputs, repository)?;
            match command {
                "lower" | "allium-lower" => Ok((
                    i32::from(
                        !a(&module["diagnostics"]).is_empty()
                            || module["references_complete"] != true,
                    ),
                    module,
                )),
                "requirements" => {
                    let needed = crate::verification::requirements(&linked)?;
                    let nodes: BTreeMap<_, _> = a(&linked["nodes"])
                        .iter()
                        .map(|node| (s(&node["id"]), node))
                        .collect();
                    let template: Vec<_> = needed.as_object().unwrap().iter().map(|(id, requirements)| json!({"id": id, "intent_id": id,
                        "covers": a(requirements).iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), "against": nodes[id.as_str()]["closure_hash"]})).collect();
                    Ok((
                        0,
                        json!({"schema": "intent-coverage-plan/1", "graph_fingerprint": linked["fingerprint"], "requirements": needed,"obligation_refs":crate::traceability::obligations(&linked)?,
                        "subjects": crate::verification::subjects(&linked)?, "review_template": template,
                        "assurance": "template for reviewed test mappings; not implemented tests or evidence"}),
                    ))
                }
                "verify" => {
                    let result = crate::verification::rpc(
                        "verify",
                        &[linked.clone(), targets.clone()],
                        &json!({}),
                    )?;
                    let report = analyze(&linked, &targets, Some(&result), None)?;
                    Ok((
                        i32::from(
                            a(&report["rows"])
                                .iter()
                                .any(|row| row["evidence"] != "passing-tests"),
                        ),
                        result,
                    ))
                }
                "graph" => {
                    let attempts = args
                        .many("attempt")
                        .iter()
                        .map(|path| read_json(Path::new(path)))
                        .collect::<Result<Vec<_>>>()?;
                    Ok((
                        0,
                        build(
                            &linked,
                            &targets,
                            load_evidence(args)?.as_ref(),
                            args.get("registry"),
                            &json!(attempts),
                            None,
                            &json!([]),
                        )?,
                    ))
                }
                _ => {
                    let basis = args
                        .get("registry")
                        .map(|path| crate::registry::rpc("load", &[json!(path)], &json!({})))
                        .transpose()?;
                    let report = analyze(
                        &linked,
                        &targets,
                        load_evidence(args)?.as_ref(),
                        basis.as_ref().map(|state| &state["basis"]),
                    )?;
                    if command == "plan" {
                        Ok((0, crate::service::plan(&report)?))
                    } else {
                        Ok((
                            i32::from(a(&report["diagnostics"]).iter().any(|diagnostic| {
                                matches!(
                                    s(&diagnostic["severity"]),
                                    "unresolved" | "conflicting" | "error"
                                )
                            })),
                            report,
                        ))
                    }
                }
            }
        }
        "module-check" | "module-graph" => {
            let module = read_json(Path::new(args.required("module")?))?;
            frontend::validate(&module)?;
            let linked = frontend::to_linked(&module)?;
            let targets = if let Some(manifest) = args.get("manifest") {
                inputs.insert(resolve(Path::new(manifest))?);
                crate::verification::load_manifest(Path::new(manifest), &linked)?
            } else {
                json!([])
            };
            protect_artifacts(&mut inputs, &targets)?;
            protect(output, &inputs, None)?;
            if command == "module-check" {
                Ok((
                    0,
                    json!({"valid": true, "snapshot": module["snapshot"]["fingerprint"]}),
                ))
            } else {
                Ok((
                    0,
                    build(
                        &linked,
                        &targets,
                        load_evidence(args)?.as_ref(),
                        None,
                        &json!([]),
                        None,
                        &json!([]),
                    )?,
                ))
            }
        }
        "graph-check" | "trace" | "context" | "context-read" | "context-check" => {
            protect(output, &inputs, None)?;
            let graph = read_json(Path::new(args.required("graph")?))?;
            match command {
                "graph-check" => {
                    crate::context_graph::validate(&graph)?;
                    Ok((
                        0,
                        json!({"valid": true, "fingerprint": graph["fingerprint"], "authenticated": false}),
                    ))
                }
                "trace" => Ok((
                    0,
                    crate::context_graph::rpc(
                        "trace",
                        &[graph, json!(args.required("intent")?)],
                        &json!({}),
                    )?,
                )),
                "context" => {
                    let values = vec![
                        graph,
                        json!(args.many("focus")),
                        json!(args.get("purpose").unwrap_or("design")),
                        args.integer("max-definitions", None)?,
                    ];
                    let result = if args.get("format") == Some("full") {
                        crate::context_graph::rpc("context", &values, &json!({}))?
                    } else {
                        let mut values = values;
                        values.push(args.integer("max-bytes", Some(16384))?);
                        crate::retrieval::rpc("compact", &values, &json!({}))?
                    };
                    Ok((0, result))
                }
                "context-read" => Ok((
                    0,
                    crate::retrieval::rpc(
                        "read",
                        &[
                            graph,
                            read_json(Path::new(args.required("packet")?))?,
                            json!(args.required("resource")?),
                            json!(args.get("cursor")),
                            args.integer("max-bytes", Some(16384))?,
                        ],
                        &json!({}),
                    )?,
                )),
                _ => {
                    let result = crate::context_graph::rpc(
                        "check_context",
                        &[read_json(Path::new(args.required("packet")?))?, graph],
                        &json!({}),
                    )?;
                    Ok((i32::from(result["status"] == "stale"), result))
                }
            }
        }
        "git-init" | "git-show" | "git-propose" | "git-verify" | "git-review" | "git-adopt"
        | "git-graph" => {
            let repo = resolve(Path::new(args.required("repository")?))?;
            protect(output, &inputs, Some(&repo))?;
            let repo_value = json!(repo.to_string_lossy());
            let configuration = if command == "git-init" {
                json!({"project": args.required("project")?, "manifest": args.required("manifest")?})
            } else {
                crate::git_registry::rpc("configuration", &[repo_value.clone()], &json!({}))?
            };
            let source = if let Some(candidate) = args.get("candidate") {
                candidate.to_string()
            } else if let Some(attempt) = args.get("attempt") {
                s(&read_json(Path::new(attempt))?["source_commit"]).to_string()
            } else {
                s(
                    &crate::git_registry::rpc("load", &[repo_value.clone()], &json!({}))?["basis"]
                        ["source_commit"],
                )
                .to_string()
            };
            {
                let candidate =
                    crate::git_registry::candidate(&repo, &source, Some(&configuration))?;
                for path in a(&candidate.linked["documents"]) {
                    inputs.insert(resolve(&repo.join(s(path)))?);
                }
                inputs.insert(resolve(&repo.join(s(&configuration["manifest"])))?);
                inputs.insert(resolve(&repo.join(crate::git_registry::MARKER))?);
                inputs.insert(resolve(&repo.join(crate::review::FILE))?);
                if output.is_some() {
                    protect_snapshot_review(&repo, candidate.snapshot.path(), &mut inputs)?;
                }
                for target in a(&candidate.targets) {
                    for artifact in a(&target["artifacts"]) {
                        let path = Path::new(s(&target["cwd"])).join(s(artifact));
                        let relative =
                            path.strip_prefix(candidate.snapshot.path()).map_err(|_| {
                                IntentError::new(
                                    "invalid_git_registry",
                                    "Artifacts must stay inside the committed snapshot",
                                )
                            })?;
                        inputs.insert(resolve(&repo.join(relative))?);
                    }
                }
            }
            if output.is_some() {
                inputs.extend(crate::review::protected_paths(&repo, None)?);
                if command != "git-init" {
                    let accepted =
                        crate::git_registry::snapshot(&repo, s(&configuration["accepted_ref"]))?;
                    protect_snapshot_review(&repo, accepted.path(), &mut inputs)?;
                }
            }
            protect(output, &inputs, Some(&repo))?;
            let (code, result) = match command {
                "git-init" => (
                    0,
                    crate::git_registry::rpc(
                        "initialize",
                        &[
                            repo_value,
                            json!(source),
                            json!(args.required("project")?),
                            json!(args.required("manifest")?),
                            json!(args.required("scope")?),
                            json!(args.many("required-goal")),
                            json!(args.many("required-target")),
                            json!(args
                                .get("accepted-ref")
                                .unwrap_or("refs/heads/intent-accepted")),
                        ],
                        &json!({"require_loop": args.get("require-loop") == Some("true"), "require_review": args.get("require-review") == Some("true")}),
                    )?,
                ),
                "git-show" => (0, crate::registry::rpc("show", &[repo_value], &json!({}))?),
                "git-propose" => (
                    0,
                    crate::git_registry::rpc(
                        "prepare",
                        &[
                            repo_value,
                            json!(source),
                            selections(&args.many("select"))?,
                            json!(args.required("kind")?),
                        ],
                        &json!({}),
                    )?,
                ),
                "git-verify" => {
                    let evidence = crate::git_registry::rpc(
                        "verify_candidate",
                        &[repo_value, json!(source)],
                        &json!({}),
                    )?;
                    let candidate = crate::git_registry::candidate(&repo, &source, None)?;
                    let report =
                        analyze(&candidate.linked, &candidate.targets, Some(&evidence), None)?;
                    (
                        i32::from(
                            a(&report["rows"])
                                .iter()
                                .any(|row| row["evidence"] != "passing-tests"),
                        ),
                        evidence,
                    )
                }
                "git-graph" => {
                    let attempts = args
                        .many("attempt")
                        .iter()
                        .map(|path| read_json(Path::new(path)))
                        .collect::<Result<Vec<_>>>()?;
                    (
                        0,
                        crate::git_registry::rpc(
                            "graph",
                            &[
                                repo_value,
                                json!(source),
                                load_evidence(args)?.unwrap_or(Value::Null),
                                json!(attempts),
                            ],
                            &json!({}),
                        )?,
                    )
                }
                _ => {
                    let attempt = read_json(Path::new(args.required("attempt")?))?;
                    let evidence = load_evidence(args)?.unwrap_or(Value::Null);
                    let receipt = args
                        .get("loop-receipt")
                        .map(|path| read_json(Path::new(path)))
                        .transpose()?
                        .unwrap_or(Value::Null);
                    let result = if command == "git-adopt" {
                        crate::git_registry::rpc(
                            "adopt",
                            &[
                                repo_value,
                                attempt,
                                evidence,
                                json!(args.required("reason")?),
                                receipt,
                            ],
                            &json!({}),
                        )?
                    } else {
                        crate::git_registry::rpc(
                            "review",
                            &[repo_value, attempt, evidence, receipt],
                            &json!({}),
                        )?
                    };
                    (i32::from(result["adoption"] == "blocked"), result)
                }
            };
            Ok((code, result))
        }
        _ => Err(IntentError::new(
            "invalid_input",
            format!("Unknown command: {command}"),
        )),
    }
}

/// Returns captured output for both the actual CLI and the direct test boundary.
pub fn execute(argv: &[String]) -> (i32, String, String) {
    const TOP_HELP: &str = r#"Intent — Allium-driven development with evidence and Git adoption.

Usage:
  intent ACTION [options]              Routine authoring workflow
  intent advanced COMMAND [options]    Lower-level interfaces

Actions: setup, select, alternatives, choose, tests, review,
         prepare, run, status, accept, explore

Start here:
  intent setup
  intent status
  intent prepare --goal GOAL
  intent explore

Omitted --root uses the nearest configured workspace or current directory.
Run `intent setup --help` for action options and `intent advanced --help` for
lower-level groups.
"#;
    const ADVANCED_HELP: &str = r#"Lower-level Intent interfaces

Usage: intent advanced COMMAND [options]

Workspace and discovery:
  workspace-init, discover, workspace-view, workspace-graph
Evidence and governance:
  init, status, run, query, complete, core, authority
  review-init, review-record, review-baseline, review-check
Allium and context:
  allium-lower, lower, module-check, module-graph, requirements
  verify, check, plan, graph, graph-check, trace
  link, context, context-read, context-check
Agent loop:
  loop-prepare, loop-read, loop-checkpoint, loop-ingest, loop-check
Git adoption:
  git-init, git-show, git-propose, git-verify, git-review
  git-adopt, git-graph
Local work:
  work-create, work-show, work-status, work-launch, work-resume
  work-cancel, work-hold, work-release, work-recover
  work-candidate, work-complete

Use `intent --help` for routine work.
"#;
    if argv.first().is_some_and(|arg| arg == "help") {
        if argv.get(1).is_some_and(|a| a == "explore") {
            return (0, crate::explorer::HELP.to_owned(), String::new());
        }
        let mut args = argv[1..].to_vec();
        args.push("--help".into());
        return execute(&args);
    }
    if argv.is_empty() {
        return (0, TOP_HELP.to_string(), String::new());
    }
    if argv.first().is_some_and(|arg| arg == "advanced") {
        if argv.len() > 1
            && matches!(
                argv[1].as_str(),
                "author"
                    | "advanced"
                    | "setup"
                    | "select"
                    | "alternatives"
                    | "choose"
                    | "tests"
                    | "review"
                    | "prepare"
                    | "accept"
            )
        {
            let error = IntentError::new(
                "invalid_input",
                "Choose a lower-level command after advanced; use intent ACTION for routine authoring",
            );
            return (
                2,
                String::new(),
                util::pretty(&json!({"error": error.detail})),
            );
        }
        if argv.len() == 1 || matches!(argv[1].as_str(), "--help" | "-h") {
            return (0, ADVANCED_HELP.to_string(), String::new());
        }
        if argv[2..]
            .iter()
            .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
        {
            return crate::cli_presentation::advanced_help(&argv[1..]);
        }
        if argv[1] == "link" {
            return crate::authoring::execute(&argv[1..]);
        }
        return execute_lower(&argv[1..]);
    }
    if argv.first().is_some_and(|arg| {
        matches!(
            arg.as_str(),
            "setup"
                | "select"
                | "alternatives"
                | "choose"
                | "tests"
                | "review"
                | "prepare"
                | "run"
                | "status"
                | "accept"
        )
    }) {
        return crate::authoring::execute(argv);
    }
    if argv.len() == 1 && matches!(argv[0].as_str(), "--help" | "-h") {
        return (0, TOP_HELP.to_string(), String::new());
    }
    let error = IntentError::new("invalid_input", format!("Unknown command: {}", argv[0]));
    crate::cli_presentation::error(argv, &error)
}

fn execute_lower(argv: &[String]) -> (i32, String, String) {
    let normalized;
    let argv = if argv.first().is_some_and(|v| v == "core")
        && argv.get(1).is_some_and(|v| !v.starts_with('-'))
    {
        normalized = [
            vec![
                "core".to_string(),
                "--operation".to_string(),
                argv[1].clone(),
            ],
            argv[2..].to_vec(),
        ]
        .concat();
        normalized.as_slice()
    } else {
        argv
    };
    match parse(argv).and_then(|args| {
        let (code, result) = run(&args)?;
        if let Some(output) = args.get("output") {
            protect_runtime(Some(output), args.get("allium").map(Path::new))?;
            write_json(Path::new(output), &result)?;
            Ok((code, util::pretty(&json!({"output": output, "exit_code": code, "summary": result.get("summary").unwrap_or(&Value::Null)}))))
        } else { Ok((code, util::pretty(&result))) }
    }) {
        Ok((code, stdout)) => (code, stdout, String::new()),
        Err(error) => (2, String::new(), util::pretty(&json!({"error": error.detail}))),
    }
}
