//! Durable local requirement context and current test-design review guards.
use crate::util::*;
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const FILE: &str = "review-governance.json";
const REQUIREMENT: &str = "intent-requirement-revision/1";
const DECISION: &str = "intent-decision-revision/1";
const BASELINE: &str = "intent-test-baseline/1";
const REVIEW: &str = "intent-test-design-review/2";
fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_review_governance")
}
fn invalid(error: IntentError) -> IntentError {
    IntentError::new("invalid_review_governance", error.to_string())
}
fn unsigned(v: &Value) -> Value {
    let mut x = v.clone();
    x.as_object_mut().map(|m| m.remove("fingerprint"));
    x
}
fn seal(v: Value) -> Value {
    let mut x = unsigned(&v);
    x["fingerprint"] = json!(digest(&x));
    x
}
fn person(v: &Value) -> bool {
    exact_keys(v, &["kind", "id"]) && text(&v["id"]) && ["human", "agent"].contains(&s(&v["kind"]))
}
fn hashes(v: &Value, nonempty: bool) -> bool {
    v.as_object().is_some_and(|m| {
        (!nonempty || !m.is_empty())
            && m.iter()
                .all(|(k, v)| !k.trim().is_empty() && hash_string(v))
    })
}
fn names(v: &Value) -> BTreeSet<String> {
    a(v).iter().map(|v| s(v).to_owned()).collect()
}
fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}
fn safe_name(v: &str) -> bool {
    !v.trim().is_empty()
        && !Path::new(v).is_absolute()
        && Path::new(v).components().all(|p| {
            !matches!(
                p,
                std::path::Component::ParentDir | std::path::Component::CurDir
            ) && p.as_os_str() != ".git"
        })
}
fn normalized_cwd(v: &str) -> bool {
    v == "."
        || (safe_name(v)
            && Path::new(v)
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
                == v)
}
fn target_cwd(root: &Path, target: &Value) -> Result<String> {
    let directory = resolve(Path::new(s(&target["cwd"])))?;
    let relative = directory.strip_prefix(root).map_err(|_| {
        IntentError::new(
            "invalid_review_governance",
            "Runner directory must remain inside workspace",
        )
    })?;
    let name = if relative.as_os_str().is_empty() {
        ".".into()
    } else {
        relative
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    };
    check(normalized_cwd(&name), "Invalid runner directory")?;
    check(
        crate::workspace::relative(root, &name, true)
            .map_err(invalid)?
            .is_dir(),
        "Runner directory must exist",
    )?;
    Ok(name)
}
fn path(root: &Path, name: &str, exists: bool) -> Result<PathBuf> {
    check(
        safe_name(name),
        "Expected a safe workspace-relative review path",
    )?;
    crate::workspace::relative(root, name, exists).map_err(invalid)
}

