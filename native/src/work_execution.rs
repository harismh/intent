//! Local Git work authority. Host observations never grant adoption authority.
use crate::{git_registry as git, util::*, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub const WORK_REF: &str = "refs/intent/work-execution";
const STORE_FILE: &str = "work-execution.json";
fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_work_execution")
}
pub fn permitted(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "work_blocked")
}
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn full_commit(repo: &Path, value: &str) -> Result<String> {
    check(
        crate::registry::basis_reference(&json!(value)),
        "Expected a full Git commit ID",
    )?;
    check(
        git::commit(repo, value)? == value,
        "Expected an exact full Git commit ID",
    )?;
    Ok(value.into())
}
fn signed(mut value: Value) -> Value {
    value.as_object_mut().unwrap().remove("fingerprint");
    value["fingerprint"] = json!(digest(&value));
    value
}
fn string_set(value: &Value) -> BTreeSet<&str> {
    a(value).iter().map(s).collect()
}
fn subset(small: &Value, large: &Value) -> bool {
    string_set(small).is_subset(&string_set(large))
}

#[derive(Clone)]
pub struct Authority {
    pub repo: PathBuf,
    pub common: PathBuf,
    pub controls: PathBuf,
    pub worktrees: PathBuf,
}
impl Authority {
    pub fn open(path: &Path) -> Result<Self> {
        let input = resolve(path)?;
        let common = git::config_path(&input)?.parent().unwrap().to_path_buf();
        // The first worktree is the owning checkout, including when called from
        // an alias or a linked checkout. Work authority lives in the common dir.
        let listing = git::command_text(&input, &["worktree", "list", "--porcelain"])?;
        let root = listing
            .lines()
            .find_map(|l| l.strip_prefix("worktree "))
            .ok_or_else(|| {
                IntentError::new(
                    "invalid_work_execution",
                    "A local working repository is required",
                )
            })?;
        let repo = resolve(Path::new(root))?;
        Ok(Self {
            controls: common.join("intent-work-execution"),
            worktrees: repo.join(".intent/worktrees"),
            repo,
            common,
        })
    }
    pub fn artifacts(&self, work: &str, attempt: &str) -> PathBuf {
        self.controls.join("artifacts").join(work).join(attempt)
    }
    pub fn managed_paths(&self) -> Result<()> {
        no_symlinks(&self.worktrees, &self.repo)?;
        no_symlinks(&self.controls, &self.common)
    }
    pub fn owned_path(&self, path: &Path, control: bool) -> Result<()> {
        let root = if control {
            &self.controls
        } else {
            &self.worktrees
        };
        check(
            path.starts_with(root),
            "Path is outside managed work authority",
        )?;
        no_symlinks(path, if control { &self.common } else { &self.repo })
    }
    pub fn workspace(&self, path: &Path) -> Result<()> {
        self.owned_path(path, false)?;
        check(
            resolve(path)? == path
                && git::config_path(path)?.parent() == Some(self.common.as_path())
                && resolve(Path::new(&git::command_text(
                    path,
                    &["rev-parse", "--show-toplevel"],
                )?))?
                    == path,
            "Managed workspace does not belong to this Git authority",
        )
    }
}
fn no_symlinks(path: &Path, root: &Path) -> Result<()> {
    check(path.starts_with(root), "Managed path leaves its authority")?;
    let mut current = root.to_path_buf();
    for component in path.strip_prefix(root).unwrap().components() {
        current.push(component);
        if let Ok(meta) = fs::symlink_metadata(&current) {
            check(
                !meta.file_type().is_symlink(),
                "Managed work/control paths must not use symlinks",
            )?;
        }
    }
    Ok(())
}

