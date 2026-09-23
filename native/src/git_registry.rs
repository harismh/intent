//! Exact committed snapshots and compare-and-swap adoption on a dedicated Git ref.
use crate::util::*;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const MARKER: &str = ".intent/accepted.json";
pub const CONFIG: &str = "intent-registry.json";
fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_git_registry")
}
pub fn relative(value: &str) -> bool {
    !value.trim().is_empty()
        && !Path::new(value).is_absolute()
        && !Path::new(value)
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        && !value.starts_with(".git/")
}
pub fn git(
    repo: &Path,
    args: &[String],
    input: Option<&[u8]>,
    env: &BTreeMap<String, String>,
    ok: &[i32],
) -> Result<Vec<u8>> {
    let mut callback_args = vec![json!(repo.to_string_lossy())];
    callback_args.extend(args.iter().map(|x| json!(x)));
    if let Some(result) = callback(
        "git_registry.git",
        Value::Array(callback_args),
        json!({"input":input.map(byte_value),"env":env,"ok":ok}),
    ) {
        return value_bytes(&result?);
    }
    let mut command = vec![
        "git".into(),
        "-C".into(),
        repo.to_string_lossy().into_owned(),
    ];
    command.extend_from_slice(args);
    let result = run_env(&command, None, input, 60, env)
        .map_err(|e| IntentError::new("git_error", e.to_string()))?;
    require(
        ok.contains(&result.status),
        if result.stderr.trim().is_empty() {
            "Git command failed"
        } else {
            result.stderr.trim()
        },
        "git_error",
    )?;
    Ok(result.stdout_bytes)
}
pub fn command(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    git(
        repo,
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        None,
        &BTreeMap::new(),
        &[0],
    )
}
pub fn command_text(repo: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(command(repo, args)?)
        .map(|v| v.trim().to_string())
        .map_err(|e| IntentError::new("git_error", e.to_string()))
}
pub fn commit(repo: &Path, reference: &str) -> Result<String> {
    check(
        !reference.trim().is_empty() && !reference.starts_with('-'),
        "Expected a Git revision",
    )?;
    command_text(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ],
    )
}
pub struct Snapshot {
    directory: TempDir,
    _execution: crate::execution_context::SnapshotAnchor,
    pub source: String,
}
impl Snapshot {
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
}
pub fn snapshot(repo: &Path, reference: &str) -> Result<Snapshot> {
    let source = commit(repo, reference)?;
    let directory = TempDir::new("intent-git-snapshot-")?;
    let listing = command(repo, &["ls-tree", "-rz", &source])?;
    for record in listing.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let tab = record
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(|| IntentError::new("git_error", "Malformed Git tree record"))?;
        let metadata = std::str::from_utf8(&record[..tab])
            .map_err(|e| IntentError::new("git_error", e.to_string()))?;
        let name = std::str::from_utf8(&record[tab + 1..])
            .map_err(|e| IntentError::new("git_error", e.to_string()))?;
        let fields: Vec<_> = metadata.split_whitespace().collect();
        check(relative(name), "Unsafe snapshot path")?;
        check(
            fields.len() == 3 && fields[1] == "blob" && ["100644", "100755"].contains(&fields[0]),
            "Snapshot symlinks, submodules and special files need an adapter",
        )?;
        let destination = directory.path().join(name);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::write(
            &destination,
            command(repo, &["cat-file", "blob", fields[2]])?,
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                &destination,
                fs::Permissions::from_mode(if fields[0] == "100755" { 0o755 } else { 0o644 }),
            )?;
        }
    }
    let execution = crate::execution_context::SnapshotAnchor::new(directory.path(), repo)?;
    Ok(Snapshot {
        directory,
        source,
        _execution: execution,
    })
}
pub fn config_path(repo: &Path) -> Result<PathBuf> {
    Ok(resolve(&repo.join(command_text(repo, &["rev-parse", "--git-common-dir"])?))?.join(CONFIG))
}