pub struct Store {
    pub value: Value,
    heads: BTreeMap<(String, String), Value>,
    baselines: BTreeMap<String, Value>,
    native: BTreeMap<(String, String), crate::core::Record>,
    authority_revision: Option<String>,
}
impl Store {
    fn parse(value: Value) -> Result<Self> {
        check(
            exact_keys(&value, &["schema", "profile", "records", "fingerprint"])
                && value["schema"] == "intent-review-governance/1"
                && value["profile"] == "review-enforced"
                && value["records"].is_array(),
            "Invalid review governance envelope",
        )?;
        check(
            hash_string(&value["fingerprint"]) && value["fingerprint"] == digest(&unsigned(&value)),
            "Review governance fingerprint does not match records",
        )?;
        let mut store = Self {
            value: value.clone(),
            heads: BTreeMap::new(),
            baselines: BTreeMap::new(),
            native: BTreeMap::new(),
            authority_revision: None,
        };
        for record in a(&value["records"]) {
            store.accept(record)?;
        }
        Ok(store)
    }
    fn accept(&mut self, r: &Value) -> Result<()> {
        check(
            r.is_object()
                && hash_string(&r["fingerprint"])
                && r["fingerprint"] == digest(&unsigned(r)),
            "Invalid review record fingerprint",
        )?;
        let schema = s(&r["schema"]);
        if schema == BASELINE {
            check(
                exact_keys(
                    r,
                    &[
                        "schema",
                        "id",
                        "inputs",
                        "source_commit",
                        "correction_reason",
                        "fingerprint",
                    ],
                ) && hash_string(&r["id"])
                    && r["id"] == digest(&r["inputs"]),
                "Invalid baseline identity",
            )?;
            check(
                r["source_commit"].is_null()
                    || crate::registry::basis_reference(&r["source_commit"]),
                "Invalid baseline provenance commit",
            )?;
            check(
                r["correction_reason"].is_null() || text(&r["correction_reason"]),
                "Invalid test correction reason",
            )?;
            validate_inputs(&r["inputs"])?;
            check(
                !self.baselines.contains_key(s(&r["id"])),
                "Duplicate baseline identity",
            )?;
            self.baselines.insert(s(&r["id"]).into(), r.clone());
            return Ok(());
        }
        let mut fields = vec!["schema", "id", "revision", "previous", "fingerprint"];
        match schema {
            REQUIREMENT => fields.extend([
                "scope",
                "definitions",
                "origin",
                "outcome",
                "assumptions",
                "supplied_by",
            ]),
            DECISION => fields.extend([
                "scope",
                "definitions",
                "question",
                "options",
                "requires_human",
                "blocking",
                "status",
                "resolution",
                "reason",
            ]),
            REVIEW => fields.extend([
                "baseline",
                "reviewer",
                "verdict",
                "checks",
                "findings",
                "human_judgments",
                "summary",
            ]),
            _ => {
                return Err(IntentError::new(
                    "invalid_review_governance",
                    "Unknown review record schema",
                ))
            }
        }
        check(
            exact_keys(r, &fields) && text(&r["id"]) && positive_integer(&r["revision"]),
            "Invalid record fields or revision",
        )?;
        let key = (schema.to_string(), s(&r["id"]).to_string());
        if let Some(old) = self.heads.get(&key) {
            check(
                r["previous"] == old["fingerprint"]
                    && r["revision"] == increment_integer(&old["revision"])?,
                "Revision must extend the current record head",
            )?;
        } else {
            check(
                r["revision"] == 1 && r["previous"].is_null(),
                "First revision must be one with no predecessor",
            )?;
        }
        if schema == REQUIREMENT || schema == DECISION {
            check(
                strings(&r["scope"], true)
                    && hashes(&r["definitions"], true)
                    && a(&r["scope"])
                        .iter()
                        .all(|id| r["definitions"].get(s(id)).is_some()),
                "Record requires complete declared semantic scope",
            )?;
        }
        if schema == REQUIREMENT {
            check(
                exact_keys(&r["origin"], &["kind", "reference", "summary"])
                    && ["kind", "reference", "summary"]
                        .iter()
                        .all(|k| text(&r["origin"][*k]))
                    && text(&r["outcome"])
                    && strings(&r["assumptions"], false)
                    && person(&r["supplied_by"]),
                "Invalid requirement origin, outcome, assumptions or supplier",
            )?;
        } else if schema == DECISION {
            check(
                text(&r["question"])
                    && strings(&r["options"], true)
                    && r["requires_human"].is_boolean()
                    && r["blocking"].is_boolean()
                    && ["open", "resolved", "deferred"].contains(&s(&r["status"]))
                    && text(&r["reason"]),
                "Invalid decision fields",
            )?;
            if r["status"] == "resolved" {
                let x = &r["resolution"];
                check(exact_keys(x,&["choice","rationale","supplied_by"])&&a(&r["options"]).contains(&x["choice"])&&text(&x["rationale"])&&person(&x["supplied_by"])&&(r["requires_human"]!=true||x["supplied_by"]["kind"]=="human"),"Decision resolution must select a recorded option and preserve required human provenance")?;
            } else {
                check(
                    r["resolution"].is_null(),
                    "Unresolved decisions cannot carry a resolution",
                )?;
            }
        } else {
            let baseline = self.baselines.get(s(&r["baseline"])).ok_or_else(|| {
                IntentError::new(
                    "invalid_review_governance",
                    "Review references an unknown baseline",
                )
            })?;
            check(
                person(&r["reviewer"])
                    && r["reviewer"]["id"] != baseline["inputs"]["test_author"]["id"]
                    && ["approved", "changes-requested", "human-decision-required"]
                        .contains(&s(&r["verdict"]))
                    && text(&r["summary"]),
                "Review must have independent identity, verdict and summary",
            )?;
            check(
                r["checks"].is_array() && a(&r["checks"]).len() == 4,
                "Review requires all four criteria",
            )?;
            let mut criteria = BTreeSet::new();
            for criterion in a(&r["checks"]) {
                check(
                    exact_keys(criterion, &["name", "result", "evidence"])
                        && ["expectations", "coverage", "observation", "judgment"]
                            .contains(&s(&criterion["name"]))
                        && criteria.insert(s(&criterion["name"]))
                        && ["pass", "fail"].contains(&s(&criterion["result"]))
                        && text(&criterion["evidence"]),
                    "Invalid or duplicate review criterion",
                )?;
            }
            check(
                r["findings"].is_array()
                    && a(&r["findings"]).iter().all(|x| {
                        exact_keys(x, &["source", "test", "reason"])
                            && ["source", "test", "reason"].iter().all(|k| text(&x[*k]))
                    })
                    && strings(&r["human_judgments"], false),
                "Invalid review findings or judgment references",
            )?;
            for reference in a(&r["human_judgments"]) {
                check(
                    self.heads
                        .values()
                        .any(|x| x["schema"] == DECISION && x["fingerprint"] == *reference),
                    "Unknown or superseded human judgment reference",
                )?;
            }
            if r["verdict"] == "approved" {
                check(
                    a(&r["findings"]).is_empty()
                        && a(&r["checks"]).iter().all(|x| x["result"] == "pass"),
                    "Approval requires passing criteria and no unresolved findings",
                )?;
            }
        }
        self.heads.insert(key, r.clone());
        Ok(())
    }
}
fn validate_inputs(i: &Value) -> Result<()> {
    check(
        exact_keys(
            i,
            &[
                "focus",
                "scope",
                "targets",
                "requirements",
                "decisions",
                "files",
                "test_files",
                "helper_files",
                "test_author",
                "reconciliation",
            ],
        ) && strings(&i["focus"], true)
            && hashes(&i["scope"], true)
            && hashes(&i["requirements"], false)
            && hashes(&i["decisions"], false)
            && hashes(&i["files"], true)
            && person(&i["test_author"])
            && strings(&i["test_files"], true)
            && strings(&i["helper_files"], false)
            && text(&i["reconciliation"]),
        "Invalid reviewed baseline inputs",
    )?;
    let mut files = names(&i["test_files"]);
    let helpers = names(&i["helper_files"]);
    check(
        files.is_disjoint(&helpers),
        "Test and helper roles must be disjoint",
    )?;
    files.extend(helpers);
    check(
        files.insert(s(&i["reconciliation"]).into())
            && files == keys(&i["files"])
            && files.iter().all(|x| safe_name(x)),
        "Baseline file roles must exactly cover frozen files",
    )?;
    check(
        i["targets"].as_object().is_some_and(|m| !m.is_empty()),
        "Baseline needs selected targets",
    )?;
    for (id, t) in i["targets"].as_object().unwrap() {
        check(
            !id.trim().is_empty()
                && (exact_keys(t, &["cwd", "command", "artifacts", "bindings", "checks"])
                    || exact_keys(
                        t,
                        &[
                            "cwd",
                            "command",
                            "artifacts",
                            "bindings",
                            "checks",
                            "runner",
                        ],
                    )
                    || exact_keys(
                        t,
                        &[
                            "cwd",
                            "command",
                            "artifacts",
                            "bindings",
                            "checks",
                            "artifact_links",
                        ],
                    )
                    || exact_keys(
                        t,
                        &[
                            "cwd",
                            "command",
                            "artifacts",
                            "bindings",
                            "checks",
                            "runner",
                            "artifact_links",
                        ],
                    ))
                && normalized_cwd(s(&t["cwd"]))
                && t["command"].is_array()
                && !a(&t["command"]).is_empty()
                && a(&t["command"]).iter().all(text)
                && strings(&t["artifacts"], true)
                && t["bindings"].is_object()
                && t["checks"].is_array()
                && t.get("artifact_links").is_none_or(Value::is_array),
            "Invalid baseline target declaration",
        )?;
    }
    Ok(())
}
const PROJECTION_ID: &str = "@review-governance";