pub struct Store {
    pub revision: String,
    pub records: Vec<Value>,
    pub works: BTreeMap<String, Value>,
}
impl Store {
    pub fn load(authority: &Authority) -> Result<Self> {
        let raw = git::git(
            &authority.repo,
            &["rev-parse".into(), "--verify".into(), WORK_REF.into()],
            None,
            &BTreeMap::new(),
            &[0, 128],
        )?;
        let revision = String::from_utf8_lossy(&raw).trim().to_string();
        if revision.is_empty() {
            return Ok(Self {
                revision: "none".into(),
                records: vec![],
                works: BTreeMap::new(),
            });
        }
        full_commit(&authority.repo, &revision)?;
        check(
            git::command_text(&authority.repo, &["ls-tree", "--name-only", &revision])?
                == STORE_FILE,
            "Work store must have exactly its fixed record file",
        )?;
        let mut cursor = revision.clone();
        let mut descendant: Option<Vec<Value>> = None;
        let mut newest = Vec::new();
        let mut visited = BTreeSet::new();
        loop {
            check(visited.insert(cursor.clone()), "Cyclic work store history")?;
            let bytes = git::command(
                &authority.repo,
                &["show", &format!("{cursor}:{STORE_FILE}")],
            )?;
            let value = parse_json(&String::from_utf8_lossy(&bytes))?;
            check(
                exact_keys(&value, &["schema", "records"])
                    && value["schema"] == "intent-work-store/1"
                    && value["records"].is_array()
                    && !a(&value["records"]).is_empty(),
                "Invalid work store envelope",
            )?;
            let records = a(&value["records"]).to_vec();
            if let Some(child) = &descendant {
                check(
                    child.len() > records.len() && child.starts_with(&records),
                    "Work publication changed its parent's exact record prefix",
                )?;
            } else {
                newest = records.clone();
            }
            let parents = git::command_text(
                &authority.repo,
                &["rev-list", "--parents", "-n", "1", &cursor],
            )?;
            if records.len() == 1 {
                check(
                    records[0]["kind"] == "create",
                    "Initial work publication must create one definition",
                )?;
                // Initial store has no preceding store, but retains its base as
                // a Git parent. Later publications always parent the old store first.
                let parent_ids: Vec<_> = parents.split_whitespace().skip(1).collect();
                check(
                    parent_ids == vec![s(&records[0]["payload"]["base_revision"])],
                    "Invalid initial work retention parent",
                )?;
                break;
            }
            cursor = parents
                .split_whitespace()
                .nth(1)
                .ok_or_else(|| {
                    IntentError::new("invalid_work_execution", "Work history lost its parent")
                })?
                .into();
            descendant = Some(records);
        }
        let mut store = Self {
            revision,
            records: newest,
            works: BTreeMap::new(),
        };
        let mut previous = Value::Null;
        let mut ids = BTreeSet::new();
        let mut attempts = BTreeSet::new();
        for record in &store.records {
            check(
                exact_keys(
                    record,
                    &[
                        "schema",
                        "id",
                        "work_id",
                        "kind",
                        "previous",
                        "payload",
                        "fingerprint",
                    ],
                ) && record["schema"] == "intent-work-record/1"
                    && valid_id(s(&record["id"]))
                    && valid_id(s(&record["work_id"]))
                    && ids.insert(s(&record["id"]))
                    && record["previous"] == previous
                    && signed(record.clone()) == *record,
                "Invalid work record chain",
            )?;
            replay(&mut store.works, &mut attempts, record)?;
            previous = record["fingerprint"].clone();
        }
        Ok(store)
    }
    pub fn work(&self, id: &str) -> Result<Value> {
        let mut result = self
            .works
            .get(id)
            .cloned()
            .ok_or_else(|| IntentError::new("invalid_work_execution", "Unknown work ID"))?;
        result["revision"] = json!(self.revision);
        Ok(result)
    }
    fn expect(&self, revision: &str) -> Result<()> {
        require(
            self.revision == revision,
            "Work revision changed; inspect and retry explicitly",
            "stale_work_revision",
        )
    }
    pub fn publish(
        &self,
        authority: &Authority,
        work: &str,
        kind: &str,
        payload: Value,
    ) -> Result<Store> {
        let record = signed(
            json!({"schema":"intent-work-record/1", "id":format!("record-{}", unique_id()), "work_id":work,
            "kind":kind, "previous":self.records.last().map(|r| &r["fingerprint"]), "payload":payload}),
        );
        // Validate the transition before creating objects or touching the ref.
        let mut works = self.works.clone();
        let mut attempts: BTreeSet<String> = works
            .values()
            .flat_map(|w| a(&w["attempts"]).iter().map(|t| s(&t["id"]).to_owned()))
            .collect();
        replay(&mut works, &mut attempts, &record)?;
        let mut records = self.records.clone();
        records.push(record);
        let value = json!({"schema":"intent-work-store/1","records":records});
        let blob = git::git(
            &authority.repo,
            &["hash-object".into(), "-w".into(), "--stdin".into()],
            Some(canonical(&value).as_bytes()),
            &BTreeMap::new(),
            &[0],
        )?;
        let entry = format!(
            "100644 blob {}\t{STORE_FILE}\n",
            String::from_utf8_lossy(&blob).trim()
        );
        let tree = git::git(
            &authority.repo,
            &["mktree".into()],
            Some(entry.as_bytes()),
            &BTreeMap::new(),
            &[0],
        )?;
        let mut argv = vec![
            "commit-tree".into(),
            String::from_utf8_lossy(&tree).trim().into(),
        ];
        if self.revision != "none" {
            argv.extend(["-p".into(), self.revision.clone()]);
        }
        let retain = match kind {
            "create" => Some(s(
                &value["records"][records.len() - 1]["payload"]["base_revision"]
            )),
            "candidate" => Some(s(
                &value["records"][records.len() - 1]["payload"]["candidate_commit"]
            )),
            _ => None,
        };
        if let Some(source) = retain {
            if source != self.revision {
                argv.extend(["-p".into(), source.into()]);
            }
        }
        argv.extend(["-m".into(), format!("intent work {work}: {kind}")]);
        let commit = git::git(&authority.repo, &argv, None, &BTreeMap::new(), &[0])?;
        let revision = String::from_utf8_lossy(&commit).trim().to_string();
        let previous = if self.revision == "none" {
            "0".repeat(revision.len())
        } else {
            self.revision.clone()
        };
        let publication = git::command(
            &authority.repo,
            &["update-ref", WORK_REF, &revision, &previous],
        );
        if let Err(error) = publication {
            let current = git::commit(&authority.repo, WORK_REF).unwrap_or_else(|_| "none".into());
            if current != self.revision {
                return Err(IntentError::new(
                    "stale_work_revision",
                    "Work revision changed; inspect and retry explicitly",
                ));
            }
            return Err(error);
        }
        Ok(Store {
            revision,
            records,
            works,
        })
    }
}

