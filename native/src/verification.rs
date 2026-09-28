//! Reviewed target mappings and read-only evidence assessment.
use crate::linked::is_obligation;
use crate::util::{
    self, a, argument, callback, digest, exact_keys, hash_string, path_arg, read_json, require,
    resolve, s, sha256, strings, text, IntentError, Result,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_verification")
}

pub fn verifier_hash() -> Result<String> {
    if let Some(value) = callback("verification.verifier_hash", json!([]), json!({})) {
        let value = value?;
        check(value.is_string(), "Invalid verifier fingerprint callback")?;
        return Ok(s(&value).to_owned());
    }
    native_verifier_hash()
}

pub fn native_verifier_hash() -> Result<String> {
    let root = util::root_path()?;
    let mut hashes = Map::new();
    for path in util::files(&root.join("native/src"))? {
        if path.extension().is_some_and(|extension| extension == "rs") {
            hashes.insert(
                path.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                json!(sha256(&fs::read(path)?)),
            );
        }
    }
    for name in [
        "native/Cargo.toml",
        "native/Cargo.lock",
        "native/build.rs",
        "native/vendor/allium-tools.source.json",
    ] {
        hashes.insert(name.into(), json!(sha256(&fs::read(root.join(name))?)));
    }
    hashes.insert(
        "native_executable".into(),
        json!(sha256(&fs::read(std::env::current_exe()?)?)),
    );
    Ok(digest(&Value::Object(hashes)))
}

pub fn requirements(graph: &Value) -> Result<Value> {
    let subjects: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .filter(|node| is_obligation(node))
        .map(|node| (s(&node["id"]).to_owned(), node))
        .collect();
    let mut result = Map::new();
    for identity in subjects.keys() {
        result.insert(identity.clone(), json!([{"id":"behavior","kind":"declaration","description":"Reviewed tests for this Allium declaration"}]));
    }
    for module in a(&graph["nodes"])
        .iter()
        .filter(|node| node["kind"] == "module")
    {
        let plans = a(&module["source"]["allium_tools"]["reports"]["plan"]["obligations"]);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for plan in plans {
            *counts.entry(s(&plan["id"])).or_default() += 1;
        }
        for plan in plans {
            let start = plan["source_span"]["start"].as_u64().unwrap_or(u64::MAX);
            let end = plan["source_span"]["end"].as_u64().unwrap_or(u64::MAX);
            let selected = subjects
                .values()
                .filter(|node| {
                    node["source"]["file"] == module["source"]["file"]
                        && node["source"]["byte_start"].as_u64().unwrap_or(u64::MAX) <= start
                        && start <= end
                        && end <= node["source"]["byte_end"].as_u64().unwrap_or(0)
                })
                .min_by_key(|node| {
                    node["source"]["byte_end"]
                        .as_u64()
                        .unwrap_or(0)
                        .saturating_sub(node["source"]["byte_start"].as_u64().unwrap_or(0))
                });
            let selected = selected.ok_or_else(|| {
                IntentError::new(
                    "invalid_verification",
                    format!(
                        "Allium plan obligation has no enclosing behavioral declaration: {}",
                        s(&plan["id"])
                    ),
                )
            })?;
            let id = s(&plan["id"]);
            let occurrence = seen.entry(id).or_default();
            *occurrence += 1;
            let identity = if counts[id] > 1 {
                format!("{id}@{occurrence}")
            } else {
                id.to_owned()
            };
            result
                .get_mut(s(&selected["id"]))
                .unwrap()
                .as_array_mut()
                .unwrap()
                .push(json!({"id":identity,"kind":"allium-plan","upstream":plan}));
        }
    }
    Ok(Value::Object(result))
}

pub fn coverage_fingerprint(items: &Value) -> String {
    let mut ids: Vec<_> = a(items).iter().map(|item| s(&item["id"])).collect();
    ids.sort();
    digest(&json!(ids))
}