pub fn configured(repo: &Path) -> bool {
    repo.exists()
        && !repo.join("registry.json").exists()
        && config_path(repo).is_ok_and(|path| path.is_file())
}
pub fn configuration(repo: &Path) -> Result<Value> {
    let value = read_json(&config_path(repo)?)?;
    let fields = [
        "schema",
        "scope",
        "accepted_ref",
        "project",
        "manifest",
        "required_goals",
        "required_targets",
        "authority",
    ];
    check(
        value.as_object().is_some_and(|m| {
            fields.iter().all(|key| m.contains_key(*key))
                && m.keys().all(|key| {
                    fields.contains(&key.as_str())
                        || key == "require_loop"
                        || key == "require_review"
                })
        }) && value["schema"] == "intent-git-registry/2",
        "Invalid Git registry configuration",
    )?;
    check(
        value.get("require_loop").is_none_or(Value::is_boolean),
        "Invalid workflow policy",
    )?;
    check(
        value.get("require_review").is_none_or(Value::is_boolean),
        "Invalid review policy",
    )?;
    check(
        text(&value["scope"]) && value["authority"] == "local-repository-access",
        "Invalid scope/authority",
    )?;
    check(
        text(&value["accepted_ref"]) && s(&value["accepted_ref"]).starts_with("refs/heads/"),
        "Invalid accepted branch ref",
    )?;
    check(
        command(repo, &["check-ref-format", s(&value["accepted_ref"])])?.is_empty(),
        "Invalid accepted branch ref",
    )?;
    check(
        relative(s(&value["project"])) && relative(s(&value["manifest"])),
        "Project inputs must be relative repository paths",
    )?;
    check(
        strings(&value["required_goals"], true) && strings(&value["required_targets"], true),
        "Required review scope must be explicit",
    )?;
    Ok(value)
}
pub fn authority(config: &Value) -> Value {
    Value::Object(
        [
            "scope",
            "accepted_ref",
            "required_goals",
            "required_targets",
            "authority",
            "require_loop",
            "require_review",
        ]
        .into_iter()
        .filter_map(|key| config.get(key).map(|value| (key.to_owned(), value.clone())))
        .collect(),
    )
}
pub fn anchored(value: &Value, root: &Path, source: &str) -> Value {
    match value {
        Value::Object(map) => {
            let mut result: Value = Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), anchored(v, root, source)))
                    .collect(),
            );
            if let Some(file) = result["file"].as_str().map(PathBuf::from) {
                if file.is_absolute() {
                    if let Ok(path) = file.strip_prefix(root) {
                        result["file"] = json!(path.to_string_lossy());
                        result["commit"] = json!(source);
                    }
                }
            }
            if let Some(document) = result["document"].as_str().map(PathBuf::from) {
                if let Ok(path) = document.strip_prefix(root) {
                    result["document"] = json!(path.to_string_lossy());
                }
            }
            result
        }
        Value::Array(values) => {
            Value::Array(values.iter().map(|v| anchored(v, root, source)).collect())
        }
        _ => value.clone(),
    }
}
pub struct Candidate {
    pub linked: Value,
    pub targets: Value,
    pub snapshot: Snapshot,
    pub source: String,
}
impl Candidate {
    pub fn path(&self) -> &Path {
        self.snapshot.path()
    }
}
pub fn candidate(repo: &Path, source: &str, config: Option<&Value>) -> Result<Candidate> {
    let config = match config {
        Some(value) => value.clone(),
        None => configuration(repo)?,
    };
    let snapshot = snapshot(repo, source)?;
    let source = snapshot.source.clone();
    let root = snapshot.path();
    let project = root.join(s(&config["project"]));
    let project_root = project.parent().unwrap();
    let module = crate::allium::lower_with_commit(&project, None, Some(&source))?;
    let mut graph = crate::frontend::to_linked(&module)?;
    graph["documents"] = json!(a(&graph["documents"])
        .iter()
        .map(|p| project_root.join(s(p)).to_string_lossy().into_owned())
        .collect::<Vec<_>>());
    for node in graph["nodes"].as_array_mut().unwrap() {
        node["source"]["file"] = json!(project_root
            .join(s(&node["source"]["file"]))
            .to_string_lossy());
        node["document"] = json!(project_root.join(s(&node["document"])).to_string_lossy());
    }
    let targets = crate::verification::load_manifest_context(
        &root.join(s(&config["manifest"])),
        &graph,
        Some((root, repo)),
    )?;
    for target in a(&targets) {
        for artifact in a(&target["artifacts"]) {
            check(
                resolve(&Path::new(s(&target["cwd"])).join(s(artifact)))?.starts_with(root),
                "Artifacts must stay inside the committed snapshot",
            )?;
        }
    }
    graph = anchored(&graph, root, &source);
    let documents = a(&graph["documents"])
        .iter()
        .map(|p| {
            Path::new(s(p))
                .strip_prefix(root)
                .map(|p| json!(p.to_string_lossy()))
                .map_err(|_| {
                    IntentError::new("invalid_git_registry", "Snapshot document left root")
                })
        })
        .collect::<Result<Vec<_>>>()?;
    graph["documents"] = json!(documents);
    graph["source_commit"] = json!(source);
    Ok(Candidate {
        linked: graph,
        targets,
        snapshot,
        source,
    })
}
pub fn revision(repo: &Path, identity: &str) -> Result<Value> {
    check(
        crate::registry::basis_reference(&json!(identity)),
        "Invalid accepted commit ID",
    )?;
    check(
        commit(repo, identity)? == identity,
        "Accepted commit IDs must be full hashes",
    )?;
    let parsed = (|| {
        let bytes = command(repo, &["show", &format!("{identity}:{MARKER}")])?;
        parse_json(
            &String::from_utf8(bytes)
                .map_err(|e| IntentError::new("invalid_git_registry", e.to_string()))?,
        )
    })();
    let body = parsed.map_err(|_| {
        IntentError::new(
            "invalid_git_registry",
            "Commit has no valid accepted-state record",
        )
    })?;
    check(
        body.is_object()
            && body["schema"] == "intent-basis/2"
            && body["kind"] == "accepted_revision",
        "Invalid accepted-state record",
    )?;
    let fields = [
        "schema",
        "kind",
        "revision",
        "scope",
        "parent",
        "source_commit",
        "authority_fingerprint",
        "selections",
        "projection",
        "targets",
        "graph",
        "evidence",
        "decision",
    ];
    check(
        fields.iter().all(|key| body.get(*key).is_some())
            && text(&body["scope"])
            && crate::registry::basis_reference(&body["source_commit"])
            && (body["parent"].is_null() || crate::registry::basis_reference(&body["parent"])),
        "Missing or invalid accepted-state fields",
    )?;
    check(
        nonnegative_integer(&body["revision"])
            && body["projection"].is_object()
            && body["selections"].is_object(),
        "Invalid accepted projection",
    )?;
    let parents = command_text(repo, &["rev-list", "--parents", "-n", "1", identity])?;
    let parents = parents.split_whitespace().skip(1).collect::<Vec<_>>();
    check(
        body["parent"].is_null() || parents.contains(&s(&body["parent"])),
        "Recorded basis is not a Git parent",
    )?;
    check(
        parents.contains(&s(&body["source_commit"])) || body["source_commit"] == body["parent"],
        "Source snapshot is not a Git parent",
    )?;
    Ok(body)
}
pub fn load(repo: &Path) -> Result<Value> {
    let repo = resolve(repo)?;
    let config = configuration(&repo)?;
    let head = commit(&repo, s(&config["accepted_ref"]))?;
    let body = revision(&repo, &head)?;
    let auth = authority(&config);
    check(
        body["scope"] == auth["scope"] && body["authority_fingerprint"] == digest(&auth),
        "Accepted state disagrees with repository policy configuration",
    )?;
    Ok(
        json!({"path":repo,"basis_id":head,"basis":body,"authority":auth,"backend":"git","configuration":config}),
    )
}
pub fn review_required(state: &Value) -> bool {
    // The accepted observation persists a later opt-in without a separate,
    // non-atomic configuration write. Every subsequent adoption retains it.
    state["configuration"]["require_review"] == true
        || state["basis"].get("review_governance").is_some()
}
pub fn store_commit(
    repo: &Path,
    source: &str,
    body: &Value,
    message: &str,
    parents: &[String],
) -> Result<String> {
    let blob = git(
        repo,
        &["hash-object".into(), "-w".into(), "--stdin".into()],
        Some(pretty(body).as_bytes()),
        &BTreeMap::new(),
        &[0],
    )?;
    let blob = String::from_utf8_lossy(&blob).trim().to_owned();
    let directory = TempDir::new("intent-git-index-")?;
    let env = BTreeMap::from([(
        "GIT_INDEX_FILE".into(),
        directory
            .path()
            .join("index")
            .to_string_lossy()
            .into_owned(),
    )]);
    git(repo, &["read-tree".into(), source.into()], None, &env, &[0])?;
    git(
        repo,
        &[
            "update-index".into(),
            "--add".into(),
            "--cacheinfo".into(),
            format!("100644,{blob},{MARKER}"),
        ],
        None,
        &env,
        &[0],
    )?;
    let tree = git(repo, &["write-tree".into()], None, &env, &[0])?;
    let tree = String::from_utf8_lossy(&tree).trim().to_owned();
    drop(directory);
    let mut args = vec!["commit-tree".into(), tree];
    let mut seen = std::collections::BTreeSet::new();
    for parent in parents {
        if seen.insert(parent) {
            args.extend(["-p".into(), parent.clone()]);
        }
    }
    Ok(String::from_utf8_lossy(&git(
        repo,
        &args,
        Some(format!("{message}\n").as_bytes()),
        &BTreeMap::new(),
        &[0],
    )?)
    .trim()
    .to_owned())
}
pub fn initialize(
    repo: &Path,
    source: &str,
    project: &str,
    manifest: &str,
    scope: &str,
    required_goals: &Value,
    required_targets: &Value,
    accepted_ref: &str,
    require_loop: bool,
) -> Result<Value> {
    initialize_with_review(
        repo,
        source,
        project,
        manifest,
        scope,
        required_goals,
        required_targets,
        accepted_ref,
        require_loop,
        false,
    )
}
pub fn initialize_with_review(
    repo: &Path,
    source: &str,
    project: &str,
    manifest: &str,
    scope: &str,
    required_goals: &Value,
    required_targets: &Value,
    accepted_ref: &str,
    require_loop: bool,
    require_review: bool,
) -> Result<Value> {
    let repo = resolve(repo)?;
    let path = config_path(&repo)?;
    check(
        !path.exists(),
        "Repository already has an intent configuration",
    )?;
    let source = commit(&repo, source)?;
    check(
        accepted_ref.starts_with("refs/heads/"),
        "Use a dedicated refs/heads/ accepted ref",
    )?;
    command(&repo, &["check-ref-format", accepted_ref])?;
    git(
        &repo,
        &[
            "show-ref".into(),
            "--verify".into(),
            "--quiet".into(),
            accepted_ref.into(),
        ],
        None,
        &BTreeMap::new(),
        &[0, 1],
    )?;
    let probe = run(
        &[
            "git".into(),
            "-C".into(),
            repo.to_string_lossy().into_owned(),
            "rev-parse".into(),
            "--verify".into(),
            accepted_ref.into(),
        ],
        None,
        None,
        60,
    )?;
    check(
        probe.status != 0,
        "Accepted ref already exists; initialization never replaces it",
    )?;
    let mut config = json!({"schema":"intent-git-registry/2","scope":scope,"accepted_ref":accepted_ref,"project":project,"manifest":manifest,"required_goals":required_goals,"required_targets":required_targets,"authority":"local-repository-access"});
    if require_loop {
        config["require_loop"] = json!(true);
    }
    {
        let snapshot = snapshot(&repo, &source)?;
        if require_review || crate::review::load(snapshot.path())?.is_some() {
            config["require_review"] = json!(true);
        }
    }
    check(
        !scope.trim().is_empty()
            && relative(project)
            && relative(manifest)
            && strings(required_goals, true)
            && strings(required_targets, true),
        "Invalid project configuration",
    )?;
    {
        let candidate = candidate(&repo, &source, Some(&config))?;
        check(
            a(required_goals).iter().all(|goal| {
                a(&candidate.linked["nodes"])
                    .iter()
                    .any(|n| n["id"] == *goal && n["kind"] == "goal")
            }),
            "Required goal absent from source snapshot",
        )?;
        check(
            a(required_targets)
                .iter()
                .all(|target| a(&candidate.targets).iter().any(|t| t["id"] == *target)),
            "Required target absent from source snapshot",
        )?;
    }
    let auth = authority(&config);
    let body = json!({"schema":"intent-basis/2","kind":"accepted_revision","revision":0,"scope":scope,"parent":null,"source_commit":source,"authority_fingerprint":digest(&auth),"selections":{},"projection":{},"targets":{},"graph":null,"evidence":null,"decision":null});
    let identity = store_commit(
        &repo,
        &source,
        &body,
        "Initialize intent accepted basis",
        &[source.clone()],
    )?;
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(pretty(&config).as_bytes())?;
    }
    if let Err(error) = command(
        &repo,
        &[
            "update-ref",
            accepted_ref,
            &identity,
            &"0".repeat(identity.len()),
        ],
    ) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(
        json!({"backend":"git","repository":repo,"accepted_ref":accepted_ref,"basis_id":identity,"source_commit":source}),
    )
}
pub fn prepare(repo: &Path, source: &str, selections: &Value, kind: &str) -> Result<Value> {
    let state = load(repo)?;
    let candidate = candidate(repo, source, Some(&state["configuration"]))?;
    crate::registry::prepare(
        &candidate.linked,
        &candidate.targets,
        &state,
        selections,
        kind,
    )
}
pub fn verify_candidate(repo: &Path, source: &str) -> Result<Value> {
    let config = configuration(repo)?;
    let candidate = candidate(repo, source, Some(&config))?;
    let mut value = anchored(
        &crate::verification::verify(&candidate.linked, &candidate.targets)?,
        candidate.path(),
        &candidate.source,
    );
    value["source_snapshot"] =
        json!({"commit":candidate.source,"configuration_fingerprint":digest(&config)});
    Ok(value)
}
pub fn evaluated(
    repo: &Path,
    attempt: &Value,
    evidence: Option<&Value>,
    state: &Value,
    graph: &Value,
    targets: &Value,
    workflow: Option<&Value>,
) -> Result<Value> {
    crate::registry::validate_attempt(attempt)?;
    check(
        attempt["schema"] == "intent-attempt/3",
        "Git attempts must pin their source commit",
    )?;
    let mut result = crate::registry::review(graph, targets, evidence, state, attempt)?;
    let blockers = result["blockers"].as_array_mut().unwrap();
    if graph["source_commit"] != attempt["source_commit"] {
        blockers.push(
            json!({"code":"changed_attempt","message":"Graph is not the pinned source commit"}),
        );
    }
    if attempt["configuration_fingerprint"] != digest(&state["configuration"]) {
        blockers.push(json!({"code":"changed_configuration","message":"Project configuration changed after preparation"}));
    }
    let expected = json!({"commit":attempt["source_commit"],"configuration_fingerprint":digest(&state["configuration"])});
    if evidence.is_none_or(|e| e["source_snapshot"] != expected) {
        blockers.push(json!({"code":"wrong_source_snapshot","message":"Evidence must identify the proposed committed snapshot"}));
    }
    if workflow.is_some() || state["configuration"]["require_loop"] == true {
        let issues = crate::workflow::adoption_blockers(
            workflow,
            graph,
            targets,
            s(&attempt["source_commit"]),
            &result["projection"],
        )?;
        result["blockers"]
            .as_array_mut()
            .unwrap()
            .extend(a(&issues).iter().cloned());
    }
    let finding_issues = crate::core::gate::adoption_blockers(
        repo,
        s(&attempt["source_commit"]),
        state,
        &result["projection"],
        &attempt["targets"],
    )?;
    result["blockers"]
        .as_array_mut()
        .unwrap()
        .extend(finding_issues);
    let governance_snapshot = snapshot(repo, s(&attempt["source_commit"]))?;
    // Both native judgments and imported wire metadata use the same gate. An
    // invalid authority must be assessed as blocked rather than treated absent.
    let candidate_has_review =
        crate::review::load(governance_snapshot.path()).map_or(true, |store| store.is_some());
    if review_required(state) || candidate_has_review {
        let observation = crate::review::adoption(
            repo,
            s(&attempt["source_commit"]),
            state,
            graph,
            targets,
            &result["projection"],
        )?;
        result["blockers"]
            .as_array_mut()
            .unwrap()
            .extend(a(&observation["diagnostics"]).iter().cloned());
        result["review_governance"] = observation;
    }
    result["adoption"] = json!(if a(&result["blockers"]).is_empty() {
        "ready-for-decision"
    } else {
        "blocked"
    });
    Ok(result)
}
pub fn review(
    repo: &Path,
    attempt: &Value,
    evidence: Option<&Value>,
    workflow: Option<&Value>,
) -> Result<Value> {
    crate::registry::validate_attempt(attempt)?;
    check(
        attempt["schema"] == "intent-attempt/3",
        "Expected a Git attempt",
    )?;
    let state = load(repo)?;
    let candidate = candidate(
        repo,
        s(&attempt["source_commit"]),
        Some(&state["configuration"]),
    )?;
    evaluated(
        repo,
        attempt,
        evidence,
        &state,
        &candidate.linked,
        &candidate.targets,
        workflow,
    )
}
pub fn adopt(
    repo: &Path,
    attempt: &Value,
    evidence: Option<&Value>,
    reason: &str,
    workflow: Option<&Value>,
) -> Result<Value> {
    crate::registry::validate_attempt(attempt)?;
    check(
        attempt["schema"] == "intent-attempt/3" && !reason.trim().is_empty(),
        "Git adoption requires a pinned attempt and reason",
    )?;
    let state = load(repo)?;
    let candidate = candidate(
        repo,
        s(&attempt["source_commit"]),
        Some(&state["configuration"]),
    )?;
    let mut result = evaluated(
        repo,
        attempt,
        evidence,
        &state,
        &candidate.linked,
        &candidate.targets,
        workflow,
    )?;
    if !a(&result["blockers"]).is_empty() {
        return Ok(result);
    }
    let actor = command_text(repo, &["var", "GIT_COMMITTER_IDENT"])?;
    let decision = json!({"kind":"adoption_decision","actor":actor,"scope":state["authority"]["scope"],"permission":attempt["change_kind"],"attempt_id":attempt["id"],"basis_id":state["basis_id"],"authority_fingerprint":digest(&state["authority"]),"reason":reason,"created_at":timestamp()});
    let projection = &result["projection"];
    let mut body = json!({"schema":"intent-basis/2","kind":"accepted_revision","revision":increment_integer(&state["basis"]["revision"])?,"scope":state["authority"]["scope"],"parent":state["basis_id"],"source_commit":candidate.source,"authority_fingerprint":digest(&state["authority"]),"selections":attempt["selections"],"projection":projection,"targets":attempt["targets"],
        "graph":{"nodes":a(&candidate.linked["nodes"]).iter().filter(|n|projection.get(s(&n["id"])).is_some()).collect::<Vec<_>>(),"edges":a(&candidate.linked["edges"]).iter().filter(|e|projection.get(s(&e["from"])).is_some()&&projection.get(s(&e["to"])).is_some()).collect::<Vec<_>>()},
        "evidence":{"fingerprint":digest(evidence.unwrap()),"document":evidence},"decision":decision,"attempt":attempt});
    if let Some(workflow) = workflow {
        body["workflow"] = workflow.clone();
    }
    if let Some(review) = result.get("review_governance") {
        body["review_governance"] = review.clone();
    }
    let identity = store_commit(
        repo,
        &candidate.source,
        &body,
        reason,
        &[s(&state["basis_id"]).into(), candidate.source.clone()],
    )?;
    let publication = (|| {
        check(
            configuration(repo)? == state["configuration"],
            "Configuration changed during adoption",
        )?;
        command(
            repo,
            &[
                "update-ref",
                s(&state["configuration"]["accepted_ref"]),
                &identity,
                s(&state["basis_id"]),
            ],
        )?;
        Ok::<(), IntentError>(())
    })();
    if publication.is_err() {
        result["adoption"] = json!("blocked");
        result["blockers"].as_array_mut().unwrap().push(json!({"code":"stale_basis","message":"Accepted ref or configuration changed during adoption; review again"}));
        return Ok(result);
    }
    for (key,value) in json!({"adoption":"adopted","authorized":true,"authority":"local-repository-access","accepted_basis_id":identity,"revision":body["revision"],"decision":decision}).as_object().unwrap(){result[key]=value.clone();}
    Ok(result)
}
pub fn graph(
    repo: &Path,
    source: &str,
    evidence: Option<&Value>,
    attempts: &Value,
) -> Result<Value> {
    let candidate = candidate(repo, source, None)?;
    crate::context_graph::rpc(
        "build",
        &[
            candidate.linked.clone(),
            candidate.targets.clone(),
            evidence.cloned().unwrap_or(Value::Null),
            json!(repo),
            attempts.clone(),
        ],
        &json!({}),
    )
}
pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    let repo = path_arg(&get(0, "repo", Value::Null))?;
    match function {
        "config_path" => Ok(json!(config_path(&repo)?)),
        "configuration" => configuration(&repo),
        "load" => load(&repo),
        "revision" => revision(&repo, s(&get(1, "identity", Value::Null))),
        "initialize" => initialize_with_review(
            &repo,
            s(&get(1, "source", Value::Null)),
            s(&get(2, "project", Value::Null)),
            s(&get(3, "manifest", Value::Null)),
            s(&get(4, "scope", Value::Null)),
            &get(5, "required_goals", Value::Null),
            &get(6, "required_targets", Value::Null),
            s(&get(7, "accepted_ref", json!("refs/heads/intent-accepted"))),
            get(8, "require_loop", json!(false)) == true,
            get(9, "require_review", json!(false)) == true,
        ),
        "prepare" => prepare(
            &repo,
            s(&get(1, "source", Value::Null)),
            &get(2, "selections", Value::Null),
            s(&get(3, "kind", Value::Null)),
        ),
        "verify_candidate" => verify_candidate(&repo, s(&get(1, "source", Value::Null))),
        "review" | "adopt" => {
            let attempt = get(1, "attempt", Value::Null);
            let evidence = get(2, "evidence", Value::Null);
            let workflow = get(
                if function == "adopt" { 4 } else { 3 },
                "workflow",
                Value::Null,
            );
            let evidence = (!evidence.is_null()).then_some(&evidence);
            let workflow = (!workflow.is_null()).then_some(&workflow);
            if function == "review" {
                review(&repo, &attempt, evidence, workflow)
            } else {
                adopt(
                    &repo,
                    &attempt,
                    evidence,
                    s(&get(3, "reason", Value::Null)),
                    workflow,
                )
            }
        }
        "graph" => {
            let evidence = get(2, "evidence", Value::Null);
            graph(
                &repo,
                s(&get(1, "source", Value::Null)),
                (!evidence.is_null()).then_some(&evidence),
                &get(3, "attempts", json!([])),
            )
        }
        "store_commit" => {
            let parents = get(4, "parents", json!([]));
            let parents = a(&parents)
                .iter()
                .map(|v| s(v).to_owned())
                .collect::<Vec<_>>();
            Ok(json!(store_commit(
                &repo,
                s(&get(1, "source", Value::Null)),
                &get(2, "body", Value::Null),
                s(&get(3, "message", Value::Null)),
                &parents
            )?))
        }
        "git" => {
            let arguments = args
                .iter()
                .skip(1)
                .map(|v| s(v).to_owned())
                .collect::<Vec<_>>();
            let input = get(usize::MAX, "input", Value::Null);
            let bytes = value_bytes(&input)?;
            let environment = get(usize::MAX, "env", json!({}));
            let env = environment
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), s(v).into())).collect())
                .unwrap_or_default();
            let ok = get(usize::MAX, "ok", json!([0]));
            let ok = a(&ok)
                .iter()
                .filter_map(Value::as_i64)
                .map(|n| n as i32)
                .collect::<Vec<_>>();
            Ok(byte_value(&git(
                &repo,
                &arguments,
                (!input.is_null()).then_some(bytes.as_slice()),
                &env,
                &ok,
            )?))
        }
        _ => Err(IntentError::new(
            "not_implemented",
            format!("git_registry.{function} is not implemented"),
        )),
    }
}