fn current_index(work: &Value) -> Option<usize> {
    a(&work["attempts"])
        .iter()
        .position(|t| t["id"] == work["current_attempt"])
}
pub fn current(work: &Value) -> Result<&Value> {
    current_index(work)
        .map(|i| &work["attempts"][i])
        .ok_or_else(|| IntentError::new("invalid_work_execution", "Work has no current attempt"))
}
fn validate_definition_shape(d: &Value) -> Result<()> {
    check(
        exact_keys(
            d,
            &[
                "schema",
                "id",
                "requirements",
                "focus",
                "targets",
                "base_revision",
                "dependencies",
                "preparation_phase",
                "required_acceptance",
            ],
        ) && d["schema"] == "intent-work-definition/1"
            && valid_id(s(&d["id"]))
            && strings(&d["focus"], true)
            && strings(&d["targets"], true)
            && strings(&d["dependencies"], false)
            && crate::registry::basis_reference(&d["base_revision"])
            && ["elicit", "propagate", "review", "implementation"]
                .contains(&s(&d["preparation_phase"])),
        "Invalid immutable work definition",
    )?;
    check(
        !a(&d["requirements"]).is_empty() && d["requirements"].is_array(),
        "Canonical requirement references are required",
    )?;
    let mut refs = BTreeSet::new();
    for r in a(&d["requirements"]) {
        check(
            exact_keys(r, &["id", "revision"])
                && text(&r["id"])
                && hash_string(&r["revision"])
                && refs.insert((s(&r["id"]), s(&r["revision"]))),
            "Invalid or duplicate requirement revision",
        )?;
    }
    let r = &d["required_acceptance"];
    check(
        exact_keys(
            r,
            &[
                "accepted_ref",
                "authority_fingerprint",
                "configuration_fingerprint",
                "focus",
                "targets",
                "selections",
                "require_review",
                "require_loop",
            ],
        ) && text(&r["accepted_ref"])
            && hash_string(&r["authority_fingerprint"])
            && hash_string(&r["configuration_fingerprint"])
            && strings(&r["focus"], true)
            && strings(&r["targets"], true)
            && r["selections"].is_object()
            && r["require_review"].is_boolean()
            && r["require_loop"].is_boolean()
            && subset(&d["focus"], &r["focus"])
            && subset(&d["targets"], &r["targets"]),
        "Invalid or weakened required acceptance",
    )
}
fn validate_attempt(t: &Value, work: &Value) -> Result<()> {
    check(
        exact_keys(
            t,
            &[
                "id",
                "work_id",
                "fence",
                "parent_attempt",
                "workspace",
                "status",
                "observation",
                "cancellation_requested",
                "artifacts",
            ],
        ) && valid_id(s(&t["id"]))
            && t["work_id"] == work["definition"]["id"]
            && t["fence"].as_u64().is_some()
            && (t["parent_attempt"].is_null() || valid_id(s(&t["parent_attempt"])))
            && text(&t["workspace"])
            && ["starting", "running", "stopped", "uncertain"].contains(&s(&t["status"]))
            && t["cancellation_requested"].is_boolean()
            && strings(&t["artifacts"], false),
        "Invalid attempt observation",
    )?;
    let o = &t["observation"];
    check(
        exact_keys(
            o,
            &[
                "invocation_id",
                "process_identity",
                "session_id",
                "outcome",
                "quiescent",
                "evidence",
                "diagnostic",
            ],
        ) && o["invocation_id"] == t["id"]
            && [
                "pending",
                "running",
                "succeeded",
                "failed",
                "cancelled",
                "unknown",
            ]
            .contains(&s(&o["outcome"]))
            && o["quiescent"].is_boolean()
            && strings(&o["evidence"], false)
            && ["process_identity", "session_id", "diagnostic"]
                .iter()
                .all(|k| o[*k].is_null() || text(&o[*k]))
            && (t["status"] != "stopped" || o["quiescent"] == true),
        "Invalid process observation",
    )
}
fn replay(
    works: &mut BTreeMap<String, Value>,
    all_attempts: &mut BTreeSet<String>,
    record: &Value,
) -> Result<()> {
    let id = s(&record["work_id"]);
    let p = &record["payload"];
    let kind = s(&record["kind"]);
    if kind == "create" {
        validate_definition_shape(p)?;
        check(
            p["id"] == id
                && !works.contains_key(id)
                && a(&p["dependencies"])
                    .iter()
                    .all(|d| s(d) != id && works.contains_key(s(d))),
            "Duplicate work or unknown dependency",
        )?;
        works.insert(id.into(), json!({"schema":"intent-work-status/1","revision":null,"definition":p,"status":"pending","fence":0,
            "current_attempt":null,"attempts":[],"hold":null,"resolutions":[],"handoff":null,"completion":null,"diagnostics":[]}));
        return Ok(());
    }
    let w = works.get_mut(id).ok_or_else(|| {
        IntentError::new("invalid_work_execution", "Record refers to unknown work")
    })?;
    check(w["status"] != "completed", "Completed work is immutable")?;
    if kind == "attempt" {
        validate_attempt(p, w)?;
        let fresh = p["parent_attempt"].is_null();
        check(
            ((fresh && w["status"] == "pending")
                || (!fresh
                    && matches!(s(&w["status"]), "pending" | "awaiting_acceptance")
                    && p["parent_attempt"] == w["current_attempt"]))
                && all_attempts.insert(s(&p["id"]).into())
                && p["fence"].as_u64() == w["fence"].as_u64().and_then(|n| n.checked_add(1))
                && p["status"] == "starting"
                && all_quiescent(w),
            "Attempt violates exclusive fenced claim",
        )?;
        w["fence"] = p["fence"].clone();
        w["current_attempt"] = p["id"].clone();
        w["status"] = json!("active");
        w["handoff"] = Value::Null;
        w["diagnostics"] = json!([]);
        w["attempts"].as_array_mut().unwrap().push(p.clone());
        return Ok(());
    }
    check(p["fence"] == w["fence"], "Record has a stale fence")?;
    match kind {
        "observation" => {
            check(
                exact_keys(p, &["fence", "attempt"]),
                "Invalid observation record",
            )?;
            let t = &p["attempt"];
            validate_attempt(t, w)?;
            let old = current(w)?;
            check(
                t["id"] == old["id"]
                    && t["fence"] == w["fence"]
                    && t["parent_attempt"] == old["parent_attempt"]
                    && t["workspace"] == old["workspace"]
                    && (old["observation"]["session_id"].is_null()
                        || t["observation"]["session_id"] == old["observation"]["session_id"])
                    && (!old["cancellation_requested"].as_bool().unwrap()
                        || t["cancellation_requested"] == true),
                "Observation does not belong to current claim",
            )?;
            let from = s(&old["status"]);
            let to = s(&t["status"]);
            check(
                from == to
                    || matches!(
                        (from, to),
                        ("starting", "running" | "stopped" | "uncertain")
                            | ("running", "stopped" | "uncertain")
                            | ("uncertain", "running" | "stopped")
                    ),
                "Observation violates attempt lifecycle",
            )?;
            let i = current_index(w).unwrap();
            w["attempts"][i] = t.clone();
            if w["status"] == "active" && t["status"] == "stopped" {
                w["status"] = json!("pending");
            }
            w["diagnostics"] = if t["observation"]["diagnostic"].is_null() {
                json!([])
            } else {
                json!([t["observation"]["diagnostic"]])
            };
        }
        "cancel" => {
            check(
                exact_keys(p, &["fence"]) && w["status"] != "cancelled",
                "Invalid cancellation",
            )?;
            w["status"] = json!("cancelled");
            if let Some(i) = current_index(w) {
                w["attempts"][i]["cancellation_requested"] = json!(true);
            }
        }
        "hold" => {
            check(
                exact_keys(p, &["fence", "hold"])
                    && !matches!(s(&w["status"]), "held" | "cancelled"),
                "Work cannot be held",
            )?;
            validate_hold(&p["hold"])?;
            w["hold"] = p["hold"].clone();
            w["status"] = json!("held");
            if let Some(i) = current_index(w) {
                w["attempts"][i]["cancellation_requested"] = json!(true);
            }
        }
        "release" => {
            check(
                exact_keys(p, &["fence", "resolution"]) && w["status"] == "held" && quiescent(w),
                "Held work must be quiescent before release",
            )?;
            validate_resolution(&p["resolution"], &w["hold"])?;
            w["resolutions"]
                .as_array_mut()
                .unwrap()
                .push(p["resolution"].clone());
            w["hold"] = Value::Null;
            w["status"] = json!(if w["handoff"].is_null() {
                "pending"
            } else {
                "awaiting_acceptance"
            });
        }
        "candidate" => {
            check(
                exact_keys(p, &["attempt_id", "fence", "candidate_commit", "artifacts"])
                    && w["status"] == "pending"
                    && quiescent(w)
                    && p["attempt_id"] == w["current_attempt"]
                    && crate::registry::basis_reference(&p["candidate_commit"])
                    && strings(&p["artifacts"], false),
                "Invalid candidate handoff",
            )?;
            w["handoff"] = p.clone();
            w["status"] = json!("awaiting_acceptance");
        }
        "complete" => {
            check(
                exact_keys(
                    p,
                    &[
                        "attempt_id",
                        "fence",
                        "accepted_basis",
                        "source_commit",
                        "decision_id",
                        "evidence_fingerprint",
                        "authority_fingerprint",
                        "configuration_fingerprint",
                        "focus",
                        "targets",
                        "selections",
                    ],
                ) && w["status"] == "awaiting_acceptance"
                    && quiescent(w)
                    && p["attempt_id"] == w["current_attempt"]
                    && p["source_commit"] == w["handoff"]["candidate_commit"]
                    && crate::registry::basis_reference(&p["accepted_basis"])
                    && hash_string(&p["decision_id"])
                    && hash_string(&p["evidence_fingerprint"])
                    && p["authority_fingerprint"]
                        == w["definition"]["required_acceptance"]["authority_fingerprint"]
                    && p["configuration_fingerprint"]
                        == w["definition"]["required_acceptance"]["configuration_fingerprint"]
                    && p["focus"] == w["definition"]["required_acceptance"]["focus"]
                    && p["targets"] == w["definition"]["required_acceptance"]["targets"]
                    && p["selections"] == w["definition"]["required_acceptance"]["selections"],
                "Invalid completion observation",
            )?;
            w["completion"] = p.clone();
            w["status"] = json!("completed");
        }
        _ => return check(false, "Unknown work record kind"),
    }
    Ok(())
}
pub fn quiescent(work: &Value) -> bool {
    work["current_attempt"].is_null()
        || current(work)
            .is_ok_and(|t| t["status"] == "stopped" && t["observation"]["quiescent"] == true)
}
pub fn all_quiescent(work: &Value) -> bool {
    a(&work["attempts"])
        .iter()
        .all(|t| t["status"] == "stopped" && t["observation"]["quiescent"] == true)
}
fn validate_hold(value: &Value) -> Result<()> {
    check(
        exact_keys(
            value,
            &["schema", "id", "reason", "supplier", "decision_references"],
        ) && value["schema"] == "intent-work-hold/1"
            && valid_id(s(&value["id"]))
            && text(&value["reason"])
            && exact_keys(&value["supplier"], &["kind", "id"])
            && matches!(s(&value["supplier"]["kind"]), "human" | "agent")
            && text(&value["supplier"]["id"])
            && value["decision_references"].is_array()
            && a(&value["decision_references"]).iter().all(|r| {
                exact_keys(r, &["id", "revision"]) && text(&r["id"]) && hash_string(&r["revision"])
            }),
        "Invalid work hold",
    )
}
fn validate_resolution(value: &Value, hold: &Value) -> Result<()> {
    check(
        exact_keys(value, &["schema", "hold_id", "rationale", "supplier"])
            && value["schema"] == "intent-work-resolution/1"
            && value["hold_id"] == hold["id"]
            && text(&value["rationale"])
            && exact_keys(&value["supplier"], &["kind", "id"])
            && value["supplier"]["kind"] == "human"
            && text(&value["supplier"]["id"]),
        "Release requires an explicit human resolution of this hold",
    )
}

