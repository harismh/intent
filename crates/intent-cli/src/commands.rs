use crate::explorer::{ExplorerOptions, serve_explorer};
use crate::render::{
    self, AcceptCommandOutput, CommandOutput, InspectMappingView, OnboardingOutput,
    RecordPublishedOutput, ReviewInspectOutput, RunCommandOutput, SourceFileView,
    StatusWithHistoryOutput, TargetRunItem,
};
use intent_allium::analyze_workspace;
use intent_jcs::Digest;
use intent_model::{
    AcceptedBasis, AdapterKind, AlliumSnapshot, CaseId, Contributor, ContributorKind, DecisionData,
    DecisionStatus, FindingData, FindingDisposition, FindingStatus, InputPin,
    InputPinKind, IntentError, ObligationId, ObligationMapping, ObservationState,
    RecordEnvelope, RecordPayload, RecordRef, ResolutionKind, Result, RunOutcome, SelectionData,
    SubjectId, TargetConfig, TargetId, TestBaselineData, TestReviewData, UnsignedRecord, Verdict,
    WitnessVerdict, WorkspaceConfig,
};
use intent_runtime::{
    ExternalClaimSpec, assess_workspace, build_test_baseline, compute_runner_digest,
    execute_target, git_adopt, ingest_loop_artifacts, verify_external_claim,
};
use intent_store::Store;
use intent_store::config::{
    CONFIG_FILE, discover_allium_files, find_workspace_root, init_workspace, load_config,
    save_config, validate_safe_rel_path,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RECORD_SCHEMA: &str = "intent-record/2";

pub struct InitArgs {
    pub root: Option<PathBuf>,
    pub namespace: Option<String>,
    pub specs: Vec<String>,
    pub target: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub adapter: Option<String>,
    pub cwd: Option<String>,
    pub junit_path: Option<String>,
    pub timeout_ms: Option<u64>,
    pub artifacts: Vec<String>,
    pub binds: Vec<String>,
}

pub struct StatusArgs {
    pub root: Option<PathBuf>,
    pub history: bool,
}

pub struct SelectArgs {
    pub root: Option<PathBuf>,
    pub subject: String,
    pub candidates: Vec<String>,
    pub choose: Option<String>,
    pub by: String,
    pub kind: ContributorKind,
    pub reason: String,
}

pub struct DecisionArgs {
    pub root: Option<PathBuf>,
    pub id: String,
    pub subject: String,
    pub question: Option<String>,
    pub options: Vec<String>,
    pub status: Option<DecisionStatus>,
    pub choice: Option<String>,
    pub human_required: bool,
    pub non_blocking: bool,
    pub by: String,
    pub kind: ContributorKind,
    pub reason: String,
}

pub struct TestsArgs {
    pub root: Option<PathBuf>,
    pub subjects: Vec<String>,
    pub target: String,
    pub tests: Vec<String>,
    pub helpers: Vec<String>,
    pub cases: Vec<String>,
    pub covers: Vec<String>,
    pub reconciliation: Option<PathBuf>,
    pub by: String,
    pub kind: ContributorKind,
    pub reason: String,
}

pub struct ReviewArgs {
    pub root: Option<PathBuf>,
    pub subject: String,
    pub target: String,
    pub inspect: bool,
    pub verdict: Option<Verdict>,
    pub by: Option<String>,
    pub kind: ContributorKind,
    pub summary: Option<String>,
    pub expectations: Option<String>,
    pub coverage: Option<String>,
}

pub struct RunArgs {
    pub root: Option<PathBuf>,
    pub subject: Option<String>,
    pub target: Option<String>,
    pub by: Option<String>,
    pub kind: ContributorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingAction {
    Open,
    Resolve,
    Defer,
    Supersede,
    Reopen,
}

pub struct FindingArgs {
    pub root: Option<PathBuf>,
    pub action: FindingAction,
    pub id: String,
    pub subject: String,
    pub target: Option<String>,
    pub counterexample: Option<String>,
    pub commit: Option<String>,
    pub file: Option<String>,
    pub decision: Option<String>,
    pub successor: Option<String>,
    pub resolution: Option<ResolutionKind>,
    pub non_blocking: bool,
    pub by: String,
    pub kind: ContributorKind,
    pub reason: String,
}

pub struct ClaimArgs {
    pub root: Option<PathBuf>,
    pub id: String,
    pub subject: String,
    pub method: String,
    pub version: String,
    pub symbol: String,
    pub file: String,
    pub obligations: Vec<String>,
    pub assumptions: Vec<String>,
    pub command: String,
    pub args: Vec<String>,
    pub timeout_ms: Option<u64>,
    pub by: String,
    pub kind: ContributorKind,
}

pub struct IngestArgs {
    pub root: Option<PathBuf>,
    pub slug: String,
    pub subjects: Vec<String>,
    pub targets: Vec<String>,
    pub harness_root: Option<PathBuf>,
    pub by: String,
    pub kind: ContributorKind,
}

pub struct AcceptArgs {
    pub root: Option<PathBuf>,
    pub commit: String,
    pub by: String,
    pub kind: ContributorKind,
    pub reason: String,
}

pub struct ExploreArgs {
    pub root: Option<PathBuf>,
    pub options: ExplorerOptions,
}

fn resolve_existing_root(root_opt: Option<&Path>) -> Result<PathBuf> {
    match root_opt {
        Some(dir) => {
            let meta = fs::symlink_metadata(dir).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    IntentError::NotFound(format!("Workspace root not found: {}", dir.display()))
                }
                _ => IntentError::Io(e),
            })?;
            if meta.file_type().is_symlink() {
                return Err(IntentError::InvalidInput(format!(
                    "Refusing symlink workspace root: {}",
                    dir.display()
                )));
            }
            if !meta.is_dir() {
                return Err(IntentError::InvalidInput(format!(
                    "Workspace root is not a directory: {}",
                    dir.display()
                )));
            }
            Ok(fs::canonicalize(dir)?)
        }
        None => find_workspace_root(Path::new(".")),
    }
}

fn make_actor(id: String, kind: ContributorKind) -> Result<Contributor> {
    if id.trim().is_empty() {
        return Err(IntentError::InvalidInput("Actor id (--by) must not be empty".into()));
    }
    Ok(Contributor { id, kind })
}

fn resolve_subject(spec: &AlliumSnapshot, raw: &str) -> Result<SubjectId> {
    if raw.trim().is_empty() {
        return Err(IntentError::InvalidInput("Subject must not be empty".into()));
    }
    if let Ok(candidate) = SubjectId::new(raw) {
        if spec.declarations.contains_key(&candidate) {
            return Ok(candidate);
        }
    }
    if let Some(decl) = spec.declarations.values().find(|d| d.locator == raw) {
        return Ok(decl.id.clone());
    }
    Err(IntentError::NotFound(format!(
        "Subject '{}' not found in Allium snapshot (expected canonical SubjectId or locator)",
        raw
    )))
}

fn resolve_behavioral_subject(spec: &AlliumSnapshot, raw: &str) -> Result<SubjectId> {
    let id = resolve_subject(spec, raw)?;
    let decl = &spec.declarations[&id];
    if !decl.behavioral || !decl.kind.is_behavioral() {
        return Err(IntentError::InvalidInput(format!(
            "Subject '{}' ({:?}) is not a behavioral declaration",
            id, decl.kind
        )));
    }
    Ok(id)
}

