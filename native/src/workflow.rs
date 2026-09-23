//! Host contract for upstream Allium skills; semantic phase judgments stay upstream.
use crate::{util::*, workspace};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub const PHASES: &[&str] = &["distill", "tend", "weed", "propagate", "witness"];
pub const ASSURANCE: &str =
    "unsigned-local-workflow-observation; semantic phase judgments are not formal proofs";
fn check(condition: bool, message: &str) -> Result<()> {
    require(condition, message, "invalid_allium_workflow")
}
pub fn sealed(mut value: Value) -> Value {
    value["fingerprint"] = json!(digest(&value));
    value
}
fn integrity(value: &Value, schema: &str) -> Result<()> {
    let mut body = value.clone();
    if let Some(map) = body.as_object_mut() {
        map.remove("fingerprint");
    }
    check(
        value.is_object() && value["schema"] == schema && value["fingerprint"] == digest(&body),
        &format!("Invalid or altered {schema}"),
    )
}
fn path_string(value: &Value) -> bool {
    text(value)
        && !Path::new(s(value)).is_absolute()
        && !Path::new(s(value))
            .components()
            .any(|part| part == std::path::Component::ParentDir || part.as_os_str() == ".git")
}
fn slug(value: &str) -> bool {
    !value.is_empty()
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
pub fn validate_request(value: &Value) -> Result<()> {
    integrity(value, "intent-loop-request/1")?;
    let mut legacy = value.clone();
    let object = legacy
        .as_object_mut()
        .ok_or_else(|| IntentError::new("invalid_allium_workflow", "Expected request object"))?;
    object.remove("cache");
    let phase = object.remove("phase");
    let preparatory = phase
        .as_ref()
        .is_some_and(|p| matches!(s(p), "elicit" | "propagate" | "review"));
    check(
        phase.is_none() || preparatory || phase.as_ref().is_some_and(|p| p == "implementation"),
        "Invalid request phase",
    )?;
    check(
        exact_keys(
            &legacy,
            &[
                "schema",
                "goal",
                "slug",
                "focus",
                "targets",
                "project",
                "manifest",
                "workflow",
                "context",
                "entrypoint",
                "ledger",
                "witness",
                "commands",
                "host_contract",
                "authority",
                "fingerprint",
            ],
        ) && text(&value["goal"])
            && strings(&value["focus"], true)
            && strings(&value["targets"], !preparatory),
        "Invalid host request fields",
    )?;
    check(
        ["project", "manifest", "ledger", "witness"]
            .iter()
            .all(|key| {
                (*key == "manifest" && preparatory && value[*key].is_null())
                    || path_string(&value[*key])
            }),
        "Invalid host request paths",
    )?;
    check(
        slug(s(&value["slug"]))
            && value["ledger"] == format!(".allium-loop/{}.json", s(&value["slug"]))
            && value["witness"] == format!(".allium-loop/{}.witness.json", s(&value["slug"])),
        "Invalid native run paths",
    )?;
    check(
        value["authority"] == json!({"adopt":false,"merge":false,"deploy":false}),
        "Host request cannot grant adoption authority",
    )
}
pub fn runtime() -> Result<(PathBuf, Value)> {
    let root = root_path()?;
    let lock = read_json(&root.join("allium-workflow.lock.json"))?;
    check(
        lock["schema"] == "intent-allium-workflow/1"
            && lock["revision"].as_str().is_some_and(|s| {
                s.len() == 40
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }),
        "Invalid workflow lock",
    )?;
    let base = workspace::relative(&root, s(&lock["path"]), true)?;
    let mut actual = Map::new();
    for path in files(&base)? {
        if path
            .components()
            .any(|part| part.as_os_str() == "__pycache__")
        {
            continue;
        }
        actual.insert(
            path.strip_prefix(&base)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            json!(sha256(&fs::read(path)?)),
        );
    }
    check(
        Value::Object(actual) == lock["files"],
        "Vendored Allium workflow differs from its lock",
    )?;
    let metadata = json!({"repository":lock["repository"],"revision":lock["revision"],"version":lock["version"],"fingerprint":digest(&lock)});
    Ok((base, metadata))
}
pub fn validate_schema(value: &Value, schema: &Value, path: &str) -> Result<()> {
    let supported = [
        "$schema",
        "$id",
        "title",
        "description",
        "type",
        "required",
        "properties",
        "additionalProperties",
        "items",
        "enum",
        "const",
    ];
    check(
        schema
            .as_object()
            .is_some_and(|map| map.keys().all(|key| supported.contains(&key.as_str()))),
        &format!("Unsupported upstream schema keyword at {path}"),
    )?;
    if let Some(kind) = schema.get("type") {
        check(
            matches!(s(kind), "object" | "array" | "string" | "integer"),
            "Unsupported upstream schema type",
        )?;
        let valid = match s(kind) {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "integer" => integer(value),
            _ => false,
        };
        check(valid, &format!("Wrong type at {path}"))?;
    }
    check(
        schema.get("const").is_none_or(|expected| value == expected),
        &format!("Wrong constant at {path}"),
    )?;
    check(
        schema
            .get("enum")
            .is_none_or(|items| a(items).contains(value)),
        &format!("Unknown value at {path}"),
    )?;
    if let Some(map) = value.as_object() {
        check(
            a(&schema["required"])
                .iter()
                .all(|key| map.contains_key(s(key))),
            &format!("Missing required fields at {path}"),
        )?;
        check(
            schema["additionalProperties"] != false
                || map
                    .keys()
                    .all(|key| schema["properties"].get(key).is_some()),
            &format!("Unknown fields at {path}"),
        )?;
        for (key, item) in map {
            if let Some(property) = schema["properties"].get(key) {
                validate_schema(item, property, &format!("{path}.{key}"))?;
            }
        }
    }
    if let (Some(values), Some(items)) = (value.as_array(), schema.get("items")) {
        for (index, item) in values.iter().enumerate() {
            validate_schema(item, items, &format!("{path}[{index}]"))?;
        }
    }
    Ok(())
}
pub fn native(value: &Value, kind: &str, base: Option<&Path>) -> Result<Value> {
    let root = match base {
        Some(base) => base.to_path_buf(),
        None => runtime()?.0,
    };
    let name = if matches!(kind, "ledger" | "trace-entry") {
        kind.to_owned()
    } else {
        format!("{kind}-result")
    };
    let schema = read_json(
        &root
            .join("skills/allium/references/schemas")
            .join(format!("{name}.schema.json")),
    )?;
    validate_schema(value, &schema, "$")?;
    Ok(value.clone())
}
fn validate_trace(trace: &Value, tick: &Value) -> Result<()> {
    check(trace.is_array() && !a(trace).is_empty(), "Missing trace")?;
    for entry in a(trace) {
        native(entry, "trace-entry", None)?;
        let tests = entry["tests"].as_object().unwrap();
        let questions = entry["open_questions"].as_object().unwrap();
        check(
            tests
                .values()
                .chain(questions.values())
                .chain(std::iter::once(&entry["uncovered_obligations"]))
                .all(|n| integer(n) && n.as_u64().is_some()),
            "Negative trace counters",
        )?;
    }
    check(
        tick.as_u64() == Some(a(trace).len() as u64)
            && a(trace)
                .iter()
                .enumerate()
                .all(|(i, entry)| entry["tick"].as_u64() == Some(i as u64 + 1)),
        "Invalid retained trace order",
    )
}
pub fn validate_checkpoint(point: &Value) -> Result<Value> {
    integrity(point, "intent-loop-checkpoint/1")?;
    check(
        exact_keys(
            point,
            &[
                "schema",
                "request",
                "goal",
                "focus",
                "scope",
                "targets",
                "projection",
                "ledger_path",
                "witness_path",
                "inputs",
                "artifacts",
                "native",
                "source_commit",
                "fingerprint",
            ],
        ) && text(&point["goal"])
            && hash_string(&point["request"]),
        "Invalid checkpoint fields",
    )?;
    check(
        ["focus", "scope", "targets"]
            .iter()
            .all(|key| strings(&point[*key], true))
            && a(&point["focus"])
                .iter()
                .all(|id| a(&point["scope"]).contains(id)),
        "Invalid checkpoint scope",
    )?;
    let scope: BTreeSet<_> = a(&point["scope"]).iter().map(s).collect();
    check(
        point["projection"].as_object().is_some_and(|map| {
            map.keys().map(String::as_str).collect::<BTreeSet<_>>() == scope
                && map.values().all(hash_string)
        }),
        "Invalid checkpoint projection",
    )?;
    check(
        path_string(&point["ledger_path"]) && path_string(&point["witness_path"]),
        "Invalid checkpoint paths",
    )?;
    check(
        point["source_commit"].is_null()
            || crate::registry::basis_reference(&point["source_commit"]),
        "Invalid source commit",
    )?;
    let pins = &point["inputs"];
    check(
        exact_keys(
            pins,
            &[
                "project",
                "manifest",
                "files",
                "graph_fingerprint",
                "source_snapshot",
                "targets",
                "tool_binaries",
                "workflow",
                "verifier",
            ],
        ),
        "Invalid input pins",
    )?;
    check(
        path_string(&pins["project"]) && path_string(&pins["manifest"]),
        "Invalid pinned project paths",
    )?;
    for mapping in [&pins["files"], &point["artifacts"]] {
        check(
            mapping.as_object().is_some_and(|map| {
                !map.is_empty()
                    && map
                        .iter()
                        .all(|(key, value)| path_string(&json!(key)) && hash_string(value))
            }),
            "Invalid artifact pins",
        )?;
    }
    let target_ids: BTreeSet<_> = a(&point["targets"]).iter().map(s).collect();
    check(
        pins["targets"].as_object().is_some_and(|map| {
            map.keys().map(String::as_str).collect::<BTreeSet<_>>() == target_ids
                && map.values().all(hash_string)
        }),
        "Invalid target pins",
    )?;
    check(
        hash_string(&pins["graph_fingerprint"])
            && hash_string(&pins["verifier"])
            && pins["tool_binaries"].is_array()
            && !a(&pins["tool_binaries"]).is_empty()
            && a(&pins["tool_binaries"]).iter().all(hash_string),
        "Invalid tool/graph pins",
    )?;
    check(
        exact_keys(&point["native"], &["ledger", "trace"]),
        "Invalid retained records",
    )?;
    let ledger = native(&point["native"]["ledger"], "ledger", None)?;
    check(
        ledger["goal"] == point["goal"]
            && ledger["tick"].as_u64().is_some_and(|n| n >= 1)
            && ledger.get("last_results").is_none_or(Value::is_object),
        "Invalid retained ledger",
    )?;
    check(
        ledger.get("generated_test_hashes").is_none_or(|v| {
            v.as_object().is_some_and(|map| {
                map.iter()
                    .all(|(key, value)| path_string(&json!(key)) && text(value))
            })
        }),
        "Invalid retained test hashes",
    )?;
    if let Some(phases) = ledger["last_results"].as_object() {
        for (phase, result) in phases {
            check(PHASES.contains(&phase.as_str()), "Unknown phase")?;
            native(result, phase, None)?;
        }
    }
    validate_trace(&point["native"]["trace"], &ledger["tick"])?;
    Ok(point.clone())
}
pub fn records(root: &Path, ledger_path: &str) -> Result<(Value, Value)> {
    let (base, _) = runtime()?;
    let ledger_path = workspace::relative(root, ledger_path, true)?;
    let ledger = native(&read_json(&ledger_path)?, "ledger", Some(&base))?;
    check(
        ledger["tick"].as_u64().is_some_and(|n| n >= 1) && text(&ledger["goal"]),
        "Ledger must identify a goal and completed tick",
    )?;
    check(
        ledger.get("last_results").is_none_or(Value::is_object),
        "Phase results must be an object",
    )?;
    check(
        ledger.get("generated_test_hashes").is_none_or(|v| {
            v.as_object().is_some_and(|map| {
                map.iter()
                    .all(|(key, value)| !key.trim().is_empty() && text(value))
            })
        }),
        "Invalid generated test hashes",
    )?;
    if let Some(phases) = ledger["last_results"].as_object() {
        for (phase, result) in phases {
            check(
                PHASES.contains(&phase.as_str()),
                &format!("Unknown phase in ledger: {phase}"),
            )?;
            native(result, phase, Some(&base))?;
        }
    }
    let trace_path = ledger_path.with_extension("trace.jsonl");
    workspace::relative(
        root,
        &trace_path.strip_prefix(root).unwrap().to_string_lossy(),
        true,
    )?;
    let trace = fs::read_to_string(&trace_path)?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| native(&parse_json(line)?, "trace-entry", Some(&base)))
        .collect::<Result<Vec<_>>>()?;
    let trace = json!(trace);
    validate_trace(&trace, &ledger["tick"])?;
    let artifacts: Map<String, Value> = [ledger_path, trace_path]
        .iter()
        .map(|path| {
            Ok((
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                json!(sha256(&fs::read(path)?)),
            ))
        })
        .collect::<Result<_>>()?;
    Ok((
        json!({"ledger":ledger,"trace":trace}),
        Value::Object(artifacts),
    ))
}
pub fn verifier_hash() -> Result<String> {
    if let Some(value) = callback("workflow.verifier_hash", json!([]), json!({})) {
        let value = value?;
        check(value.is_string(), "Invalid verifier fingerprint callback")?;
        return Ok(s(&value).into());
    }
    crate::verification::native_verifier_hash()
}
pub fn verify(graph: &Value, targets: &Value) -> Result<Value> {
    if let Some(value) = callback("workflow.verify", json!([graph, targets]), json!({})) {
        return value;
    }
    crate::verification::verify(graph, targets)
}
pub fn pins(
    root: &Path,
    workspace: &Value,
    module: &Value,
    linked: &Value,
    targets: &Value,
) -> Result<Value> {
    let (_, workflow) = runtime()?;
    let project = s(&workspace["project"]);
    let project_parent = Path::new(project).parent().unwrap_or(Path::new(""));
    let manifest = s(&workspace["manifest"]);
    let mut input_files: Map<String, Value> = a(&module["snapshot"]["files"])
        .iter()
        .map(|file| {
            (
                project_parent
                    .join(s(&file["path"]))
                    .to_string_lossy()
                    .into_owned(),
                file["sha256"].clone(),
            )
        })
        .collect();
    if !manifest.is_empty() {
        input_files.insert(
            manifest.into(),
            json!(sha256(&fs::read(root.join(manifest))?)),
        );
    }
    if root.join(crate::review::FILE).exists() {
        let path = workspace::relative(root, crate::review::FILE, true)?;
        input_files.insert(crate::review::FILE.into(), json!(sha256(&fs::read(path)?)));
    }
    for target in a(targets) {
        check(
            a(&target["missing_artifacts"]).is_empty(),
            "Missing target artifacts",
        )?;
        if let Some(hashes) = target["artifact_hashes"].as_object() {
            for (path, hash) in hashes {
                input_files.insert(
                    Path::new(manifest)
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(path)
                        .to_string_lossy()
                        .into_owned(),
                    hash.clone(),
                );
            }
        }
    }
    let tools: BTreeSet<_> = a(&linked["nodes"])
        .iter()
        .filter(|n| n["kind"] == "module")
        .map(|n| s(&n["source"]["allium_tools"]["binary_sha256"]))
        .collect();
    let target_hashes: Map<String, Value> = a(targets)
        .iter()
        .map(|t| (s(&t["id"]).into(), t["fingerprint"].clone()))
        .collect();
    Ok(
        json!({"project":project,"manifest":manifest,"files":input_files,"graph_fingerprint":linked["fingerprint"],"source_snapshot":module["snapshot"],"targets":target_hashes,"tool_binaries":tools,"workflow":workflow,"verifier":verifier_hash()?}),
    )
}
pub fn committed(root: &Path, files: &Value) -> Result<Option<String>> {
    let invoke = |args: &[&str]| {
        let mut command = vec![
            "git".into(),
            "-C".into(),
            root.to_string_lossy().into_owned(),
        ];
        command.extend(args.iter().map(|s| s.to_string()));
        run(&command, None, None, 10)
    };
    let probe = invoke(&["rev-parse", "--show-toplevel"])?;
    if probe.status != 0 {
        return Ok(None);
    }
    let repo = resolve(Path::new(probe.stdout.trim()))?;
    let head = invoke(&["rev-parse", "HEAD"])?;
    if head.status != 0 {
        return Ok(None);
    }
    let identity = head.stdout.trim().to_owned();
    let prefix = root.strip_prefix(&repo).map_err(|_| {
        IntentError::new(
            "invalid_allium_workflow",
            "Workspace is outside its Git repository",
        )
    })?;
    for (path, expected) in files.as_object().unwrap() {
        let result = invoke(&[
            "show",
            &format!("{identity}:{}", prefix.join(path).to_string_lossy()),
        ])?;
        if result.status != 0 || sha256(&result.stdout_bytes) != s(expected) {
            return Ok(None);
        }
    }
    Ok(Some(identity))
}