pub fn policy(authority: &Authority, definition: &Value) -> Result<Value> {
    let state = git::load(&authority.repo)?;
    let r = &definition["required_acceptance"];
    check(
        r["accepted_ref"] == state["configuration"]["accepted_ref"]
            && r["authority_fingerprint"] == digest(&state["authority"])
            && r["configuration_fingerprint"] == digest(&state["configuration"]),
        "Registered authority or configuration changed",
    )?;
    check(
        (!git::review_required(&state) || r["require_review"] == true)
            && (state["configuration"]["require_loop"] != true || r["require_loop"] == true)
            && subset(&state["authority"]["required_targets"], &r["targets"])
            && a(&state["authority"]["required_goals"])
                .iter()
                .all(|g| r["selections"].get(s(g)).is_some()),
        "Required acceptance weakens inherited policy",
    )?;
    Ok(state)
}
fn validate_definition(authority: &Authority, store: &Store, d: &Value) -> Result<()> {
    validate_definition_shape(d)?;
    check(
        !store.works.contains_key(s(&d["id"]))
            && a(&d["dependencies"])
                .iter()
                .all(|id| valid_id(s(id)) && id != &d["id"] && store.works.contains_key(s(id))),
        "Duplicate work or unknown dependency",
    )?;
    full_commit(&authority.repo, s(&d["base_revision"]))?;
    let state = policy(authority, d)?;
    let candidate = git::candidate(
        &authority.repo,
        s(&d["base_revision"]),
        Some(&state["configuration"]),
    )?;
    let r = &d["required_acceptance"];
    let projection = crate::registry::selection_projection(&candidate.linked, &r["selections"])?;
    check(
        a(&d["focus"])
            .iter()
            .chain(a(&r["focus"]))
            .all(|id| projection.get(s(id)).is_some())
            && a(&d["targets"])
                .iter()
                .chain(a(&r["targets"]))
                .all(|id| a(&candidate.targets).iter().any(|t| t["id"] == *id)),
        "Unknown or unselected canonical focus/target",
    )?;
    for link in a(&d["requirements"]) {
        check(
            crate::review::requirement_revision(
                candidate.path(),
                s(&link["id"]),
                s(&link["revision"]),
            )?,
            "Canonical requirement revision does not resolve at the pinned base",
        )?;
    }
    Ok(())
}
pub fn prepare(authority: &Authority, definition: &Value, root: &Path) -> Result<Value> {
    let _execution = crate::execution_context::SnapshotAnchor::new(root, &authority.repo)?;
    let state = policy(authority, definition)?;
    if definition["preparation_phase"] == "implementation" {
        // An immutable work definition retains its original requirement basis.
        // History remains valid, but a new launch cannot reuse it after either
        // the owning authority or the actual workspace advances that head.
        for (location, source) in [("authority", authority.repo.as_path()), ("workspace", root)] {
            for link in a(&definition["requirements"]) {
                let current = crate::review::current_record(
                    source,
                    "intent-requirement-revision/1",
                    s(&link["id"]),
                )?;
                permitted(
                    current["fingerprint"] == link["revision"],
                    &format!(
                        "Work requirement {} changed in {}: expected {}, current {}. Create a new work definition for the current reviewed requirement basis",
                        s(&link["id"]), location, s(&link["revision"]), s(&current["fingerprint"])
                    ),
                )?;
            }
        }
        let (_, _, graph, available_targets) = crate::workspace::load(
            root,
            Some(s(&state["configuration"]["project"])),
            Some(s(&state["configuration"]["manifest"])),
            None,
        )?;
        let mut subjects = BTreeSet::new();
        for subject in a(&definition["focus"]) {
            let node = a(&graph["nodes"])
                .iter()
                .find(|n| n["id"] == *subject)
                .ok_or_else(|| {
                    IntentError::new(
                        "invalid_work_execution",
                        "Work subject is absent from the selected canonical project",
                    )
                })?;
            subjects.insert(s(subject).to_owned());
            subjects.extend(a(&node["closure"]).iter().map(|v| s(v).to_owned()));
        }
        let subjects: Vec<_> = subjects.into_iter().collect();
        let targets: Vec<_> = a(&definition["targets"])
            .iter()
            .map(|v| s(v).to_owned())
            .collect();
        let mut holds = crate::core::gate::scope_blockers(&authority.repo, &subjects, &targets)?;
        holds.extend(crate::review::authority_holds(
            &authority.repo,
            root,
            &graph,
            &available_targets,
            &definition["focus"],
            &definition["targets"],
        )?);
        holds.extend(crate::core::gate::inherit_findings(
            &authority.repo,
            root,
            &subjects,
            &targets,
        )?);
        holds.extend(crate::core::gate::accepted_holds(
            &authority.repo,
            root,
            &state,
            &subjects,
            &targets,
        )?);
        permitted(
            holds.is_empty(),
            &format!(
                "Work authority findings or judgments block continuation: {}",
                canonical(&json!(holds))
            ),
        )?;
    }

    let goal=format!("Fulfil work {} using canonical requirement revisions {} and the declared acceptance in its immutable work definition. Follow the pinned Allium workflow.", s(&definition["id"]),canonical(&definition["requirements"]));
    let slug = format!("work-{}", &digest(&definition["id"])[..24]);
    let result = crate::workflow::prepare_selected(
        root,
        &goal,
        &slug,
        &definition["focus"],
        &definition["targets"],
        None,
        "compact",
        16384,
        Some(s(&definition["preparation_phase"])),
        Some(s(&state["configuration"]["project"])),
        Some(s(&state["configuration"]["manifest"])),
        git::review_required(&state) || definition["required_acceptance"]["require_review"] == true,
    )?;
    permitted(
        result["schema"] == "intent-loop-request/1",
        &format!("Work preparation blocked: {}", canonical(&result)),
    )?;
    Ok(result)
}