fn parse_adapter(raw: &str) -> Result<AdapterKind> {
    match raw {
        "cargo_test" => Ok(AdapterKind::CargoTest),
        "junit_xml" => Ok(AdapterKind::JunitXml),
        "vitest_json" => Ok(AdapterKind::VitestJson),
        "unittest" => Ok(AdapterKind::Unittest),
        "intent_json" => Ok(AdapterKind::IntentJson),
        "exit_status" => Ok(AdapterKind::ExitStatus),
        other => Err(IntentError::InvalidInput(format!(
            "Unknown adapter '{other}'; expected one of cargo_test, junit_xml, vitest_json, unittest, intent_json, exit_status"
        ))),
    }
}

fn is_git_repo(root: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--git-dir"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn read_accepted_optional(
    root: &Path,
    config: &WorkspaceConfig,
) -> Result<Option<(String, Digest, AcceptedBasis)>> {
    if is_git_repo(root) {
        git_adopt::read_accepted(root, &config.policy.accepted_ref)
    } else {
        Ok(None)
    }
}

fn build_record(
    id: String,
    predecessor: Option<Digest>,
    subject: SubjectId,
    target: Option<TargetId>,
    inputs: Vec<InputPin>,
    evidence: Vec<RecordRef>,
    payload: RecordPayload,
) -> UnsignedRecord {
    UnsignedRecord {
        schema: RECORD_SCHEMA.to_string(),
        id,
        predecessor,
        origin: payload.origin(),
        subject,
        target,
        inputs,
        evidence,
        limits: Vec::new(),
        payload,
    }
}

// ---------------------------------------------------------------------------
// 1. intent init
// ---------------------------------------------------------------------------

pub fn cmd_init(args: InitArgs) -> Result<CommandOutput> {
    let target_flags_used = args.command.is_some()
        || !args.args.is_empty()
        || args.adapter.is_some()
        || args.cwd.is_some()
        || args.junit_path.is_some()
        || args.timeout_ms.is_some()
        || !args.artifacts.is_empty()
        || !args.binds.is_empty();
    if target_flags_used && args.target.is_none() {
        return Err(IntentError::InvalidInput(
            "Target options (--command, --adapter, etc.) require --target ID".into(),
        ));
    }

    let root = match args.root {
        Some(dir) => {
            if dir.exists() {
                resolve_existing_root(Some(&dir))?
            } else if dir.is_absolute() {
                dir
            } else {
                std::env::current_dir()?.join(dir)
            }
        }
        None => find_workspace_root(Path::new("."))?,
    };

    let config_path = root.join(CONFIG_FILE);
    let namespace = if let Some(ns) = args.namespace {
        ns
    } else if config_path.exists() {
        load_config(&root)?.namespace
    } else {
        let base_source = if root.exists() {
            fs::canonicalize(&root)?
        } else {
            root.clone()
        };
        base_source
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("workspace")
            .to_string()
    };

    let mut config = init_workspace(&root, &namespace, args.specs)?;
    let canon_root = fs::canonicalize(&root)?;

    if let Some(target_raw) = args.target {
        let target_id = TargetId::new(target_raw)?;
        let prog = args.command.ok_or_else(|| {
            IntentError::InvalidInput("--command PROG is required when configuring --target".into())
        })?;
        let adapter_raw = args.adapter.ok_or_else(|| {
            IntentError::InvalidInput(
                "--adapter is required when configuring --target".into(),
            )
        })?;
        let adapter = parse_adapter(&adapter_raw)?;
        let mut command = vec![prog];
        command.extend(args.args);

        let mut bindings = BTreeMap::new();
        if !args.binds.is_empty() {
            let spec_opt = analyze_workspace(&canon_root, &config).ok();
            for b in args.binds {
                let (subj_raw, sym) = b.split_once('=').ok_or_else(|| {
                    IntentError::InvalidInput(format!(
                        "Invalid --bind '{b}'; expected SUBJECT=SYMBOL"
                    ))
                })?;
                if sym.trim().is_empty() {
                    return Err(IntentError::InvalidInput(format!(
                        "Symbol in --bind '{b}' must not be empty"
                    )));
                }
                let subj = match spec_opt {
                    Some(ref snap) => resolve_subject(snap, subj_raw)
                        .or_else(|_| SubjectId::new(subj_raw))?,
                    None => SubjectId::new(subj_raw)?,
                };
                bindings.insert(subj, sym.to_string());
            }
        }

        let target_cfg = TargetConfig {
            command,
            cwd: args.cwd.unwrap_or_else(|| ".".to_string()),
            adapter,
            junit_path: args.junit_path,
            timeout_ms: args.timeout_ms.unwrap_or(60_000),
            artifacts: args.artifacts,
            bindings,
            links: Vec::new(),
        };
        config.targets.insert(target_id, target_cfg);
        save_config(&canon_root, &config)?;
        Store::init(&canon_root)?;
    }

    let human = render::render_init(&canon_root.display().to_string(), &config);
    CommandOutput::ok(human, &config)
}

// ---------------------------------------------------------------------------
// 2. intent status
// ---------------------------------------------------------------------------

pub fn cmd_status(args: StatusArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config_path = root.join(CONFIG_FILE);

    if !config_path.exists() {
        let discovered_specs = discover_allium_files(&root)?;
        let onboarding = OnboardingOutput {
            initialized: false,
            root: root.display().to_string(),
            discovered_specs,
            next_action: "Run `intent init` to initialize intent.toml and intent-records/.".into(),
        };
        let human = render::render_onboarding(&onboarding);
        return CommandOutput::ok(human, &onboarding);
    }

    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;

    let (records, store_head, operations) = if Store::is_initialized(&root) {
        let store = Store::open(&root)?;
        let recs = store.current_records()?;
        let head = store.head().cloned();
        let ops = if args.history {
            Some(store.all_operations()?)
        } else {
            None
        };
        (recs, head, ops)
    } else {
        let ops = if args.history { Some(Vec::new()) } else { None };
        (Vec::new(), None, ops)
    };

    let accepted = read_accepted_optional(&root, &config)?.map(|(_, _, b)| b);
    let assessment = assess_workspace(
        &root,
        &config,
        &spec,
        &records,
        store_head.as_ref(),
        accepted.as_ref(),
    )?;

    let human = render::render_status(&assessment, operations.as_deref());
    if let Some(ops) = operations {
        let combined = StatusWithHistoryOutput {
            assessment,
            operations: ops,
        };
        CommandOutput::ok(human, &combined)
    } else {
        CommandOutput::ok(human, &assessment)
    }
}

// ---------------------------------------------------------------------------
// 3. intent select
// ---------------------------------------------------------------------------

