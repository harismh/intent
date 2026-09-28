//! Source-first command adapter. Choices, reviews, observations and adoption stay
//! in the existing core/review/Git authorities. Local support is only navigation.
use crate::core::{store::Store, Record, RecordData};
use crate::{
    allium, authoring_journey, authoring_prepare, core, frontend, git_registry, review, util::*,
    verification, workspace, Result,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const SUPPORT: &str = ".intent/authoring/support.json";
const CATALOG: &str = ".intent/authoring/catalog.json";
const GOAL: &str = "author.goal:";
const REFINEMENT: &str = "author.refinement:";
const CHOICE: &str = "author.choice:";
#[derive(Default)]
struct Args {
    action: String,
    values: BTreeMap<String, Vec<String>>,
}
impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.values
            .get(k)
            .and_then(|v| v.last())
            .map(String::as_str)
    }
    fn required(&self, k: &str) -> Result<&str> {
        self.get(k)
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| IntentError::new("invalid_input", format!("--{k} is required")))
    }
    fn many(&self, k: &str) -> Vec<String> {
        self.values.get(k).cloned().unwrap_or_default()
    }
    fn actor(&self) -> Result<Value> {
        let kind = self.required("kind")?;
        require(
            ["human", "agent"].contains(&kind),
            "Contributor kind must be human or agent",
            "invalid_input",
        )?;
        Ok(json!({"id":self.required("by")?,"kind":kind}))
    }
}
pub(crate) fn options(action: &str) -> Result<BTreeSet<&'static str>> {
    let mut allowed: BTreeSet<&str> = ["root", "json", "output", "verbose", "quiet"]
        .into_iter()
        .collect();
    let extra: &[&str] = match action {
        "setup" => &[
            "spec",
            "project",
            "manifest",
            "namespace",
            "target",
            "command",
            "arg",
            "artifact",
            "adapter",
            "timeout-ms",
        ],
        "alternatives" | "choose" => &["intent", "candidate", "by", "kind", "reason"],
        "select" => &["source", "by", "kind", "reason"],
        "tests" => &[
            "candidate",
            "target",
            "test",
            "helper",
            "case",
            "covers",
            "reconciliation",
            "by",
            "kind",
            "reason",
        ],
        "link" => &[
            "target", "intent", "role", "check", "path", "line", "remove",
        ],
        "review" => &[
            "candidate",
            "target",
            "by",
            "kind",
            "verdict",
            "summary",
            "expectations",
            "coverage",
            "observation",
            "judgment",
        ],
        "run" => &["candidate", "target"],
        "prepare" => &["goal", "slug", "phase", "focus", "target"],
        "status" => &["intent", "candidate", "target", "history"],
        "accept" => &["commit", "reason", "loop-receipt"],
        _ => {
            return Err(IntentError::new(
                "invalid_input",
                format!("Unknown action {action}"),
            ))
        }
    };
    allowed.extend(extra);
    Ok(allowed)
}

