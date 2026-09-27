//! Admission and deterministic projections of pinned upstream result schemas.
//! This module does not select, route, or execute Allium phases.
use super::{
    authority, inputs,
    store::{self, Store, RECORD_SCHEMA, RESULT_SCHEMA},
    types::*,
};
use crate::{util, workflow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    run_id: String,
    goal: String,
    mode: LoopMode,
    tick: u64,
    phase: PhaseKind,
    reason: String,
    subject: String,
    target: Option<String>,
    result_path: String,
    #[serde(default)]
    evidence: Vec<RecordSelection>,
    expected_store_revision: Option<String>,
}
#[derive(Deserialize)]
struct GeneratedTest {
    path: String,
    hash: String,
}
#[derive(Deserialize)]
struct Obligations {
    total: u64,
    covered: u64,
    uncovered: u64,
}
#[derive(Deserialize)]
struct Propagated {
    obligations: Obligations,
    generated_tests: Vec<GeneratedTest>,
    summary: String,
    #[serde(default)]
    test_paths: Vec<String>,
}

fn path(context: &AuthorityContext, name: &str) -> Result<PathBuf> {
    store::nonempty(name, "Phase artifact path")?;
    let candidate = Path::new(name);
    let path = fs::canonicalize(if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        context.root.join(candidate)
    })?;
    store::require(
        path.starts_with(&context.root) && path.is_file(),
        "Phase artifacts must be existing files within the configured root",
    )?;
    Ok(path)
}