pub fn subjects(graph: &Value) -> Result<Value> {
    let mut nodes: Vec<_> = a(&graph["nodes"]).iter().collect();
    nodes.sort_by_key(|node| s(&node["id"]));
    Ok(Value::Array(nodes.iter().map(|node| json!({"id":node["id"],"kind":node["kind"],"target_binding":is_obligation(node),"catalog_obligation":is_obligation(node),
        "guidance":if is_obligation(node) {"Review native tests against this behavioral declaration."} else if node["kind"] == "actor" {"Keep in context; review actor predicates through governing rules/surfaces."} else {"Context or organizational declaration; not a direct behavioral obligation."}})).collect()))
}

pub fn load_manifest(path: &Path, graph: &Value) -> Result<Value> {
    load_manifest_context(path, graph, None)
}
pub(crate) fn load_manifest_context(
    path: &Path,
    graph: &Value,
    anchor: Option<(&Path, &Path)>,
) -> Result<Value> {
    let path = resolve(path)?;
    let parent = path.parent().unwrap();
    let data = read_json(&path)?;
    check(
        exact_keys(&data, &["schema", "targets"])
            && matches!(s(&data["schema"]), "intent-targets/2" | "intent-targets/3" | "intent-targets/4"),
        "Expected intent-targets/2, intent-targets/3 or intent-targets/4; legacy expression adapters are archived",
    )?;
    check(
        data["targets"].is_array() && !a(&data["targets"]).is_empty(),
        "A nonempty target list is required",
    )?;
    let required = requirements(graph)?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let mut result = Vec::new();
    let mut ids = BTreeSet::new();
    for source in a(&data["targets"]) {
        let linked = data["schema"] == "intent-targets/4";
        let native =
            data["schema"] == "intent-targets/3" || (linked && source.get("runner").is_some());
        let fields: &[&str] = if linked && native {
            &[
                "id",
                "command",
                "artifacts",
                "bindings",
                "checks",
                "runner",
                "artifact_links",
            ]
        } else if linked {
            &[
                "id",
                "command",
                "artifacts",
                "bindings",
                "checks",
                "artifact_links",
            ]
        } else if native {
            &["id", "command", "artifacts", "bindings", "checks", "runner"]
        } else {
            &["id", "command", "artifacts", "bindings", "checks"]
        };
        if native {
            check(
                exact_keys(&source["runner"], &["adapter", "timeout_ms"])
                    && matches!(s(&source["runner"]["adapter"]), "unittest" | "intent_json")
                    && source["runner"]["timeout_ms"]
                        .as_u64()
                        .is_some_and(|n| (1..=86_400_000).contains(&n)),
                "Unsupported coverage adapter or invalid configured execution limit",
            )?;
        }
        check(exact_keys(source, fields), "Invalid target fields")?;
        check(
            text(&source["id"]) && ids.insert(s(&source["id"]).to_owned()),
            "Target IDs must be unique",
        )?;
        check(
            source["command"].is_array()
                && !a(&source["command"]).is_empty()
                && a(&source["command"]).iter().all(text),
            "Expected a command argument array",
        )?;
        check(
            strings(&source["artifacts"], true),
            "Declared implementation and test artifacts are required",
        )?;
        check(source["bindings"].is_object(), "Bindings must be an object")?;
        for (identity, symbol) in source["bindings"].as_object().unwrap() {
            let kind = nodes
                .get(identity.as_str())
                .map(|node| s(&node["kind"]))
                .unwrap_or("unknown ID");
            check(required.get(identity).is_some(), &format!("Target {}: binding {identity} ({kind}) is not an eligible behavioral declaration; inspect intent requirements subject eligibility.{}", s(&source["id"]), if kind == "actor" { " Review actor predicates through governing rules/surfaces and retain the actor in context." } else { "" }))?;
            check(
                text(symbol),
                &format!(
                    "Target {}: binding {identity} requires a nonempty code reference",
                    s(&source["id"])
                ),
            )?;
        }
        check(source["checks"].is_array(), "Checks must be an array")?;
        let mut cases = BTreeSet::new();
        for case in a(&source["checks"]) {
            let native_cases = native
                && (source["runner"]["adapter"] == "unittest" || case.get("cases").is_some());
            let fields: &[&str] = if native_cases {
                &["id", "intent_id", "covers", "against", "cases"]
            } else {
                &["id", "intent_id", "covers", "against"]
            };
            check(
                exact_keys(case, fields),
                "Unexpected test mapping fields; behavior belongs in Allium",
            )?;
            if native_cases {
                check(
                    strings(&case["cases"], true),
                    "Required native cases must be nonempty and unique",
                )?;
            }
            check(
                text(&case["id"])
                    && cases.insert(s(&case["id"]).to_owned())
                    && text(&case["intent_id"])
                    && required.get(s(&case["intent_id"])).is_some(),
                "Invalid or duplicate test mapping",
            )?;
            let known: BTreeSet<_> = a(&required[s(&case["intent_id"])])
                .iter()
                .map(|item| s(&item["id"]))
                .collect();
            check(
                strings(&case["covers"], true)
                    && a(&case["covers"])
                        .iter()
                        .all(|cover| known.contains(s(cover))),
                "Test coverage names an unknown Allium obligation",
            )?;
            check(
                hash_string(&case["against"]),
                "Test mappings must pin the reviewed Allium closure",
            )?;
        }
        if linked {
            check(
                source["artifact_links"].is_array(),
                "Artifact links must be an array",
            )?;
            let declared: BTreeSet<_> = a(&source["artifacts"]).iter().map(s).collect();
            let checks: BTreeMap<_, _> = a(&source["checks"])
                .iter()
                .map(|case| (s(&case["id"]), case))
                .collect();
            let mut seen = BTreeSet::new();
            let mut line_counts = BTreeMap::new();
            for link in a(&source["artifact_links"]) {
                let role = s(&link["role"]);
                let expected: &[&str] = if role == "test" {
                    &["role", "intent_id", "check_id", "path", "line"]
                } else {
                    &["role", "intent_id", "path", "line"]
                };
                let intent_id = s(&link["intent_id"]);
                let check_id = s(&link["check_id"]);
                let path = s(&link["path"]);
                let line = link["line"].as_u64().unwrap_or(0);
                check(
                    matches!(role, "implementation" | "test")
                        && exact_keys(link, expected)
                        && text(&link["intent_id"])
                        && text(&link["path"])
                        && line > 0
                        && source["bindings"].get(intent_id).is_some()
                        && declared.contains(path)
                        && (role != "test"
                            || checks
                                .get(check_id)
                                .is_some_and(|case| case["intent_id"] == intent_id))
                        && seen.insert((
                            role.to_owned(),
                            intent_id.to_owned(),
                            check_id.to_owned(),
                            path.to_owned(),
                            line,
                        )),
                    "Artifact link must name a unique declared file and matching binding or check",
                )?;
                let artifact = resolve(&parent.join(path))?;
                check(
                    artifact.starts_with(parent),
                    "Artifact link leaves the target project directory",
                )?;
                if artifact.is_file() {
                    let lines = if let Some(lines) = line_counts.get(path) {
                        *lines
                    } else {
                        let bytes = fs::read(&artifact)?;
                        let count = bytes.iter().filter(|byte| **byte == b'\n').count() as u64
                            + u64::from(bytes.last().is_some_and(|byte| *byte != b'\n'));
                        line_counts.insert(path.to_owned(), count);
                        count
                    };
                    check(
                        line <= lines,
                        "Artifact link line exceeds its declared file",
                    )?;
                }
            }
        }
        let mut hashes = Map::new();
        let mut missing = Vec::new();
        for name in a(&source["artifacts"]) {
            let artifact = resolve(&parent.join(s(name)))?;
            check(
                artifact.starts_with(parent),
                "Artifacts must stay inside the target project directory",
            )?;
            if artifact.is_file() {
                hashes.insert(s(name).into(), json!(sha256(&fs::read(artifact)?)));
            } else {
                hashes.insert(s(name).into(), Value::Null);
                missing.push(name.clone());
            }
        }
        let execution_context =
            crate::execution_context::capture(parent, &source["command"], anchor)?;
        let fingerprint = digest(
            &json!({"target":source,"artifact_hashes":hashes,"execution_context":execution_context}),
        );
        let mut value = source.clone();
        value["checks"]
            .as_array_mut()
            .unwrap()
            .sort_by(|left, right| s(&left["id"]).cmp(s(&right["id"])));
        value["fingerprint"] = json!(fingerprint);
        value["artifact_hashes"] = json!(hashes);
        value["missing_artifacts"] = json!(missing);
        value["cwd"] = json!(parent.to_string_lossy());
        value["execution_context"] = execution_context;
        if let Some((snapshot, authority)) = anchor {
            value["execution_anchor"] = json!({"snapshot":snapshot,"authority":authority});
        }
        result.push(value);
    }
    result.sort_by(|left, right| s(&left["id"]).cmp(s(&right["id"])));
    Ok(json!(result))
}