pub fn cmd_select(args: SelectArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    if args.reason.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--reason TEXT must not be empty".into(),
        ));
    }

    let subject = if args.candidates.is_empty() && args.choose.is_none() {
        resolve_behavioral_subject(&spec, &args.subject)?
    } else {
        resolve_subject(&spec, &args.subject).or_else(|_| SubjectId::new(&args.subject))?
    };

    let rec_id = format!("selection:{subject}");
    let existing = store.head_record(&rec_id)?;
    let predecessor = existing.as_ref().map(|e| e.revision.clone());

    let (candidates, selected) = if !args.candidates.is_empty() {
        if args.candidates.len() < 2 {
            return Err(IntentError::InvalidInput(
                "--candidate requires at least 2 competing behavioral candidates".into(),
            ));
        }
        let mut resolved_candidates = Vec::with_capacity(args.candidates.len());
        let mut seen = BTreeSet::new();
        for raw_cand in &args.candidates {
            let cid = resolve_behavioral_subject(&spec, raw_cand)?;
            if seen.insert(cid.clone()) {
                resolved_candidates.push(cid);
            }
        }
        if resolved_candidates.len() < 2 {
            return Err(IntentError::InvalidInput(
                "--candidate requires at least 2 distinct behavioral candidates".into(),
            ));
        }
        let chosen = match args.choose {
            Some(raw_choose) => {
                let c = resolve_behavioral_subject(&spec, &raw_choose)?;
                if !resolved_candidates.contains(&c) {
                    return Err(IntentError::InvalidInput(format!(
                        "Chosen subject '{}' is not in --candidate list",
                        c
                    )));
                }
                Some(c)
            }
            None => None,
        };
        (resolved_candidates, chosen)
    } else if let Some(raw_choose) = args.choose {
        let prev_env = existing.as_ref().ok_or_else(|| {
            IntentError::NotFound(format!(
                "No existing selection record '{}' found to choose from",
                rec_id
            ))
        })?;
        let RecordPayload::Selection(ref prev_sel) = prev_env.content.payload else {
            return Err(IntentError::Conflict(format!(
                "Existing record '{}' is not a Selection",
                rec_id
            )));
        };
        let chosen = resolve_behavioral_subject(&spec, &raw_choose)?;
        if !prev_sel.candidates.contains(&chosen) {
            return Err(IntentError::InvalidInput(format!(
                "Chosen subject '{}' is not among existing candidates for '{}'",
                chosen, subject
            )));
        }
        (prev_sel.candidates.clone(), Some(chosen))
    } else {
        (vec![subject.clone()], Some(subject.clone()))
    };

    let mut inputs = Vec::new();
    if let Some(ref chosen) = selected {
        if let Some(decl) = spec.declarations.get(chosen) {
            inputs.push(InputPin {
                kind: InputPinKind::SpecClosure,
                key: chosen.as_str().to_string(),
                path: None,
                digest: decl.closure_hash.clone(),
            });
        }
    }

    let sel_data = SelectionData {
        intent: subject.clone(),
        candidates,
        selected,
        rationale: args.reason,
        contributor: actor.clone(),
        relationships: Vec::new(),
    };

    let rec = build_record(
        rec_id,
        predecessor,
        subject,
        None,
        inputs,
        Vec::new(),
        RecordPayload::Selection(sel_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "select", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_select(&published_env, &sel_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: sel_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 4. intent decision
// ---------------------------------------------------------------------------

pub fn cmd_decision(args: DecisionArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    if args.id.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Decision --id must not be empty".into(),
        ));
    }
    if args.reason.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--reason TEXT must not be empty".into(),
        ));
    }

    let subject = resolve_subject(&spec, &args.subject)?;
    let existing = store.head_record(&args.id)?;
    let prev = match existing.as_ref() {
        Some(env) => match &env.content.payload {
            RecordPayload::Decision(d) => Some(d),
            _ => {
                return Err(IntentError::Conflict(format!(
                    "Record '{}' already exists with non-Decision payload",
                    args.id
                )));
            }
        },
        None => None,
    };

    let question = match args.question {
        Some(q) if !q.trim().is_empty() => q,
        Some(_) => {
            return Err(IntentError::InvalidInput(
                "--question must not be empty".into(),
            ));
        }
        None => match prev {
            Some(p) => p.question.clone(),
            None => {
                return Err(IntentError::InvalidInput(
                    "--question TEXT is required when creating a new decision".into(),
                ));
            }
        },
    };

    let options = if !args.options.is_empty() {
        args.options
    } else if let Some(p) = prev {
        p.options.clone()
    } else {
        Vec::new()
    };

    let status = match args.status {
        Some(s) => s,
        None => {
            if args.choice.is_some() {
                DecisionStatus::Resolved
            } else {
                DecisionStatus::Open
            }
        }
    };

    if let Some(ref ch) = args.choice {
        if !options.is_empty() && !options.contains(ch) {
            return Err(IntentError::InvalidInput(format!(
                "Choice '{}' is not one of the declared options [{}]",
                ch,
                options.join(", ")
            )));
        }
    }

    let human_required = args.human_required || prev.is_some_and(|p| p.human_required);
    if human_required && status == DecisionStatus::Resolved && actor.kind != ContributorKind::Human
    {
        return Err(IntentError::Blocked(format!(
            "Decision '{}' requires a human contributor to resolve (actor '{}' is {:?})",
            args.id, actor.id, actor.kind
        )));
    }

    let mut inputs = Vec::new();
    if let Some(decl) = spec.declarations.get(&subject) {
        inputs.push(InputPin {
            kind: InputPinKind::SpecClosure,
            key: subject.as_str().to_string(),
            path: None,
            digest: decl.closure_hash.clone(),
        });
    }

    let dec_data = DecisionData {
        status,
        question,
        options,
        choice: args.choice,
        rationale: args.reason,
        supplier: actor.clone(),
        human_required,
        blocking: !args.non_blocking,
    };

    let rec = build_record(
        args.id,
        existing.map(|e| e.revision),
        subject,
        None,
        inputs,
        Vec::new(),
        RecordPayload::Decision(dec_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "decision", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_decision(&published_env, &dec_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: dec_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 5. intent tests
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReconciliationEntry {
    subject: String,
    obligation: String,
    case: String,
    #[serde(default)]
    against_closure: Option<String>,
}

pub fn cmd_tests(args: TestsArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    if args.reason.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--reason TEXT must not be empty".into(),
        ));
    }
    if args.subjects.is_empty() {
        return Err(IntentError::InvalidInput(
            "At least one --subject is required".into(),
        ));
    }
    if args.tests.is_empty() {
        return Err(IntentError::InvalidInput(
            "At least one --test PATH is required".into(),
        ));
    }
    if args.cases.is_empty() {
        return Err(IntentError::InvalidInput(
            "At least one --case CASE is required".into(),
        ));
    }

    let mut subjects = Vec::with_capacity(args.subjects.len());
    for raw in &args.subjects {
        subjects.push(resolve_behavioral_subject(&spec, raw)?);
    }
    let primary_subject = subjects[0].clone();
    let target_id = TargetId::new(args.target)?;

    let mut cases = Vec::with_capacity(args.cases.len());
    for c in &args.cases {
        cases.push(CaseId::new(c)?);
    }

    let mut explicit_mappings: Vec<ObligationMapping> = Vec::new();
    for spec_str in &args.covers {
        let (left, case_raw) = spec_str.split_once('=').ok_or_else(|| {
            IntentError::InvalidInput(format!(
                "Invalid --covers '{spec_str}'; expected OBLIGATION=CASE or SUBJECT:OBLIGATION=CASE"
            ))
        })?;
        let case = CaseId::new(case_raw)?;
        let (subj, ob) = if let Some((subj_raw, ob_raw)) = left.rsplit_once(':') {
            (
                resolve_behavioral_subject(&spec, subj_raw)?,
                ObligationId::new(ob_raw)?,
            )
        } else {
            (primary_subject.clone(), ObligationId::new(left)?)
        };
        let decl = &spec.declarations[&subj];
        explicit_mappings.push(ObligationMapping {
            subject: subj,
            against_closure: decl.closure_hash.clone(),
            obligation: ob,
            case,
        });
    }

    if let Some(ref rec_path) = args.reconciliation {
        let bytes = fs::read(rec_path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => IntentError::NotFound(format!(
                "Reconciliation file not found: {}",
                rec_path.display()
            )),
            _ => IntentError::Io(e),
        })?;
        let entries: Vec<ReconciliationEntry> = serde_json::from_slice(&bytes)?;
        for entry in entries {
            let subj = resolve_behavioral_subject(&spec, &entry.subject)?;
            let ob = ObligationId::new(entry.obligation)?;
            let case = CaseId::new(entry.case)?;
            let against_closure = match entry.against_closure {
                Some(ref raw) => Digest::parse(raw.clone())?,
                None => spec.declarations[&subj].closure_hash.clone(),
            };
            explicit_mappings.push(ObligationMapping {
                subject: subj,
                against_closure,
                obligation: ob,
                case,
            });
        }
    }

    let (baseline_data, input_pins) = build_test_baseline(
        &root,
        &config,
        &spec,
        &target_id,
        &subjects,
        &cases,
        &explicit_mappings,
        &args.tests,
        &args.helpers,
        actor.clone(),
        args.reason,
    )?;

    let rec_id = format!("baseline:{primary_subject}:{target_id}");
    let predecessor = store.head_record(&rec_id)?.map(|e| e.revision);

    let rec = build_record(
        rec_id,
        predecessor,
        primary_subject,
        Some(target_id),
        input_pins,
        Vec::new(),
        RecordPayload::TestBaseline(baseline_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "tests", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_tests(&published_env, &baseline_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: baseline_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 6. intent review
// ---------------------------------------------------------------------------

pub fn cmd_review(args: ReviewArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;

    let subject = resolve_behavioral_subject(&spec, &args.subject)?;
    let target_id = TargetId::new(args.target)?;
    let baseline_id = format!("baseline:{subject}:{target_id}");

    let baseline_env = store.head_record(&baseline_id)?.ok_or_else(|| {
        IntentError::NotFound(format!(
            "No TestBaseline '{}' found; run `intent tests` first",
            baseline_id
        ))
    })?;
    let RecordPayload::TestBaseline(ref baseline) = baseline_env.content.payload else {
        return Err(IntentError::Conflict(format!(
            "Record '{}' is not a TestBaseline",
            baseline_id
        )));
    };

    if args.inspect || args.verdict.is_none() {
        let decl = spec.declarations.get(&subject).ok_or_else(|| {
            IntentError::NotFound(format!("Subject '{}' missing from snapshot", subject))
        })?;
        let spec_src = fs::read_to_string(root.join(&decl.source.file))?;
        let decl_lines =
            render::number_lines_slice(&spec_src, decl.source.byte_start, decl.source.byte_end);

        let mut test_files = Vec::new();
        for (path, digest) in &baseline.test_files {
            validate_safe_rel_path(&root, path)?;
            let src = fs::read_to_string(root.join(path))?;
            test_files.push(SourceFileView {
                path: path.clone(),
                digest: digest.as_str().to_string(),
                numbered_lines: render::number_all_lines(&src),
            });
        }
        let mut helper_files = Vec::new();
        for (path, digest) in &baseline.helper_files {
            validate_safe_rel_path(&root, path)?;
            let src = fs::read_to_string(root.join(path))?;
            helper_files.push(SourceFileView {
                path: path.clone(),
                digest: digest.as_str().to_string(),
                numbered_lines: render::number_all_lines(&src),
            });
        }

        let mappings = baseline
            .mappings
            .iter()
            .map(|m| {
                let description = spec.declarations.get(&m.subject).and_then(|d| {
                    d.obligations
                        .iter()
                        .find(|o| o.id == m.obligation)
                        .map(|o| o.description.clone())
                });
                InspectMappingView {
                    subject: m.subject.clone(),
                    obligation: m.obligation.clone(),
                    description,
                    case: m.case.clone(),
                    against_closure: m.against_closure.as_str().to_string(),
                }
            })
            .collect();

        let view = ReviewInspectOutput {
            subject,
            target: target_id,
            baseline: baseline_env.reference(),
            author: baseline.author.clone(),
            declaration_locator: decl.locator.clone(),
            declaration_lines: decl_lines,
            test_files,
            helper_files,
            mappings,
        };
        let human = render::render_review_inspect(&view);
        return CommandOutput::ok(human, &view);
    }

    let verdict = args.verdict.expect("checked Some above");
    let by = args.by.ok_or_else(|| {
        IntentError::InvalidInput("--by ACTOR is required when recording a review verdict".into())
    })?;
    let summary = args.summary.ok_or_else(|| {
        IntentError::InvalidInput(
            "--summary TEXT is required when recording a review verdict".into(),
        )
    })?;
    if summary.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--summary TEXT must not be empty".into(),
        ));
    }
    let reviewer = make_actor(by, args.kind)?;

    if reviewer.id == baseline.author.id {
        return Err(IntentError::Blocked(format!(
            "Self-review is blocked: reviewer '{}' is the author of baseline '{}'",
            reviewer.id, baseline_id
        )));
    }

    // Verify closures, test/helper file hashes, and runner config are still current.
    for (subj, pinned_hash) in &baseline.subject_closures {
        let decl = spec.declarations.get(subj).ok_or_else(|| {
            IntentError::Blocked(format!(
                "Baseline '{}' is stale: subject '{}' is no longer in Allium snapshot",
                baseline_id, subj
            ))
        })?;
        if &decl.closure_hash != pinned_hash {
            return Err(IntentError::Blocked(format!(
                "Baseline '{}' is stale: spec closure for '{}' changed since baseline was recorded",
                baseline_id, subj
            )));
        }
    }

    for (path, pinned_hash) in baseline.test_files.iter().chain(baseline.helper_files.iter()) {
        validate_safe_rel_path(&root, path)?;
        let full = root.join(path);
        let bytes = fs::read(&full).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => IntentError::Blocked(format!(
                "Baseline '{}' is stale: file '{}' no longer exists on disk",
                baseline_id, path
            )),
            _ => IntentError::Io(e),
        })?;
        let actual = Digest::from_bytes(&bytes);
        if &actual != pinned_hash {
            return Err(IntentError::Blocked(format!(
                "Baseline '{}' is stale: file '{}' changed on disk since baseline was recorded",
                baseline_id, path
            )));
        }
    }

    let target_cfg = config.targets.get(&target_id).ok_or_else(|| {
        IntentError::NotFound(format!(
            "Target '{}' not found in workspace config",
            target_id
        ))
    })?;
    let current_runner = compute_runner_digest(target_cfg)?;
    if current_runner != baseline.runner_digest {
        return Err(IntentError::Blocked(format!(
            "Baseline '{}' is stale: runner configuration for target '{}' changed",
            baseline_id, target_id
        )));
    }

    let review_id = format!("review:{subject}:{target_id}");
    let predecessor = store.head_record(&review_id)?.map(|e| e.revision);

    let review_data = TestReviewData {
        baseline: baseline_env.reference(),
        verdict,
        author: baseline.author.clone(),
        reviewer: reviewer.clone(),
        summary,
        expectations: args.expectations,
        coverage_notes: args.coverage,
    };

    let pins = vec![InputPin {
        kind: InputPinKind::RecordRev,
        key: baseline_id,
        path: None,
        digest: baseline_env.revision.clone(),
    }];

    let rec = build_record(
        review_id,
        predecessor,
        subject,
        Some(target_id),
        pins,
        vec![baseline_env.reference()],
        RecordPayload::TestReview(review_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "review", reviewer, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_review_verdict(&published_env, &review_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: review_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 7. intent run
// ---------------------------------------------------------------------------

pub fn cmd_run(args: RunArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;

    let actor = match args.by {
        Some(id) => make_actor(id, args.kind)?,
        None => Contributor {
            id: std::env::var("USER")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "intent-runner".to_string()),
            kind: args.kind,
        },
    };

    let filter_subject = match args.subject {
        Some(ref raw) => Some(resolve_behavioral_subject(&spec, raw)?),
        None => None,
    };

    let target_ids: Vec<TargetId> = if let Some(ref raw_target) = args.target {
        let tid = TargetId::new(raw_target)?;
        if !config.targets.contains_key(&tid) {
            return Err(IntentError::NotFound(format!(
                "Target '{}' not found in workspace config",
                tid
            )));
        }
        vec![tid]
    } else if !config.policy.required_targets.is_empty() {
        config.policy.required_targets.clone()
    } else {
        config.targets.keys().cloned().collect()
    };

    if target_ids.is_empty() {
        return Err(IntentError::Blocked(
            "No target configured in workspace".into(),
        ));
    }

    let current_records = store.current_records()?;
    let mut unsigned_records = Vec::new();
    let mut pending_meta: Vec<(TargetId, AdapterKind)> = Vec::new();

    for target_id in &target_ids {
        let target_cfg = config.targets.get(target_id).ok_or_else(|| {
            IntentError::NotFound(format!(
                "Required target '{}' not found in workspace config",
                target_id
            ))
        })?;

        let matching_baselines: Vec<(&RecordEnvelope, &TestBaselineData)> = current_records
            .iter()
            .filter_map(|env| {
                if env.content.target.as_ref() != Some(target_id) {
                    return None;
                }
                let RecordPayload::TestBaseline(ref tb) = env.content.payload else {
                    return None;
                };
                if let Some(ref s) = filter_subject {
                    let covers = tb.subject_closures.contains_key(s)
                        || tb.mappings.iter().any(|m| &m.subject == s);
                    if !covers {
                        return None;
                    }
                }
                Some((env, tb))
            })
            .collect();

        let mut spec_closures: BTreeMap<SubjectId, Digest> = BTreeMap::new();
        let mut test_files: BTreeMap<String, Digest> = BTreeMap::new();
        let mut helper_files: BTreeMap<String, Digest> = BTreeMap::new();
        let mut requested_cases: Vec<CaseId> = Vec::new();

        if target_cfg.adapter != AdapterKind::ExitStatus {
            if matching_baselines.is_empty() {
                return Err(IntentError::Blocked(format!(
                    "No active TestBaseline found for target '{}'{}",
                    target_id,
                    filter_subject
                        .as_ref()
                        .map(|s| format!(" covering '{}'", s))
                        .unwrap_or_default()
                )));
            }

            for (b_env, tb) in &matching_baselines {
                if config.policy.require_review {
                    let b_ref = b_env.reference();
                    let latest_review = current_records.iter().rev().find_map(|rec| {
                        match &rec.content.payload {
                            RecordPayload::TestReview(tr) if tr.baseline == b_ref => Some(tr),
                            _ => None,
                        }
                    });
                    let Some(rev) = latest_review else {
                        return Err(IntentError::Blocked(format!(
                            "Target '{}' baseline '{}' has not been reviewed (require_review = true)",
                            target_id, b_env.content.id
                        )));
                    };
                    if rev.verdict != Verdict::Approved || rev.reviewer.id == tb.author.id {
                        return Err(IntentError::Blocked(format!(
                            "Target '{}' baseline '{}' review is not Approved (verdict {:?})",
                            target_id, b_env.content.id, rev.verdict
                        )));
                    }
                }

                for subj in tb.subject_closures.keys() {
                    if let Some(decl) = spec.declarations.get(subj) {
                        spec_closures.insert(subj.clone(), decl.closure_hash.clone());
                    }
                }
                for (path, dig) in &tb.test_files {
                    test_files.insert(path.clone(), dig.clone());
                }
                for (path, dig) in &tb.helper_files {
                    helper_files.insert(path.clone(), dig.clone());
                }
                for m in &tb.mappings {
                    if filter_subject.as_ref().is_none_or(|s| &m.subject == s) {
                        requested_cases.push(m.case.clone());
                    }
                }
                if requested_cases.is_empty() {
                    requested_cases.extend(tb.cases.iter().cloned());
                }
            }
        } else {
            for (b_env, tb) in &matching_baselines {
                let _ = b_env;
                for subj in tb.subject_closures.keys() {
                    if let Some(decl) = spec.declarations.get(subj) {
                        spec_closures.insert(subj.clone(), decl.closure_hash.clone());
                    }
                }
                for (path, dig) in &tb.test_files {
                    test_files.insert(path.clone(), dig.clone());
                }
                for (path, dig) in &tb.helper_files {
                    helper_files.insert(path.clone(), dig.clone());
                }
            }
            if let Some(ref s) = filter_subject {
                if let Some(decl) = spec.declarations.get(s) {
                    spec_closures.insert(s.clone(), decl.closure_hash.clone());
                }
            } else if spec_closures.is_empty() {
                for rec in &current_records {
                    if let RecordPayload::Selection(ref sel) = rec.content.payload {
                        if let Some(ref chosen) = sel.selected {
                            if let Some(decl) = spec.declarations.get(chosen) {
                                spec_closures.insert(chosen.clone(), decl.closure_hash.clone());
                            }
                        }
                    }
                }
            }
        }

        let captured = execute_target(
            &root,
            target_id,
            target_cfg,
            &spec_closures,
            &test_files,
            &helper_files,
            &requested_cases,
            |bytes, mt| store.put_blob(bytes, mt),
        )?;

        let (obs_id, obs_subject) = if let Some(ref s) = filter_subject {
            (format!("observation:{s}:{target_id}"), s.clone())
        } else if spec_closures.len() == 1 {
            let only_subj = spec_closures.keys().next().unwrap().clone();
            (format!("observation:{only_subj}:{target_id}"), only_subj)
        } else {
            let subj = spec_closures
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| SubjectId::new("workspace").expect("non-empty"));
            (format!("observation:workspace:{target_id}"), subj)
        };

        let predecessor = store.head_record(&obs_id)?.map(|e| e.revision);
        let rec = build_record(
            obs_id,
            predecessor,
            obs_subject,
            Some(target_id.clone()),
            captured.input_pins,
            Vec::new(),
            RecordPayload::TestObservation(captured.observation),
        );
        unsigned_records.push(rec);
        pending_meta.push((target_id.clone(), target_cfg.adapter));
    }

    let (op, sealed) = store.publish_batch(None, "run", actor, unsigned_records)?;

    let mut runs = Vec::with_capacity(sealed.len());
    let mut all_succeeded = true;
    for (env, (target, adapter)) in sealed.into_iter().zip(pending_meta) {
        let RecordPayload::TestObservation(obs_data) = env.content.payload.clone() else {
            unreachable!("published observation");
        };
        if obs_data.outcome != RunOutcome::Succeeded {
            all_succeeded = false;
        }
        runs.push(TargetRunItem {
            target,
            adapter,
            outcome: obs_data.outcome,
            observation: env,
            data: obs_data,
        });
    }

    let human = render::render_run(&runs);
    let exit_code = if all_succeeded { 0 } else { 1 };
    CommandOutput::with_exit(
        exit_code,
        human,
        &RunCommandOutput {
            all_succeeded,
            operation: op,
            runs,
        },
    )
}

// ---------------------------------------------------------------------------
// 8. intent finding
// ---------------------------------------------------------------------------

fn resolve_verified_decision(store: &Store, dec_id: &str) -> Result<RecordEnvelope> {
    let env = store.head_record(dec_id)?.ok_or_else(|| {
        IntentError::NotFound(format!("Decision '{}' not found in store", dec_id))
    })?;
    let RecordPayload::Decision(ref dec) = env.content.payload else {
        return Err(IntentError::InvalidInput(format!(
            "Record '{}' is not a Decision",
            dec_id
        )));
    };
    if dec.status != DecisionStatus::Resolved {
        return Err(IntentError::Blocked(format!(
            "Decision '{}' has status {:?}, must be Resolved",
            dec_id, dec.status
        )));
    }
    Ok(env)
}

pub fn cmd_finding(args: FindingArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    if args.id.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Finding --id must not be empty".into(),
        ));
    }
    if args.reason.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--reason TEXT must not be empty".into(),
        ));
    }

    let subject = resolve_subject(&spec, &args.subject)?;
    let cli_target = match args.target {
        Some(ref t) => Some(TargetId::new(t)?),
        None => None,
    };

    let existing = store.head_record(&args.id)?;
    let prev = match existing.as_ref() {
        Some(env) => match &env.content.payload {
            RecordPayload::Finding(f) => Some((env, f)),
            _ => {
                return Err(IntentError::Conflict(format!(
                    "Record '{}' already exists with non-Finding payload",
                    args.id
                )));
            }
        },
        None => None,
    };

    let mut inputs = Vec::new();
    let mut evidence = Vec::new();

    let (status, observed_closure, counterexample, blocking, target, disposition) = match args.action
    {
        FindingAction::Open => {
            if prev.is_some() {
                return Err(IntentError::Conflict(format!(
                    "Finding '{}' already exists; use `reopen` or another transition",
                    args.id
                )));
            }
            let ce = args.counterexample.ok_or_else(|| {
                IntentError::InvalidInput(
                    "--counterexample TEXT is required when opening a finding".into(),
                )
            })?;
            if ce.trim().is_empty() {
                return Err(IntentError::InvalidInput(
                    "--counterexample TEXT must not be empty".into(),
                ));
            }
            let decl = &spec.declarations[&subject];
            let dec_ref = if args.non_blocking {
                let dec_id = args.decision.ok_or_else(|| {
                    IntentError::InvalidInput(
                        "--non-blocking requires --decision ID referencing a resolved Decision"
                            .into(),
                    )
                })?;
                let dec_env = resolve_verified_decision(&store, &dec_id)?;
                let r = dec_env.reference();
                evidence.push(r.clone());
                Some(r)
            } else {
                None
            };
            inputs.push(InputPin {
                kind: InputPinKind::SpecClosure,
                key: subject.as_str().to_string(),
                path: None,
                digest: decl.closure_hash.clone(),
            });
            (
                FindingStatus::Open,
                decl.closure_hash.clone(),
                ce,
                !args.non_blocking,
                cli_target,
                Some(FindingDisposition {
                    rationale: args.reason,
                    resolution_kind: None,
                    correcting_change: None,
                    decision: dec_ref,
                    successor: None,
                }),
            )
        }
        FindingAction::Defer => {
            let (prev_env, prev_f) = prev.ok_or_else(|| {
                IntentError::NotFound(format!("Finding '{}' not found", args.id))
            })?;
            if prev_f.status != FindingStatus::Open {
                return Err(IntentError::Conflict(format!(
                    "Cannot defer finding '{}' from status {:?} (must be Open)",
                    args.id, prev_f.status
                )));
            }
            let dec_ref = if args.non_blocking {
                let dec_id = args.decision.ok_or_else(|| {
                    IntentError::InvalidInput(
                        "--non-blocking requires --decision ID referencing a resolved Decision"
                            .into(),
                    )
                })?;
                let dec_env = resolve_verified_decision(&store, &dec_id)?;
                let r = dec_env.reference();
                evidence.push(r.clone());
                Some(r)
            } else {
                None
            };
            (
                FindingStatus::Deferred,
                prev_f.observed_closure.clone(),
                args.counterexample
                    .unwrap_or_else(|| prev_f.counterexample.clone()),
                !args.non_blocking,
                cli_target.or_else(|| prev_env.content.target.clone()),
                Some(FindingDisposition {
                    rationale: args.reason,
                    resolution_kind: None,
                    correcting_change: None,
                    decision: dec_ref,
                    successor: None,
                }),
            )
        }
        FindingAction::Reopen => {
            let (prev_env, prev_f) = prev.ok_or_else(|| {
                IntentError::NotFound(format!("Finding '{}' not found", args.id))
            })?;
            if !matches!(
                prev_f.status,
                FindingStatus::Deferred | FindingStatus::Resolved
            ) {
                return Err(IntentError::Conflict(format!(
                    "Cannot reopen finding '{}' from status {:?} (must be Deferred or Resolved)",
                    args.id, prev_f.status
                )));
            }
            let dec_ref = if args.non_blocking {
                let dec_id = args.decision.ok_or_else(|| {
                    IntentError::InvalidInput(
                        "--non-blocking requires --decision ID referencing a resolved Decision"
                            .into(),
                    )
                })?;
                let dec_env = resolve_verified_decision(&store, &dec_id)?;
                let r = dec_env.reference();
                evidence.push(r.clone());
                Some(r)
            } else {
                None
            };
            (
                FindingStatus::Open,
                prev_f.observed_closure.clone(),
                args.counterexample
                    .unwrap_or_else(|| prev_f.counterexample.clone()),
                !args.non_blocking,
                cli_target.or_else(|| prev_env.content.target.clone()),
                Some(FindingDisposition {
                    rationale: args.reason,
                    resolution_kind: None,
                    correcting_change: None,
                    decision: dec_ref,
                    successor: None,
                }),
            )
        }
        FindingAction::Supersede => {
            let (prev_env, prev_f) = prev.ok_or_else(|| {
                IntentError::NotFound(format!("Finding '{}' not found", args.id))
            })?;
            if !matches!(
                prev_f.status,
                FindingStatus::Open | FindingStatus::Deferred | FindingStatus::Resolved
            ) {
                return Err(IntentError::Conflict(format!(
                    "Cannot supersede finding '{}' from status {:?}",
                    args.id, prev_f.status
                )));
            }
            let succ_id = args.successor.ok_or_else(|| {
                IntentError::InvalidInput(
                    "--successor ID is required when superseding a finding".into(),
                )
            })?;
            let succ_env = store.head_record(&succ_id)?.ok_or_else(|| {
                IntentError::NotFound(format!("Successor finding '{}' not found", succ_id))
            })?;
            if !matches!(succ_env.content.payload, RecordPayload::Finding(_)) {
                return Err(IntentError::InvalidInput(format!(
                    "Successor '{}' is not a Finding",
                    succ_id
                )));
            }
            let succ_ref = succ_env.reference();
            evidence.push(succ_ref.clone());
            (
                FindingStatus::Superseded,
                prev_f.observed_closure.clone(),
                args.counterexample
                    .unwrap_or_else(|| prev_f.counterexample.clone()),
                false,
                cli_target.or_else(|| prev_env.content.target.clone()),
                Some(FindingDisposition {
                    rationale: args.reason,
                    resolution_kind: None,
                    correcting_change: None,
                    decision: None,
                    successor: Some(succ_ref),
                }),
            )
        }
        FindingAction::Resolve => {
            let (prev_env, prev_f) = prev.ok_or_else(|| {
                IntentError::NotFound(format!("Finding '{}' not found", args.id))
            })?;
            if !matches!(prev_f.status, FindingStatus::Open | FindingStatus::Deferred) {
                return Err(IntentError::Conflict(format!(
                    "Cannot resolve finding '{}' from status {:?} (must be Open or Deferred)",
                    args.id, prev_f.status
                )));
            }
            let resolution_kind = args.resolution.ok_or_else(|| {
                IntentError::InvalidInput(
                    "--resolution implementation_correction|intent_change is required for resolve"
                        .into(),
                )
            })?;
            let effective_target = cli_target.or_else(|| prev_env.content.target.clone());

            match resolution_kind {
                ResolutionKind::ImplementationCorrection => {
                    let correcting_change = match (args.commit, args.file) {
                        (Some(rev), _) => {
                            let oid = git_adopt::resolve_commit(&root, &rev)?;
                            let dig = Digest::parse(oid.clone())
                                .unwrap_or_else(|_| Digest::from_bytes(oid.as_bytes()));
                            InputPin {
                                kind: InputPinKind::GitCommit,
                                key: oid,
                                path: None,
                                digest: dig,
                            }
                        }
                        (None, Some(rel_path)) => {
                            let resolved = validate_safe_rel_path(&root, &rel_path)?;
                            let bytes = fs::read(&resolved).map_err(|e| match e.kind() {
                                std::io::ErrorKind::NotFound => IntentError::NotFound(format!(
                                    "Correcting file '{}' not found",
                                    rel_path
                                )),
                                _ => IntentError::Io(e),
                            })?;
                            InputPin {
                                kind: InputPinKind::ImplementationFile,
                                key: rel_path.clone(),
                                path: Some(rel_path),
                                digest: Digest::from_bytes(&bytes),
                            }
                        }
                        (None, None) => {
                            return Err(IntentError::InvalidInput(
                                "resolve with implementation_correction requires --commit OID or --file PATH"
                                    .into(),
                            ));
                        }
                    };

                    // Verify current passing TestObservation exists for subject/target and attach to evidence.
                    let all_records = store.current_records()?;
                    let accepted = read_accepted_optional(&root, &config)?.map(|(_, _, b)| b);
                    let assessment = assess_workspace(
                        &root,
                        &config,
                        &spec,
                        &all_records,
                        store.head(),
                        accepted.as_ref(),
                    )?;

                    let matching_rows: Vec<_> = assessment
                        .rows
                        .iter()
                        .filter(|r| {
                            r.subject == subject
                                && effective_target.as_ref().is_none_or(|t| &r.target == t)
                        })
                        .collect();

                    if matching_rows.is_empty()
                        || !matching_rows
                            .iter()
                            .all(|r| r.observation == ObservationState::Passed)
                    {
                        return Err(IntentError::Blocked(format!(
                            "Cannot resolve finding '{}' by implementation_correction without a current passing TestObservation for '{}'",
                            args.id, subject
                        )));
                    }

                    let mut obs_targets: BTreeSet<&TargetId> = BTreeSet::new();
                    for r in &matching_rows {
                        obs_targets.insert(&r.target);
                    }
                    for t in obs_targets {
                        if let Some(obs_env) = all_records.iter().rev().find(|rec| {
                            rec.content.target.as_ref() == Some(t)
                                && matches!(rec.content.payload, RecordPayload::TestObservation(_))
                                && (rec.content.subject == subject
                                    || rec.content.inputs.iter().any(|p| {
                                        p.kind == InputPinKind::SpecClosure
                                            && p.key == subject.as_str()
                                    }))
                        }) {
                            let obs_ref = obs_env.reference();
                            if !evidence.contains(&obs_ref) {
                                evidence.push(obs_ref);
                            }
                        }
                    }

                    if evidence.is_empty() {
                        return Err(IntentError::Blocked(format!(
                            "Cannot resolve finding '{}': no matching TestObservation record found",
                            args.id
                        )));
                    }

                    inputs.push(correcting_change.clone());
                    (
                        FindingStatus::Resolved,
                        prev_f.observed_closure.clone(),
                        args.counterexample
                            .unwrap_or_else(|| prev_f.counterexample.clone()),
                        false,
                        effective_target,
                        Some(FindingDisposition {
                            rationale: args.reason,
                            resolution_kind: Some(ResolutionKind::ImplementationCorrection),
                            correcting_change: Some(correcting_change),
                            decision: None,
                            successor: None,
                        }),
                    )
                }
                ResolutionKind::IntentChange => {
                    let dec_id = args.decision.ok_or_else(|| {
                        IntentError::InvalidInput(
                            "resolve with intent_change requires --decision ID referencing a resolved Decision"
                                .into(),
                        )
                    })?;
                    let dec_env = resolve_verified_decision(&store, &dec_id)?;
                    let dec_ref = dec_env.reference();
                    evidence.push(dec_ref.clone());
                    (
                        FindingStatus::Resolved,
                        prev_f.observed_closure.clone(),
                        args.counterexample
                            .unwrap_or_else(|| prev_f.counterexample.clone()),
                        false,
                        effective_target,
                        Some(FindingDisposition {
                            rationale: args.reason,
                            resolution_kind: Some(ResolutionKind::IntentChange),
                            correcting_change: None,
                            decision: Some(dec_ref),
                            successor: None,
                        }),
                    )
                }
            }
        }
    };

    let finding_data = FindingData {
        status,
        observed_closure,
        counterexample,
        blocking,
        supplier: actor.clone(),
        disposition,
    };

    let rec = build_record(
        args.id,
        existing.map(|e| e.revision),
        subject,
        target,
        inputs,
        evidence,
        RecordPayload::Finding(finding_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "finding", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_finding(&published_env, &finding_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: finding_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 9. intent claim
// ---------------------------------------------------------------------------

pub fn cmd_claim(args: ClaimArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    if args.id.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "Claim --id must not be empty".into(),
        ));
    }

    let subject = resolve_behavioral_subject(&spec, &args.subject)?;
    let decl = &spec.declarations[&subject];
    let mut obligations = Vec::with_capacity(args.obligations.len());
    for ob in args.obligations {
        obligations.push(ObligationId::new(ob)?);
    }

    let mut command = vec![args.command];
    command.extend(args.args);

    let claim_spec = ExternalClaimSpec {
        method_name: args.method,
        method_version: args.version,
        claim_symbol: args.symbol,
        claim_file: args.file,
        against_closure: decl.closure_hash.clone(),
        obligations,
        assumptions: args.assumptions,
        input_files: Vec::new(),
        subject: Some(subject.clone()),
    };

    let (claim_data, pins) = verify_external_claim(
        &root,
        &command,
        ".",
        args.timeout_ms.unwrap_or(60_000),
        claim_spec,
        |bytes, mt| store.put_blob(bytes, mt),
    )?;

    let predecessor = store.head_record(&args.id)?.map(|e| e.revision);
    let rec = build_record(
        args.id,
        predecessor,
        subject,
        None,
        pins,
        Vec::new(),
        RecordPayload::VerificationClaim(claim_data.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "claim", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_claim(&published_env, &claim_data);
    CommandOutput::ok(
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: claim_data,
        },
    )
}

// ---------------------------------------------------------------------------
// 10. intent ingest
// ---------------------------------------------------------------------------

fn resolve_harness_root(explicit: Option<&Path>, workspace_root: &Path) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        return resolve_existing_root(Some(dir));
    }
    if let Ok(env_dir) = std::env::var("INTENT_HOME") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            return resolve_existing_root(Some(Path::new(trimmed)));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("allium-workflow.lock.json").is_file() {
                return Ok(anc.to_path_buf());
            }
        }
    }
    for anc in workspace_root.ancestors() {
        if anc.join("allium-workflow.lock.json").is_file() {
            return Ok(anc.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("allium-workflow.lock.json").is_file() {
                return Ok(anc.to_path_buf());
            }
        }
    }
    Err(IntentError::NotFound(
        "Could not locate harness root containing allium-workflow.lock.json; pass --harness-root or set INTENT_HOME"
            .into(),
    ))
}