pub fn ready_context(
    root: &Path,
    workspace: &Value,
    linked: &Value,
    targets: &Value,
    focus: &Value,
    context_format: &str,
    max_bytes: usize,
) -> Result<Value> {
    check(
        matches!(context_format, "full" | "compact"),
        "Unknown context format",
    )?;
    let graph = crate::context_graph::rpc(
        "build",
        &[linked.clone(), targets.clone()],
        &json!({"workspace":[workspace,root]}),
    )?;
    let packet = crate::query::context(&graph, focus, "implementation", None)?;
    let status = crate::query::check_context(&packet, &graph)?;
    if status["status"] != "current" {
        let frontier = a(&packet["graph"]["frontier"])
            .iter()
            .map(|item| {
                format!(
                    "{}: {}",
                    s(item.get("intent_id").unwrap_or(&item["node"])),
                    s(&item["reason"])
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let diagnostics = a(&linked["diagnostics"])
            .iter()
            .filter(|d| a(&packet["scope"]).contains(&d["intent_id"]))
            .map(|d| s(&d["message"]))
            .collect::<Vec<_>>()
            .join("; ");
        let reasons = a(&status["reasons"])
            .iter()
            .map(s)
            .collect::<Vec<_>>()
            .join(", ");
        check(
            false,
            &format!(
                "Context preflight failed ({reasons}): {frontier}{}",
                if diagnostics.is_empty() {
                    String::new()
                } else {
                    format!(". {diagnostics}")
                }
            ),
        )?;
    }
    if context_format == "compact" {
        crate::retrieval::compact(&graph, focus, "implementation", None, max_bytes)
    } else {
        Ok(packet)
    }
}
pub fn prepare(
    root: &Path,
    goal: &str,
    slug_value: &str,
    focus: &Value,
    target_ids: &Value,
    binary: Option<&Path>,
    context_format: &str,
    max_bytes: usize,
) -> Result<Value> {
    prepare_for_phase(
        root,
        goal,
        slug_value,
        focus,
        target_ids,
        binary,
        context_format,
        max_bytes,
        None,
    )
}
pub fn prepare_for_phase(
    root: &Path,
    goal: &str,
    slug_value: &str,
    focus: &Value,
    target_ids: &Value,
    binary: Option<&Path>,
    context_format: &str,
    max_bytes: usize,
    phase: Option<&str>,
) -> Result<Value> {
    prepare_selected(
        root,
        goal,
        slug_value,
        focus,
        target_ids,
        binary,
        context_format,
        max_bytes,
        phase,
        None,
        None,
        false,
    )
}

/// Preparation for a registered authority. The legacy discovery wrapper above
/// keeps its existing behavior; a host must retain the authority's selections
/// and inherited review floor even when the selected source predates adoption.
pub fn prepare_selected(
    root: &Path,
    goal: &str,
    slug_value: &str,
    focus: &Value,
    target_ids: &Value,
    binary: Option<&Path>,
    context_format: &str,
    max_bytes: usize,
    phase: Option<&str>,
    project: Option<&str>,
    manifest: Option<&str>,
    require_review: bool,
) -> Result<Value> {
    let root = resolve(root)?;
    let phase = phase.unwrap_or("implementation");
    require(
        ["elicit", "propagate", "review", "implementation"].contains(&phase),
        "Unsupported preparation phase",
        "invalid_input",
    )?;
    check(
        !goal.trim().is_empty() && slug(slug_value),
        "Goal and lowercase goal slug required",
    )?;
    let (workspace, module, linked, targets) = workspace::load(&root, project, manifest, binary)?;
    check(
        strings(target_ids, phase == "implementation")
            && a(target_ids)
                .iter()
                .all(|id| a(&targets).iter().any(|t| t["id"] == *id)),
        "Choose existing target IDs",
    )?;
    let selected = json!(a(&targets)
        .iter()
        .filter(|t| a(target_ids).contains(&t["id"]))
        .collect::<Vec<_>>());
    let review_required = crate::review::required(&root)?;
    // Preparatory Allium phases can be targetless. The review assessment below
    // requires target IDs even though its preparatory branch adds no gate.
    if phase == "implementation" || require_review || (review_required && !a(target_ids).is_empty())
    {
        let review = crate::review::assess(
            &root,
            &linked,
            &targets,
            focus,
            target_ids,
            phase,
            require_review || review_required,
        )?;
        if review["status"] == "blocked" {
            return Ok(review);
        }
    }
    let packet = if phase == "implementation" {
        ready_context(
            &root,
            &workspace,
            &linked,
            &selected,
            focus,
            context_format,
            max_bytes,
        )?
    } else {
        check(
            matches!(context_format, "full" | "compact"),
            "Unknown context format",
        )?;
        let graph = crate::context_graph::rpc(
            "build",
            &[linked.clone(), selected.clone()],
            &json!({"workspace":[workspace,root]}),
        )?;
        if context_format == "compact" {
            crate::retrieval::compact(&graph, focus, "design", None, max_bytes)?
        } else {
            crate::query::context(&graph, focus, "design", None)?
        }
    };
    let cache = if context_format == "compact" {
        let graph = crate::context_graph::rpc(
            "build",
            &[linked.clone(), selected.clone()],
            &json!({"workspace":[workspace,root]}),
        )?;
        Some(crate::context_cache::prepare(
            &root, &workspace, &module, &selected, &graph, &packet, binary,
        )?)
    } else {
        None
    };
    let (base, workflow) = runtime()?;
    let harness = root_path()?;
    let mut focus = a(focus).to_vec();
    focus.sort_by(|a, b| s(a).cmp(s(b)));
    let mut ids = a(target_ids).to_vec();
    ids.sort_by(|a, b| s(a).cmp(s(b)));
    let commands=a(&selected).iter().map(|t|{
        let cwd=Path::new(s(&t["cwd"])).strip_prefix(&root).map_err(|_|IntentError::new("invalid_allium_workflow","Target is outside workspace"))?;
        let cwd=if cwd.as_os_str().is_empty(){".".into()}else{cwd.to_string_lossy().into_owned()};
        Ok(json!({"target":t["id"],"cwd":cwd,"argv":t["command"],"protocol":"intent-test-request/1; use intent verify, not a bare invocation"}))
    }).collect::<Result<Vec<_>>>()?;
    let mut request = json!({"schema":"intent-loop-request/1","goal":goal,"slug":slug_value,"focus":focus,"targets":ids,"project":workspace["project"],"manifest":workspace["manifest"],"workflow":workflow,"context":packet,"entrypoint":base.join("skills/allium/SKILL.md"),"ledger":format!(".allium-loop/{slug_value}.json"),"witness":format!(".allium-loop/{slug_value}.witness.json"),"commands":commands,
        "host_contract":[
            "Run the pinned upstream Allium skill for this goal in the selected workspace/worktree.",
            "Use its native routing, phase schemas, ledger, trace, caps and witness; the harness does not replace them.",
            format!("For compact context, use intent loop-read with this saved request and the selected workspace root. Read the index, follow cursors, and fetch relevant node references for definitions, sources, work and evidence before acting. See {}. A complete closure does not mean all content has been delivered or reviewed.",harness.join("RETRIEVAL_SPEC.md").display()),
            format!("After propagation and before implementation, follow {}: independently review assertions and source reconciliation, resolve blocking human judgments, and freeze the reviewed source/test/mapping baseline. This host protocol is additional to the native witness.",harness.join("TEST_REVIEW.md").display()),
            "Before the final witness, commit candidate inputs if Git adoption is intended, remove any previous witness artifact, and run intent loop-checkpoint.",
            "Freeze spec/code/tests/ledger/trace while the witness runs. Then run intent loop-ingest.",
            "Readiness or witness PASS does not grant Git adoption, merge or deployment authority."],
        "authority":{"adopt":false,"merge":false,"deploy":false}});
    if let Some(cache) = cache {
        request["cache"] = cache;
    }
    if phase != "implementation" {
        request["phase"] = json!(phase);
    }
    Ok(sealed(request))
}
fn selected(targets: &Value, ids: &Value) -> Value {
    json!(a(targets)
        .iter()
        .filter(|t| a(ids).contains(&t["id"]))
        .collect::<Vec<_>>())
}
pub fn read_context(
    root: &Path,
    request: &Value,
    resource: &str,
    cursor: Option<&str>,
    max_bytes: usize,
    binary: Option<&Path>,
) -> Result<Value> {
    let root = resolve(root)?;
    validate_request(request)?;
    if request.get("cache").is_some() {
        return crate::context_cache::read(&root, request, resource, cursor, max_bytes, binary);
    }
    let (workspace, _, linked, targets) = workspace::load(
        &root,
        Some(s(&request["project"])),
        Some(s(&request["manifest"])),
        binary,
    )?;
    let selected = selected(&targets, &request["targets"]);
    check(
        a(&selected).len() == a(&request["targets"]).len(),
        "Stale request: selected target removed",
    )?;
    let graph = crate::context_graph::rpc(
        "build",
        &[linked, selected],
        &json!({"workspace":[workspace,root]}),
    )?;
    crate::retrieval::read(&graph, &request["context"], resource, cursor, max_bytes)
}
pub fn checkpoint(root: &Path, request: &Value, binary: Option<&Path>) -> Result<Value> {
    let root = resolve(root)?;
    validate_request(request)?;
    check(
        path_string(&request["manifest"]) && strings(&request["targets"], true),
        "Checkpoint requires a target manifest and nonempty target scope",
    )?;
    check(
        request["workflow"] == runtime()?.1,
        "Workflow changed since request",
    )?;
    let (workspace, module, linked, targets) = workspace::load(
        &root,
        Some(s(&request["project"])),
        Some(s(&request["manifest"])),
        binary,
    )?;
    let all_targets = targets;
    let targets = selected(&all_targets, &request["targets"]);
    check(
        a(&targets).len() == a(&request["targets"]).len(),
        "Requested target removed",
    )?;
    {
        let review = crate::review::assess(
            &root,
            &linked,
            &all_targets,
            &request["focus"],
            &request["targets"],
            "implementation",
            crate::review::required(&root)?,
        )?;
        check(
            review["status"] == "permitted",
            &format!(
                "Implementation review required at checkpoint: {}",
                canonical(&review["diagnostics"])
            ),
        )?;
    }
    let nodes: BTreeMap<_, _> = a(&linked["nodes"])
        .iter()
        .map(|n| (s(&n["id"]), n))
        .collect();
    check(
        a(&request["focus"])
            .iter()
            .all(|id| nodes.contains_key(s(id))),
        "Requested declaration removed",
    )?;
    ready_context(
        &root,
        &workspace,
        &linked,
        &targets,
        &request["focus"],
        "full",
        16384,
    )?;
    let scope: BTreeSet<_> = a(&request["focus"])
        .iter()
        .flat_map(|subject| a(&nodes[s(subject)]["closure"]).iter().map(s))
        .collect();
    let (data, artifacts) = records(&root, s(&request["ledger"]))?;
    check(
        data["ledger"]["goal"] == request["goal"],
        "Ledger goal differs from request",
    )?;
    check(
        !workspace::relative(&root, s(&request["witness"]), false)?.exists(),
        "Remove or archive the previous witness before checkpointing",
    )?;
    let captured = pins(&root, &workspace, &module, &linked, &targets)?;
    let commit = committed(&root, &captured["files"])?;
    let projection: Map<String, Value> = scope
        .iter()
        .map(|id| ((*id).into(), nodes[id]["own_hash"].clone()))
        .collect();
    validate_checkpoint(&sealed(
        json!({"schema":"intent-loop-checkpoint/1","request":request["fingerprint"],"goal":request["goal"],"focus":request["focus"],"scope":scope,"targets":request["targets"],"projection":projection,"ledger_path":request["ledger"],"witness_path":request["witness"],"inputs":captured,"artifacts":artifacts,"native":data,"source_commit":commit}),
    ))
}
pub fn current(root: &Path, point: &Value, binary: Option<&Path>) -> Result<(bool, Value, Value)> {
    validate_checkpoint(point)?;
    let root = resolve(root)?;
    let (workspace, module, linked, targets) = workspace::load(
        &root,
        Some(s(&point["inputs"]["project"])),
        Some(s(&point["inputs"]["manifest"])),
        binary,
    )?;
    let targets = selected(&targets, &point["targets"]);
    let actual = pins(&root, &workspace, &module, &linked, &targets)?;
    let holds = crate::core::gate::scope_blockers(
        &root,
        &a(&point["scope"])
            .iter()
            .map(|v| s(v).to_owned())
            .collect::<Vec<_>>(),
        &a(&point["targets"])
            .iter()
            .map(|v| s(v).to_owned())
            .collect::<Vec<_>>(),
    )?;
    Ok((
        holds.is_empty()
            && crate::core::compare_dependencies(
                &crate::dependencies::reading(&point["inputs"]),
                &crate::dependencies::reading(&actual),
            )
            .is_empty(),
        linked,
        targets,
    ))
}
pub fn consistency(point: &Value, witness: &Value) -> Vec<String> {
    let mut blockers = BTreeSet::new();
    let ledger = &point["native"]["ledger"];
    let trace = a(&point["native"]["trace"]);
    let last = &ledger["last_results"];
    if witness["verdict"] != "PASS" {
        blockers.insert(format!("witness-{}", s(&witness["verdict"]).to_lowercase()));
    }
    let names = a(&witness["checks"])
        .iter()
        .map(|c| s(&c["name"]))
        .collect::<Vec<_>>();
    if names.is_empty() || names.iter().copied().collect::<BTreeSet<_>>().len() != names.len() {
        blockers.insert("empty-or-duplicate-witness-checks".into());
    }
    let required = [
        "tests-pass",
        "no-test-weakened",
        "coverage",
        "weed-verdict",
        "open-questions",
        "convergence",
    ];
    let passing: BTreeSet<_> = a(&witness["checks"])
        .iter()
        .filter(|c| c["result"] == "pass" && text(&c["ground_truth"]))
        .map(|c| s(&c["name"]))
        .collect();
    if !required.iter().all(|name| passing.contains(name))
        || !a(&witness["violations"]).is_empty()
        || a(&witness["checks"]).iter().any(|c| c["result"] == "fail")
    {
        blockers.insert("incomplete-witness".into());
    }
    let weed = &last["weed"];
    let propagate = &last["propagate"];
    if weed["verdict"] != "clean" || !a(&weed["divergences"]).is_empty() {
        blockers.insert("weed-not-clean".into());
    }
    let counts = &propagate["obligations"];
    if !counts["total"].as_u64().is_some_and(|n| n > 0)
        || counts["total"] != counts["covered"]
        || counts["uncovered"] != 0
        || !a(&propagate["uncovered_obligations"]).is_empty()
    {
        blockers.insert("uncovered-obligations".into());
    }
    if let Some(tick) = trace.last() {
        if !tick["tests"]["passed"].as_u64().is_some_and(|n| n > 0)
            || tick["tests"]["failed"] != 0
            || tick["weed"] != "clean"
            || tick["uncovered_obligations"] != 0
            || tick["open_questions"]["blocking"] != 0
        {
            blockers.insert("trace-not-converged".into());
        }
    } else {
        blockers.insert("trace-not-converged".into());
    }
    if ledger["mode"] == "code-first" && last.get("distill").is_none() {
        blockers.insert("missing-distill".into());
    }
    blockers.into_iter().collect()
}

// Recheck contradictions visible in the retained envelope. This does not authenticate
// observations or infer complete coverage without rebuilding the candidate graph.
fn retained_blockers(
    point: &Value,
    witness: &Value,
    evidence: Option<&Value>,
) -> Result<Vec<String>> {
    let mut blockers: BTreeSet<_> = consistency(point, witness).into_iter().collect();
    let ledger = &point["native"]["ledger"];
    let baselines = &ledger["generated_test_hashes"];
    let plain = |value: &Value| {
        s(value)
            .strip_prefix("sha256:")
            .unwrap_or(s(value))
            .to_owned()
    };
    let mut seen = BTreeSet::new();
    for item in a(&ledger["last_results"]["propagate"]["generated_tests"]) {
        let path = s(&item["path"]);
        check(seen.insert(path), "Duplicate generated test path")?;
        if plain(&baselines[path]) != plain(&item["hash"]) {
            blockers.insert(format!("generated-test-hash-mismatch:{path}"));
        }
    }
    if let Some(baselines) = baselines.as_object() {
        for (path, expected) in baselines {
            match point["inputs"]["files"].get(path) {
                None => {
                    blockers.insert(format!("undeclared-generated-test:{path}"));
                }
                Some(observed) => {
                    if plain(expected) != s(observed) {
                        blockers.insert(format!("generated-test-hash-mismatch:{path}"));
                    }
                }
            }
        }
    }
    if let Some(evidence) = evidence {
        let mut invalid = evidence["graph_fingerprint"] != point["inputs"]["graph_fingerprint"]
            || evidence["verifier_fingerprint"] != point["inputs"]["verifier"];
        for target in a(&point["targets"]) {
            let id = s(target);
            invalid |= evidence["targets"][id]["fingerprint"] != point["inputs"]["targets"][id];
            let records = a(&evidence["records"])
                .iter()
                .filter(|record| {
                    record["target_id"] == *target
                        && a(&point["scope"]).contains(&record["subject_id"])
                })
                .collect::<Vec<_>>();
            invalid |= records.is_empty()
                || records
                    .iter()
                    .any(|record| record["outcome"] != "passing-tests");
        }
        if invalid {
            blockers.insert("current-target-tests-not-passing".into());
        }
    }
    Ok(blockers.into_iter().collect())
}
pub fn ingest(root: &Path, point: &Value, binary: Option<&Path>) -> Result<Value> {
    let root = resolve(root)?;
    let (fresh, linked, targets) = current(&root, point, binary)?;
    check(
        fresh,
        "Inputs changed since witness checkpoint; run a new checkpoint and witness",
    )?;
    let (data, artifacts) = records(&root, s(&point["ledger_path"]))?;
    check(
        artifacts == point["artifacts"] && data == point["native"],
        "Native loop records changed during witness",
    )?;
    let witness_path = workspace::relative(&root, s(&point["witness_path"]), true)?;
    let witness = native(&read_json(&witness_path)?, "witness", None)?;
    check(
        witness["record_path"] == point["witness_path"],
        "Witness names a different run",
    )?;
    let mut blockers: BTreeSet<String> = retained_blockers(point, &witness, None)?
        .into_iter()
        .collect();
    let baselines = &data["ledger"]["generated_test_hashes"];
    let generated = a(&data["ledger"]["last_results"]["propagate"]["generated_tests"]);
    let mut seen = BTreeSet::new();
    for item in generated {
        let path = s(&item["path"]);
        check(seen.insert(path), "Duplicate generated test path")?;
        if s(&baselines[path])
            .strip_prefix("sha256:")
            .unwrap_or(s(&baselines[path]))
            != s(&item["hash"])
                .strip_prefix("sha256:")
                .unwrap_or(s(&item["hash"]))
        {
            blockers.insert(format!("generated-test-hash-mismatch:{path}"));
        }
    }
    if let Some(baselines) = baselines.as_object() {
        for (name, expected) in baselines {
            let path = workspace::relative(&root, name, true)?;
            let observed = sha256(&fs::read(path)?);
            if s(expected).strip_prefix("sha256:").unwrap_or(s(expected)) != observed {
                blockers.insert(format!("generated-test-hash-mismatch:{name}"));
            }
            if point["inputs"]["files"][name] != observed {
                blockers.insert(format!("undeclared-generated-test:{name}"));
            }
        }
    }
    let evidence = verify(&linked, &targets)?;
    blockers.extend(retained_blockers(point, &witness, Some(&evidence))?);
    let analysis = crate::service::analyze(&linked, &targets, Some(&evidence), None)?;
    let rows = a(&analysis["rows"])
        .iter()
        .filter(|row| a(&point["scope"]).contains(&row["intent_id"]))
        .collect::<Vec<_>>();
    if rows.is_empty()
        || rows.iter().any(|r| {
            r["evidence"] != "passing-tests"
                || r["freshness"] != "current"
                || r["meaning"] != "resolved"
        })
    {
        blockers.insert("current-target-tests-not-passing".into());
    }
    check(
        current(&root, point, binary)?.0
            && records(&root, s(&point["ledger_path"]))?.1 == point["artifacts"]
            && read_json(&witness_path)? == witness,
        "Inputs or loop records changed during ingestion",
    )?;
    validate_receipt(&sealed(
        json!({"schema":"intent-loop-receipt/1","checkpoint":point,"witness":witness,"verification":evidence,"status":if blockers.is_empty(){"witness-pass"}else{"blocked"},"blockers":blockers,"assurance":ASSURANCE}),
    ))
}
pub fn validate_receipt(value: &Value) -> Result<Value> {
    integrity(value, "intent-loop-receipt/1")?;
    check(
        exact_keys(
            value,
            &[
                "schema",
                "checkpoint",
                "witness",
                "verification",
                "blockers",
                "status",
                "assurance",
                "fingerprint",
            ],
        ),
        "Invalid receipt fields",
    )?;
    let point = validate_checkpoint(&value["checkpoint"])?;
    native(&value["witness"], "witness", None)?;
    crate::verification::validate_evidence(&value["verification"])?;
    check(
        value["witness"]["record_path"] == point["witness_path"],
        "Retained witness names another run",
    )?;
    check(
        strings(&value["blockers"], false)
            && value["status"]
                == if a(&value["blockers"]).is_empty() {
                    "witness-pass"
                } else {
                    "blocked"
                }
            && value["assurance"] == ASSURANCE,
        "Invalid receipt status or assurance",
    )?;
    check(
        retained_blockers(&point, &value["witness"], Some(&value["verification"]))?
            .iter()
            .all(|b| a(&value["blockers"]).contains(&json!(b))),
        "Receipt hides workflow contradictions",
    )?;
    Ok(value.clone())
}
pub fn assess(root: &Path, receipt: &Value, binary: Option<&Path>) -> Result<Value> {
    validate_receipt(receipt)?;
    let (fresh, _, _) = current(root, &receipt["checkpoint"], binary)?;
    Ok(
        json!({"schema":"intent-loop-status/1","receipt":receipt["fingerprint"],"freshness":if fresh{"current"}else{"stale"},"status":receipt["status"],"blockers":receipt["blockers"],"adoption":"requires-explicit-git-decision","assurance":ASSURANCE}),
    )
}
pub fn adoption_blockers(
    receipt: Option<&Value>,
    graph: &Value,
    targets: &Value,
    source: &str,
    projection: &Value,
) -> Result<Value> {
    let Some(receipt) = receipt else {
        return Ok(
            json!([{"code":"workflow_required","message":"A current Allium workflow receipt is required"}]),
        );
    };
    validate_receipt(receipt)?;
    let point = &receipt["checkpoint"];
    let pins = &point["inputs"];
    let mut issues = Vec::new();
    if receipt["status"] != "witness-pass" {
        issues.push("Workflow has unresolved blockers");
    }
    if point["source_commit"] != source {
        issues.push("Workflow must witness the proposed committed inputs");
    }
    if pins["source_snapshot"] != graph["frontend"]["snapshot"]
        || pins["graph_fingerprint"] != graph["fingerprint"]
    {
        issues.push("Workflow specification differs from candidate");
    }
    if !projection
        .as_object()
        .unwrap()
        .keys()
        .all(|key| a(&point["scope"]).contains(&json!(key)))
    {
        issues.push("Workflow scope omits selected intent");
    }
    let expected: Map<String, Value> = a(targets)
        .iter()
        .map(|t| (s(&t["id"]).into(), t["fingerprint"].clone()))
        .collect();
    if pins["targets"] != Value::Object(expected) {
        issues.push("Workflow target revisions differ from candidate");
    }
    let binaries: BTreeSet<_> = a(&graph["nodes"])
        .iter()
        .filter(|n| n["kind"] == "module")
        .map(|n| s(&n["source"]["allium_tools"]["binary_sha256"]))
        .collect();
    if pins["workflow"] != runtime()?.1
        || pins["verifier"] != verifier_hash()?
        || pins["tool_binaries"] != json!(binaries)
    {
        issues.push("Workflow tooling changed");
    }
    let analysis = crate::service::analyze(graph, targets, Some(&receipt["verification"]), None)?;
    let rows = a(&analysis["rows"])
        .iter()
        .filter(|r| projection.get(s(&r["intent_id"])).is_some())
        .collect::<Vec<_>>();
    if rows.is_empty()
        || rows
            .iter()
            .any(|r| r["evidence"] != "passing-tests" || r["freshness"] != "current")
    {
        issues.push("Workflow target observations are stale or incomplete");
    }
    Ok(json!(issues
        .into_iter()
        .map(|message| json!({"code":"invalid_workflow_evidence","message":message}))
        .collect::<Vec<_>>()))
}
pub fn decorate(
    builder: &mut crate::context_graph::Builder,
    context: &str,
    receipt: &Value,
    freshness: &str,
) -> Result<()> {
    validate_receipt(receipt)?;
    let node = builder.node("loop_run", json!({"receipt":receipt,"freshness":freshness}))?;
    builder.edge(context, &node, "has-loop", context);
    for subject in a(&receipt["checkpoint"]["scope"]) {
        let concept = builder.concept(s(subject))?;
        builder.edge(&node, &concept, "about-intent", context);
        if let Some(definition) = builder
            .definitions
            .get(context)
            .and_then(|m| m.get(s(subject)))
            .cloned()
        {
            if builder.nodes[&definition]["data"]["own_hash"]
                == receipt["checkpoint"]["projection"][s(subject)]
            {
                builder.edge(&node, &definition, "observes-definition", context);
            }
        }
    }
    Ok(())
}
pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    match function {
        "runtime" => {
            let (base, metadata) = runtime()?;
            Ok(json!([base, metadata]))
        }
        "sealed" => Ok(sealed(get(0, "value", Value::Null))),
        "native" => {
            let base = optional_path(&get(2, "base", Value::Null))?;
            native(
                &get(0, "value", Value::Null),
                s(&get(1, "kind", Value::Null)),
                base.as_deref(),
            )
        }
        "validate_schema" => {
            validate_schema(
                &get(0, "value", Value::Null),
                &get(1, "schema", Value::Null),
                s(&get(2, "path", json!("$"))),
            )?;
            Ok(Value::Null)
        }
        "validate_request" => {
            validate_request(&get(0, "value", Value::Null))?;
            Ok(Value::Null)
        }
        "validate_checkpoint" => validate_checkpoint(&get(0, "point", Value::Null)),
        "validate_receipt" => validate_receipt(&get(0, "value", Value::Null)),
        "verify" => verify(&get(0, "graph", Value::Null), &get(1, "targets", json!([]))),
        "verifier_hash" => Ok(json!(verifier_hash()?)),
        "prepare" => {
            let binary = optional_path(&get(5, "binary", Value::Null))?;
            prepare_for_phase(
                &path_arg(&get(0, "root", Value::Null))?,
                s(&get(1, "goal", Value::Null)),
                s(&get(2, "slug", Value::Null)),
                &get(3, "focus", Value::Null),
                &get(4, "target_ids", Value::Null),
                binary.as_deref(),
                s(&get(6, "context_format", json!("full"))),
                optional_usize(&get(7, "max_bytes", json!(16384)), "invalid_retrieval")?
                    .unwrap_or(16384),
                get(8, "phase", Value::Null).as_str(),
            )
        }
        "read_context" => {
            let binary = optional_path(&get(5, "binary", Value::Null))?;
            let cursor = get(3, "cursor", Value::Null);
            check(
                cursor.is_null() || cursor.is_string(),
                "Invalid retrieval cursor",
            )?;
            read_context(
                &path_arg(&get(0, "root", Value::Null))?,
                &get(1, "request", Value::Null),
                s(&get(2, "resource", Value::Null)),
                cursor.as_str(),
                crate::retrieval::budget(&get(4, "max_bytes", json!(16384)))?,
                binary.as_deref(),
            )
        }
        "checkpoint" | "ingest" | "assess" => {
            let root = path_arg(&get(0, "root", Value::Null))?;
            let binary = optional_path(&get(2, "binary", Value::Null))?;
            match function {
                "checkpoint" => {
                    checkpoint(&root, &get(1, "request", Value::Null), binary.as_deref())
                }
                "ingest" => ingest(&root, &get(1, "point", Value::Null), binary.as_deref()),
                _ => assess(&root, &get(1, "receipt", Value::Null), binary.as_deref()),
            }
        }
        _ => Err(IntentError::new(
            "not_implemented",
            format!("workflow.{function} is not implemented"),
        )),
    }
}