pub fn validate_record(record: &Value) -> Result<()> {
    check(
        exact_keys(
            record,
            &[
                "target_id",
                "check_id",
                "subject_id",
                "obligation_hash",
                "check_fingerprint",
                "requirements_fingerprint",
                "covers",
                "outcome",
                "details",
            ],
        ),
        "Malformed test observation",
    )?;
    check(
        ["target_id", "check_id", "subject_id"]
            .iter()
            .all(|key| text(&record[*key])),
        "Missing test identity",
    )?;
    check(
        [
            "obligation_hash",
            "check_fingerprint",
            "requirements_fingerprint",
        ]
        .iter()
        .all(|key| hash_string(&record[*key])),
        "Invalid observation fingerprint",
    )?;
    check(
        strings(&record["covers"], true)
            && ["passing-tests", "failing", "blocked"].contains(&s(&record["outcome"]))
            && record["details"].is_string(),
        "Invalid observation outcome/coverage",
    )
}

pub fn validate_evidence(value: &Value) -> Result<Value> {
    check(
        value.is_object() && value["schema"] == "intent-evidence/2",
        "Expected intent-evidence/2; old example evidence cannot verify Allium",
    )?;
    let required = [
        "schema",
        "method",
        "created_at",
        "graph_fingerprint",
        "verifier_fingerprint",
        "frontend_fingerprint",
        "targets",
        "records",
        "summary",
    ];
    check(
        required.iter().all(|key| value.get(*key).is_some())
            && value
                .as_object()
                .unwrap()
                .keys()
                .all(|key| required.contains(&key.as_str()) || key == "source_snapshot"),
        "Invalid evidence fields",
    )?;
    check(
        value["method"] == "target-tests"
            && value["targets"].is_object()
            && value["records"].is_array(),
        "Invalid evidence method/collections",
    )?;
    check(
        [
            "graph_fingerprint",
            "verifier_fingerprint",
            "frontend_fingerprint",
        ]
        .iter()
        .all(|key| value[*key].as_str().is_some_and(|v| v.len() == 64)),
        "Missing evidence fingerprint",
    )?;
    let mut seen = BTreeSet::new();
    let mut summary = json!({"blocked":0,"failing":0,"passing-tests":0});
    for record in a(&value["records"]) {
        validate_record(record)?;
        check(
            seen.insert((s(&record["target_id"]), s(&record["check_id"])))
                && value["targets"].get(s(&record["target_id"])).is_some(),
            "Duplicate observation or missing target metadata",
        )?;
        let outcome = s(&record["outcome"]);
        summary[outcome] = json!(summary[outcome].as_u64().unwrap() + 1);
    }
    check(
        value["summary"] == summary,
        "Evidence summary disagrees with records",
    )?;
    check(
        value["targets"]
            .as_object()
            .unwrap()
            .iter()
            .all(|(key, metadata)| {
                !key.trim().is_empty()
                    && metadata.is_object()
                    && metadata["fingerprint"]
                        .as_str()
                        .is_some_and(|v| v.len() == 64)
            }),
        "Invalid target metadata",
    )?;
    Ok(value.clone())
}