pub(crate) fn completion(authority: &Authority, work: &Value, basis_id: &str) -> Result<Value> {
    let state = policy(authority, &work["definition"])?;
    full_commit(&authority.repo, basis_id)?;
    let mut cursor = s(&state["basis_id"]).to_string();
    let mut visited = BTreeSet::new();
    let body = loop {
        check(
            visited.insert(cursor.clone()),
            "Cyclic accepted-record lineage",
        )?;
        let body = git::revision(&authority.repo, &cursor)?;
        if cursor == basis_id {
            break body;
        }
        check(
            text(&body["parent"]),
            "Named acceptance is not in the current accepted-record predecessor chain",
        )?;
        cursor = s(&body["parent"]).into();
    };
    let r = &work["definition"]["required_acceptance"];
    let proposal = &body["attempt"];
    let decision = &body["decision"];
    check(
        body["source_commit"] == work["handoff"]["candidate_commit"]
            && body["authority_fingerprint"] == r["authority_fingerprint"]
            && body["scope"] == state["authority"]["scope"]
            && decision.is_object()
            && decision["kind"] == "adoption_decision",
        "Accepted decision does not match the exact candidate and authority",
    )?;
    crate::registry::validate_attempt(proposal)?;
    check(
        proposal["configuration_fingerprint"] == r["configuration_fingerprint"]
            && proposal["source_commit"] == body["source_commit"]
            && proposal["basis_id"] == body["parent"]
            && proposal["scope"] == body["scope"]
            && proposal["selections"] == body["selections"]
            && proposal["targets"] == body["targets"]
            && decision["attempt_id"] == proposal["id"]
            && decision["basis_id"] == body["parent"]
            && decision["authority_fingerprint"] == body["authority_fingerprint"]
            && decision["scope"] == body["scope"]
            && decision["permission"] == proposal["change_kind"]
            && text(&decision["actor"])
            && text(&decision["reason"]),
        "Accepted attempt and decision are inconsistent",
    )?;
    check(
        r["selections"]
            .as_object()
            .unwrap()
            .iter()
            .all(|(g, v)| body["selections"].get(g) == Some(v))
            && a(&r["focus"])
                .iter()
                .all(|id| body["projection"].get(s(id)).is_some())
            && a(&r["targets"])
                .iter()
                .all(|id| body["targets"].get(s(id)).is_some()),
        "Accepted projection omits required meaning or targets",
    )?;
    let candidate = git::candidate(
        &authority.repo,
        s(&body["source_commit"]),
        Some(&state["configuration"]),
    )?;
    check(
        proposal["graph_fingerprint"] == candidate.linked["fingerprint"]
            && crate::registry::selection_projection(&candidate.linked, &body["selections"])?
                == body["projection"],
        "Accepted projection no longer matches its retained source",
    )?;
    let evidence = &body["evidence"]["document"];
    crate::verification::validate_evidence(evidence)?;
    check(
        body["evidence"]["fingerprint"] == digest(evidence)
            && evidence["graph_fingerprint"] == proposal["graph_fingerprint"]
            && evidence["source_snapshot"]
                == json!({"commit":body["source_commit"],"configuration_fingerprint":r["configuration_fingerprint"]})
            && evidence["summary"]["blocked"] == 0
            && evidence["summary"]["failing"] == 0,
        "Accepted evidence is inconsistent",
    )?;
    for target in a(&candidate.targets) {
        let id = s(&target["id"]);
        check(
            body["targets"][id] == target["fingerprint"]
                && evidence["targets"][id]["fingerprint"] == target["fingerprint"],
            "Accepted target identity changed",
        )?;
    }
    historical_evidence(
        &candidate.linked,
        &candidate.targets,
        &body["projection"],
        evidence,
    )?;
    if r["require_review"] == true {
        check(
            body["review_governance"]["status"] == "permitted"
                && body["review_governance"]["phase"] == "adoption"
                && a(&body["review_governance"]["diagnostics"]).is_empty(),
            "Accepted decision lacks required review governance",
        )?;
        let mut historical = state.clone();
        historical["basis_id"] = body["parent"].clone();
        historical["basis"] = git::revision(&authority.repo, s(&body["parent"]))?;
        let review = crate::review::adoption(
            &authority.repo,
            s(&body["source_commit"]),
            &historical,
            &candidate.linked,
            &candidate.targets,
            &body["projection"],
        )?;
        check(
            review == body["review_governance"],
            "Retained review governance does not match the accepted source and predecessor",
        )?;
    }
    if r["require_loop"] == true {
        crate::workflow::validate_receipt(&body["workflow"])?;
        check(
            body["workflow"]["status"] == "witness-pass"
                && body["workflow"]["checkpoint"]["source_commit"] == body["source_commit"],
            "Accepted decision lacks its required exact witness",
        )?;
        let point = &body["workflow"]["checkpoint"];
        check(
            point["inputs"]["source_snapshot"] == candidate.linked["frontend"]["snapshot"]
                && point["inputs"]["graph_fingerprint"] == candidate.linked["fingerprint"]
                && point["inputs"]["targets"] == body["targets"]
                && body["projection"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .all(|id| a(&point["scope"]).contains(&json!(id))),
            "Retained witness scope or input identities differ from acceptance",
        )?;
        historical_evidence(
            &candidate.linked,
            &candidate.targets,
            &body["projection"],
            &body["workflow"]["verification"],
        )?;
    }
    Ok(
        json!({"attempt_id":work["current_attempt"],"fence":work["fence"],"accepted_basis":basis_id,"source_commit":body["source_commit"],
        "decision_id":digest(decision),"evidence_fingerprint":digest(evidence),"authority_fingerprint":r["authority_fingerprint"],
        "configuration_fingerprint":r["configuration_fingerprint"],"focus":r["focus"],"targets":r["targets"],"selections":r["selections"]}),
    )
}

/// Check the accepted tests against their committed cases and coverage. This
/// deliberately does not compare the old verifier identity with today's binary
/// and does not execute a test or recreate the old adoption decision.
fn historical_evidence(
    graph: &Value,
    targets: &Value,
    projection: &Value,
    evidence: &Value,
) -> Result<()> {
    crate::verification::validate_evidence(evidence)?;
    check(
        evidence["graph_fingerprint"] == graph["fingerprint"]
            && evidence["frontend_fingerprint"]
                == crate::verification::frontend_fingerprint(graph)?,
        "Historical evidence names another graph producer",
    )?;
    let requirements = crate::verification::requirements(graph)?;
    let obligations: Vec<_> = a(&graph["nodes"])
        .iter()
        .filter(|n| crate::linked::is_obligation(n) && projection.get(s(&n["id"])).is_some())
        .collect();
    check(
        !obligations.is_empty(),
        "Accepted selection has no behavioral obligations",
    )?;
    for node in obligations {
        check(
            node["meaning"] == "resolved",
            "Accepted obligation has unresolved meaning",
        )?;
        let required = &requirements[s(&node["id"])];
        let expected: BTreeSet<_> = a(required).iter().map(|r| s(&r["id"])).collect();
        for target in a(targets) {
            let mut covered = BTreeSet::new();
            for case in a(&target["checks"])
                .iter()
                .filter(|c| c["intent_id"] == node["id"])
            {
                let record = a(&evidence["records"])
                    .iter()
                    .find(|r| r["target_id"] == target["id"] && r["check_id"] == case["id"])
                    .ok_or_else(|| {
                        IntentError::new(
                            "invalid_work_execution",
                            "Accepted evidence omits a declared check",
                        )
                    })?;
                check(
                    record["outcome"] == "passing-tests"
                        && case["against"] == node["closure_hash"]
                        && record["subject_id"] == node["id"]
                        && record["obligation_hash"] == node["closure_hash"]
                        && record["check_fingerprint"] == digest(case)
                        && record["requirements_fingerprint"]
                            == crate::verification::coverage_fingerprint(required)
                        && record["covers"] == case["covers"]
                        && evidence["targets"][s(&target["id"])]["fingerprint"]
                            == target["fingerprint"],
                    "Accepted test observation does not match its retained case",
                )?;
                covered.extend(a(&record["covers"]).iter().map(s));
            }
            check(
                expected.is_subset(&covered),
                "Accepted evidence omits required behavioral coverage",
            )?;
        }
    }
    Ok(())
}

fn protected_output(
    authority: &Authority,
    output: Option<&str>,
    extra: &BTreeSet<PathBuf>,
    executable: Option<&Path>,
) -> Result<()> {
    let mut inputs = extra.clone();
    if let Some(executable) = executable {
        inputs.insert(resolve(executable)?);
    }
    if output.is_some() {
        for file in crate::workspace::inventory(&authority.repo, &[])? {
            inputs.insert(resolve(&authority.repo.join(file))?);
        }
        for tree in [&authority.controls, &authority.worktrees] {
            if tree.exists() {
                for path in files(tree)? {
                    inputs.insert(resolve(&path)?);
                }
            }
        }
        let path = resolve(Path::new(output.unwrap()))?;
        check(
            !path.starts_with(&authority.worktrees) && !path.starts_with(&authority.controls),
            "Output would overwrite managed work or retained host evidence",
        )?;
    }
    crate::cli::protect(output, &inputs, Some(&authority.repo))
}
pub fn execute(
    command: &str,
    args: &BTreeMap<String, Vec<String>>,
    inputs: &BTreeSet<PathBuf>,
) -> Result<(i32, Value)> {
    match execute_inner(command, args, inputs) {
        Err(error)
            if matches!(
                s(&error.detail["code"]),
                "work_blocked" | "stale_work_revision"
            ) =>
        {
            let id = args.get("work").and_then(|v| v.last());
            let repo = args.get("repository").and_then(|v| v.last());
            if let (Some(id), Some(repo)) = (id, repo) {
                let authority = Authority::open(Path::new(repo))?;
                let mut state = Store::load(&authority)?.work(id)?;
                let diagnostic = json!({"code":error.detail["code"],"work_id":id,"attempt_id":state["current_attempt"],"explanation":error.detail["message"]});
                state["diagnostics"]
                    .as_array_mut()
                    .unwrap()
                    .push(diagnostic);
                Ok((1, state))
            } else {
                Err(error)
            }
        }
        result => result,
    }
}
fn execute_inner(
    command: &str,
    args: &BTreeMap<String, Vec<String>>,
    inputs: &BTreeSet<PathBuf>,
) -> Result<(i32, Value)> {
    let get = |key: &str| args.get(key).and_then(|v| v.last()).map(String::as_str);
    let authority = Authority::open(Path::new(get("repository").unwrap_or(".")))?;
    let executable = if matches!(command, "work-launch" | "work-resume") {
        Some(crate::codex_host::executable(get("host-executable"))?)
    } else {
        None
    };
    // A pure metadata read uses only the validated Git store. Obstructed runtime
    // paths must not hide that durable state from the operator.
    if command != "work-show" || get("output").is_some() {
        authority.managed_paths()?;
    }
    protected_output(&authority, get("output"), inputs, executable.as_deref())?;
    let store = Store::load(&authority)?;
    if !matches!(command, "work-show" | "work-status") {
        store.expect(get("expected-revision").unwrap_or(""))?;
    }
    if command == "work-create" {
        let definition = read_json(Path::new(get("definition").unwrap()))?;
        validate_definition(&authority, &store, &definition)?;
        let id = s(&definition["id"]).to_string();
        return Ok((
            0,
            store
                .publish(&authority, &id, "create", definition)?
                .work(&id)?,
        ));
    }
    let id = get("work").unwrap();
    check(valid_id(id), "Invalid work ID")?;
    let work = store.work(id)?;
    if command == "work-show" {
        return Ok((0, work));
    }
    if command == "work-status" {
        let mut result = work;
        if let Some(index) = current_index(&result) {
            let observed = crate::codex_host::recover(&authority, &result)?;
            result["attempts"][index] = observed;
        }
        return Ok((0, result));
    }
    if matches!(command, "work-launch" | "work-resume") {
        return crate::codex_host::launch(
            &authority,
            &store,
            &work,
            get("attempt").unwrap(),
            get("from-attempt"),
            executable.as_ref().unwrap(),
        );
    }
    let fence = get("fence")
        .unwrap()
        .parse::<u64>()
        .map_err(|_| IntentError::new("invalid_input", "Fence must be a nonnegative integer"))?;
    check(
        work["fence"].as_u64() == Some(fence),
        "Current work fence does not match",
    )?;
    check(
        work["status"] != "completed",
        "Completed work cannot be changed",
    )?;
    let payload = match command {
        "work-cancel" => json!({"fence":fence}),
        "work-hold" => json!({"fence":fence,"hold":read_json(Path::new(get("hold").unwrap()))?}),
        "work-release" => {
            json!({"fence":fence,"resolution":read_json(Path::new(get("resolution").unwrap()))?})
        }
        "work-recover" => {
            if work["current_attempt"].is_null() {
                return Ok((0, work));
            }
            let observed = crate::codex_host::recover(&authority, &work)?;
            return Ok((
                0,
                store
                    .publish(
                        &authority,
                        id,
                        "observation",
                        json!({"fence":fence,"attempt":observed}),
                    )?
                    .work(id)?,
            ));
        }
        "work-candidate" | "work-complete" => {
            let attempt = get("attempt").unwrap();
            permitted(
                work["current_attempt"] == attempt && quiescent(&work),
                "Only the current quiescent attempt may hand off or complete",
            )?;
            if command == "work-candidate" {
                check(
                    work["status"] == "pending",
                    "Work is not ready for candidate handoff",
                )?;
                let candidate = full_commit(&authority.repo, get("candidate").unwrap())?;
                let workspace = Path::new(s(&current(&work)?["workspace"]));
                authority.workspace(workspace)?;
                check(
                    git::commit(workspace, "HEAD")? == candidate,
                    "Candidate must equal the managed worktree HEAD",
                )?;
                json!({"attempt_id":attempt,"fence":fence,"candidate_commit":candidate,"artifacts":args.get("artifact").cloned().unwrap_or_default()})
            } else {
                check(
                    work["status"] == "awaiting_acceptance",
                    "Work is not awaiting acceptance",
                )?;
                completion(&authority, &work, get("accepted-basis").unwrap())?
            }
        }
        _ => return Err(IntentError::new("invalid_input", "Unknown work operation")),
    };
    let kind = command.strip_prefix("work-").unwrap();
    let result = store.publish(&authority, id, kind, payload)?;
    Ok((0, result.work(id)?))
}

/// Only an owner of this exact invocation can append observations. A changed
/// global ref can be retried without retrying any process side effect.
pub fn observe(authority: &Authority, work_id: &str, attempt: &Value) -> Result<Value> {
    for _ in 0..16 {
        let store = Store::load(authority)?;
        let work = store.work(work_id)?;
        check(
            work["current_attempt"] == attempt["id"] && work["fence"] == attempt["fence"],
            "Observation lost its current fence",
        )?;
        // Recovery can prove exit before the owning supervisor publishes its
        // final observation. Delayed progress cannot revive that invocation;
        // a later stopped observation may still retain its actual exit evidence.
        if current(&work)?["status"] == "stopped" && attempt["status"] != "stopped" {
            return Ok(work);
        }
        let mut attempt = attempt.clone();
        if current(&work)?["cancellation_requested"] == true {
            attempt["cancellation_requested"] = json!(true);
        }
        match store.publish(
            authority,
            work_id,
            "observation",
            json!({"fence":attempt["fence"],"attempt":attempt}),
        ) {
            Ok(store) => return store.work(work_id),
            Err(error) => {
                if Store::load(authority)?.revision == store.revision {
                    return Err(error);
                }
            }
        }
    }
    Err(IntentError::new(
        "invalid_work_execution",
        "Work publication remained busy; retained process evidence requires recovery",
    ))
}