pub fn cmd_ingest(args: IngestArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let config = load_config(&root)?;
    let spec = analyze_workspace(&root, &config)?;
    let mut store = Store::open(&root)?;
    let actor = make_actor(args.by, args.kind)?;

    let subjects: Vec<SubjectId> = if !args.subjects.is_empty() {
        let mut out = Vec::with_capacity(args.subjects.len());
        for s in &args.subjects {
            out.push(resolve_behavioral_subject(&spec, s)?);
        }
        out
    } else {
        let mut selected = Vec::new();
        for rec in store.current_records()? {
            if let RecordPayload::Selection(ref sel) = rec.content.payload {
                if let Some(ref chosen) = sel.selected {
                    if !selected.contains(chosen) {
                        selected.push(chosen.clone());
                    }
                }
            }
        }
        if selected.is_empty() {
            return Err(IntentError::InvalidInput(
                "No --subject given and no active Selection found".into(),
            ));
        }
        selected
    };

    let targets: Vec<TargetId> = if !args.targets.is_empty() {
        let mut out = Vec::with_capacity(args.targets.len());
        for t in &args.targets {
            out.push(TargetId::new(t)?);
        }
        out
    } else if !config.policy.required_targets.is_empty() {
        config.policy.required_targets.clone()
    } else {
        config.targets.keys().cloned().collect()
    };

    let harness_root = resolve_harness_root(args.harness_root.as_deref(), &root)?;
    let receipt = ingest_loop_artifacts(
        &root,
        &harness_root,
        &spec,
        &args.slug,
        &subjects,
        &targets,
        |bytes, mt| store.put_blob(bytes, mt),
    )?;

    let pins: Vec<InputPin> = receipt
        .subject_closures
        .iter()
        .map(|(subj, dig)| InputPin {
            kind: InputPinKind::SpecClosure,
            key: subj.as_str().to_string(),
            path: None,
            digest: dig.clone(),
        })
        .collect();

    let rec_id = format!("loop:{}", args.slug);
    let predecessor = store.head_record(&rec_id)?.map(|e| e.revision);
    let target = if targets.len() == 1 {
        Some(targets[0].clone())
    } else {
        None
    };

    let rec = build_record(
        rec_id,
        predecessor,
        subjects[0].clone(),
        target,
        pins,
        Vec::new(),
        RecordPayload::LoopReceipt(receipt.clone()),
    );

    let (op, mut sealed) = store.publish_batch(None, "ingest", actor, vec![rec])?;
    let published_env = sealed.pop().expect("one published record");
    let human = render::render_ingest(&published_env, &receipt);
    let exit_code = match receipt.verdict {
        WitnessVerdict::WitnessPass => 0,
        WitnessVerdict::Blocked => 1,
    };

    CommandOutput::with_exit(
        exit_code,
        human,
        &RecordPublishedOutput {
            operation: op,
            record: published_env,
            data: receipt,
        },
    )
}