pub fn load_evidence(path: Option<&Path>) -> Result<Option<Value>> {
    path.map(|path| validate_evidence(&read_json(path)?))
        .transpose()
}

pub fn frontend_fingerprint(graph: &Value) -> Result<String> {
    let mut producers = Vec::new();
    for node in a(&graph["nodes"])
        .iter()
        .filter(|node| node["kind"] == "module")
    {
        let source = &node["source"]["allium_tools"];
        let mut producer = json!({"version":source["version"],"binary_sha256":source["binary_sha256"],"source_revision":source["source_revision"]});
        if let Some(parser) = source.get("parser") {
            producer["parser"] = parser.clone();
        }
        producers.push(producer);
    }
    producers.sort_by_key(digest);
    Ok(digest(
        &json!({"producer":graph["frontend"]["producer"],"tools":producers}),
    ))
}

pub fn fresh(
    record: &Value,
    case: &Value,
    subject: &Value,
    target: &Value,
    evidence: &Value,
    required: &Value,
    graph: &Value,
) -> Result<bool> {
    use crate::core::InputKind;
    use crate::dependencies::pin;
    let expected = vec![
        pin(InputKind::Definition, "closure", &record["obligation_hash"]),
        pin(InputKind::Definition, "reviewed-closure", &case["against"]),
        pin(InputKind::Definition, "subject", &record["subject_id"]),
        pin(InputKind::Definition, "mapped-subject", &case["intent_id"]),
        pin(InputKind::Test, "check-id", &record["check_id"]),
        pin(InputKind::Test, "mapping", &record["check_fingerprint"]),
        pin(
            InputKind::Test,
            "requirements",
            &record["requirements_fingerprint"],
        ),
        pin(InputKind::Test, "covers", &record["covers"]),
        pin(
            InputKind::Target,
            s(&target["id"]),
            &evidence["targets"][s(&target["id"])]["fingerprint"],
        ),
        pin(
            InputKind::Tool,
            "verifier",
            &evidence["verifier_fingerprint"],
        ),
        pin(
            InputKind::Tool,
            "frontend",
            &evidence["frontend_fingerprint"],
        ),
    ];
    let current = vec![
        pin(InputKind::Definition, "closure", &subject["closure_hash"]),
        pin(
            InputKind::Definition,
            "reviewed-closure",
            &subject["closure_hash"],
        ),
        pin(InputKind::Definition, "subject", &case["intent_id"]),
        pin(InputKind::Definition, "mapped-subject", &subject["id"]),
        pin(InputKind::Test, "check-id", &case["id"]),
        pin(InputKind::Test, "mapping", &json!(digest(case))),
        pin(
            InputKind::Test,
            "requirements",
            &json!(coverage_fingerprint(required)),
        ),
        pin(InputKind::Test, "covers", &case["covers"]),
        pin(InputKind::Target, s(&target["id"]), &target["fingerprint"]),
        pin(InputKind::Tool, "verifier", &json!(verifier_hash()?)),
        pin(
            InputKind::Tool,
            "frontend",
            &json!(frontend_fingerprint(graph)?),
        ),
    ];
    Ok(subject["meaning"] == "resolved"
        && crate::core::compare_dependencies(&expected, &current).is_empty())
}