fn projection_body(authority: &crate::core::store::Store) -> Result<Option<Value>> {
    match authority.head_record(PROJECTION_ID)? {
        None => Ok(None),
        Some(record) => match record.content.payload {
            crate::core::RecordData::GovernanceProjection(data) => {
                let value: Value = serde_json::from_slice(&authority.body(&data.body)?)?;
                Store::parse(value.clone())?;
                let context = authority.context()?;
                check(
                    fs::read(path(&context.root, FILE, true)?)? == authority.body(&data.body)?,
                    "Governance projection bytes diverged from canonical record authority",
                )?;
                Ok(Some(value))
            }
            _ => Err(invalid(IntentError::new(
                "invalid_core",
                "Reserved governance projection has another producer",
            ))),
        },
    }
}

fn publish_projection(
    authority: &crate::core::store::Store,
    value: &Value,
    update: bool,
) -> Result<()> {
    use crate::core::{Category, GovernanceProjectionData, RecordContent, RecordData};
    Store::parse(value.clone())?;
    let root = authority.context()?.root;
    let destination = path(&root, FILE, true)?;
    let bytes = if update {
        (serde_json::to_string_pretty(value)? + "\n").into_bytes()
    } else {
        fs::read(&destination)?
    };
    let previous = authority.head_record(PROJECTION_ID)?;
    let content = RecordContent {
        schema:crate::core::store::RECORD_SCHEMA.into(), id:PROJECTION_ID.into(),
        predecessor:previous.map(|r|r.revision), category:Category::Derived,
        subject:PROJECTION_ID.into(),target:None,inputs:vec![],evidence:vec![],
        limits:vec!["Compatibility history is a checked projection of this core authority; identities remain locally asserted".into()],
        payload:RecordData::GovernanceProjection(GovernanceProjectionData{body:authority.put_body(&bytes,"application/json")?}),
    };
    let change = if update {
        Some(crate::core::store::FileChange {
            path: destination.clone(),
            before: fs::read(destination)?,
            after: bytes,
        })
    } else {
        None
    };
    authority.publish_with_file(content, change)?;
    Ok(())
}

/// Explicit initialization is the only import boundary. Reads never import or
/// repair divergent files, and replay cannot replace an existing authority.
pub(crate) fn import_projection(authority: &crate::core::store::Store) -> Result<()> {
    let context = authority.context()?;
    if authority.path != context.root.join("intent-records") {
        return Ok(());
    }
    let p = path(&context.root, FILE, false)?;
    if let Some(retained) = projection_body(authority)? {
        check(
            p.is_file() && read_json(&p)? == retained,
            "Governance projection diverged from canonical record authority",
        )?;
    } else if p.exists() {
        let value = read_json(&p)?;
        publish_projection(authority, &value, false)?;
    }
    Ok(())
}

pub(crate) fn native_id_available(
    authority: &crate::core::store::Store,
    id: &str,
    kind: &str,
) -> Result<()> {
    check(
        id != PROJECTION_ID,
        "Reserved governance projection is producer-owned",
    )?;
    let schema = match kind {
        "requirement" => REQUIREMENT,
        "decision" => DECISION,
        "test_review" => REVIEW,
        _ => return Ok(()),
    };
    if let Some(value) = projection_body(authority)? {
        let store = Store::parse(value)?;
        check(!store.heads.contains_key(&(schema.into(),id.into())),
            "This logical judgment belongs to imported history; use review-record to append its exact retained successor")?;
    }
    Ok(())
}

pub(crate) fn validate_native_author(
    root: &Path,
    baseline: &str,
    author: &crate::core::Contributor,
) -> Result<()> {
    let store = load(root)?.ok_or_else(|| {
        invalid(IntentError::new(
            "invalid_core",
            "Canonical review baseline missing",
        ))
    })?;
    let basis = store.baselines.get(baseline).ok_or_else(|| {
        invalid(IntentError::new(
            "invalid_core",
            "Canonical review baseline missing",
        ))
    })?;
    check(
        serde_json::to_value(author)? == basis["inputs"]["test_author"],
        "Review author must match the exact retained baseline author",
    )
}

fn native_projection(record: &crate::core::Record) -> Option<(String, Value)> {
    use crate::core::{DecisionStatus, InputKind, RecordData};
    let definitions: Map<String, Value> = record
        .content
        .inputs
        .iter()
        .filter(|i| i.kind == InputKind::Definition)
        .filter_map(|i| {
            i.key
                .strip_prefix("own:")
                .map(|id| (id.into(), json!(i.digest)))
        })
        .collect();
    let base = json!({"id":record.content.id,"fingerprint":record.revision,"scope":[record.content.subject],"definitions":definitions,"target":record.content.target});
    let (schema, mut value) = match &record.content.payload {
        RecordData::Requirement(data) => (REQUIREMENT, json!({"outcome":data.summary})),
        RecordData::Decision(data) => (
            DECISION,
            json!({"question":data.question,"status":data.status,
            "blocking":data.status==DecisionStatus::Open||data.human_required,"requires_human":data.human_required,
            "resolution":{"choice":data.choice,"rationale":data.rationale,"supplied_by":data.supplier}}),
        ),
        RecordData::TestReview(data) => (
            REVIEW,
            json!({"baseline":data.baseline,"verdict":serde_json::to_value(&data.verdict).ok()?.as_str()?.replace('_',"-"),
            "reviewer":data.reviewer,"checks":data.criteria,"summary":data.summary}),
        ),
        _ => return None,
    };
    value.as_object_mut()?.extend(base.as_object()?.clone());
    value["schema"] = json!(schema);
    Some((schema.into(), value))
}

pub fn load(root: &Path) -> Result<Option<Store>> {
    let p = path(root, FILE, false)?;
    if !root.join("intent-records/HEAD").is_file() {
        return if p.exists() {
            Store::parse(read_json(&p).map_err(invalid)?).map(Some)
        } else {
            Ok(None)
        };
    }
    let authority = crate::core::store::Store::load(&root.join("intent-records"))?;
    check(
        authority.context()?.root == fs::canonicalize(root)?,
        "Canonical review authority cannot redirect this workspace",
    )?;
    let retained = projection_body(&authority)?;
    check(
        !p.exists() || retained.is_some(),
        "Initialize the canonical governance import before relying on its projection",
    )?;
    if let Some(value) = &retained {
        check(
            p.is_file() && read_json(&p)? == *value,
            "Governance projection diverged from canonical record authority",
        )?;
    }
    let has_projection = retained.is_some();
    let mut store = Store::parse(retained.unwrap_or_else(|| {
        seal(
            json!({"schema":"intent-review-governance/1","profile":"review-enforced","records":[]}),
        )
    }))?;
    store.authority_revision = Some(authority.revision.clone());
    for record in authority.records()? {
        if let Some((schema, value)) = native_projection(&record) {
            let key = (schema, record.content.id.clone());
            check(
                !store.heads.contains_key(&key),
                "Canonical and compatibility histories conflict on one logical judgment ID",
            )?;
            store.heads.insert(key.clone(), value);
            store.native.insert(key, record);
        }
    }
    if !has_projection && store.native.is_empty() {
        return Ok(None);
    }
    Ok(Some(store))
}