// ---------------------------------------------------------------------------
// 11. intent accept
// ---------------------------------------------------------------------------

pub fn cmd_accept(args: AcceptArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    let actor = make_actor(args.by, args.kind)?;

    if args.reason.trim().is_empty() {
        return Err(IntentError::InvalidInput(
            "--reason TEXT must not be empty".into(),
        ));
    }

    let commit_oid = git_adopt::resolve_commit(&root, &args.commit)?;
    let snap_dir = git_adopt::materialize_commit(&root, &commit_oid)?;
    let snap_root = snap_dir.path();

    let snap_cfg = load_config(snap_root).map_err(|e| match e {
        IntentError::NotFound(msg) => IntentError::Blocked(format!(
            "Committed tree {} is missing workspace config: {msg}",
            &commit_oid[..commit_oid.len().min(12)]
        )),
        other => other,
    })?;
    let snap_spec = analyze_workspace(snap_root, &snap_cfg)?;
    let snap_store = Store::open(snap_root).map_err(|e| match e {
        IntentError::NotFound(msg) => IntentError::Blocked(format!(
            "Committed tree {} is missing intent-records store: {msg}",
            &commit_oid[..commit_oid.len().min(12)]
        )),
        other => other,
    })?;
    let snap_records = snap_store.current_records()?;

    let prev_accepted = git_adopt::read_accepted(&root, &snap_cfg.policy.accepted_ref)?;
    let assessment = assess_workspace(
        snap_root,
        &snap_cfg,
        &snap_spec,
        &snap_records,
        snap_store.head(),
        prev_accepted.as_ref().map(|(_, _, b)| b),
    )?;

    if !assessment.adoption_ready {
        let reasons: Vec<String> = assessment
            .blockers
            .iter()
            .map(|b| format!("{:?}: {}", b.code, b.message))
            .collect();
        return Err(IntentError::Blocked(format!(
            "Commit {} is not adoption-ready: {}",
            &commit_oid[..commit_oid.len().min(12)],
            if reasons.is_empty() {
                assessment.next_action.clone()
            } else {
                reasons.join("; ")
            }
        )));
    }

    let store_head = snap_store.head().cloned().ok_or_else(|| {
        IntentError::Blocked("Committed store has no operations to adopt".into())
    })?;

    let mut selections = BTreeMap::new();
    for sel in &assessment.selections {
        if let Some(ref chosen) = sel.selected {
            selections.insert(sel.intent.clone(), chosen.clone());
        }
    }

    let mut subject_closures = BTreeMap::new();
    for subj in &assessment.selected_subjects {
        if let Some(decl) = snap_spec.declarations.get(subj) {
            subject_closures.insert(subj.clone(), decl.closure_hash.clone());
        }
    }
    for row in &assessment.rows {
        if let Some(decl) = snap_spec.declarations.get(&row.subject) {
            subject_closures.insert(row.subject.clone(), decl.closure_hash.clone());
        }
    }

    let kind = git_adopt::determine_adoption_kind(
        prev_accepted.as_ref().map(|(_, _, b)| b),
        &selections,
        &subject_closures,
    );

    let targets: Vec<TargetId> = if !snap_cfg.policy.required_targets.is_empty() {
        let set: BTreeSet<TargetId> = snap_cfg.policy.required_targets.iter().cloned().collect();
        set.into_iter().collect()
    } else {
        snap_cfg.targets.keys().cloned().collect()
    };

    let loop_receipt = snap_records
        .iter()
        .rev()
        .find(|r| matches!(r.content.payload, RecordPayload::LoopReceipt(_)))
        .map(|r| r.reference());

    let (expected_ref_oid, parent_basis, revision) = match prev_accepted {
        Some((ref oid, ref dig, ref basis)) => {
            (Some(oid.as_str()), Some(dig.clone()), basis.revision + 1)
        }
        None => (None, None, 1),
    };

    let basis = AcceptedBasis {
        schema: "intent-accepted/2".to_string(),
        revision,
        parent_basis,
        source_commit: commit_oid,
        kind,
        selections,
        subject_closures,
        targets,
        store_head,
        loop_receipt,
        reason: args.reason,
        adopted_by: actor,
        adopted_at: jiff::Timestamp::now().to_string(),
    };

    let (accepted_commit, basis_digest) = git_adopt::publish_accepted(
        &root,
        &snap_cfg.policy.accepted_ref,
        expected_ref_oid,
        &basis,
    )?;

    let out_data = AcceptCommandOutput {
        accepted_ref: snap_cfg.policy.accepted_ref,
        accepted_commit,
        basis_digest: basis_digest.as_str().to_string(),
        kind,
        basis,
    };
    let human = render::render_accept(&out_data);
    CommandOutput::ok(human, &out_data)
}

// ---------------------------------------------------------------------------
// 12. intent explore
// ---------------------------------------------------------------------------

pub fn cmd_explore(args: ExploreArgs) -> Result<CommandOutput> {
    let root = resolve_existing_root(args.root.as_deref())?;
    serve_explorer(&root, args.options)?;
    CommandOutput::ok(String::new(), &serde_json::json!({ "closed": true }))
}