fn capture_path(
    store: &Store,
    context: &AuthorityContext,
    kind: InputKind,
    key: String,
    name: &str,
) -> Result<RetainedInput> {
    let path = path(context, name)?;
    store.put_body(&fs::read(&path)?, "application/octet-stream")?;
    inputs::file_input(context, kind, key, &path)
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::nonempty(&request.id, "Phase record id")?;
    store::nonempty(&request.run_id, "Run identity")?;
    store::nonempty(&request.goal, "Run goal")?;
    store::nonempty(&request.reason, "Phase routing reason")?;
    store::require(request.tick > 0, "Phase tick must be positive")?;
    store::require(
        store.head_record(&request.id)?.is_none(),
        "Phase record id is already retained",
    )?;
    for record in store.records()? {
        if let RecordData::PhaseResult(data) = record.content.payload {
            if data.run_id == request.run_id {
                store::require(
                    data.goal == request.goal && data.mode == request.mode,
                    "A recorded run cannot silently change its goal or mode",
                )?;
            }
        }
    }
    let context = store.context()?;
    let source = path(&context, &request.result_path)?;
    let bytes = fs::read(&source)?;
    let result =
        util::parse_json(std::str::from_utf8(&bytes).map_err(|e| store::invalid(e.to_string()))?)?;
    let (upstream, _) = workflow::runtime()?;
    workflow::native(&result, request.phase.name(), Some(&upstream))?;
    let schema_path = upstream
        .join("skills/allium/references/schemas")
        .join(format!("{}-result.schema.json", request.phase.name()));
    let schema_bytes = fs::read(&schema_path)?;
    let mut captured = authority::mandatory_inputs(
        &context,
        &request.subject,
        request.target.as_deref(),
        "phase",
    )?;
    captured.push(capture_path(
        store,
        &context,
        InputKind::Source,
        format!("phase-result:{}", request.id),
        &request.result_path,
    )?);
    captured.push(inputs::file_input(
        &context,
        InputKind::Tool,
        format!("allium-result-schema:{}", request.phase.name()),
        &schema_path,
    )?);
    match request.phase {
        PhaseKind::Distill | PhaseKind::Tend => {
            let name = result["spec_path"]
                .as_str()
                .ok_or_else(|| store::invalid("Phase has no spec path"))?;
            captured.push(capture_path(
                store,
                &context,
                InputKind::Source,
                format!("phase-source:{name}"),
                name,
            )?);
        }
        PhaseKind::Propagate => {
            let propagated: Propagated = serde_json::from_value(result.clone())?;
            store::require(
                propagated
                    .obligations
                    .covered
                    .checked_add(propagated.obligations.uncovered)
                    == Some(propagated.obligations.total),
                "Propagate obligation counts are inconsistent",
            )?;
            let mut names = BTreeSet::new();
            for test in propagated.generated_tests {
                store::require(
                    names.insert(test.path.clone()),
                    "Duplicate generated test path",
                )?;
                let input = capture_path(
                    store,
                    &context,
                    InputKind::Test,
                    format!("generated-test:{}", test.path),
                    &test.path,
                )?;
                store::require(
                    test.hash == format!("sha256:{}", input.digest),
                    "Generated test hash differs from the exact existing artifact",
                )?;
                captured.push(input);
            }
            for name in propagated.test_paths {
                captured.push(capture_path(
                    store,
                    &context,
                    InputKind::Test,
                    format!("phase-test:{name}"),
                    &name,
                )?);
            }
        }
        PhaseKind::Weed => {
            for name in util::a(&result["artefacts"]).iter().map(util::s) {
                captured.push(capture_path(
                    store,
                    &context,
                    InputKind::Source,
                    format!("phase-artifact:{name}"),
                    name,
                )?);
            }
        }
        PhaseKind::Witness => {
            let name = result["record_path"]
                .as_str()
                .ok_or_else(|| store::invalid("Witness has no record path"))?;
            captured.push(capture_path(
                store,
                &context,
                InputKind::Source,
                format!("witness-record:{name}"),
                name,
            )?);
        }
    }
    let evidence = store.evidence(&request.evidence)?;
    let result = store.put_body(&bytes, "application/json")?;
    let result_schema = store.put_body(&schema_bytes, "application/schema+json")?;
    let data = PhaseData {
        run_id: request.run_id,
        goal: request.goal,
        mode: request.mode,
        tick: request.tick,
        phase: request.phase,
        reason: request.reason,
        result,
        result_schema,
        provenance: "submitted_result".into(),
    };
    store.response(store.publish(RecordContent{schema:RECORD_SCHEMA.into(),id:request.id,predecessor:None,category:Category::Observed,subject:request.subject,target:request.target,inputs:inputs::normalize(captured)?,evidence,limits:vec!["This records a validated submitted result; it does not establish agent execution or adoption".into()],payload:RecordData::PhaseResult(data)})?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectionRequest {
    run_id: String,
}
#[derive(Serialize)]
struct Ledger {
    goal: String,
    mode: LoopMode,
    tick: u64,
    open_questions: Vec<String>,
    generated_test_hashes: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reconciliation: Option<String>,
    last_results: BTreeMap<String, Value>,
    witness_records: Vec<String>,
}
#[derive(Serialize)]
struct TraceTests {
    passed: u64,
    failed: u64,
}
#[derive(Serialize)]
struct Questions {
    blocking: u64,
    parked: u64,
}
#[derive(Serialize)]
struct TracePhase {
    name: String,
    reason: String,
}
#[derive(Serialize)]
struct Trace {
    tick: u64,
    phases: Vec<TracePhase>,
    tests: TraceTests,
    weed: String,
    uncovered_obligations: u64,
    open_questions: Questions,
}

fn diagnostic(record: &Record, explanation: impl Into<String>) -> Diagnostic {
    Diagnostic{code:DiagnosticCode::Unknown,subject:record.content.subject.clone(),target:record.content.target.clone(),record:Some(record.reference()),input:None,expected_digest:None,current_digest:None,explanation:explanation.into(),next_action:"Capture current native observations and explicit phase results for the missing projection facts".into()}
}

pub(crate) fn projection(store: &Store, value: &Value) -> Result<Value> {
    let request: ProjectionRequest = serde_json::from_value(value.clone())?;
    let mut records = Vec::new();
    for record in store.records()? {
        if matches!(&record.content.payload,RecordData::PhaseResult(data) if data.run_id==request.run_id)
        {
            let sequence = store.publication_sequence(&record.reference())?;
            records.push((sequence, record));
        }
    }
    records.sort_by_key(|(sequence, _)| *sequence);
    let first = records
        .first()
        .map(|(_, r)| r)
        .ok_or_else(|| store::invalid("Unknown recorded phase run"))?;
    let RecordData::PhaseResult(first_data) = &first.content.payload else {
        unreachable!()
    };
    let mut ledger = Ledger {
        goal: first_data.goal.clone(),
        mode: first_data.mode.clone(),
        tick: 0,
        open_questions: vec![],
        generated_test_hashes: BTreeMap::new(),
        reconciliation: None,
        last_results: BTreeMap::new(),
        witness_records: vec![],
    };
    let mut ticks: BTreeMap<u64, Vec<&Record>> = BTreeMap::new();
    for (_, record) in &records {
        let RecordData::PhaseResult(data) = &record.content.payload else {
            unreachable!()
        };
        ticks.entry(data.tick).or_default().push(record);
    }
    let mut diagnostics = Vec::new();
    let mut traces = Vec::new();
    let mut weed = None::<String>;
    let mut uncovered = None::<u64>;
    let mut known_questions = None::<Vec<String>>;
    let mut observations: BTreeMap<SubjectTarget, (String, TestCounts)> = BTreeMap::new();
    for (tick, phases) in ticks {
        ledger.tick = tick;
        let mut routing = Vec::new();
        let start_diagnostics = diagnostics.len();
        for record in &phases {
            let RecordData::PhaseResult(data) = &record.content.payload else {
                unreachable!()
            };
            diagnostics.extend(inputs::record_diagnostics(store, record)?);
            let result: Value = serde_json::from_slice(&store.body(&data.result)?)?;
            let schema: Value = serde_json::from_slice(&store.body(&data.result_schema)?)?;
            workflow::validate_schema(&result, &schema, "$")?;
            routing.push(TracePhase {
                name: data.phase.name().into(),
                reason: data.reason.clone(),
            });
            if let Some(questions) = result["open_questions"].as_array() {
                known_questions = Some(questions.iter().map(util::s).map(str::to_owned).collect());
            }
            match data.phase {
                PhaseKind::Propagate => {
                    let propagated: Propagated = serde_json::from_value(result.clone())?;
                    uncovered = Some(propagated.obligations.uncovered);
                    ledger.reconciliation = Some(propagated.summary);
                    for test in propagated.generated_tests {
                        ledger.generated_test_hashes.insert(test.path, test.hash);
                    }
                }
                PhaseKind::Weed => weed = result["verdict"].as_str().map(str::to_owned),
                PhaseKind::Witness => {
                    if let Some(name) = result["record_path"].as_str() {
                        ledger.witness_records.push(name.into());
                    }
                }
                _ => {}
            }
            ledger.last_results.insert(data.phase.name().into(), result);
            for reference in &record.content.evidence {
                let observed = store.record(reference)?;
                if let RecordData::TestObservation(data) = &observed.content.payload {
                    if observed.pair() != record.pair() {
                        continue;
                    }
                    let stale = inputs::record_diagnostics(store, &observed)?;
                    if !stale.is_empty() {
                        diagnostics.extend(stale);
                        continue;
                    }
                    if let Some(counts) = &data.tests {
                        if data.cessation != Cessation::Proven
                            || matches!(
                                data.outcome,
                                RunOutcome::Malformed
                                    | RunOutcome::SpawnFailed
                                    | RunOutcome::TimedOut
                                    | RunOutcome::Cancelled
                            )
                        {
                            diagnostics.push(diagnostic(
                                &observed,
                                "Native observation cannot supply completed test counts",
                            ));
                            continue;
                        }
                        let key = observed.pair();
                        if observations
                            .get(&key)
                            .is_none_or(|(started, _)| started < &data.started_at)
                        {
                            observations.insert(key, (data.started_at.clone(), counts.clone()));
                        }
                    }
                }
            }
        }
        let anchor = phases.last().unwrap();
        if observations.is_empty() {
            diagnostics.push(diagnostic(
                anchor,
                format!("Tick {tick} has no current captured native test counts"),
            ));
        }
        if weed.is_none() {
            diagnostics.push(diagnostic(
                anchor,
                format!("Tick {tick} has no recorded weed verdict"),
            ));
        }
        if uncovered.is_none() {
            diagnostics.push(diagnostic(
                anchor,
                format!("Tick {tick} has no recorded uncovered-obligation count"),
            ));
        }
        if known_questions.is_none() {
            diagnostics.push(diagnostic(
                anchor,
                format!("Tick {tick} has no explicit open-question result"),
            ));
        }
        let questions = known_questions.clone().unwrap_or_default();
        ledger.open_questions = questions.clone();
        if !questions.is_empty() {
            let mut missing = diagnostic(
                anchor,
                "String-only open questions do not establish blocking versus parked counts",
            );
            missing.next_action = "Use the pinned Allium loop guidance §5 to classify questions and retain its native trace. Trace counts alone cannot identify question dispositions; this projection does not yet admit that classification and remains incomplete. Do not delete questions or infer that they are parked.".into();
            diagnostics.push(missing);
        }
        if diagnostics.len() == start_diagnostics {
            let tests = TraceTests {
                passed: observations.values().map(|(_, c)| c.passed).sum(),
                failed: observations
                    .values()
                    .map(|(_, c)| c.failed + c.skipped)
                    .sum(),
            };
            let trace = Trace {
                tick,
                phases: routing,
                tests,
                weed: weed.clone().unwrap(),
                uncovered_obligations: uncovered.unwrap(),
                open_questions: Questions {
                    blocking: 0,
                    parked: 0,
                },
            };
            workflow::native(&serde_json::to_value(&trace)?, "trace-entry", None)?;
            traces.push(trace);
        }
    }
    let ledger_value = serde_json::to_value(&ledger)?;
    workflow::native(&ledger_value, "ledger", None)?;
    let ledger = store.put_body(&store::canonical(&ledger)?, "application/json")?;
    let mut trace_bytes = Vec::new();
    for trace in &traces {
        trace_bytes.extend(store::canonical(trace)?);
        trace_bytes.push(b'\n');
    }
    let trace = store.put_body(&trace_bytes, "application/x-ndjson")?;
    let mut report = format!(
        "# Recorded Allium run: {}\n\nGoal: {}\n\nProjection: {}\n\n",
        request.run_id,
        first_data.goal,
        if diagnostics.is_empty() {
            "complete"
        } else {
            "incomplete"
        }
    );
    for (_, record) in &records {
        let RecordData::PhaseResult(data) = &record.content.payload else {
            unreachable!()
        };
        report.push_str(&format!(
            "- Tick {} — {}: {} (submitted result {})\n",
            data.tick,
            data.phase.name(),
            data.reason,
            record.revision
        ));
    }
    for d in &diagnostics {
        report.push_str(&format!("- Missing or stale fact: {}\n", d.explanation));
    }
    report.push_str("\nA complete projection does not establish agent execution, convergence, or Git adoption.\n");
    let report = store.put_body(report.as_bytes(), "text/markdown")?;
    Ok(
        json!({"schema":RESULT_SCHEMA,"run_id":request.run_id,"ledger":ledger,"trace":trace,"report":report,"complete":diagnostics.is_empty(),"diagnostics":diagnostics}),
    )
}