pub(crate) fn current_record(root: &Path, schema: &str, id: &str) -> Result<Value> {
    load(root)?
        .and_then(|store| store.heads.get(&(schema.into(), id.into())).cloned())
        .ok_or_else(|| {
            IntentError::new(
                "invalid_review_governance",
                format!("Unknown canonical record {id}"),
            )
        })
}

pub(crate) fn requirement_revision(root: &Path, id: &str, revision: &str) -> Result<bool> {
    if let Some(store) = load(root)? {
        if a(&store.value["records"])
            .iter()
            .any(|r| r["schema"] == REQUIREMENT && r["id"] == id && r["fingerprint"] == revision)
        {
            return Ok(true);
        }
    }
    if root.join("intent-records/HEAD").is_file() {
        let authority = crate::core::store::Store::load(&root.join("intent-records"))?;
        if let Some(mut head) = authority.head_record(id)? {
            loop {
                if head.revision == revision {
                    return Ok(matches!(
                        head.content.payload,
                        crate::core::RecordData::Requirement(_)
                    ));
                }
                let Some(previous) = head.content.predecessor else {
                    break;
                };
                head = authority.record(&crate::core::RecordReference {
                    id: id.into(),
                    revision: previous,
                })?;
            }
        }
    }
    Ok(false)
}

pub fn required(root: &Path) -> Result<bool> {
    if root.join(FILE).exists() {
        load(root)?;
        return Ok(true);
    }
    // Legacy backend routing cannot hide an existing Git policy authority.
    if crate::git_registry::config_path(root).is_ok_and(|path| path.is_file()) {
        return Ok(crate::git_registry::review_required(
            &crate::git_registry::load(root)?,
        ));
    }
    Ok(false)
}
/// Conservative output protection uses declarations even when their baseline
/// is stale. Record validity and gate diagnostics remain the operation's job.
pub fn protected_paths(root: &Path, incoming: Option<&Value>) -> Result<BTreeSet<PathBuf>> {
    let store_path = path(root, FILE, false)?;
    let mut result = BTreeSet::from([
        resolve(&store_path)?,
        resolve(&root.join(".review-governance.lock"))?,
    ]);
    let value = read_json(&store_path).ok();
    for record in value
        .as_ref()
        .into_iter()
        .flat_map(|v| a(&v["records"]).iter())
        .chain(incoming)
    {
        for name in keys(&record["inputs"]["files"]) {
            if safe_name(&name) {
                result.insert(resolve(&root.join(name))?);
            }
        }
    }
    Ok(result)
}
fn projection(graph: &Value, focus: &Value) -> Result<Value> {
    check(
        strings(focus, true),
        "Choose nonempty unique Allium focus IDs",
    )?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|n| (s(&n["id"]), n))
        .collect();
    let mut ids = BTreeSet::new();
    for id in a(focus) {
        let node = nodes.get(s(id)).ok_or_else(|| {
            IntentError::new("invalid_review_governance", "Unknown Allium focus ID")
        })?;
        ids.extend(a(&node["closure"]).iter().map(s));
    }
    Ok(Value::Object(
        ids.into_iter()
            .map(|id| (id.to_owned(), nodes[id]["own_hash"].clone()))
            .collect(),
    ))
}
/// Explain existing conservative dependency edges; never infer semantic relationships.
pub(crate) fn scope_context(root: &Path, graph: &Value, focus: &Value) -> Result<Value> {
    let scope = projection(graph, focus)?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|n| (s(&n["id"]), n))
        .collect();
    let mut paths = BTreeMap::<String, Vec<String>>::new();
    let mut pending = std::collections::VecDeque::new();
    for id in a(focus) {
        paths.insert(s(id).to_owned(), vec![s(id).to_owned()]);
        pending.push_back(s(id).to_owned());
    }
    while let Some(id) = pending.pop_front() {
        for dependency in a(&nodes[id.as_str()]["dependencies"]) {
            let next = s(dependency);
            if !paths.contains_key(next) {
                let mut path = paths[&id].clone();
                path.push(next.to_owned());
                paths.insert(next.to_owned(), path);
                pending.push_back(next.to_owned());
            }
        }
    }
    let describe = |node: &&Value| {
        json!({"subject":node["id"],"source":node["source"],
        "meaning":node["meaning"],"questions":node["questions"],
        "dependency_path":paths.get(s(&node["id"])).cloned().unwrap_or_default()})
    };
    let discovery = crate::workspace::discover(root, None, None)?;
    let loaded_files: BTreeSet<_> = a(&graph["nodes"])
        .iter()
        .filter_map(|n| n["source"]["file"].as_str())
        .collect();
    let unloaded: Vec<_> = a(&discovery["files"])
        .iter()
        .filter(|f| f["role"] == "spec" && !loaded_files.contains(s(&f["path"])))
        .map(|f| f["path"].clone())
        .collect();
    Ok(
        json!({"focus":focus,"closure":keys(&scope),"unloaded_sources":unloaded,
        "unresolved":a(&graph["nodes"]).iter()
            .filter(|n| scope.get(s(&n["id"])).is_some() && n["meaning"] != "resolved")
            .map(|n| describe(&n)).collect::<Vec<_>>(),
        "excluded":a(&graph["nodes"]).iter()
            .filter(|n| scope.get(s(&n["id"])).is_none() && n["source"].is_object())
            .map(|n| describe(&n)).collect::<Vec<_>>(),
        "policy":"Scope follows existing conservative Allium module/import dependencies. Exclusion is not resolution or approval; never drop an in-scope question to unlock execution."}),
    )
}

pub(crate) fn diagnostic_text(diagnostic: &Value) -> String {
    let mut text = s(&diagnostic["message"]).to_owned();
    if let Some(file) = diagnostic["source"]["file"].as_str() {
        text.push_str(&format!(" at {}:{}", file, diagnostic["source"]["line"]));
    }
    for question in a(&diagnostic["questions"]) {
        text.push_str(&format!(" Question: {}", s(question)));
    }
    let path: Vec<_> = a(&diagnostic["dependency_path"]).iter().map(s).collect();
    if !path.is_empty() {
        text.push_str(&format!(" Scope: {}", path.join(" -> ")));
    }
    text
}