pub fn verify(graph: &Value, targets: &Value) -> Result<Value> {
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let required = requirements(graph)?;
    let mut records = Vec::new();
    let mut metadata = Map::new();
    for target in a(targets) {
        metadata.insert(s(&target["id"]).to_owned(),json!({"fingerprint":target["fingerprint"],"command":target["command"],"assurance":"unsigned-local-target-tests","execution_context":target["execution_context"]}));
        let mapped: BTreeSet<_> = a(&target["checks"])
            .iter()
            .map(|case| s(&case["intent_id"]))
            .collect();
        let definitions: Map<_,_> = mapped.iter().map(|identity|((*identity).to_owned(),json!({"body":nodes[*identity]["semantic_body"],"closure_hash":nodes[*identity]["closure_hash"],"requirements":required[*identity]}))).collect();
        let request = json!({"schema":"intent-test-request/1","request_id":util::unique_id(),"checks":target["checks"],"definitions":definitions});
        let mut outcomes: BTreeMap<String, Value> = BTreeMap::new();
        let mut error = if !a(&target["missing_artifacts"]).is_empty() {
            Some(format!(
                "Missing declared artifacts: {}",
                a(&target["missing_artifacts"])
                    .iter()
                    .map(s)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        } else if a(&target["checks"])
            .iter()
            .any(|case| nodes[s(&case["intent_id"])]["meaning"] != "resolved")
        {
            Some("Resolve Allium diagnostics before executing this target suite".to_owned())
        } else if a(&target["checks"])
            .iter()
            .any(|case| target["bindings"].get(s(&case["intent_id"])).is_none())
        {
            Some("Test mappings include unbound Allium declarations".to_owned())
        } else if a(&target["checks"])
            .iter()
            .any(|case| case["against"] != nodes[s(&case["intent_id"])]["closure_hash"])
        {
            Some("Tests were reviewed against a different Allium revision; review tests and update their explicit against pins".to_owned())
        } else {
            None
        };
        if error.is_none() && !a(&target["checks"]).is_empty() {
            let execution = (|| -> Result<()> {
                check(
                    target["execution_context"] == crate::execution_context::current(target)?,
                    "Runner working directory or executable changed before execution",
                )?;
                let input = util::canonical(&request);
                let command: Vec<_> = a(&target["command"])
                    .iter()
                    .map(|value| s(value).to_owned())
                    .collect();
                let (completed, native_response) = if target.get("runner").is_some() {
                    let executed = crate::target_runner::execute(target, &request)?;
                    metadata.get_mut(s(&target["id"])).unwrap()["execution"] = executed.observation;
                    let response = executed.result?;
                    let output = util::canonical(&response);
                    (
                        util::ProcessResult::from_value(
                            &json!({"returncode":executed.exit_code,"stdout":output,"stderr":""}),
                        )?,
                        Some(response),
                    )
                } else {
                    let completed = if let Some(result) = callback(
                        "verification.subprocess.run",
                        json!([target["command"]]),
                        json!({"input":input,"cwd":target["cwd"],"capture_output":true,"text":true,"timeout":10}),
                    ) {
                        util::ProcessResult::from_value(&result?)?
                    } else {
                        util::run(
                            &command,
                            Some(Path::new(s(&target["cwd"]))),
                            Some(input.as_bytes()),
                            10,
                        )?
                    };
                    (completed, None)
                };
                let stdout = std::str::from_utf8(&completed.stdout_bytes).map_err(|error| {
                    IntentError::new(
                        "invalid_verification",
                        format!("Runner stdout is not valid UTF-8: {error}"),
                    )
                })?;
                std::str::from_utf8(&completed.stderr_bytes).map_err(|error| {
                    IntentError::new(
                        "invalid_verification",
                        format!("Runner stderr is not valid UTF-8: {error}"),
                    )
                })?;
                let response = if let Some(response) = native_response {
                    response
                } else {
                    util::parse_json(stdout)?
                };
                check(
                    exact_keys(&response, &["schema", "request_id", "results"])
                        && response["schema"] == "intent-test-results/1"
                        && response["request_id"] == request["request_id"],
                    "Runner response does not match the current request",
                )?;
                check(
                    response["results"].is_array(),
                    "Runner results must be an array",
                )?;
                for result in a(&response["results"]) {
                    check(
                        exact_keys(result, &["check_id", "outcome", "details"])
                            && text(&result["check_id"])
                            && !outcomes.contains_key(s(&result["check_id"])),
                        "Duplicate or invalid runner result",
                    )?;
                    check(
                        ["passed", "failed", "skipped"].contains(&s(&result["outcome"]))
                            && result["details"].is_string(),
                        "Invalid runner outcome",
                    )?;
                    outcomes.insert(s(&result["check_id"]).into(), result.clone());
                }
                let expected: BTreeSet<_> = a(&target["checks"])
                    .iter()
                    .map(|case| s(&case["id"]))
                    .collect();
                check(
                    outcomes.keys().map(String::as_str).collect::<BTreeSet<_>>() == expected,
                    "Runner omitted or added declared tests",
                )?;
                check(
                    [0, 1].contains(&completed.status)
                        && !(completed.status != 0
                            && outcomes
                                .values()
                                .all(|result| result["outcome"] == "passed")),
                    "Test process exited unsuccessfully",
                )?;
                check(
                    target["execution_context"] == crate::execution_context::current(target)?,
                    "Runner working directory or executable changed during execution",
                )?;
                let hashes = target["artifact_hashes"].as_object().ok_or_else(|| {
                    IntentError::new("invalid_verification", "Missing artifact hashes")
                })?;
                for (name, hash) in hashes {
                    let path = Path::new(s(&target["cwd"])).join(name);
                    check(
                        path.is_file() && sha256(&fs::read(path)?) == *hash,
                        "Declared artifacts changed while tests were running",
                    )?;
                }
                Ok(())
            })();
            if let Err(failure) = execution {
                error = Some(failure.to_string());
            }
        }
        for case in a(&target["checks"]) {
            let node = nodes[s(&case["intent_id"])];
            let result = outcomes.get(s(&case["id"]));
            let outcome = if error.is_some() || result.is_none() {
                "blocked"
            } else {
                match s(&result.unwrap()["outcome"]) {
                    "passed" => "passing-tests",
                    "failed" => "failing",
                    _ => "blocked",
                }
            };
            let details = error.as_ref().map(|error| json!(error)).unwrap_or_else(|| {
                result
                    .map(|result| result["details"].clone())
                    .unwrap_or(json!("Runner did not return a result"))
            });
            records.push(json!({"target_id":target["id"],"check_id":case["id"],"subject_id":case["intent_id"],"obligation_hash":node["closure_hash"],"check_fingerprint":digest(case),"requirements_fingerprint":coverage_fingerprint(&required[s(&node["id"])]),"covers":case["covers"],"outcome":outcome,"details":details}));
        }
    }
    let summary: Map<_, _> = ["blocked", "failing", "passing-tests"]
        .iter()
        .map(|state| {
            (
                (*state).to_owned(),
                json!(records
                    .iter()
                    .filter(|record| record["outcome"] == *state)
                    .count()),
            )
        })
        .collect();
    validate_evidence(
        &json!({"schema":"intent-evidence/2","method":"target-tests","created_at":util::timestamp(),"graph_fingerprint":graph["fingerprint"],"verifier_fingerprint":verifier_hash()?,"frontend_fingerprint":frontend_fingerprint(graph)?,"targets":metadata,"records":records,"summary":summary}),
    )
}

pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    match function {
        "requirements" => requirements(&get(0, "graph", Value::Null)),
        "subjects" => subjects(&get(0, "graph", Value::Null)),
        "load_manifest" => load_manifest(
            &path_arg(&get(0, "path", Value::Null))?,
            &get(1, "graph", Value::Null),
        ),
        "validate_evidence" => validate_evidence(&get(0, "value", Value::Null)),
        "verify" => verify(&get(0, "graph", Value::Null), &get(1, "targets", json!([]))),
        "verifier_hash" => Ok(json!(verifier_hash()?)),
        "frontend_fingerprint" => Ok(json!(frontend_fingerprint(&get(0, "graph", Value::Null))?)),
        _ => Err(IntentError::new(
            "not_implemented",
            format!("verification.{function} is awaiting its implementation stage"),
        )),
    }
}