pub(crate) fn repeated(action: &str, key: &str) -> bool {
    [
        "spec", "arg", "artifact", "test", "helper", "case", "covers",
    ]
    .contains(&key)
        || (action == "prepare" && ["focus", "target"].contains(&key))
        || (key == "candidate" && action == "alternatives")
}
fn parse(argv: &[String]) -> Result<Args> {
    let action = argv
        .first()
        .ok_or_else(|| IntentError::new("invalid_input", "Choose an action"))?
        .clone();
    let allowed = options(&action)?;
    let mut args = Args {
        action,
        ..Args::default()
    };
    let mut n = 1;
    while n < argv.len() {
        let raw = argv[n].strip_prefix("--").ok_or_else(|| {
            IntentError::new("invalid_input", format!("Expected flag: {}", argv[n]))
        })?;
        let (k, v) = raw
            .split_once('=')
            .map(|(k, v)| (k, Some(v)))
            .unwrap_or((raw, None));
        require(
            allowed.contains(k),
            &format!("Unknown argument --{k}"),
            "invalid_input",
        )?;
        let value = if ["json", "history", "remove", "verbose", "quiet"].contains(&k) {
            require(v.is_none(), "Flag takes no value", "invalid_input")?;
            "true".into()
        } else if let Some(v) = v {
            v.into()
        } else {
            n += 1;
            argv.get(n)
                .filter(|v| !v.starts_with("--"))
                .cloned()
                .ok_or_else(|| {
                    IntentError::new("invalid_input", format!("--{k} requires a value"))
                })?
        };
        let repeated = repeated(&args.action, k);
        if repeated {
            args.values.entry(k.into()).or_default().push(value);
        } else {
            require(
                !args.values.contains_key(k),
                &format!("Duplicate --{k}"),
                "invalid_input",
            )?;
            args.values.insert(k.into(), vec![value]);
        }
        n += 1;
    }
    Ok(args)
}
fn result(
    action: &str,
    state: &str,
    summary: impl Into<String>,
    next: Option<&str>,
    details: Value,
) -> Value {
    json!({"schema":"intent-authoring-result/1","action":action,"state":state,"summary":summary.into(),"next_action":next,"details":details})
}
fn blocked(action: &str, message: impl Into<String>, details: Value) -> (i32, Value) {
    let message = message.into();
    (
        1,
        result(action, "blocked", &message, Some(&message), details),
    )
}
fn invalid(message: impl Into<String>) -> IntentError {
    IntentError::new("invalid_authoring", message)
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.is_file() && fs::read(path)? == bytes {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Destination needs a directory"))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".authoring-{}", unique_id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&temp, path)?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
fn save(root: &Path, path: &str, value: &Value) -> Result<()> {
    if path == SUPPORT {
        for (key, plan) in value["plans"]
            .as_object()
            .ok_or_else(|| invalid("Missing support plans"))?
        {
            let authority = store(root)?;
            let id = format!("author.plan:{key}");
            let previous = authority.head_record(&id)?;
            let bytes = core::store::canonical(plan)?;
            let body = authority.put_body(&bytes, "application/json")?;
            if previous.as_ref().is_some_and(
                |r| matches!(&r.content.payload, RecordData::SupportPlan(d) if d.body == body),
            ) {
                continue;
            }
            require(
                previous
                    .as_ref()
                    .is_none_or(|r| matches!(r.content.payload, RecordData::SupportPlan(_))),
                "Plan identity has another authority",
                "invalid_authoring",
            )?;
            authority.publish(core::RecordContent {
                schema: core::store::RECORD_SCHEMA.into(),
                id,
                predecessor: previous.map(|r| r.revision),
                category: core::Category::Derived,
                subject: s(&plan["candidate"]).into(),
                target: Some(s(&plan["target"]).into()),
                inputs: vec![],
                evidence: vec![],
                limits: vec![
                    "Proposed mapping; baseline and independent review determine current support."
                        .into(),
                ],
                payload: RecordData::SupportPlan(core::SupportPlanData { body }),
            })?;
        }
    }
    atomic(
        &workspace::relative(root, path, false)?,
        pretty(value).as_bytes(),
    )
}
fn support(root: &Path) -> Result<Value> {
    let p = workspace::relative(root, SUPPORT, false)?;
    let cached = if p.is_file() {
        read_json(&p).ok()
    } else {
        None
    };
    let mut value = cached
        .clone()
        .filter(|v| {
            v["schema"] == "intent-authoring-support/1"
                && v["plans"].is_object()
                && v["inspections"].is_object()
        })
        .unwrap_or_else(
            || json!({"schema":"intent-authoring-support/1","plans":{},"inspections":{}}),
        );
    // Legacy caches are read only until the next explicit mapping action. Once
    // native plans exist, the cache cannot add, remove or overwrite their authority.
    if root.join("intent-records/HEAD").is_file() {
        let authority = store(root)?;
        let mut plans = Map::new();
        for record in authority.records()? {
            if let RecordData::SupportPlan(data) = record.content.payload {
                let plan: Value = serde_json::from_slice(&authority.body(&data.body)?)?;
                plans.insert(plan_key(s(&plan["candidate"]), s(&plan["target"])), plan);
            }
        }
        if !plans.is_empty() {
            value["plans"] = Value::Object(plans);
        } else {
            require(!p.is_file() || cached.as_ref().is_some_and(|v|v["schema"]=="intent-authoring-support/1" && v["plans"].is_object() && v["inspections"].is_object()), "Invalid legacy authoring navigation; restore its retained baseline before migration", "invalid_authoring")?;
        }
    }
    Ok(value)
}
const PENDING_MAPPING: &str = ".intent/authoring/pending-mapping.json";
fn mapping_request(args: &Args) -> Value {
    json!(args
        .values
        .iter()
        .filter(|(key, _)| !["json", "output", "root", "verbose", "quiet"].contains(&key.as_str()))
        .collect::<BTreeMap<_, _>>())
}
fn begin_mapping(root: &Path, args: &Args) -> Result<()> {
    save(
        root,
        PENDING_MAPPING,
        &json!({"schema":"intent-pending-mapping/1","request":mapping_request(args)}),
    )
}
fn check_pending(root: &Path, args: &Args) -> Result<()> {
    let path = workspace::relative(root, PENDING_MAPPING, false)?;
    if path.is_file() && args.action != "status" {
        let pending = read_json(&path)?;
        require(args.action == "tests" && pending["request"] == mapping_request(args),
            "An interrupted mapping publication needs recovery: repeat the same intent tests command before other changes.", "incomplete_publication")?;
    }
    Ok(())
}
fn plan_key(candidate: &str, target: &str) -> String {
    digest(&json!([candidate, target]))
}
fn review_id(candidate: &str, target: &str) -> String {
    format!("author.review:{}", plan_key(candidate, target))
}
fn store(root: &Path) -> Result<Store> {
    Store::load(&root.join("intent-records"))
}
fn frame(root: &Path) -> Result<(Value, Value, Value, Value)> {
    workspace::load(root, None, None, None)
}
fn node<'a>(graph: &'a Value, id: &str) -> Result<&'a Value> {
    a(&graph["nodes"]).iter().find(|n|n["id"]==id).ok_or_else(||invalid(format!("Source declaration {id} is missing; run intent setup with the intended --spec files")))
}
fn source(root: &Path, n: &Value) -> Result<Value> {
    let path = s(&n["source"]["file"]);
    let text = fs::read_to_string(workspace::relative(root, path, true)?)?;
    let start = n["source"]["byte_start"].as_u64().unwrap_or(0) as usize;
    let end = n["source"]["byte_end"]
        .as_u64()
        .unwrap_or(text.len() as u64) as usize;
    let excerpt = text
        .get(start..end)
        .ok_or_else(|| invalid("Official source span is no longer current"))?;
    Ok(
        json!({"selector":format!("{path}#{}",s(&n["source"]["selector"])),"path":path,"line":n["source"]["line"],"name":n["name"],"text":excerpt}),
    )
}
fn resolve_source(root: &Path, graph: &Value, selector: &str) -> Result<Value> {
    let candidates: Vec<_> = a(&graph["nodes"])
        .iter()
        .filter(|n| {
            ["contract", "rule", "surface"].contains(&s(&n["kind"]))
                && (n["name"] == selector
                    || format!(
                        "{}#{}",
                        s(&n["source"]["file"]),
                        s(&n["source"]["selector"])
                    ) == selector)
        })
        .cloned()
        .collect();
    if candidates.len() != 1 {
        let options = candidates
            .iter()
            .map(|n| {
                format!(
                    "{}#{}",
                    s(&n["source"]["file"]),
                    s(&n["source"]["selector"])
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Err(invalid(format!(
            "Choose one Allium behavior for {selector}: {}",
            if options.is_empty() {
                "no matching declaration"
            } else {
                &options
            }
        )));
    }
    source(root, &candidates[0])?;
    Ok(candidates[0].clone())
}
fn current(store: &Store, r: &Record) -> bool {
    core::inputs::record_diagnostics(store, r).is_ok_and(|d| d.is_empty())
}
fn choose_record(root: &Path, intent: &str) -> Result<Option<Record>> {
    store(root)?.head_record(&format!("{CHOICE}{intent}"))
}
fn selected_ref(root: &Path, intent: &str) -> Result<Option<String>> {
    Ok(
        choose_record(root, intent)?.and_then(|r| match r.content.payload {
            RecordData::Decision(d) if d.status == core::DecisionStatus::Resolved => d.choice,
            _ => None,
        }),
    )
}
fn groups(graph: &Value) -> Vec<&Value> {
    a(&graph["nodes"])
        .iter()
        .filter(|n| n["kind"] == "goal" && s(&n["id"]).starts_with(GOAL))
        .collect()
}
fn group_for(graph: &Value, candidate: &str) -> Result<Value> {
    let rid = format!("{REFINEMENT}{candidate}");
    let refinement = node(graph, &rid)?;
    require(
        refinement["kind"] == "refinement",
        "Select this behavior with intent select or register alternatives first",
        "invalid_authoring",
    )?;
    Ok(refinement.clone())
}
fn record(
    root: &Path,
    id: &str,
    kind: &str,
    subject: &str,
    target: Option<&str>,
    inputs: Value,
    data: Value,
) -> Result<Record> {
    let authority = store(root)?;
    record_from(&authority, id, kind, subject, target, inputs, data)
}
// The caller may have validated a semantic judgment against this exact head.
// Never substitute a fresh store/head between that validation and publication.
fn record_from(
    authority: &Store,
    id: &str,
    kind: &str,
    subject: &str,
    target: Option<&str>,
    inputs: Value,
    data: Value,
) -> Result<Record> {
    let previous = authority.head_record(id)?;
    let value = core::execute(
        &authority.path,
        "record",
        &json!({"id":id,"kind":kind,"subject":subject,"target":target,"inputs":inputs,"data":data,"expected_revision":previous.map(|r|r.revision),"expected_store_revision":authority.revision}),
    )?;
    serde_json::from_value(value["record"].clone()).map_err(Into::into)
}
struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn lower_plan(root: &Path, config: &Value) -> Result<(Value, Value)> {
    let temp = TempFile(root.join(format!(".intent-author-plan-{}.json", unique_id())));
    fs::write(&temp.0, pretty(config))?;
    let module = allium::lower(&temp.0, None)?;
    require(
        !a(&module["diagnostics"])
            .iter()
            .any(|d| d["severity"] == "conflicting"),
        "Allium has structural errors; correct the named specification before setup",
        "invalid_authoring",
    )?;
    let graph = frontend::to_linked(&module)?;
    Ok((module, graph))
}
fn validate_source(root: &Path, file: &str) -> Result<()> {
    let text = fs::read_to_string(workspace::relative(root, file, true)?)?;
    let parsed = allium::parse_source(&text)?;
    require(
        a(&parsed["diagnostics"]).is_empty(),
        &format!("Invalid Allium source: {file}: {}", parsed["diagnostics"]),
        "invalid_authoring",
    )
}

fn inside_base(root: &Path, base: &Path, name: &str, exists: bool) -> Result<String> {
    let path = workspace::relative(root, name, exists)?;
    let relative = path
        .strip_prefix(base)
        .map_err(|_| invalid(format!("{name} must be inside {}", base.display())))?;
    Ok(relative
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/"))
}
fn from_base(root: &Path, base: &Path, name: &str, exists: bool) -> Result<String> {
    let prefix = base
        .strip_prefix(root)
        .map_err(|_| invalid("Configuration base leaves workspace"))?;
    let joined = prefix
        .join(name)
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    workspace::relative(root, &joined, exists)?;
    Ok(joined)
}
fn discover_config(
    root: &Path,
    config: &Value,
    args: &Args,
    flag: &str,
    standard: &str,
) -> Result<String> {
    if let Some(name) = args.get(flag).or_else(|| config[flag].as_str()) {
        workspace::relative(root, name, false)?;
        return Ok(name.into());
    }
    let explicit_roots: Vec<_> = ["spec_roots", "implementation_roots", "decision_roots"]
        .iter()
        .flat_map(|k| a(&config[*k]).iter().map(|v| s(v).to_owned()))
        .collect();
    let names: Vec<_> = workspace::inventory(root, &explicit_roots)?
        .into_iter()
        .filter(|p| Path::new(p).file_name().is_some_and(|n| n == standard))
        .collect();
    match names.as_slice() {
        [] => Ok(standard.into()),
        [name] => Ok(name.clone()),
        _ => Err(invalid(format!(
            "Choose --{flag} from {}",
            names.join(", ")
        ))),
    }
}
fn setup(root: &Path, args: &Args) -> Result<(i32, Value)> {
    // Recover discovery from an absent generated manifest without publishing first.
    let config_path = workspace::relative(root, workspace::CONFIG, false)?;
    let config = if config_path.is_file() {
        read_json(&config_path)?
    } else {
        json!({})
    };
    let project_name = discover_config(root, &config, args, "project", "project.json")?;
    let manifest_name = discover_config(root, &config, args, "manifest", "targets.json")?;
    let project_path = workspace::relative(root, &project_name, false)?;
    let manifest_path = workspace::relative(root, &manifest_name, false)?;
    let project_base = project_path.parent().unwrap();
    let manifest_base = manifest_path.parent().unwrap();
    require(manifest_path.is_file() || manifest_base == root, "New target manifests must have the workspace root as their parent; reuse an existing native layout with --manifest", "invalid_authoring")?;
    require(
        project_base.is_dir(),
        "The selected project parent directory must exist",
        "invalid_authoring",
    )?;
    let existing = project_path.is_file();
    let mut project = if existing {
        read_json(&project_path)?
    } else {
        json!({"schema":"intent-allium-project/1","namespace":args.get("namespace").unwrap_or_else(||root.file_name().and_then(|v|v.to_str()).unwrap_or("project")),"files":[],"identities":{},"catalogs":[]})
    };
    if let Some(namespace) = args.get("namespace") {
        require(
            !namespace.trim().is_empty(),
            "Namespace is required",
            "invalid_input",
        )?;
        project["namespace"] = json!(namespace);
    }
    let files = if !args.many("spec").is_empty() {
        args.many("spec")
            .iter()
            .map(|file| inside_base(root, project_base, file, true))
            .collect::<Result<Vec<_>>>()?
    } else if existing {
        a(&project["files"])
            .iter()
            .map(|x| s(x).to_owned())
            .collect()
    } else {
        let discovered = workspace::discover(root, None, None)?;
        a(&discovered["project_draft"]["files"])
            .iter()
            .map(|v| inside_base(root, project_base, s(v), true))
            .collect::<Result<Vec<_>>>()?
    };
    require(
        !files.is_empty(),
        "Choose Allium files with --spec PATH",
        "invalid_authoring",
    )?;
    for file in &files {
        let path = from_base(root, project_base, file, true)?;
        validate_source(root, &path)?;
    }
    project["files"] = json!(files);
    for file in a(&project["catalogs"]) {
        from_base(root, project_base, s(file), true)?;
    }
    let mut manifest = if manifest_path.is_file() {
        read_json(&manifest_path)?
    } else {
        json!({"schema":"intent-targets/4","targets":[]})
    };
    if let Some(id) = args.get("target") {
        require(
            !id.trim().is_empty(),
            "Target name is required",
            "invalid_input",
        )?;
        let position = a(&manifest["targets"]).iter().position(|t| t["id"] == id);
        let mut target=position.map(|n|manifest["targets"][n].clone()).unwrap_or_else(||json!({"id":id,"command":[],"artifacts":[],"bindings":{},"checks":[],"runner":{"adapter":"unittest","timeout_ms":10000}}));
        if position.is_none() && manifest["schema"] == "intent-targets/4" {
            target["artifact_links"] = json!([]);
        }
        if let Some(command) = args.get("command") {
            let mut argv = vec![command.to_owned()];
            argv.extend(args.many("arg"));
            target["command"] = json!(argv);
        } else {
            require(
                args.many("arg").is_empty(),
                "--arg requires an explicit --command",
                "invalid_input",
            )?;
        }
        if !args.many("artifact").is_empty() {
            target["artifacts"] = json!(args
                .many("artifact")
                .iter()
                .map(|p| inside_base(root, manifest_base, p, true))
                .collect::<Result<Vec<_>>>()?);
        }
        if let Some(adapter) = args.get("adapter") {
            target["runner"]["adapter"] = json!(adapter);
        }
        if let Some(timeout) = args.get("timeout-ms") {
            target["runner"]["timeout_ms"] = json!(timeout
                .parse::<u64>()
                .map_err(|_| invalid("Execution limit must be positive milliseconds"))?);
        }
        require(
            !a(&target["command"]).is_empty(),
            "Choose an explicit target --command",
            "invalid_authoring",
        )?;
        if position.is_none() {
            require(
                args.get("adapter").is_some() && !a(&target["artifacts"]).is_empty(),
                "New target needs --adapter and declared --artifact paths",
                "invalid_authoring",
            )?;
        }
        for artifact in a(&target["artifacts"]) {
            from_base(root, manifest_base, s(artifact), true)?;
        }
        if let Some(n) = position {
            manifest["targets"][n] = target;
        } else {
            manifest["targets"]
                .as_array_mut()
                .ok_or_else(|| invalid("Target list required"))?
                .push(target);
        }
        manifest["targets"]
            .as_array_mut()
            .unwrap()
            .sort_by(|a, b| s(&a["id"]).cmp(s(&b["id"])));
    }
    // Generate explicit identities through the official frontend, preserving only
    // independently retained matching declaration meanings during a move.
    let old_mappings = project["identities"]
        .as_object()
        .cloned()
        .ok_or_else(|| invalid("Project identities required"))?;
    let mut draft = project.clone();
    draft["catalogs"] = json!([]);
    draft["identities"] = json!({});
    let (module, _) = lower_plan(project_base, &draft)?;
    let available: BTreeMap<String, Value> = a(&module["definitions"])
        .iter()
        .map(|d| {
            (
                format!(
                    "{}#{}",
                    s(&d["source"]["file"]),
                    s(&d["source"]["selector"])
                ),
                d.clone(),
            )
        })
        .collect();
    let mut mappings = old_mappings.clone();
    let mut moves = Vec::new();
    let authority = if root.join("intent-records/HEAD").is_file() {
        Some(store(root)?)
    } else {
        None
    };
    // Positional selectors (notably OpenQuestion:0, OpenQuestion:1, ...) can
    // change when a sibling is removed or reordered. Match their retained
    // definition basis before assigning any old identity to a new position.
    let positional = |locator: &str| {
        locator
            .split_once('#')
            .and_then(|(_, selector)| selector.rsplit_once(':'))
            .is_some_and(|(_, index)| {
                !index.is_empty() && index.bytes().all(|c| c.is_ascii_digit())
            })
    };
    let file_present = |file: &str| {
        available
            .keys()
            .any(|locator| locator.starts_with(&format!("{file}#")))
    };
    let positioned: Vec<_> = old_mappings
        .iter()
        .filter(|(old, _)| {
            old.split_once('#')
                .is_some_and(|(file, _)| positional(old) && file_present(file))
        })
        .collect();
    for (old, _) in &positioned {
        mappings.remove(*old);
    }
    let retained = authority.as_ref().map(Store::records).transpose()?;
    for (old, id) in positioned {
        let (file, selector) = old.split_once('#').unwrap();
        let prefix = selector.rsplit_once(':').unwrap().0;
        let candidates: Vec<_> = available
            .keys()
            .filter(|new| {
                new.split_once('#').is_some_and(|(new_file, new_selector)| {
                    new_file == file
                        && new_selector
                            .rsplit_once(':')
                            .is_some_and(|(new_prefix, _)| new_prefix == prefix)
                })
            })
            .collect();
        let old_count = old_mappings
            .keys()
            .filter(|key| {
                key.split_once('#').is_some_and(|(f, sel)| {
                    f == file && sel.rsplit_once(':').is_some_and(|(p, _)| p == prefix)
                })
            })
            .count();
        let mut matches = Vec::new();
        if let Some(authority) = &authority {
            let mut bases = BTreeSet::new();
            if let Some(basis) = authority
                .head
                .initial_identities
                .get(s(id))
                .filter(|basis| basis.locator == *old)
            {
                bases.insert(basis.definition.clone());
            }
            for record in retained.as_ref().unwrap() {
                for input in &record.content.inputs {
                    if input.kind == core::InputKind::Definition
                        && input.key == format!("own:{}", s(id))
                        && input.resolver == "canonical:workspace"
                    {
                        bases.insert(input.digest.clone());
                    }
                }
            }
            // A declaration added after initial authority setup has no retained
            // definition basis yet. Its existing locator remains stable on an
            // unchanged rerun; a later positional shift cannot claim the old
            // identity without independent evidence.
            if !bases.is_empty() {
                for new in &candidates {
                    if mappings.contains_key(*new) {
                        continue;
                    }
                    let mut trial = project.clone();
                    let mut trial_map: Map<String, Value> = mappings
                        .iter()
                        .filter(|(locator, _)| available.contains_key(*locator))
                        .map(|(locator, id)| (locator.clone(), id.clone()))
                        .collect();
                    for candidate in &candidates {
                        trial_map.entry((*candidate).clone()).or_insert_with(|| {
                            json!(format!("author.probe:{}", digest(&json!(candidate))))
                        });
                    }
                    trial_map.insert((*new).clone(), id.clone());
                    trial["identities"] = Value::Object(trial_map);
                    let (_, graph) = lower_plan(project_base, &trial)?;
                    if let Ok(candidate) = node(&graph, s(id)) {
                        let hash = s(&candidate["own_hash"]);
                        if bases.contains(hash) {
                            matches.push(((*new).clone(), hash.to_owned()));
                        }
                    }
                }
            }
        }
        require(
            matches.len() <= 1,
            &format!(
                "Ambiguous positional identity {old}; matching declarations: {}",
                matches
                    .iter()
                    .map(|(new, _)| new.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "invalid_authoring",
        )?;
        if let Some((new, definition)) = matches.pop() {
            mappings.insert(new.clone(), id.clone());
            if new != *old {
                moves.push((s(id).to_owned(), old.clone(), new, definition));
            }
        } else if (authority.is_none() || old_count == candidates.len())
            && available.contains_key(old)
            && !mappings.contains_key(old)
            && match s(id).rsplit_once(":new:") {
                Some((_, suffix)) => {
                    let fingerprint = suffix.split_once(':').map(|(hash, _)| hash).unwrap_or("");
                    let current = source(root, &available[old])?;
                    digest(&json!(current["text"])) == fingerprint
                }
                None => true,
            }
        {
            // With no retained basis, or an unchanged positional cardinality,
            // keep a same-selector edit. A removed sibling instead retires an
            // unmatched old identity rather than binding it to a shifted peer.
            mappings.insert(old.clone(), id.clone());
        }
    }
    // A declaration removed from a still-present file has no current locator.
    // Historical identity bases remain retained in the core store.
    for old in old_mappings.keys() {
        if old
            .split_once('#')
            .is_some_and(|(file, _)| file_present(file))
            && !available.contains_key(old)
        {
            mappings.remove(old);
        }
    }
    let missing_files: BTreeSet<String> = mappings
        .keys()
        .filter(|old| !available.contains_key(*old))
        .filter_map(|old| old.split_once('#').map(|(file, _)| file.to_owned()))
        .collect();
    for old_file in missing_files {
        let authority = authority.as_ref().ok_or_else(|| {
            invalid(format!(
                "Source {old_file} moved without a retained definition basis"
            ))
        })?;
        let entries: Vec<_> = old_mappings
            .iter()
            .filter(|(old, _)| {
                old.split_once('#')
                    .is_some_and(|(file, _)| file == old_file)
            })
            .collect();
        // Own-definition identity includes explicit catalog relationships. The
        // initialized source hash predates those relationships, so consider all
        // independently retained producer bases, never a caller-supplied hash.
        let mut bases: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let retained = authority.records()?;
        for (old, id) in &entries {
            let mut definitions = BTreeSet::new();
            if let Some(b) = authority
                .head
                .initial_identities
                .get(s(id))
                .filter(|b| b.locator == **old)
            {
                definitions.insert(b.definition.clone());
            }
            for r in &retained {
                for input in &r.content.inputs {
                    if input.kind == core::InputKind::Definition
                        && input.key == format!("own:{}", s(id))
                        && input.resolver == "canonical:workspace"
                    {
                        definitions.insert(input.digest.clone());
                    }
                }
            }
            require(
                !definitions.is_empty(),
                &format!("No retained identity basis for {old}; inspect the source move"),
                "invalid_authoring",
            )?;
            bases.insert((*old).clone(), definitions);
        }
        let proposed_files: BTreeSet<String> = available
            .keys()
            .filter(|locator| !old_mappings.contains_key(*locator))
            .filter_map(|locator| locator.split_once('#').map(|(file, _)| file.to_owned()))
            .collect();
        let mut matches = Vec::new();
        for new_file in &proposed_files {
            if !entries.iter().all(|(old, _)| {
                available.contains_key(&format!("{new_file}#{}", old.split_once('#').unwrap().1))
            }) {
                continue;
            }
            let mut trial = project.clone();
            let mut trial_map: Map<String, Value> = mappings
                .iter()
                .filter(|(locator, _)| available.contains_key(*locator))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (old, id) in &entries {
                trial_map.insert(
                    format!("{new_file}#{}", old.split_once('#').unwrap().1),
                    (*id).clone(),
                );
            }
            trial["identities"] = Value::Object(trial_map);
            let (_, trial_graph) = lower_plan(project_base, &trial)?;
            if entries.iter().all(|(old, id)| {
                node(&trial_graph, s(id)).is_ok_and(|n| bases[*old].contains(s(&n["own_hash"])))
            }) {
                matches.push((new_file.clone(), trial_graph));
            }
        }
        if matches.len() != 1 {
            return Err(invalid(format!(
                "Choose a unique unchanged source move for {old_file}; candidates: {}",
                if matches.is_empty() {
                    proposed_files.into_iter().collect::<Vec<_>>().join(", ")
                } else {
                    matches
                        .iter()
                        .map(|(file, _)| file.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            )));
        }
        let (new_file, reconciled_graph) = matches.remove(0);
        for (old, id) in entries {
            let new = format!("{new_file}#{}", old.split_once('#').unwrap().1);
            mappings.remove(old);
            mappings.insert(new.clone(), id.clone());
            moves.push((
                s(id).to_owned(),
                old.clone(),
                new,
                s(&node(&reconciled_graph, s(id))?["own_hash"]).to_owned(),
            ));
        }
    }
    for (locator, d) in &available {
        if !mappings.contains_key(locator) {
            let default_id = d["id"].clone();
            let previously_used = old_mappings.values().any(|id| id == &default_id)
                || mappings.values().any(|id| id == &default_id);
            mappings.insert(
                locator.clone(),
                if positional(locator) && previously_used {
                    let excerpt = source(root, d)?;
                    json!(format!(
                        "{}:new:{}:{}",
                        s(&default_id),
                        digest(&json!(excerpt["text"])),
                        unique_id()
                    ))
                } else {
                    default_id
                },
            );
        }
    }
    project["identities"] = Value::Object(mappings);
    let (_, graph) = lower_plan(project_base, &project)?;
    if !a(&manifest["targets"]).is_empty() {
        let temp =
            TempFile(manifest_base.join(format!(".intent-author-target-{}.json", unique_id())));
        fs::write(&temp.0, pretty(&manifest))?;
        verification::load_manifest(&temp.0, &graph)?;
    }
    let mut config = if config.is_object() {
        config.clone()
    } else {
        json!({})
    };
    config["schema"] = json!("intent-workspace-config/1");
    config["namespace"] = project["namespace"].clone();
    config["project"] = json!(project_name);
    if !a(&manifest["targets"]).is_empty() {
        config["manifest"] = json!(manifest_name);
    }
    // All validation precedes publication; each support file uses durable rename.
    // Interrupted prefixes are repeatable from the same explicitly supplied plan.
    if moves.is_empty() {
        save(root, &project_name, &project)?;
    } else {
        crate::core::identity::reconcile_project(root, &project, &moves)?;
    }
    if !a(&manifest["targets"]).is_empty() {
        save(root, &manifest_name, &manifest)?;
    }
    save(root, workspace::CONFIG, &config)?;
    core::execute(
        &root.join("intent-records"),
        "init",
        &json!({"root":root,"project":project_name}),
    )?;
    if review::load(root)?.is_none() {
        review::initialize(root)?;
    }
    let configured_targets = a(&manifest["targets"]).len();
    Ok((
        0,
        result(
            "setup",
            "ready",
            if configured_targets == 0 {
                "Allium sources are configured; no implementation target is configured."
            } else {
                "Allium sources and implementation targets are configured."
            },
            Some(if configured_targets == 0 {
                "Select one authored behavior, then configure an implementation target before test review."
            } else {
                "Select one authored behavior or relate competing alternatives; inspect intent status for the next gate."
            }),
            json!({"project":project_name,"manifest":if a(&manifest["targets"]).is_empty(){Value::Null}else{json!(manifest_name)},"targets":a(&manifest["targets"]).iter().map(|t|t["id"].clone()).collect::<Vec<_>>(),"choices":[],"executed_commands":0}),
        ),
    ))
}

fn alternatives(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let actor = args.actor()?;
    let reason = args.required("reason")?;
    let (ws, _, graph, _) = frame(root)?;
    let direct = args.action == "select";
    let intent = resolve_source(
        root,
        &graph,
        args.required(if direct { "source" } else { "intent" })?,
    )?;
    let mut candidates = if direct {
        vec![intent.clone()]
    } else {
        Vec::new()
    };
    if !direct {
        for selector in args.many("candidate") {
            candidates.push(resolve_source(root, &graph, &selector)?);
        }
        require(
            candidates.len() >= 2,
            "Register at least two candidate behaviors; use intent select for one behavior",
            "invalid_authoring",
        )?;
    }
    let ids: BTreeSet<_> = candidates.iter().map(|n| s(&n["id"])).collect();
    require(
        ids.len() == candidates.len() && (direct || !ids.contains(s(&intent["id"]))),
        "Candidates must be distinct behaviors other than the desired intent",
        "invalid_authoring",
    )?;
    let p = root.join(s(&ws["project"]));
    let mut project = read_json(&p)?;
    let catalog_name = from_base(root, p.parent().unwrap(), CATALOG, false)?;
    let catalog_path = workspace::relative(root, &catalog_name, false)?;
    let mut catalog = if catalog_path.is_file() {
        read_json(&catalog_path)?
    } else {
        json!({"schema":"intent-catalog/1","goals":[],"refinements":[]})
    };
    let goal = format!("{GOAL}{}", s(&intent["id"]));
    if !a(&catalog["goals"]).iter().any(|g| g["id"] == goal) {
        require(
            !a(&graph["nodes"]).iter().any(|n| n["id"] == goal),
            "Generated goal conflicts with existing authored meaning",
            "invalid_authoring",
        )?;
        catalog["goals"].as_array_mut().unwrap().push(json!({"id":goal,"revision":1,"name":intent["name"],"meaning":format!("Authored intent declaration {}. Behavioral text remains in Allium.",s(&intent["id"]))}));
    }
    for candidate in &candidates {
        let id = format!("{REFINEMENT}{}", s(&candidate["id"]));
        if !a(&catalog["refinements"]).iter().any(|r| r["id"] == id) {
            require(
                !a(&graph["nodes"]).iter().any(|n| n["id"] == id),
                "Generated refinement conflicts with existing authored meaning",
                "invalid_authoring",
            )?;
            catalog["refinements"].as_array_mut().unwrap().push(json!({"id":id,"revision":1,"name":candidate["name"],"meaning":format!("Candidate declaration {}; relationship reviewed by {} ({}): {reason}",s(&candidate["id"]),s(&actor["id"]),s(&actor["kind"])),"goal":goal,"obligations":[candidate["id"]]}));
        } else {
            require(
                a(&catalog["refinements"])
                    .iter()
                    .find(|r| r["id"] == id)
                    .unwrap()["goal"]
                    == goal,
                "Candidate already belongs to another intent group; preserve that relationship",
                "invalid_authoring",
            )?;
        }
    }
    if !a(&project["catalogs"]).contains(&json!(CATALOG)) {
        project["catalogs"]
            .as_array_mut()
            .ok_or_else(|| invalid("Catalog list required"))?
            .push(json!(CATALOG));
    }
    save(root, &catalog_name, &catalog)?;
    atomic(&p, pretty(&project).as_bytes())?;
    let (_, _, graph, _) = frame(root)?;
    for candidate in &candidates {
        let subject = format!("{REFINEMENT}{}", s(&candidate["id"]));
        let id = format!("author.requirement:{}", s(&candidate["id"]));
        let authority = store(root)?;
        if authority
            .head_record(&id)?
            .is_none_or(|r| !current(&authority, &r))
        {
            record(
                root,
                &id,
                "requirement",
                &subject,
                None,
                json!([{"kind":"definition","key":intent["id"]}]),
                json!({"summary":format!("{} interprets {}. {} ({}) supplied the relationship: {reason}. Source meanings remain in their Allium declarations.",s(&candidate["name"]),s(&intent["name"]),s(&actor["id"]),s(&actor["kind"])),"references":[],"relationships":[{"behavior":candidate["id"],"outcome":intent["id"],"assumptions":[]}]}),
            )?;
        }
    }
    let decision = format!("{CHOICE}{}", s(&intent["id"]));
    if store(root)?.head_record(&decision)?.is_none() {
        let sole_refinement = format!("{REFINEMENT}{}", s(&candidates[0]["id"]));
        let inputs = if direct {
            json!([{"kind":"definition","key":intent["id"]},{"kind":"definition","key":sole_refinement}])
        } else {
            json!([{"kind":"definition","key":intent["id"]}])
        };
        let question = if direct {
            format!("Is {} selected for implementation?", s(&intent["name"]))
        } else {
            format!(
                "Which candidate behavior should implement {}?",
                s(&intent["name"])
            )
        };
        let decision_data = json!({
            "status":if direct{"resolved"}else{"open"},
            "question":question,
            "rationale":reason,
            "supplier":actor,
            "choice":if direct{json!(sole_refinement)}else{Value::Null},
            "human_required":false
        });
        record(
            root,
            &decision,
            "decision",
            &goal,
            None,
            inputs,
            decision_data,
        )?;
    }
    let selected = selected_ref(root, s(&intent["id"]))?;
    let all: Vec<_> = a(&graph["nodes"])
        .iter()
        .filter(|n| n["kind"] == "refinement" && n["goal"] == goal)
        .map(|n| source(root, node(&graph, s(&n["obligations"][0]))?))
        .collect::<Result<_>>()?;
    let chosen = selected
        .as_deref()
        .map(|id| source(root, node(&graph, s(&node(&graph, id)?["obligations"][0]))?))
        .transpose()?;
    Ok((0,result("alternatives",if chosen.is_some(){"ready"}else{"needs-choice"},"Candidate behaviors are retained against their authored intent.",Some("Inspect the alternatives and choose an interpretation, or prepare tests while the choice remains open."),json!({"intent":source(root,&intent)?,"candidates":all,"selected":chosen,"decision_status":if chosen.is_some(){"resolved"}else{"open"}}))))
}
fn select(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let selector = args.required("source")?.to_owned();
    let (_, _, graph, _) = frame(root)?;
    let behavior = resolve_source(root, &graph, &selector)?;
    let previous = selected_ref(root, s(&behavior["id"]))?
        .as_deref()
        .map(|id| source(root, node(&graph, s(&node(&graph, id)?["obligations"][0]))?))
        .transpose()?;
    alternatives(root, args)?;
    let mut choice = Args {
        action: "choose".into(),
        ..Args::default()
    };
    for (key, value) in [
        ("intent", selector.as_str()),
        ("candidate", selector.as_str()),
        ("by", args.required("by")?),
        ("kind", args.required("kind")?),
        ("reason", args.required("reason")?),
    ] {
        choice.values.insert(key.into(), vec![value.into()]);
    }
    let (_, chosen) = choose(root, &choice)?;
    let mut details = chosen["details"].clone();
    details["previous"] = previous.unwrap_or(Value::Null);
    Ok((
        0,
        result(
            "select",
            "recorded",
            "This authored behavior is selected for test review; adoption remains separate.",
            Some("Configure a target, then prepare and independently review actual tests."),
            details,
        ),
    ))
}
fn choose(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let actor = args.actor()?;
    let reason = args.required("reason")?;
    let (_, _, graph, targets) = frame(root)?;
    let intent = resolve_source(root, &graph, args.required("intent")?)?;
    let candidate = resolve_source(root, &graph, args.required("candidate")?)?;
    let refinement = group_for(&graph, s(&candidate["id"]))?;
    let goal = format!("{GOAL}{}", s(&intent["id"]));
    require(
        refinement["goal"] == goal,
        "This candidate is not a registered alternative for that intent",
        "invalid_authoring",
    )?;
    let authority = store(root)?;
    let id = format!("{CHOICE}{}", s(&intent["id"]));
    let previous = authority
        .head_record(&id)?
        .ok_or_else(|| invalid("Register alternatives first"))?;
    let old = match &previous.content.payload {
        RecordData::Decision(d) => d.choice.clone(),
        _ => return Err(invalid("Choice record has another canonical owner")),
    };
    let mut impact = Vec::new();
    let unchanged = old.as_deref() == Some(s(&refinement["id"])) && current(&authority, &previous);
    if !unchanged {
        let support = support(root)?;
        for plan in support["plans"].as_object().unwrap().values() {
            if plan["goal"] == goal {
                for kind in ["tests", "review"] {
                    impact.push(json!({"kind":kind,"subject":format!("{} / {}",s(&plan["candidate"]),s(&plan["target"])),"state":"stale","reason":"The governing interpretation choice changed; retain history and prepare a current test review."}));
                }
            }
        }
        for target in a(&targets) {
            if target["bindings"].as_object().is_some_and(|b| {
                b.keys().any(|id| {
                    a(&graph["nodes"])
                        .iter()
                        .any(|n| n["id"] == format!("{REFINEMENT}{id}") && n["goal"] == goal)
                })
            }) {
                impact.push(json!({"kind":"target","subject":target["id"],"state":"needs-review","reason":"The selected contract changed; review tests and obtain fresh target evidence before acceptance."}));
            }
        }
        for pending in authority.records()? {
            if let RecordData::Task(t) = &pending.content.payload {
                if pending.content.subject == goal && t.status == core::TaskStatus::Open {
                    impact.push(json!({"kind":"work","subject":pending.content.id,"state":"blocked","reason":"This pending task depends on the changed interpretation; review its current requirement basis."}));
                }
            }
        }
        record(
            root,
            &id,
            "decision",
            &goal,
            None,
            json!([{"kind":"definition","key":intent["id"]},{"kind":"definition","key":refinement["id"]}]),
            json!({"status":"resolved","question":format!("Which candidate behavior should implement {}?",s(&intent["name"])),"rationale":reason,"supplier":actor,"choice":refinement["id"],"human_required":false}),
        )?;
    }
    let old_source = old
        .as_deref()
        .map(|id| source(root, node(&graph, s(&node(&graph, id)?["obligations"][0]))?))
        .transpose()?;
    Ok((
        0,
        result(
            "choose",
            "recorded",
            format!(
                "{} is selected for implementation. Acceptance remains separate.",
                s(&candidate["name"])
            ),
            Some("Prepare and independently review tests for the current choice."),
            json!({"intent":source(root,&intent)?,"selected":source(root,&candidate)?,"previous":old_source,"adopted":false,"impact":impact}),
        ),
    ))
}
fn target<'a>(targets: &'a Value, name: Option<&str>) -> Result<&'a Value> {
    if let Some(name) = name {
        return a(targets)
            .iter()
            .find(|t| t["id"] == name)
            .ok_or_else(|| invalid(format!("Configure target {name} with intent setup")));
    }
    require(
        a(targets).len() == 1,
        &format!(
            "Choose --target from {}",
            a(targets)
                .iter()
                .map(|t| s(&t["id"]))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "invalid_authoring",
    )?;
    Ok(&a(targets)[0])
}
fn candidate(root: &Path, graph: &Value, selector: Option<&str>) -> Result<Value> {
    if let Some(selector) = selector {
        return resolve_source(root, graph, selector);
    }
    let chosen: Vec<_> = groups(graph)
        .iter()
        .filter_map(|goal| {
            selected_ref(root, s(&goal["id"]).strip_prefix(GOAL).unwrap()).transpose()
        })
        .collect::<Result<_>>()?;
    require(
        chosen.len() == 1,
        "Choose an interpretation first, or name one candidate explicitly with --candidate",
        "invalid_authoring",
    )?;
    let refinement = node(graph, &chosen[0])?;
    Ok(node(graph, s(&refinement["obligations"][0]))?.clone())
}
fn uncovered_mappings(graph: &Value, checks: &Value, scope: &Value) -> Result<Vec<Value>> {
    let required = verification::requirements(graph)?;
    let mut missing = Vec::new();
    for subject in a(scope) {
        for obligation in a(&required[s(subject)]) {
            if !a(checks).iter().any(|m| {
                m["intent_id"] == *subject
                    && m["against"]
                        == node(graph, s(subject))
                            .map(|n| n["closure_hash"].clone())
                            .unwrap_or(Value::Null)
                    && a(&m["covers"]).contains(&obligation["id"])
            }) {
                missing.push(json!({"subject":subject,"obligation":obligation["id"]}));
            }
        }
    }
    Ok(missing)
}
fn tests(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let actor = args.actor()?;
    let reason = args.required("reason")?;
    let (ws, _, graph, targets) = frame(root)?;
    let candidate = resolve_source(root, &graph, args.required("candidate")?)?;
    let refinement = group_for(&graph, s(&candidate["id"]))?;
    let target = target(&targets, Some(args.required("target")?))?.clone();
    let tid = s(&target["id"]);
    let tests = args.many("test");
    let helpers = args.many("helper");
    let cases = args.many("case");
    require(
        !tests.is_empty() && !cases.is_empty(),
        "Name actual --test files and --case identifiers",
        "invalid_authoring",
    )?;
    for file in tests.iter().chain(helpers.iter()) {
        workspace::relative(root, file, true)?;
        require(
            a(&target["artifacts"]).contains(&json!(inside_base(
                root,
                Path::new(s(&target["cwd"])),
                file,
                true
            )?)),
            &format!("Declare {file} as a target --artifact during setup"),
            "invalid_authoring",
        )?;
    }
    require(
        cases.iter().all(|c| !c.trim().is_empty())
            && cases.iter().collect::<BTreeSet<_>>().len() == cases.len(),
        "Native case identities must be nonempty and unique",
        "invalid_authoring",
    )?;
    let requirements = verification::requirements(&graph)?;
    let scope: BTreeSet<_> = a(&refinement["closure"]).iter().map(s).collect();
    let protocol = target["runner"]["adapter"] == "intent_json";
    let raw_covers = args.many("covers");
    require(
        args.get("reconciliation").is_none() || raw_covers.is_empty(),
        "Use either --reconciliation or --covers",
        "invalid_authoring",
    )?;
    let reconciliation_input = if let Some(path) = args.get("reconciliation") {
        let path = workspace::relative(root, path, true)?;
        serde_json::from_value::<crate::traceability::Reconciliation>(read_json(&path)?)?
    } else {
        let subject = s(&candidate["id"]);
        let mut entries = Vec::new();
        if raw_covers.is_empty() {
            // The everyday shorthand proposes only this declaration's prose
            // review. It never claims planner or dependency obligations.
            for case in &cases {
                entries.push(json!({"subject":subject,"against":candidate["closure_hash"],"obligation":"behavior","case":case}));
            }
        } else {
            for item in raw_covers {
                let (obligation, case) = item
                    .split_once('=')
                    .ok_or_else(|| invalid("--covers requires OBLIGATION=CASE"))?;
                entries.push(json!({"subject":subject,"against":candidate["closure_hash"],"obligation":obligation,"case":case}));
            }
        }
        serde_json::from_value(
            json!({"schema":"intent-reconciliation/1","target":tid,"source":"explicit intent tests mapping action","mappings":entries}),
        )?
    };
    let mappings =
        crate::traceability::mappings(&graph, &target, &scope, &cases, &reconciliation_input)?;
    let mut bindings = Map::new();
    for mapping in &mappings {
        let id = s(&mapping["intent_id"]);
        bindings.insert(id.to_owned(), json!(tests.join(", ")));
        if protocol {
            require(!a(&target["checks"]).iter().any(|m|m["id"]==mapping["id"] && m["intent_id"]!=id), "Actual protocol case already belongs to another candidate; preserve its mapping and choose distinct case IDs", "invalid_authoring")?;
        }
    }
    let mapped_scope: BTreeSet<_> = bindings.keys().cloned().collect();
    let manifest_name = s(&ws["manifest"]);
    let mut manifest = read_json(&root.join(manifest_name))?;
    let declaration = manifest["targets"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["id"] == tid)
        .unwrap();
    declaration["bindings"]
        .as_object_mut()
        .unwrap()
        .extend(bindings);
    declaration["checks"]
        .as_array_mut()
        .unwrap()
        .retain(|c| !mapped_scope.contains(s(&c["intent_id"])));
    declaration["checks"]
        .as_array_mut()
        .unwrap()
        .extend(mappings.clone());
    let current_checks: BTreeMap<_, _> = a(&declaration["checks"])
        .iter()
        .map(|check| {
            (
                s(&check["id"]).to_owned(),
                s(&check["intent_id"]).to_owned(),
            )
        })
        .collect();
    if let Some(links) = declaration
        .get_mut("artifact_links")
        .and_then(Value::as_array_mut)
    {
        links.retain(|link| {
            link["role"] != "test"
                || current_checks
                    .get(s(&link["check_id"]))
                    .is_some_and(|intent| intent == s(&link["intent_id"]))
        });
    }
    let uncovered = uncovered_mappings(&graph, &declaration["checks"], &refinement["closure"])?;
    begin_mapping(root, args)?;
    save(root, &manifest_name, &manifest)?;
    let key = plan_key(s(&candidate["id"]), tid);
    let reconciliation = format!(".intent/authoring/reconciliation/{key}.md");
    let source = source(root, &candidate)?;
    let prose = a(&candidate["semantic_body"]["allium_ast"]["annotations"]).len();
    let text=format!("# Proposed actual test mapping\n\nSource: {}\n\nAuthor: {} ({})\n\n{}\n\nActual cases:\n{}\n\nCandidate contract is reviewed as one unit. Machine planner obligations and prose obligations are distinct; neither counts nor preparation are approval.\n\n{}\n",s(&source["selector"]),s(&actor["id"]),s(&actor["kind"]),reason,cases.iter().map(|c|format!("- {c}")).collect::<Vec<_>>().join("\n"),s(&source["text"]));
    atomic(
        &workspace::relative(root, &reconciliation, false)?,
        text.as_bytes(),
    )?;
    let baseline = if uncovered.is_empty() {
        review::capture(
            root,
            &json!([refinement["id"]]),
            &json!([tid]),
            &json!(tests),
            &json!(helpers),
            &reconciliation,
            &actor,
            None,
        )?
    } else {
        Value::Null
    };
    let governance = review::load(root)?.ok_or_else(|| invalid("Review governance unavailable"))?;
    if !baseline.is_null()
        && !a(&governance.value["records"])
            .iter()
            .any(|r| r["schema"] == "intent-test-baseline/1" && r["id"] == baseline["id"])
    {
        review::append(root, &baseline, s(&governance.value["fingerprint"]), None)?;
    }
    let mut support = support(root)?;
    support["plans"][&key] = json!({"candidate":candidate["id"],"goal":refinement["goal"],"focus":refinement["id"],"target":tid,"baseline":baseline["id"],"author":actor,"tests":tests,"helpers":helpers,"cases":cases,"reconciliation":reconciliation,"source":source,"mappings":mappings,"propagation_reconciliation":reconciliation_input,"uncovered":uncovered});
    save(root, SUPPORT, &support)?;
    fs::remove_file(workspace::relative(root, PENDING_MAPPING, true)?)?;
    let machine = requirements
        .as_object()
        .unwrap()
        .iter()
        .filter(|(id, _)| scope.contains(id.as_str()))
        .flat_map(|(_, r)| a(r))
        .filter(|r| r["kind"] == "allium-plan")
        .count();
    let prose = if prose > 0 {
        prose
    } else {
        count_prose(&candidate["semantic_body"])
    };
    Ok((
        0,
        result(
            "tests",
            "needs-review",
            "Actual tests and their proposed source mapping are retained for independent review.",
            Some(
                "Inspect the actual tests with intent review, then record an independent verdict.",
            ),
            json!({"candidate":source,"target":tid,"review_state":"pending","tests":tests,"cases":cases,"coverage":{"machine_obligations":machine,"prose_obligations":prose,"uncovered":uncovered,"claim":"proposed"}}),
        ),
    ))
}

fn link(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let (workspace, _, graph, targets) = frame(root)?;
    let target_id = args.required("target")?;
    let target = target(&targets, Some(target_id))?;
    let intent_id = args.required("intent")?;
    node(&graph, intent_id)?;
    require(
        target["bindings"].get(intent_id).is_some(),
        "Map this behavior to the target with intent tests before linking its files",
        "invalid_authoring",
    )?;
    let role = args.required("role")?;
    require(
        matches!(role, "implementation" | "test"),
        "--role must be implementation or test",
        "invalid_input",
    )?;
    let check_id = args.get("check");
    if role == "test" {
        let check_id = check_id.ok_or_else(|| invalid("Test links require --check ID"))?;
        require(
            a(&target["checks"])
                .iter()
                .any(|check| check["id"] == check_id && check["intent_id"] == intent_id),
            "--check must name a mapped test for this behavior and target",
            "invalid_authoring",
        )?;
    } else {
        require(
            check_id.is_none(),
            "--check is only valid for test links",
            "invalid_input",
        )?;
    }
    let remove = args.get("remove").is_some();
    let path = inside_base(
        root,
        Path::new(s(&target["cwd"])),
        args.required("path")?,
        !remove,
    )?;
    require(
        a(&target["artifacts"]).contains(&json!(path)),
        "Link path must be a declared target artifact; add it with intent setup --artifact",
        "invalid_authoring",
    )?;
    if !remove {
        require(
            workspace::relative(root, args.required("path")?, true)?.is_file(),
            "Link path must be an existing regular file",
            "invalid_authoring",
        )?;
    }
    let line = args
        .required("line")?
        .parse::<u64>()
        .map_err(|_| invalid("--line must be a positive one-based line number"))?;
    require(
        line > 0,
        "--line must be a positive one-based line number",
        "invalid_input",
    )?;
    let mut location = json!({"role":role,"intent_id":intent_id,"path":path,"line":line});
    if let Some(check_id) = check_id {
        location["check_id"] = json!(check_id);
    }

    let manifest_name = s(&workspace["manifest"]);
    let manifest_path = workspace::relative(root, manifest_name, true)?;
    let mut manifest = read_json(&manifest_path)?;
    let position = a(&manifest["targets"])
        .iter()
        .position(|item| item["id"] == target_id)
        .ok_or_else(|| invalid("Selected target disappeared from its manifest"))?;
    let present = a(&manifest["targets"][position]["artifact_links"]).contains(&location);
    let changed = if remove { present } else { !present };
    if changed {
        if manifest["schema"] != "intent-targets/4" {
            manifest["schema"] = json!("intent-targets/4");
            for item in manifest["targets"].as_array_mut().unwrap() {
                item["artifact_links"] = json!([]);
            }
        }
        let links = manifest["targets"][position]["artifact_links"]
            .as_array_mut()
            .unwrap();
        if remove {
            links.retain(|item| item != &location);
        } else {
            links.push(location.clone());
        }
        let trial = TempFile(
            manifest_path
                .parent()
                .unwrap()
                .join(format!(".intent-author-links-{}.json", unique_id())),
        );
        fs::write(&trial.0, pretty(&manifest))?;
        verification::load_manifest(&trial.0, &graph)?;
        save(root, manifest_name, &manifest)?;
    }
    Ok((
        0,
        result(
            "link",
            if changed { "updated" } else { "unchanged" },
            if changed {
                "Target navigation link updated; prior test reviews no longer cover this exact target declaration."
            } else {
                "Target navigation link is already in the requested state."
            },
            changed.then_some("Run intent tests again to capture the links in a fresh baseline, then inspect them with intent review."),
            json!({"target":target_id,"link":location,"removed":remove,"manifest":manifest_name}),
        ),
    ))
}
fn count_prose(value: &Value) -> usize {
    match value {
        Value::Object(m) => m
            .iter()
            .map(|(k, v)| {
                usize::from(
                    k == "Annotation"
                        && matches!(v["kind"].as_str(), Some("Invariant" | "Guarantee")),
                ) + count_prose(v)
            })
            .sum(),
        Value::Array(a) => a.iter().map(count_prose).sum(),
        _ => 0,
    }
}
fn canonical_plan(root: &Path, graph: &Value, targets: &Value, plan: &Value) -> Result<Value> {
    if plan["baseline"].is_null() {
        return Ok(plan.clone());
    }
    let retained = review::baseline_inputs(root, graph, targets, s(&plan["baseline"]), false)?;
    let candidate = node(graph, s(&plan["candidate"]))?;
    let refinement = group_for(graph, s(&candidate["id"]))?;
    let tid = s(&plan["target"]);
    require(
        retained["focus"] == json!([refinement["id"]])
            && retained["targets"]
                .as_object()
                .is_some_and(|t| t.len() == 1 && t.contains_key(tid)),
        "Supporting baseline does not belong to this candidate and target; prepare its tests again",
        "invalid_authoring",
    )?;
    let mappings = &retained["targets"][tid]["checks"];
    let cases: BTreeSet<_> = if retained["targets"][tid]["runner"]["adapter"] == "intent_json" {
        a(mappings).iter().map(|m| s(&m["id"])).collect()
    } else {
        a(mappings)
            .iter()
            .flat_map(|m| a(&m["cases"]).iter().map(s))
            .collect()
    };
    Ok(
        json!({"candidate":candidate["id"],"goal":refinement["goal"],"focus":refinement["id"],"target":tid,"baseline":plan["baseline"],"author":retained["test_author"],"tests":retained["test_files"],"helpers":retained["helper_files"],"cases":cases,"reconciliation":retained["reconciliation"],"source":plan["source"],"mappings":mappings,"propagation_reconciliation":plan["propagation_reconciliation"]}),
    )
}
fn baseline_current(root: &Path, graph: &Value, targets: &Value, plan: &Value) -> bool {
    let before = review::baseline_inputs(root, graph, targets, s(&plan["baseline"]), false);
    let after = review::baseline_inputs(root, graph, targets, s(&plan["baseline"]), true);
    before
        .and_then(|a| after.map(|b| (a, b)))
        .is_ok_and(|(a, b)| crate::dependencies::review(&a) == crate::dependencies::review(&b))
        && node(graph, s(&plan["candidate"]))
            .and_then(|n| source(root, n))
            .is_ok_and(|current| current == plan["source"])
}
fn review_state(root: &Path, graph: &Value, targets: &Value, plan: &Value) -> Result<String> {
    if plan["baseline"].is_null() {
        return Ok("incomplete-mapping".into());
    }
    if !baseline_current(root, graph, targets, plan) {
        return Ok("stale".into());
    }
    let authority = store(root)?;
    let Some(r) = authority.head_record(&review_id(s(&plan["candidate"]), s(&plan["target"])))?
    else {
        return Ok("pending".into());
    };
    if let RecordData::TestReview(d) = &r.content.payload {
        if d.baseline != s(&plan["baseline"]) {
            return Ok("pending".into());
        }
        if !current(&authority, &r) {
            return Ok("stale".into());
        }
        Ok(match d.verdict {
            core::Verdict::Approved => "approved",
            core::Verdict::ChangesRequested => "changes-requested",
            core::Verdict::HumanDecisionRequired => "human-decision-required",
        }
        .into())
    } else {
        Err(invalid("Review identity has another authority"))
    }
}
fn inspect_files(root: &Path, paths: &Value) -> Result<Vec<Value>> {
    a(paths).iter().map(|p|Ok(json!({"path":p,"content":fs::read_to_string(workspace::relative(root,s(p),true)?)?}))).collect()
}
fn stale_selection(
    root: &Path,
    graph: &Value,
    candidate: &Value,
    tid: &str,
) -> Result<Option<Value>> {
    let refinement = group_for(graph, s(&candidate["id"]))?;
    let intent = s(&refinement["goal"]).strip_prefix(GOAL).unwrap_or("");
    let Some(choice) = choose_record(root, intent)? else {
        return Ok(None);
    };
    if current(&store(root)?, &choice) {
        return Ok(None);
    }
    let source = source(root, candidate)?;
    let quote = crate::cli_presentation::shell;
    let selection = if intent == s(&candidate["id"]) {
        format!(
            "intent select --root {} --source {}",
            quote(&root.to_string_lossy()),
            quote(s(&source["selector"]))
        )
    } else {
        format!(
            "intent choose --root {} --intent {} --candidate {}",
            quote(&root.to_string_lossy()),
            quote(intent),
            quote(s(&source["selector"]))
        )
    };
    Ok(Some(
        json!({"code":"selection_stale","source":candidate["source"],
        "message":format!("Selection is stale for {}. Refresh the decision before mapping or reviewing tests.", s(&source["selector"])),
        "repair_commands":[format!("{selection} --by CONTRIBUTOR --kind KIND --reason REASON"),
            format!("intent tests --root {} --candidate {} --target {} --help", quote(&root.to_string_lossy()), quote(s(&source["selector"])), quote(tid)),
            format!("intent review --root {} --candidate {} --target {} --by REVIEWER --kind KIND", quote(&root.to_string_lossy()), quote(s(&source["selector"])), quote(tid))],
        "repair_guidance":"Use the actual contributor kind (human or agent), identity and rationale. Repeat the original tests mapping command after selection; --help lists its required mapping flags. No choice is refreshed automatically."}),
    ))
}
fn review_action(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let actor = args.actor()?;
    let authority = store(root)?;
    let (_, _, graph, targets) = frame(root)?;
    let candidate = resolve_source(root, &graph, args.required("candidate")?)?;
    let tid = args.required("target")?;
    let target = target(&targets, Some(tid))?;
    if let Some(stale) = stale_selection(root, &graph, &candidate, tid)? {
        return Ok(blocked(
            "review",
            s(&stale["message"]),
            json!({
            "candidate":source(root,&candidate)?,"target":tid,"repair_commands":stale["repair_commands"],
            "repair_guidance":stale["repair_guidance"],"gate":{"diagnostics":[stale]}}),
        ));
    }
    let key = plan_key(s(&candidate["id"]), tid);
    let mut support = support(root)?;
    let pointer = support["plans"][&key].clone();
    if pointer.is_null() {
        return Ok(blocked(
            "review",
            "Prepare actual tests with intent tests before review.",
            json!({}),
        ));
    }
    require(
        pointer["candidate"] == candidate["id"] && pointer["target"] == tid,
        "Supporting plan points to another candidate; prepare tests again",
        "invalid_authoring",
    )?;
    let plan = canonical_plan(root, &graph, &targets, &pointer)?;
    let review_head = authority
        .head_record(&review_id(s(&candidate["id"]), tid))?
        .map(|r| r.reference());
    let inspection_key = digest(&json!([key, actor]));
    let state = review_state(root, &graph, &targets, &plan)?;
    let refinement = group_for(&graph, s(&candidate["id"]))?;
    let uncovered = uncovered_mappings(&graph, &target["checks"], &refinement["closure"])?;
    let mut details = json!({"candidate":source(root,&candidate)?,"target":tid,"review_state":state,"author":plan["author"],"reviewer":actor,"sources":inspect_files(root,&json!([candidate["source"]["file"]]))?,"tests":inspect_files(root,&plan["tests"] )?,"helpers":inspect_files(root,&plan["helpers"] )?,"cases":plan["cases"],"runner":{"argv":target["command"],"cwd":target["cwd"],"adapter":target["runner"]["adapter"],"timeout_ms":target["runner"]["timeout_ms"]},"mapping":plan["mappings"],"assumptions":["Prose interpretation and grouping require this independent review; finite cases are not a general proof."],"uncovered":uncovered,"baseline":plan["baseline"]});
    details["scope_context"] = review::scope_context(root, &graph, &json!([refinement["id"]]))?;
    if let Some(links) = target.get("artifact_links") {
        let mapped: BTreeSet<_> = a(&plan["mappings"])
            .iter()
            .map(|mapping| s(&mapping["intent_id"]))
            .collect();
        details["artifact_links"] = json!(a(links)
            .iter()
            .filter(|link| mapped.contains(s(&link["intent_id"])))
            .collect::<Vec<_>>());
    }
    let Some(verdict) = args.get("verdict") else {
        if state == "stale" {
            return Ok(blocked(
                "review",
                "Prepare a current test baseline with intent tests, then inspect again.",
                details,
            ));
        }
        support["inspections"][&inspection_key] = json!({"baseline":plan["baseline"],"plan":digest(&plan),"details":digest(&details),"review_head":review_head});
        save(root, SUPPORT, &support)?;
        return Ok((0,result("review","needs-review","Inspect the exact source, assertions, helpers, mapping and runner before giving your verdict.",Some("Record an independent verdict with evidence for expectations, coverage, observation and judgment."),details)));
    };
    require(
        ["approved", "changes-requested", "human-decision-required"].contains(&verdict),
        "Unknown review verdict",
        "invalid_input",
    )?;
    let mut criteria = Vec::new();
    require(
        verdict != "approved" || uncovered.is_empty(),
        "Complete the explicit obligation mapping before approving coverage",
        "invalid_authoring",
    )?;
    for name in ["expectations", "coverage", "observation", "judgment"] {
        criteria.push(json!({"name":name,"result":if verdict=="approved"{"pass"}else{"fail"},"evidence":args.required(name)?}));
    }
    let summary = args.required("summary")?;
    let inspected = &support["inspections"][&inspection_key];
    if inspected.is_null()
        || inspected["baseline"] != plan["baseline"]
        || inspected["plan"] != digest(&plan)
        || inspected["details"] != digest(&details)
        || inspected["review_head"] != json!(review_head)
        || state == "stale"
    {
        return Ok(blocked("review","This verdict has no current inspected baseline. Prepare changed tests if needed and inspect again.",details));
    }
    require(
        actor["id"] != plan["author"]["id"],
        "An independent reviewer must differ from the test author, regardless of actor kind",
        "invalid_authoring",
    )?;
    if verdict == "approved" {
        let intent = s(&plan["goal"]).strip_prefix(GOAL).unwrap_or("");
        if selected_ref(root, intent)?.is_none() {
            return Ok(blocked(
                "review",
                "Resolve the interpretation choice before approving implementation tests.",
                details,
            ));
        }
    }
    record_from(
        &authority,
        &review_id(s(&candidate["id"]), tid),
        "test_review",
        s(&candidate["id"]),
        Some(tid),
        json!([{"kind":"source","key":format!("authoring-source:{}",s(&candidate["id"])),"path":candidate["source"]["file"]}]),
        json!({"verdict":verdict.replace('-',"_"),"author":plan["author"],"reviewer":actor,"criteria":criteria,"baseline":plan["baseline"],"summary":summary}),
    )?;
    let mut details = details;
    details["review_state"] = json!(verdict);
    Ok((
        0,
        result(
            "review",
            "recorded",
            format!("Independent review recorded: {verdict}."),
            Some("Use intent status to see the current implementation gate."),
            details,
        ),
    ))
}

/// One effective daily implementation gate for status, prepare and execution.
pub(crate) fn implementation_gate(
    root: &Path,
    graph: &Value,
    targets: &Value,
    candidate: &str,
    target: &str,
) -> Result<Value> {
    let refinement = group_for(graph, candidate)?;
    let mut gate = review::assess(
        root,
        graph,
        targets,
        &json!([refinement["id"]]),
        &json!([target]),
        "implementation",
        true,
    )?;
    let mut extra = Vec::new();
    if let Some(stale) = stale_selection(root, graph, node(graph, candidate)?, target)? {
        extra.push(stale);
    }
    let intent = s(&refinement["goal"]).strip_prefix(GOAL).unwrap_or("");
    if selected_ref(root, intent)?.as_deref() != refinement["id"].as_str() {
        extra.push(json!({"code":"choice_required", "message":"Select this candidate before implementation."}));
    }
    let support = support(root)?;
    let plan = &support["plans"][plan_key(candidate, target)];
    if plan.is_null() || review_state(root, graph, targets, plan)? != "approved" {
        extra.push(json!({"code":"review_required", "message":"Prepare and independently review current tests before execution."}));
    }
    if root.join(PENDING_MAPPING).exists() {
        extra.push(json!({"code":"publication_incomplete", "message":"Repeat the interrupted tests command to finish mapping publication."}));
    }
    // Preserve the existing workflow currentness floor in every daily entry point.
    let authority = store(root)?;
    let mut phases = authority
        .records()?
        .into_iter()
        .filter(|r| {
            r.content.subject == candidate
                && (r.content.target.is_none() || r.content.target.as_deref() == Some(target))
                && matches!(r.content.payload, RecordData::PhaseResult(_))
        })
        .map(|r| Ok((authority.publication_sequence(&r.reference())?, r)))
        .collect::<Result<Vec<_>>>()?;
    phases.sort_by_key(|(seq, _)| *seq);
    let active = phases
        .iter()
        .rev()
        .find(|(_, r)| r.content.target.as_deref() == Some(target))
        .or_else(|| phases.last());
    if let Some((_, active)) = active {
        let RecordData::PhaseResult(active_data) = &active.content.payload else {
            unreachable!()
        };
        for name in ["distill", "tend", "propagate", "weed", "witness"] {
            let matching = |r: &Record| {
                matches!(&r.content.payload, RecordData::PhaseResult(d)
                if d.run_id == active_data.run_id && d.phase.name() == name)
            };
            let latest = phases
                .iter()
                .rev()
                .find(|(_, r)| matching(r) && r.content.target.as_deref() == Some(target))
                .or_else(|| {
                    phases
                        .iter()
                        .rev()
                        .find(|(_, r)| matching(r) && r.content.target.is_none())
                });
            if let Some((_, record)) = latest {
                if !core::inputs_current(root, &record.content.inputs)?.is_empty() {
                    extra.push(json!({"code":"phase_stale", "message":format!("Refresh stale {name} phase evidence before implementation.")}));
                }
            }
        }
    }
    gate["diagnostics"].as_array_mut().unwrap().extend(extra);
    gate["status"] = json!(if a(&gate["diagnostics"]).is_empty() {
        "permitted"
    } else {
        "blocked"
    });
    Ok(gate)
}

fn run_action(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let (_, _, graph, targets) = frame(root)?;
    let candidate = candidate(root, &graph, args.get("candidate"))?;
    let refinement = group_for(&graph, s(&candidate["id"]))?;
    let target = target(&targets, args.get("target"))?;
    let tid = s(&target["id"]);
    let gate = implementation_gate(root, &graph, &targets, s(&candidate["id"]), tid)?;
    if gate["status"] != "permitted" {
        return Ok(blocked(
            "run",
            "Resolve the current review or decision blockers before execution.",
            json!({"gate":gate,"adopted":false}),
        ));
    }
    let intent = s(&refinement["goal"])
        .strip_prefix(GOAL)
        .ok_or_else(|| invalid("Candidate has no authored intent group"))?;
    let (record, _) = core::target::execute(
        root,
        &graph,
        target,
        s(&candidate["id"]),
        &format!("{CHOICE}{intent}"),
    )?;
    let RecordData::TestObservation(observation) = &record.content.payload else {
        unreachable!()
    };
    let outcome = outcome(observation);
    Ok((
        i32::from(outcome != "passed"),
        result(
            "run",
            if outcome == "passed" {
                "passed"
            } else {
                "failed"
            },
            format!(
                "{} / {tid}: {outcome}. Acceptance remains separate.",
                s(&candidate["name"])
            ),
            Some(if outcome == "passed" {
                "Inspect the observed result and explicitly accept a committed candidate when ready."
            } else {
                "Inspect the actual target output and fix the behavior or missing mapped test execution."
            }),
            json!({"candidate":source(root,&candidate)?,"target":tid,"adopted":false,"observation":{"outcome":outcome,"tests":observation.tests,"cessation":observation.cessation,"record":record.reference(),"output":{"stdout":root.join("intent-records/bodies").join(&observation.stdout.digest),"stderr":root.join("intent-records/bodies").join(&observation.stderr.digest),"process":observation.process.as_ref().map(|b|root.join("intent-records/bodies").join(&b.digest))}}}),
        ),
    ))
}
fn outcome(d: &core::ObservationData) -> &'static str {
    match d.outcome {
        core::RunOutcome::Succeeded => "passed",
        core::RunOutcome::Failed => "failed",
        core::RunOutcome::TimedOut => "timed-out",
        core::RunOutcome::Cancelled => "cancelled",
        _ => "error",
    }
}
fn all_history(authority: &Store) -> Result<Vec<Record>> {
    let mut all = Vec::new();
    for head in authority.records()? {
        let mut cursor = Some(head);
        while let Some(r) = cursor {
            cursor = r
                .content
                .predecessor
                .as_ref()
                .map(|revision| {
                    authority.record(&core::RecordReference {
                        id: r.content.id.clone(),
                        revision: revision.clone(),
                    })
                })
                .transpose()?;
            all.push(r);
        }
    }
    let sequences: BTreeMap<_, _> = all
        .iter()
        .map(|r| {
            Ok((
                r.reference(),
                authority.publication_sequence(&r.reference())?,
            ))
        })
        .collect::<Result<_>>()?;
    all.sort_by_key(|r| sequences[&r.reference()]);
    Ok(all)
}
fn accepted_sources(root: &Path, state: &Value) -> Result<Value> {
    let commit = s(&state["basis"]["source_commit"]);
    if state["basis"]["revision"] == 0 {
        return Ok(json!({"state":"none","source_commit":null,"selections":[]}));
    }
    let snap = git_registry::snapshot(root, commit)?;
    let candidate = git_registry::candidate(root, commit, Some(&state["configuration"]))?;
    let mut pairs = Vec::new();
    for (goal, refinement) in state["basis"]["selections"]
        .as_object()
        .into_iter()
        .flatten()
    {
        if let Some(intent) = goal.strip_prefix(GOAL) {
            let r = node(&candidate.linked, s(refinement))?;
            pairs.push(json!({"intent":source(snap.path(),node(&candidate.linked,intent)?)?,"candidate":source(snap.path(),node(&candidate.linked,s(&r["obligations"][0]))?)?}));
        }
    }
    Ok(json!({"state":"accepted","source_commit":commit,"selections":pairs}))
}
fn status(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let mut details = json!({"choices":[],"reviews":[],"observations":[],"accepted":{"state":"none","source_commit":null,"selections":[]},"next_actions":[],"history":[]});
    if !root.join("intent-records/HEAD").is_file() {
        details["next_actions"] =
            json!(["Set up Allium sources and explicitly configure a target with intent setup."]);
        return Ok((
            0,
            result(
                "status",
                "ready",
                "Allium authoring has not been configured.",
                Some("Run intent setup to discover sources and configure a target when needed."),
                details,
            ),
        ));
    }
    let (_, _, graph, targets) = frame(root)?;
    let authority = store(root)?;
    let support = support(root)?;
    let mut actions = BTreeSet::new();
    let mut open = false;
    let intent_filter = args
        .get("intent")
        .map(|x| resolve_source(root, &graph, x))
        .transpose()?;
    let candidate_filter = args
        .get("candidate")
        .map(|x| resolve_source(root, &graph, x))
        .transpose()?;
    for goal in groups(&graph) {
        let id = s(&goal["id"]).strip_prefix(GOAL).unwrap();
        if intent_filter.as_ref().is_some_and(|n| n["id"] != id) {
            continue;
        }
        let mut candidates = Vec::new();
        for refinement in a(&graph["nodes"])
            .iter()
            .filter(|n| n["kind"] == "refinement" && n["goal"] == goal["id"])
        {
            candidates.push(source(
                root,
                node(&graph, s(&refinement["obligations"][0]))?,
            )?);
        }
        let selected = selected_ref(root, id)?
            .map(|r| source(root, node(&graph, s(&node(&graph, &r)?["obligations"][0]))?))
            .transpose()?;
        if selected.is_none() {
            open = true;
            actions.insert(format!(
                "Choose a candidate for {} or continue preparing its actual tests.",
                s(&node(&graph, id)?["name"])
            ));
        }
        details["choices"].as_array_mut().unwrap().push(json!({"intent":source(root,node(&graph,id)?)?,"candidates":candidates,"selected":selected}));
    }
    for plan in support["plans"].as_object().unwrap().values() {
        if args.get("target").is_some_and(|t| plan["target"] != t)
            || candidate_filter
                .as_ref()
                .is_some_and(|n| n["id"] != plan["candidate"])
        {
            continue;
        }
        let state = review_state(root, &graph, &targets, plan)?;
        if state != "approved" {
            actions.insert(format!(
                "Prepare or independently review current tests for {} / {} ({state}).",
                s(&plan["source"]["name"]),
                s(&plan["target"])
            ));
        }
        details["reviews"].as_array_mut().unwrap().push(json!({"candidate":source(root,node(&graph,s(&plan["candidate"]))?)?,"target":plan["target"],"state":state,"subjects":a(&plan["mappings"]).iter().map(|m|s(&m["intent_id"])).collect::<BTreeSet<_>>()}));
    }
    let mut records = authority.records()?;
    let sequences = records
        .iter()
        .map(|r| authority.publication_sequence(&r.reference()))
        .collect::<Result<Vec<_>>>()?;
    let mut ordered = records.into_iter().zip(sequences).collect::<Vec<_>>();
    ordered.sort_by_key(|(_, sequence)| std::cmp::Reverse(*sequence));
    records = ordered.into_iter().map(|(record, _)| record).collect();
    let mut failed_current = false;
    let mut assessed_observations = BTreeSet::new();
    let uncertain_cessation = records.iter().any(|r|matches!(&r.content.payload,RecordData::TestObservation(d) if d.cessation==core::Cessation::Unknown));
    for r in &records {
        if let RecordData::TestObservation(d) = &r.content.payload {
            if !r.content.id.starts_with("author.observation:") {
                continue;
            }
            if args
                .get("target")
                .is_some_and(|t| r.content.target.as_deref() != Some(t))
                || candidate_filter
                    .as_ref()
                    .is_some_and(|n| n["id"] != r.content.subject)
            {
                continue;
            }
            let fresh = current(&authority, r)
                && !r
                    .content
                    .limits
                    .iter()
                    .any(|l| l.starts_with("Input changed"));
            let name = s(&node(&graph, &r.content.subject)?["name"]);
            if assessed_observations.insert((r.content.subject.clone(), r.content.target.clone())) {
                if !fresh {
                    actions.insert(format!(
                        "Run current reviewed tests for {name} again; prior evidence is stale."
                    ));
                } else if d.outcome != core::RunOutcome::Succeeded {
                    failed_current = true;
                    actions.insert(format!("Inspect the failed test output for {name} / {}; fix the behavior or execution error and rerun reviewed tests.",r.content.target.as_deref().unwrap_or("")));
                }
            }
            details["observations"].as_array_mut().unwrap().push(json!({"candidate":source(root,node(&graph,&r.content.subject)?)?,"target":r.content.target,"outcome":outcome(d),"currentness":if fresh{"current"}else{"stale"},"record":r.reference(),"subjects":a(&support["plans"][plan_key(&r.content.subject,r.content.target.as_deref().unwrap_or(""))]["mappings"]).iter().map(|m|s(&m["intent_id"])).collect::<BTreeSet<_>>()}));
        }
    }
    details["relationships"] = json!(records.iter().filter_map(|r| if let RecordData::Requirement(d) = &r.content.payload { Some(json!({"record":r.reference(),"rationale":d.summary,"relationships":d.relationships,"current":current(&authority,r)})) } else {None}).collect::<Vec<_>>());
    if args.get("history").is_some() {
        for r in all_history(&authority)? {
            if !r.content.id.starts_with("author.") {
                continue;
            }
            let (kind, summary) = match &r.content.payload {
                RecordData::Decision(d) => {
                    let choice = d
                        .choice
                        .as_deref()
                        .map(|id| node(&graph, id).map(|n| s(&n["name"])).unwrap_or(id));
                    (
                        "choice",
                        match choice {
                            Some(name) => format!("Decision: select {name}. {}", d.rationale),
                            None => {
                                format!("Decision {:?}: {} {}", d.status, d.question, d.rationale)
                            }
                        },
                    )
                }
                RecordData::Requirement(d) => ("relationship", d.summary.clone()),
                RecordData::TestReview(d) => ("review", format!("{:?}: {}", d.verdict, d.summary)),
                RecordData::TestObservation(d) => (
                    "observation",
                    format!(
                        "{} / {}: {}",
                        r.content.subject,
                        r.content.target.as_deref().unwrap_or(""),
                        outcome(d)
                    ),
                ),
                _ => continue,
            };
            details["history"]
                .as_array_mut()
                .unwrap()
                .push(json!({"kind":kind,"summary":summary,"record":r.reference()}));
        }
    }
    if git_registry::configured(root) {
        let state = git_registry::load(root)?;
        details["accepted"] = accepted_sources(root, &state)?;
        if args.get("history").is_some() {
            let mut basis = state["basis"].clone();
            while !basis.is_null() {
                if basis["revision"] != 0 {
                    details["history"].as_array_mut().unwrap().push(json!({"kind":"acceptance","summary":format!("Accepted committed source {}",s(&basis["source_commit"])),"record":{"source_commit":basis["source_commit"],"decision":basis["decision"]}}));
                }
                let Some(parent) = basis["parent"].as_str() else {
                    break;
                };
                basis = git_registry::revision(root, parent)?;
                if basis.get("basis").is_some() {
                    basis = basis["basis"].clone();
                }
            }
        }
    }
    if uncertain_cessation {
        actions.insert("Execution fence: a prior process has unknown cessation. Preserve the retained process evidence; this release has no command-observation recovery operation.".into());
    }
    for choice in a(&details["choices"]) {
        if choice["selected"].is_null() {
            continue;
        }
        for target in a(&targets)
            .iter()
            .filter(|t| args.get("target").is_none_or(|id| t["id"] == id))
        {
            if !a(&details["observations"]).iter().any(|o| {
                o["candidate"]["selector"] == choice["selected"]["selector"]
                    && o["target"] == target["id"]
                    && o["currentness"] == "current"
            }) {
                actions.insert(format!(
                    "Run current reviewed tests for {} / {} before considering acceptance.",
                    s(&choice["selected"]["name"]),
                    s(&target["id"])
                ));
            }
        }
    }
    if actions.is_empty() {
        actions.insert(if a(&details["choices"]).is_empty() {
            "Select one authored behavior with intent select --source, or relate competing behaviors with intent alternatives.".into()
        } else {
            "Inspect current passing evidence and explicitly accept a committed candidate when ready.".into()
        });
    }
    if root.join(PENDING_MAPPING).is_file() {
        actions.insert(
            "Repeat the interrupted intent tests command to finish publishing its mapping.".into(),
        );
        details["publication"] = json!("incomplete");
    } else {
        details["publication"] = json!("complete");
    }
    let (_, _, after_graph, after_targets) = frame(root)?;
    require(
        digest(&after_graph) == digest(&graph)
            && digest(&after_targets) == digest(&targets)
            && store(root)?.revision == authority.revision,
        "Workspace or evidence changed while assessing support; retry status",
        "core_conflict",
    )?;
    details["snapshot"] = json!({"store_revision":authority.revision,"graph_fingerprint":graph["fingerprint"],"targets":a(&targets).iter().map(|t|json!({"target":t["id"],"revision":t["fingerprint"]})).collect::<Vec<_>>()});
    details["assessment"] = crate::traceability::assess(&graph, &targets, &details)?;
    details["next_actions"] = json!(actions);
    let next = details["next_actions"][0]
        .as_str()
        .unwrap_or("Inspect current authoring state")
        .to_owned();
    Ok((
        0,
        result(
            "status",
            if uncertain_cessation || details["publication"] == "incomplete" {
                "blocked"
            } else if failed_current {
                "failed"
            } else if open {
                "needs-choice"
            } else if details["reviews"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["state"] != "approved")
            {
                "needs-review"
            } else {
                "ready"
            },
            "Allium choices, current test support and accepted behavior.",
            Some(&next),
            details,
        ),
    ))
}
fn prepare(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let goal = args.required("goal")?;
    let slug = if let Some(value) = args.get("slug") {
        value.to_owned()
    } else {
        let words = goal
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(|part| part.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("-");
        if words.is_empty() {
            format!("goal-{}", &digest(&json!(goal))[..8])
        } else {
            words
                .chars()
                .take(64)
                .collect::<String>()
                .trim_end_matches('-')
                .to_owned()
        }
    };
    let focus = if args.many("focus").is_empty() {
        Vec::new()
    } else if root.join("intent-records/HEAD").is_file() {
        let (_, _, graph, _) = frame(root)?;
        args.many("focus")
            .iter()
            .map(|selector| {
                resolve_source(root, &graph, selector).map(|node| s(&node["id"]).to_owned())
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        args.many("focus")
    };
    let value = authoring_prepare::prepare(
        root,
        goal,
        &slug,
        args.get("phase"),
        &focus,
        &args.many("target"),
    )?;
    let code = if value["state"] == "blocked" { 1 } else { 0 };
    Ok((code, value))
}
fn accept(root: &Path, args: &Args) -> Result<(i32, Value)> {
    let source_commit = git_registry::commit(root, args.required("commit")?)?;
    let reason = args.required("reason")?;
    let (ws, _, graph, targets) = frame(root)?;
    let authority = store(root)?;
    let mut selections = Map::new();
    for goal in groups(&graph) {
        let intent = s(&goal["id"]).strip_prefix(GOAL).unwrap();
        let Some(selected) = selected_ref(root, intent)? else {
            return Ok(blocked(
                "accept",
                "Choose every required interpretation before acceptance.",
                json!({"adoption":"blocked","source_commit":source_commit,"accepted_basis":null,"blockers":[],"selected":[]}),
            ));
        };
        selections.insert(s(&goal["id"]).into(), json!(selected));
    }
    crate::registry::selection_projection(&graph, &Value::Object(selections.clone()))?;
    // Prior execution is an explicit prerequisite; acceptance does not turn a
    // verification it runs itself into invented earlier loop evidence.
    for selected in selections.values() {
        let refinement = node(&graph, s(selected))?;
        for target in a(&targets) {
            for subject in a(&refinement["obligations"]) {
                let observed=authority.records()?.iter().any(|r|r.content.subject==*subject&&r.content.target.as_deref()==Some(s(&target["id"]))&&matches!(&r.content.payload,RecordData::TestObservation(d) if d.outcome==core::RunOutcome::Succeeded)&&current(&authority,r));
                if !observed {
                    return Ok(blocked("accept","Run the selected candidate with current independent test review before acceptance.",json!({"adoption":"blocked","source_commit":source_commit,"accepted_basis":null,"blockers":[{"code":"observation_missing","message":"Current selected-candidate evidence is required"}],"selected":[]})));
                }
            }
        }
    }
    let support_assessment = assessment(root)?;
    let selected_scope: BTreeSet<_> = selections
        .values()
        .flat_map(|id| a(&node(&graph, s(id)).unwrap()["closure"]).iter().map(s))
        .collect();
    let incomplete: Vec<_> = a(&support_assessment["rows"])
        .iter()
        .filter(|row| {
            selected_scope.contains(s(&row["reference"]["subject"])) && row["passing"] != true
        })
        .collect();
    if !incomplete.is_empty() {
        return Ok(blocked(
            "accept",
            "Complete current reviewed obligation support before acceptance.",
            json!({"adoption":"blocked","assessment":support_assessment,"blockers":incomplete}),
        ));
    }
    // Require the source commit to retain the exact authoring basis the caller saw.
    {
        let snap = git_registry::snapshot(root, &source_commit)?;
        let (_, _, candidate_graph, _) = frame(snap.path())?;
        for selected in selections.values() {
            let current = node(&graph, s(selected))?;
            let committed = node(&candidate_graph, s(selected))?;
            require(
                current["closure_hash"] == committed["closure_hash"],
                "Commit the current selected source and supporting records before acceptance",
                "invalid_authoring",
            )?;
        }
        let candidate_store = store(snap.path())?;
        for goal in groups(&graph) {
            let id = format!("{CHOICE}{}", s(&goal["id"]).strip_prefix(GOAL).unwrap());
            require(
                candidate_store.head_record(&id)?.map(|r| r.revision)
                    == authority.head_record(&id)?.map(|r| r.revision),
                "Commit the current interpretation decision before acceptance",
                "invalid_authoring",
            )?;
        }
    }
    git_registry::command_text(root, &["var", "GIT_COMMITTER_IDENT"])?;
    if !git_registry::configured(root) {
        let goals = a(&graph["nodes"])
            .iter()
            .filter(|n| n["kind"] == "goal")
            .map(|n| n["id"].clone())
            .collect::<Vec<_>>();
        let required = a(&targets)
            .iter()
            .map(|t| t["id"].clone())
            .collect::<Vec<_>>();
        git_registry::initialize_with_review(
            root,
            &source_commit,
            s(&ws["project"]),
            s(&ws["manifest"]),
            s(&ws["namespace"]),
            &json!(goals),
            &json!(required),
            "refs/heads/intent-accepted",
            false,
            true,
        )?;
    }
    let state = git_registry::load(root)?;
    let kind = if state["basis"]["selections"] == Value::Object(selections.clone()) {
        let pinned = git_registry::candidate(root, &source_commit, Some(&state["configuration"]))?;
        if crate::registry::selection_projection(&pinned.linked, &json!(selections))?
            == state["basis"]["projection"]
        {
            "implementation"
        } else {
            "policy"
        }
    } else {
        "policy"
    };
    let attempt = git_registry::prepare(root, &source_commit, &json!(selections), kind)?;
    let evidence = git_registry::verify_candidate(root, &source_commit)?;
    let receipt = args
        .get("loop-receipt")
        .map(|p| read_json(Path::new(p)))
        .transpose()?;
    let evaluated = git_registry::review(root, &attempt, Some(&evidence), receipt.as_ref())?;
    if evaluated["adoption"] == "blocked" {
        return Ok(blocked(
            "accept",
            "Acceptance is blocked by current evidence, review or retained loop policy.",
            json!({"adoption":"blocked","source_commit":source_commit,"accepted_basis":state["basis_id"],"blockers":evaluated["blockers"],"selected":[]}),
        ));
    }
    let adopted = git_registry::adopt(root, &attempt, Some(&evidence), reason, receipt.as_ref())?;
    let success = adopted["adoption"] == "adopted";
    let accepted = accepted_sources(root, &git_registry::load(root)?)?;
    Ok((
        i32::from(!success),
        result(
            "accept",
            if success { "adopted" } else { "blocked" },
            if success {
                "The exact committed candidate was explicitly accepted."
            } else {
                "The accepted basis changed; inspect and review again."
            },
            None,
            json!({"adoption":adopted["adoption"],"source_commit":source_commit,"accepted_basis":adopted["accepted_basis_id"],"blockers":adopted["blockers"],"selected":accepted["selections"]}),
        ),
    ))
}
fn preflight(root: &Path, args: &Args) -> Result<()> {
    let output = args.get("output");
    crate::cli::protect_runtime(output, None)?;
    if let Some(output) = output {
        let output = resolve(Path::new(output))?;
        for area in ["intent-records", ".intent", ".allium-loop"] {
            require(
                !output.starts_with(root.join(area)),
                "Output cannot overwrite retained authority or supporting state",
                "invalid_input",
            )?;
        }
        let mut inputs = workspace::inventory(root, &[])?
            .into_iter()
            .map(|p| root.join(p))
            .collect::<BTreeSet<_>>();
        for key in ["spec", "artifact", "test", "helper", "project", "manifest"] {
            for p in args.many(key) {
                inputs.insert(workspace::relative(root, &p, false)?);
            }
        }
        for name in [
            "project.json",
            "targets.json",
            workspace::CONFIG,
            review::FILE,
        ] {
            inputs.insert(root.join(name));
        }
        inputs.extend(review::protected_paths(root, None)?);
        if let Some(path) = args.get("reconciliation") {
            inputs.insert(workspace::relative(root, path, true)?);
        }
        if let Some(receipt) = args.get("loop-receipt") {
            inputs.insert(resolve(Path::new(receipt))?);
        }
        let config = read_json(&root.join(workspace::CONFIG)).unwrap_or_else(|_| json!({}));
        for (key, standard) in [("project", "project.json"), ("manifest", "targets.json")] {
            let name = discover_config(root, &config, args, key, standard)?;
            let path = workspace::relative(root, &name, false)?;
            inputs.insert(path.clone());
            if path.is_file() {
                let declaration = read_json(&path)?;
                let base = path.parent().unwrap();
                if key == "project" {
                    for file in a(&declaration["files"])
                        .iter()
                        .chain(a(&declaration["catalogs"]))
                    {
                        inputs.insert(workspace::relative(
                            root,
                            &from_base(root, base, s(file), false)?,
                            false,
                        )?);
                    }
                } else {
                    for target in a(&declaration["targets"]) {
                        for file in a(&target["artifacts"]) {
                            inputs.insert(workspace::relative(
                                root,
                                &from_base(root, base, s(file), false)?,
                                false,
                            )?);
                        }
                        if let Some(executable) =
                            crate::execution_context::executable(s(&target["command"][0]), base)
                        {
                            inputs.insert(executable);
                        }
                    }
                }
            }
        }
        if let Ok((ws, _, graph, targets)) = frame(root) {
            for key in ["project", "manifest"] {
                if let Some(name) = ws[key].as_str() {
                    inputs.insert(root.join(name));
                }
            }
            for node in a(&graph["nodes"]) {
                inputs.insert(root.join(s(&node["source"]["file"])));
            }
            for target in a(&targets) {
                let base = Path::new(s(&target["cwd"]));
                for artifact in a(&target["artifacts"]) {
                    inputs.insert(base.join(s(artifact)));
                }
                if let Some(executable) = crate::execution_context::tool_path(target) {
                    inputs.insert(executable);
                }
            }
        }
        if root.join("authority.json").is_file() {
            inputs.extend(crate::authority::protected_paths(root)?);
        }
        crate::cli::protect(
            args.get("output"),
            &inputs,
            root.join(".git").exists().then_some(root),
        )?;
    }
    Ok(())
}
pub(crate) fn render_detailed(v: &Value) -> String {
    let mut text = format!("{}\n", s(&v["summary"]));
    if v["action"] == "prepare" {
        if let Some(entrypoint) = v["details"]["entrypoint"].as_str() {
            text.push_str(&format!("Pinned Allium skill: {entrypoint}\n"));
        }
        if let Some(phase) = v["details"]["phase"].as_str() {
            text.push_str(&format!("Phase: {phase}\n"));
        }
        if v["details"]["request"].is_object() {
            text.push_str("Prepared scoped loop request.\n");
        }
        if let Some(action) = v["details"]["handoff"]["host_action"].as_str() {
            text.push_str(&format!("Host action: {action}\n"));
        }
        if v["details"]["handoff"]["phase_admission"].is_object() {
            text.push_str("Phase results: use handoff.phase_admission request templates for existing core phase/projection APIs; templates are not evidence.\n");
        }
        for cue in a(&v["details"]["handoff"]["elicitation_focus"]) {
            text.push_str(&format!("Elicit: {}\n", s(cue)));
        }
        if let Some(diagnostic) = v["details"]["diagnostic"].as_str() {
            text.push_str(&format!("Preparation blocked: {diagnostic}\n"));
        }
    }
    for scope in [
        &v["details"]["scope_context"],
        &v["details"]["handoff"]["scope_context"],
    ] {
        for file in a(&scope["unloaded_sources"]) {
            text.push_str(&format!(
                "Outside configured project: {} (not resolved or approved)\n",
                s(file)
            ));
        }
        for excluded in a(&scope["excluded"]) {
            text.push_str(&format!(
                "Outside selected closure: {}\n",
                s(&excluded["subject"])
            ));
        }
    }
    for gate in [&v["details"]["gate"], &v["details"]["request"]] {
        for diagnostic in a(&gate["diagnostics"]) {
            text.push_str(&format!(
                "Blocked: {}\n",
                review::diagnostic_text(diagnostic)
            ));
        }
    }
    if let Some(choices) = v["details"]["choices"].as_array() {
        for choice in choices {
            if choice["intent"].is_null() {
                continue;
            }
            text.push_str(&format!(
                "\n{} ({})\n",
                s(&choice["intent"]["name"]),
                s(&choice["intent"]["selector"])
            ));
            for candidate in a(&choice["candidates"]) {
                text.push_str(&format!(
                    "\n{}{}\n{}\n",
                    if choice["selected"]["selector"] == candidate["selector"] {
                        "Selected: "
                    } else {
                        "Candidate: "
                    },
                    s(&candidate["selector"]),
                    s(&candidate["text"])
                ));
            }
        }
    }
    if v["action"] == "review" {
        for field in ["sources", "tests", "helpers"] {
            for file in a(&v["details"][field]) {
                text.push_str(&format!(
                    "\n{}\n{}\n",
                    s(&file["path"]),
                    s(&file["content"])
                ));
            }
        }
        text.push_str(&format!(
            "\nRunner and mapping: {}\n{}\n",
            v["details"]["runner"], v["details"]["mapping"]
        ));
    }
    for gap in a(&v["details"]["uncovered"])
        .iter()
        .chain(a(&v["details"]["coverage"]["uncovered"]).iter())
    {
        text.push_str(&format!(
            "Missing mapping: {} / {}\n",
            s(&gap["subject"]),
            s(&gap["obligation"])
        ));
    }
    for field in ["reviews", "observations"] {
        for item in a(&v["details"][field]) {
            text.push_str(&format!(
                "{} / {}: {} {}\n",
                s(&item["candidate"]["name"]),
                s(&item["target"]),
                s(item.get("state").unwrap_or(&item["outcome"])),
                s(&item["currentness"])
            ));
        }
    }
    if v["action"] == "status" {
        for entry in a(&v["details"]["workflow"]["entries"]) {
            let candidate = s(&entry["candidate"]["name"]);
            let target = entry["target"].as_str().unwrap_or("no target");
            let activity = s(&entry["activity"]);
            text.push_str(&format!("{candidate} / {target}: {activity}\n"));
            for diagnostic in a(&entry["implementation_check"]["diagnostics"]) {
                text.push_str(&format!(
                    "  Blocked: {}\n",
                    review::diagnostic_text(diagnostic)
                ));
            }
            for phase in a(&entry["phases"]) {
                let meaning = phase["summary"]
                    .as_str()
                    .or_else(|| phase["verdict"].as_str())
                    .unwrap_or("recorded");
                text.push_str(&format!(
                    "  Allium {} / {}: {} (inputs {})\n",
                    s(&phase["phase"]),
                    s(&phase["run_id"]),
                    meaning,
                    if phase["current"] == true {
                        "current"
                    } else {
                        "stale"
                    }
                ));
            }
            if let Some(next) = entry["next_action"].as_str() {
                text.push_str(&format!("  Next: {next}\n"));
            }
            if let Some(command) = entry["next_command"].as_str() {
                text.push_str(&format!("  Command: {command}\n"));
            }
        }
        for raw in a(&v["details"]["workflow"]["raw_observations"]) {
            text.push_str(&format!(
                "Raw command / {}: {} (case coverage unverified)\n",
                raw["target"].as_str().unwrap_or("unscoped"),
                s(&raw["outcome"])
            ));
        }
        let accepted = &v["details"]["accepted"];
        if accepted["state"] == "accepted" {
            text.push_str(&format!(
                "\nAccepted source commit: {}\n",
                s(&accepted["source_commit"])
            ));
            for selection in a(&accepted["selections"]) {
                text.push_str(&format!(
                    "Accepted {} for {} ({}).\n",
                    s(&selection["candidate"]["name"]),
                    s(&selection["intent"]["name"]),
                    s(&selection["candidate"]["selector"])
                ));
            }
        } else {
            text.push_str("\nAccepted implementation: none.\n");
        }
        for event in a(&v["details"]["history"]) {
            text.push_str(&format!(
                "History — {}: {}\n",
                s(&event["kind"]),
                s(&event["summary"])
            ));
        }
    }
    if v["action"] == "status" {
        if let Some(command) = v["details"]["next_command"].as_str() {
            if !text.contains(command) {
                text.push_str(&format!("\nNext command: {command}\n"));
            }
        }
    }
    if v["action"] == "run" && v["details"]["observation"].is_object() {
        let observation = &v["details"]["observation"];
        let counts = &observation["tests"];
        if counts.is_object() {
            text.push_str(&format!(
                "Tests: {} passed, {} failed, {} skipped; {} observed.\n",
                counts["passed"], counts["failed"], counts["skipped"], counts["total"]
            ));
        } else {
            text.push_str(
                "Native test counts are unavailable; inspect the retained command output.\n",
            );
        }
        if observation["cessation"] == "unknown" {
            text.push_str(
                "Process cessation is unknown; this execution authority remains fenced.\n",
            );
        }
        for name in ["stdout", "stderr", "process"] {
            if let Some(path) = observation["output"][name].as_str() {
                text.push_str(&format!("Read retained {name}: {path}\n"));
            }
        }
    }
    if let Some(next) = v["next_action"].as_str() {
        text.push_str(&format!("\nNext: {next}\n"));
    }
    text
}
pub fn execute(argv: &[String]) -> (i32, String, String) {
    if argv.is_empty() || argv.iter().any(|a| a == "--help" || a == "-h") {
        return crate::cli_presentation::help_result(
            argv.first().map(String::as_str).unwrap_or("status"),
        );
    }
    match parse(argv).and_then(|args| {
        let root = if let Some(explicit) = args.get("root") {
            resolve(Path::new(explicit))?
        } else {
            workspace::default_root(Path::new("."))?
        };
        require(
            root.is_dir(),
            "Authoring workspace must exist",
            "invalid_input",
        )?;
        preflight(&root, &args)?;
        let lock = if args.action != "status" {
            fs::create_dir_all(workspace::relative(&root, ".intent/authoring", false)?)?;
            Some(core::store::lock(
                &root.join(".intent/authoring/.lock"),
                true,
            )?)
        } else {
            None
        };
        check_pending(&root,&args)?;
        let (code, mut value) = match args.action.as_str() {
            "setup" => setup(&root, &args),
            "select" => select(&root, &args),
            "alternatives" => alternatives(&root, &args),
            "choose" => choose(&root, &args),
            "tests" => tests(&root, &args),
            "link" => link(&root, &args),
            "review" => review_action(&root, &args),
            "prepare" => prepare(&root, &args),
            "run" => run_action(&root, &args),
            "status" => status(&root, &args).and_then(|(code, mut value)| {
                authoring_journey::augment(
                    &root,
                    &mut value,
                    args.get("candidate"),
                    args.get("target"),
                )?;
                Ok((code, value))
            }),
            "accept" => accept(&root, &args),
            _ => unreachable!(),
        }?;
        drop(lock);
        if args.action == "prepare" && value["state"] == "ready" {
            let entrypoint = s(&value["details"]["entrypoint"]).to_owned();
            let phase = s(&value["details"]["phase"]).to_owned();
            let request_file = args.get("output").map(|output| {
                let path = Path::new(output);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    std::env::current_dir().unwrap_or_else(|_| root.clone()).join(path)
                }
            });
            let request_step = request_file.as_ref().map_or_else(
                || "save this JSON with --output FILE and give that file to the host".to_string(),
                |path| format!("read the prepared request at {}", path.display()),
            );
            value["details"]["handoff"]["request_file"] = json!(request_file);
            value["details"]["handoff"]["host_action"] = json!(format!(
                "In {}, have the agent host read the pinned Allium skill at {entrypoint}, {request_step}, and begin {phase}. This preparation has not run the skill.",
                root.display()
            ));
        }
        if let Some(output) = args.get("output") {
            write_json(Path::new(output), &value)?;
        }
        Ok((
            code,
            if args.get("json").is_some() {
                pretty(&value)
            } else {
                crate::cli_presentation::render(&value, args.get("verbose").is_some() || args.get("history").is_some())
            },
        ))
    }) {
        Ok((code, out)) => (code, out, String::new()),
        Err(error) => crate::cli_presentation::error(argv, &error),
    }
}

/// Read the same retained support projection used by daily status. No tests run.
pub fn assessment(root: &Path) -> Result<Value> {
    let root = resolve(root)?;
    let (_, result) = status(
        &root,
        &Args {
            action: "status".into(),
            ..Args::default()
        },
    )?;
    Ok(result["details"]["assessment"].clone())
}