fn relevant(record: &Value, scope: &Value, graph: &Value) -> bool {
    let mut effective = keys(&record["definitions"]);
    for root in a(&record["scope"]) {
        if let Ok(current) = projection(graph, &json!([root])) {
            effective.extend(keys(&current));
        }
    }
    !effective.is_disjoint(&keys(scope))
}
fn target_applies(record: &Value, targets: &Value) -> bool {
    record["target"].is_null() || a(targets).contains(&record["target"])
}
fn selected_records(
    store: &Store,
    scope: &Value,
    graph: &Value,
    targets: &Value,
    schema: &str,
) -> Value {
    Value::Object(
        store
            .heads
            .values()
            .filter(|r| {
                r["schema"] == schema && relevant(r, scope, graph) && target_applies(r, targets)
            })
            .map(|r| (s(&r["id"]).into(), r["fingerprint"].clone()))
            .collect(),
    )
}
fn inputs(
    root: &Path,
    store: &Store,
    graph: &Value,
    targets: &Value,
    focus: &Value,
    target_ids: &Value,
    tests: &Value,
    helpers: &Value,
    reconciliation: &str,
    author: &Value,
) -> Result<Value> {
    let scope = projection(graph, focus)?;
    check(
        strings(target_ids, true)
            && a(target_ids)
                .iter()
                .all(|id| a(targets).iter().any(|t| t["id"] == *id)),
        "Choose existing target IDs",
    )?;
    let mut ts = Map::new();
    for t in a(targets)
        .iter()
        .filter(|t| a(target_ids).contains(&t["id"]))
    {
        let bindings: Map<_, _> = t["bindings"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(id, _)| scope.get(*id).is_some())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let checks = a(&t["checks"])
            .iter()
            .filter(|c| scope.get(s(&c["intent_id"])).is_some())
            .cloned()
            .collect::<Vec<_>>();
        let mut artifacts = a(&t["artifacts"]).to_vec();
        artifacts.sort_by(|x, y| s(x).cmp(s(y)));
        let mut declaration = json!({"cwd":target_cwd(root, t)?,"command":t["command"],"artifacts":artifacts,"bindings":bindings,"checks":checks});
        if let Some(runner) = t.get("runner") {
            declaration["runner"] = runner.clone();
        }
        if let Some(links) = t.get("artifact_links") {
            declaration["artifact_links"] = json!(a(links)
                .iter()
                .filter(|link| scope.get(s(&link["intent_id"])).is_some())
                .cloned()
                .collect::<Vec<_>>());
        }
        ts.insert(s(&t["id"]).into(), declaration);
    }
    let mut files = Map::new();
    for file in a(tests)
        .iter()
        .chain(a(helpers))
        .map(s)
        .chain(std::iter::once(reconciliation))
    {
        let p = path(root, file, true)?;
        check(p.is_file(), "Review dependency must be a regular file")?;
        files.insert(
            file.into(),
            json!(sha256(&fs::read(p).map_err(IntentError::from)?)),
        );
    }
    let value = json!({"focus":names(focus),"scope":scope,"targets":ts,"requirements":selected_records(store,&scope,graph,target_ids,REQUIREMENT),"decisions":selected_records(store,&scope,graph,target_ids,DECISION),"files":files,"test_files":names(tests),"helper_files":names(helpers),"test_author":author,"reconciliation":reconciliation});
    validate_inputs(&value)?;
    Ok(value)
}
fn requirements_covered(store: &Store, graph: &Value, scope: &Value, targets: &Value) -> bool {
    a(targets).iter().all(|target| {
        let covered: BTreeSet<_> = store
            .heads
            .values()
            .filter(|r| {
                r["schema"] == REQUIREMENT
                    && relevant(r, scope, graph)
                    && target_applies(r, &json!([target]))
            })
            .flat_map(|r| keys(&r["definitions"]))
            .collect();
        a(&graph["nodes"])
            .iter()
            .filter(|n| scope.get(s(&n["id"])).is_some() && crate::linked::is_obligation(n))
            .all(|n| covered.contains(s(&n["id"])))
    })
}
fn mapping_complete(graph: &Value, i: &Value) -> Result<bool> {
    let requirements = crate::verification::requirements(graph)?;
    for (id, obligations) in requirements
        .as_object()
        .unwrap()
        .iter()
        .filter(|(id, _)| i["scope"].get(*id).is_some())
    {
        for target in i["targets"].as_object().unwrap().values() {
            if !text(&target["bindings"][id]) {
                return Ok(false);
            }
            let covers: BTreeSet<_> = a(&target["checks"])
                .iter()
                .filter(|c| c["intent_id"] == *id)
                .flat_map(|c| a(&c["covers"]).iter().map(s))
                .collect();
            if a(obligations).iter().any(|o| !covers.contains(s(&o["id"]))) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
fn baseline_current(root: &Path, store: &Store, graph: &Value, targets: &Value, b: &Value) -> bool {
    let i = &b["inputs"];
    inputs(
        root,
        store,
        graph,
        targets,
        &i["focus"],
        &json!(keys(&i["targets"])),
        &i["test_files"],
        &i["helper_files"],
        s(&i["reconciliation"]),
        &i["test_author"],
    )
    .is_ok_and(|current| {
        crate::core::compare_dependencies(
            &crate::dependencies::review(i),
            &crate::dependencies::review(&current),
        )
        .is_empty()
    })
}
/// Full producing review basis, before any requested pair is projected from it.
pub(crate) fn baseline_inputs(
    root: &Path,
    graph: &Value,
    targets: &Value,
    id: &str,
    current: bool,
) -> Result<Value> {
    let store = load(root)?
        .ok_or_else(|| IntentError::new("invalid_review_governance", "Review authority missing"))?;
    let b = store
        .baselines
        .get(id)
        .ok_or_else(|| IntentError::new("invalid_review_governance", "Review baseline missing"))?;
    let i = &b["inputs"];
    if !current {
        return Ok(i.clone());
    }
    inputs(
        root,
        &store,
        graph,
        targets,
        &i["focus"],
        &json!(keys(&i["targets"])),
        &i["test_files"],
        &i["helper_files"],
        s(&i["reconciliation"]),
        &i["test_author"],
    )
}
fn baseline_changes(root: &Path, graph: &Value, targets: &Value, baseline: &Value) -> String {
    match baseline_inputs(root, graph, targets, s(&baseline["id"]), true) {
        Ok(current) => crate::core::compare_dependencies(
            &crate::dependencies::review(&baseline["inputs"]),
            &crate::dependencies::review(&current),
        )
        .iter()
        .map(|change| change.key.clone())
        .collect::<Vec<_>>()
        .join(", "),
        Err(error) => error.to_string(),
    }
}

pub fn capture(
    root: &Path,
    focus: &Value,
    target_ids: &Value,
    tests: &Value,
    helpers: &Value,
    reconciliation: &str,
    author: &Value,
    binary: Option<&Path>,
) -> Result<Value> {
    let root = resolve(root)?;
    let store = load(&root)?.ok_or_else(|| {
        IntentError::new(
            "invalid_review_governance",
            "Initialize review governance first",
        )
    })?;
    let (_, _, graph, targets) = crate::workspace::load(&root, None, None, binary)?;
    let value = inputs(
        &root,
        &store,
        &graph,
        &targets,
        focus,
        target_ids,
        tests,
        helpers,
        reconciliation,
        author,
    )?;
    check(
        requirements_covered(&store, &graph, &value["scope"], target_ids)
            && mapping_complete(&graph, &value)?,
        "Baseline requires complete requirement linkage and mapped test obligations",
    )?;
    let commit = crate::git_registry::commit(&root, "HEAD").ok();
    Ok(seal(
        json!({"schema":BASELINE,"id":digest(&value),"inputs":value,"source_commit":commit,"correction_reason":null}),
    ))
}
fn diagnostic(code: &str, scope: &Value, targets: &Value, message: &str) -> Value {
    json!({"code":code,"subjects":keys(scope),"targets":names(targets),"message":message})
}
/// A worktree keeps its own source, tests and positive approvals, but cannot
/// bypass an applicable adverse judgment published by its owning authority.
/// Imported records and native records share `load`; native holds already use
/// the typed core path, so this projection handles only retained wire heads.
pub(crate) fn authority_holds(
    authority: &Path,
    candidate: &Path,
    graph: &Value,
    targets: &Value,
    focus: &Value,
    target_ids: &Value,
) -> Result<Vec<Value>> {
    let Some(store) = load(authority)? else {
        return Ok(vec![]);
    };
    let scope = projection(graph, focus)?;
    let mut holds = Vec::new();
    for (key, record) in &store.heads {
        if store.native.contains_key(key) {
            continue;
        }
        let mut hold = if record["schema"] == DECISION
            && relevant(record, &scope, graph)
            && target_applies(record, target_ids)
        {
            let fresh =
                projection(graph, &record["scope"]).is_ok_and(|p| p == record["definitions"]);
            if !fresh {
                diagnostic(
                    "decision_stale",
                    &scope,
                    target_ids,
                    "The current authority decision has a different definition basis",
                )
            } else if record["blocking"] == true && record["status"] != "resolved" {
                diagnostic(
                    "human_decision_required",
                    &scope,
                    target_ids,
                    "The current authority decision requires resolution",
                )
            } else {
                continue;
            }
        } else if record["schema"] == REVIEW && record["verdict"] != "approved" {
            let Some(baseline) = store.baselines.get(s(&record["baseline"])) else {
                continue;
            };
            let subjects: BTreeSet<_> = a(&graph["nodes"])
                .iter()
                .filter(|node| {
                    crate::linked::is_obligation(node)
                        && scope.get(s(&node["id"])).is_some()
                        && baseline["inputs"]["scope"].get(s(&node["id"])).is_some()
                })
                .map(|node| s(&node["id"]).to_owned())
                .collect();
            let selected_targets: Vec<_> = a(target_ids)
                .iter()
                .filter(|id| baseline["inputs"]["targets"].get(s(id)).is_some())
                .cloned()
                .collect();
            if subjects.is_empty()
                || selected_targets.is_empty()
                || !baseline_current(candidate, &store, graph, targets, baseline)
            {
                continue;
            }
            json!({"code":"review_not_approved", "subjects":subjects,
                "targets":selected_targets, "baseline":record["baseline"],
                "message":"The current authority review requires changes or human judgment"})
        } else {
            continue;
        };
        hold["governance_record"] = json!({"schema":record["schema"],
            "id":record["id"],"revision":record["fingerprint"]});
        hold["next_action"] = json!("Resolve the current scoped authority judgment and prepare work against its reviewed basis");
        holds.push(hold);
    }
    Ok(holds)
}

pub fn assess(
    root: &Path,
    graph: &Value,
    targets: &Value,
    focus: &Value,
    target_ids: &Value,
    phase: &str,
    enforced: bool,
) -> Result<Value> {
    let scope = projection(graph, focus)?;
    check(
        strings(target_ids, true)
            && a(target_ids)
                .iter()
                .all(|id| a(targets).iter().any(|t| t["id"] == *id)),
        "Choose existing target IDs",
    )?;
    let store = load(root)?;
    let mut result = json!({"schema":"intent-review-check/1","status":"permitted","phase":phase,"focus":names(focus),"scope":scope,"targets":names(target_ids),"requirements":{},"decisions":{},"baselines":[],"reviews":[],"diagnostics":[]});
    result["scope_context"] = scope_context(root, graph, focus)?;
    let mut diagnostics = Vec::new();
    let protected = phase == "implementation" || phase == "adoption";
    if protected {
        diagnostics.extend(authority_holds(
            root, root, graph, targets, focus, target_ids,
        )?);
        diagnostics.extend(crate::core::gate::scope_blockers(
            root,
            &keys(&scope).into_iter().collect::<Vec<_>>(),
            &a(target_ids)
                .iter()
                .map(|v| s(v).to_owned())
                .collect::<Vec<_>>(),
        )?);
    }
    if let Some(store) = store {
        result["requirements"] = selected_records(&store, &scope, graph, target_ids, REQUIREMENT);
        result["decisions"] = selected_records(&store, &scope, graph, target_ids, DECISION);
        if !protected {
            return Ok(result);
        }
        if !requirements_covered(&store, graph, &scope, target_ids) {
            diagnostics.push(diagnostic(
                "requirement_missing",
                &scope,
                target_ids,
                "Selected behavioral scope has no requirement linkage",
            ));
        }
        for record in store.heads.values().filter(|r| {
            (r["schema"] == REQUIREMENT || r["schema"] == DECISION)
                && relevant(r, &scope, graph)
                && target_applies(r, target_ids)
        }) {
            let retained_current = if let Some(native) = store
                .native
                .get(&(s(&record["schema"]).into(), s(&record["id"]).into()))
            {
                let authority = crate::core::store::Store::load(&root.join("intent-records"))?;
                crate::core::inputs::record_diagnostics(&authority, native)?.is_empty()
            } else {
                true
            };
            let fresh = retained_current
                && projection(graph, &record["scope"]).is_ok_and(|p| p == record["definitions"]);
            if !fresh {
                diagnostics.push(diagnostic(
                    if record["schema"] == REQUIREMENT {
                        "requirement_stale"
                    } else {
                        "decision_stale"
                    },
                    &scope,
                    target_ids,
                    &format!(
                        "Definition or retained input basis changed for {}",
                        s(&record["id"])
                    ),
                ));
            }
            if record["schema"] == DECISION
                && record["blocking"] == true
                && (!fresh || record["status"] != "resolved")
            {
                diagnostics.push(diagnostic(
                    "human_decision_required",
                    &scope,
                    target_ids,
                    &format!("Blocking decision {} needs resolution", s(&record["id"])),
                ));
            }
        }
        for n in a(&graph["nodes"])
            .iter()
            .filter(|n| scope.get(s(&n["id"])).is_some() && n["meaning"] != "resolved")
        {
            let mut item = diagnostic(
                "requirement_stale",
                &scope,
                target_ids,
                &format!("Unresolved Allium meaning: {}", s(&n["id"])),
            );
            if let Some(context) = a(&result["scope_context"]["unresolved"])
                .iter()
                .find(|item| item["subject"] == n["id"])
            {
                for key in ["subject", "source", "questions", "dependency_path"] {
                    item[key] = context[key].clone();
                }
            }
            diagnostics.push(item);
        }
        let subjects: BTreeSet<_> = a(&graph["nodes"])
            .iter()
            .filter(|n| scope.get(s(&n["id"])).is_some() && crate::linked::is_obligation(n))
            .map(|n| s(&n["id"]).to_owned())
            .collect();
        let required: BTreeSet<_> = subjects
            .iter()
            .flat_map(|id| {
                a(target_ids)
                    .iter()
                    .map(move |t| (id.clone(), s(t).to_owned()))
            })
            .collect();
        let mut covered = BTreeSet::new();
        let mut stale = BTreeSet::new();
        let mut stale_inputs = BTreeSet::new();
        let mut rejected = BTreeSet::new();
        let mut baseline_refs = Vec::new();
        let mut review_refs = BTreeSet::new();
        for b in store.baselines.values() {
            let pairs: BTreeSet<_> = required
                .iter()
                .filter(|(id, t)| {
                    b["inputs"]["scope"].get(id).is_some()
                        && b["inputs"]["targets"].get(t).is_some()
                })
                .cloned()
                .collect();
            if pairs.is_empty() {
                continue;
            }
            if !baseline_current(root, &store, graph, targets, b) {
                stale_inputs.insert(baseline_changes(root, graph, targets, b));
                stale.extend(pairs);
                continue;
            }
            if !mapping_complete(graph, &b["inputs"])? {
                continue;
            }
            let mut approved_here = BTreeSet::new();
            let mut rejected_here = BTreeSet::new();
            for review in store
                .heads
                .values()
                .filter(|r| r["schema"] == REVIEW && r["baseline"] == b["id"])
            {
                let mut eligible = pairs.clone();
                if let Some(native) = store.native.get(&(REVIEW.into(), s(&review["id"]).into())) {
                    // Capture the whole baseline before projecting this judgment's
                    // declared subject closure and exact implementation target.
                    let selected = projection(graph, &json!([native.content.subject]))?;
                    eligible.retain(|(id, target)| {
                        selected.get(id).is_some()
                            && native.content.target.as_deref() == Some(target.as_str())
                    });
                    if eligible.is_empty() {
                        continue;
                    }
                    let authority = crate::core::store::Store::load(&root.join("intent-records"))?;
                    let expected =
                        crate::core::authority::review_inputs(&authority.context()?, s(&b["id"]))?;
                    if !expected
                        .iter()
                        .all(|input| native.content.inputs.contains(input))
                    {
                        stale.extend(eligible);
                        continue;
                    }
                    let changes = crate::core::inputs::record_diagnostics(&authority, native)?;
                    if !changes.is_empty() {
                        stale_inputs.extend(changes.iter().map(|d| d.explanation.clone()));
                        stale.extend(eligible);
                        continue;
                    }
                }
                if review["verdict"] == "approved" {
                    approved_here.extend(eligible);
                    review_refs.insert(s(&review["fingerprint"]).to_owned());
                } else {
                    rejected_here.extend(eligible);
                }
            }
            covered.extend(approved_here.difference(&rejected_here).cloned());
            rejected.extend(rejected_here);
            if !approved_here.is_empty() {
                baseline_refs.push(b["id"].clone());
            }
        }
        let missing: BTreeSet<_> = required.difference(&covered).cloned().collect();
        if !missing.is_disjoint(&stale) {
            diagnostics.push(diagnostic(
                "review_inputs_stale",
                &scope,
                target_ids,
                &format!(
                    "Changed complete review dependencies: {}",
                    stale_inputs.into_iter().collect::<Vec<_>>().join("; ")
                ),
            ));
        }
        if required.is_empty() || !missing.is_empty() {
            diagnostics.push(diagnostic(
                "review_required",
                &scope,
                target_ids,
                "Current approved test designs must cover every behavioral subject and target pair",
            ));
            if !missing.is_disjoint(&stale) {
                diagnostics.push(diagnostic(
                    "review_stale",
                    &scope,
                    target_ids,
                    "Reviewed inputs changed; stale baselines contribute no coverage",
                ));
            }
            if !missing.is_disjoint(&rejected) {
                diagnostics.push(diagnostic(
                    "review_not_approved",
                    &scope,
                    target_ids,
                    "A current review requires changes or human judgment",
                ));
            }
        }
        result["baselines"] = json!(baseline_refs);
        result["reviews"] = json!(review_refs);
    } else if enforced && protected {
        diagnostics.push(diagnostic(
            "review_required",
            &scope,
            target_ids,
            "Required review governance metadata is missing",
        ));
    }
    result["status"] = json!(if diagnostics.is_empty() {
        "permitted"
    } else {
        "blocked"
    });
    result["diagnostics"] = json!(diagnostics);
    Ok(result)
}
pub fn inspect(
    root: &Path,
    focus: &Value,
    target_ids: &Value,
    phase: &str,
    binary: Option<&Path>,
) -> Result<Value> {
    require(
        ["elicit", "propagate", "review", "implementation"].contains(&phase),
        "Unsupported public review phase",
        "invalid_input",
    )?;
    let root = resolve(root)?;
    let enforced = required(&root)?;
    let (_, _, graph, targets) = crate::workspace::load(&root, None, None, binary)?;
    assess(&root, &graph, &targets, focus, target_ids, phase, enforced)
}

struct Lock(fs::File);
impl Lock {
    fn acquire(root: &Path) -> Result<Self> {
        let p = path(root, ".review-governance.lock", false)?;
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let file = options.open(p)?;
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            require(
                unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0,
                "Could not lock review store",
                "review_conflict",
            )?;
        }
        #[cfg(not(unix))]
        {
            return Err(IntentError::new(
                "invalid_review_governance",
                "Atomic local review publication requires a supported advisory-lock adapter",
            ));
        }
        Ok(Self(file))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            unsafe {
                libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
            }
        }
    }
}
fn publish(root: &Path, value: &Value) -> Result<()> {
    let destination = path(root, FILE, false)?;
    let temporary = root.join(format!(".review-governance-{}", unique_id()));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        f.write_all(pretty(value).as_bytes())?;
        f.sync_all()?;
        fs::rename(&temporary, &destination)?;
        fs::File::open(root)?.sync_all()?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
pub fn initialize(root: &Path) -> Result<Value> {
    let root = resolve(root)?;
    check(root.is_dir(), "Review workspace must exist")?;
    let _lock = Lock::acquire(&root)?;
    check(
        !path(&root, FILE, false)?.exists(),
        "Review governance already exists",
    )?;
    let value = seal(
        json!({"schema":"intent-review-governance/1","profile":"review-enforced","records":[]}),
    );
    publish(&root, &value)?;
    if root.join("intent-records/HEAD").is_file() {
        import_projection(&crate::core::store::Store::load(
            &root.join("intent-records"),
        )?)?;
    }
    Ok(value)
}
pub fn append(root: &Path, record: &Value, expected: &str, binary: Option<&Path>) -> Result<Value> {
    check(record.is_object(), "Review record must be an object")?;
    let root = resolve(root)?;
    let _lock = Lock::acquire(&root)?;
    let mut store = load(&root)?.ok_or_else(|| {
        IntentError::new(
            "invalid_review_governance",
            "Initialize review governance first",
        )
    })?;
    require(
        store.value["fingerprint"] == expected,
        "Review store changed; reread before appending",
        "review_conflict",
    )?;
    check(
        !store
            .native
            .contains_key(&(s(&record["schema"]).into(), s(&record["id"]).into())),
        "This logical judgment has a canonical native head; append its exact core successor",
    )?;
    let record = if record.get("fingerprint").is_some() {
        record.clone()
    } else {
        seal(record.clone())
    };
    store.accept(&record)?;
    let (_, _, graph, targets) = crate::workspace::load(&root, None, None, binary)?;
    match s(&record["schema"]) {
        REQUIREMENT | DECISION => check(
            projection(&graph, &record["scope"])? == record["definitions"],
            "Record definition basis must match the complete current closure",
        )?,
        BASELINE => check(
            baseline_current(&root, &store, &graph, &targets, &record)
                && requirements_covered(
                    &store,
                    &graph,
                    &record["inputs"]["scope"],
                    &json!(keys(&record["inputs"]["targets"])),
                )
                && mapping_complete(&graph, &record["inputs"])?,
            "Submitted baseline omits or changes current reviewed inputs",
        )?,
        REVIEW => {
            if record["verdict"] == "approved" {
                let b = &store.baselines[s(&record["baseline"])];
                check(
                    baseline_current(&root, &store, &graph, &targets, b),
                    "Cannot approve stale reviewed inputs",
                )?;
                for d in store.heads.values().filter(|r| {
                    r["schema"] == DECISION
                        && relevant(r, &b["inputs"]["scope"], &graph)
                        && target_applies(r, &json!(keys(&b["inputs"]["targets"])))
                }) {
                    check(
                        d["blocking"] != true
                            || (d["status"] == "resolved"
                                && projection(&graph, &d["scope"])? == d["definitions"]),
                        "A blocking decision remains unresolved",
                    )?;
                }
            }
        }
        _ => unreachable!(),
    }
    store.value["records"].as_array_mut().unwrap().push(record);
    let authority_revision = store.authority_revision.clone();
    let value = seal(store.value);
    if root.join("intent-records/HEAD").is_file() {
        let authority = crate::core::store::Store::load(&root.join("intent-records"))?;
        require(
            Some(authority.revision.as_str()) == authority_revision.as_deref(),
            "Canonical review store changed; reread before appending",
            "review_conflict",
        )?;
        publish_projection(&authority, &value, true)?;
    } else {
        publish(&root, &value)?;
    }
    Ok(value)
}

pub fn adoption(
    repo: &Path,
    source: &str,
    state: &Value,
    graph: &Value,
    targets: &Value,
    projection: &Value,
) -> Result<Value> {
    let snapshot = crate::git_registry::snapshot(repo, source)?;
    let enforced = crate::git_registry::review_required(state);
    let focus = json!(keys(projection));
    let target_ids = json!(a(targets).iter().map(|t| s(&t["id"])).collect::<Vec<_>>());
    // The caller may own a different materialization of this same commit.
    // Resolve runners beside the metadata we inspect, so temporary snapshot
    // locations never enter the reviewed working-directory identity.
    let current_targets = crate::verification::load_manifest(
        &snapshot.path().join(s(&state["configuration"]["manifest"])),
        graph,
    )?;
    let mut result = match assess(
        snapshot.path(),
        graph,
        &current_targets,
        &focus,
        &target_ids,
        "adoption",
        enforced,
    ) {
        Ok(r) => r,
        Err(e) => {
            json!({"schema":"intent-review-check/1","status":"blocked","phase":"adoption","diagnostics":[diagnostic("invalid_review_governance",projection,&target_ids,&e.to_string())]})
        }
    };
    if enforced {
        let before = crate::git_registry::snapshot(repo, s(&state["basis_id"]))?;
        let old = load(before.path());
        let current = load(snapshot.path());
        if let (Ok(Some(old)), Ok(Some(current))) = (old, current) {
            if !a(&current.value["records"]).starts_with(a(&old.value["records"])) {
                result["diagnostics"]
                    .as_array_mut()
                    .unwrap()
                    .push(diagnostic(
                        "review_history_changed",
                        projection,
                        &target_ids,
                        "Candidate must retain the accepted record history in order",
                    ));
                result["status"] = json!("blocked");
            }
        }
    }
    Ok(result)
}
