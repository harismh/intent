//! Read-only explanation over the same canonical review and finding authorities.
use super::{
    authority, finding, inputs,
    store::{self, Store},
    types::*,
};
use crate::{util::*, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Boundary {
    Discovery,
    Implementation,
    Adoption,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    boundary: Boundary,
    subject: Option<String>,
    target: Option<String>,
    pairs: Option<Vec<SubjectTarget>>,
    candidate: Option<String>,
    accepted_basis: Option<String>,
}
fn diagnostic(
    code: DiagnosticCode,
    pair: &SubjectTarget,
    explanation: String,
    next: &str,
) -> Diagnostic {
    Diagnostic {
        code,
        subject: pair.subject.clone(),
        target: pair.target.clone(),
        record: None,
        input: None,
        expected_digest: None,
        current_digest: None,
        explanation,
        next_action: next.into(),
    }
}

pub(crate) fn execute(store: &Store, request: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(request.clone())?;
    store::require(
        request.pairs.is_none() || (request.subject.is_none() && request.target.is_none()),
        "Choose exact pairs or a subject/target, not both",
    )?;
    let pairs = if let Some(pairs) = request.pairs {
        pairs
    } else if let Some(subject) = request.subject {
        vec![SubjectTarget {
            subject,
            target: request.target,
        }]
    } else {
        store::require(
            request.boundary == Boundary::Discovery,
            "This gate needs a subject or exact pairs",
        )?;
        store
            .records()?
            .into_iter()
            .map(|r| r.pair())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    store::require(
        pairs.iter().all(|p| !p.subject.trim().is_empty()),
        "Gate subject must not be empty",
    )?;
    store::require(
        pairs.iter().collect::<BTreeSet<_>>().len() == pairs.len(),
        "Duplicate gate pair",
    )?;
    let context = store.context()?;
    let mut diagnostics = Vec::<Diagnostic>::new();
    let mut canonical_checks = Vec::new();
    let mut support = Vec::<RecordReference>::new();
    let mut captured_inputs = Vec::<RetainedInput>::new();
    let records = store.records()?;
    let currentness = inputs::Currentness::new(store, &records)?;
    if request.boundary != Boundary::Discovery {
        store::require(
            !pairs.is_empty(),
            "Protected gate requires a nonempty scope",
        )?;
        match authority::expanded_pairs(&context, &pairs) {
            Ok((graph, targets, expanded)) => {
                for block in finding::blocks_in_store(store, &expanded)? {
                    diagnostics.push(block.diagnostic);
                }
                for pair in &pairs {
                    let Some(target) = &pair.target else {
                        diagnostics.push(diagnostic(
                            DiagnosticCode::Missing,
                            pair,
                            "Select an implementation target for this boundary".into(),
                            "Map and select a target after elicitation",
                        ));
                        continue;
                    };
                    match crate::review::assess(
                        &context.root,
                        &graph,
                        &targets,
                        &json!([pair.subject]),
                        &json!([target]),
                        if request.boundary == Boundary::Adoption {
                            "adoption"
                        } else {
                            "implementation"
                        },
                        true,
                    ) {
                        Ok(result) => {
                            for item in a(&result["diagnostics"]) {
                                let code = if s(&item["code"]).contains("stale") {
                                    DiagnosticCode::Stale
                                } else if s(&item["code"]).contains("decision") {
                                    DiagnosticCode::Unresolved
                                } else {
                                    DiagnosticCode::Missing
                                };
                                diagnostics.push(diagnostic(code, pair,
                                    format!("{}: {}", s(&item["code"]), s(&item["message"])),
                                    "Inspect the canonical review baseline and its complete selected inputs"));
                            }
                            canonical_checks.push(result);
                        }
                        Err(error) => diagnostics.push(diagnostic(
                            DiagnosticCode::Invalid,
                            pair,
                            error.to_string(),
                            "Repair canonical project/target/review inputs",
                        )),
                    }
                    if let Ok(input) = authority::capture_canonical(
                        &context,
                        &InputKind::Definition,
                        &pair.subject,
                    ) {
                        captured_inputs.push(input);
                    }
                }
            }
            Err(error) => {
                for pair in &pairs {
                    diagnostics.push(diagnostic(
                        DiagnosticCode::Missing,
                        pair,
                        error.to_string(),
                        "Discover or select canonical Allium source and target mappings",
                    ));
                }
                for block in finding::blocks_in_store(store, &pairs)? {
                    diagnostics.push(block.diagnostic);
                }
            }
        }
        for record in &records {
            if !pairs.contains(&record.pair()) {
                continue;
            }
            let changed = currentness.diagnostics(record)?;
            let current = changed.is_empty();
            if let Some(hold) = record_hold_diagnostic(record, current) {
                diagnostics.push(hold);
            }
            match &record.content.payload {
                RecordData::TestReview(_) | RecordData::ImplementationReview(_) => {
                    let approved = match &record.content.payload {
                        RecordData::TestReview(data) => data.verdict == Verdict::Approved,
                        RecordData::ImplementationReview(data) => data.verdict == Verdict::Approved,
                        _ => false,
                    };
                    if current && approved {
                        support.push(record.reference());
                    } else if !current
                        && canonical_checks
                            .iter()
                            .any(|check| check["status"] == "blocked")
                    {
                        diagnostics.extend(changed);
                    }
                }
                RecordData::Decision(data)
                    if data.status == DecisionStatus::Resolved && !current =>
                {
                    diagnostics.extend(changed)
                }
                _ => {}
            }
        }
    }
    if request.boundary == Boundary::Adoption {
        let pair = &pairs[0];
        match (&request.candidate, &request.accepted_basis) {
            (Some(candidate), Some(basis)) => {
                let actual = crate::git_registry::load(&context.root)?;
                if actual["basis_id"] != *basis {
                    diagnostics.push(diagnostic(
                        DiagnosticCode::Stale,
                        pair,
                        "Accepted basis changed".into(),
                        "Prepare a new exact Git attempt",
                    ));
                }
                crate::git_registry::commit(&context.root, candidate)?;
                diagnostics.push(diagnostic(DiagnosticCode::Missing, pair,
                    "Publication also requires an exact Git attempt, current mapped evidence and repeated authority review".into(),
                    "Use git-review and explicit git-adopt with those retained inputs"));
            }
            _ => diagnostics.push(diagnostic(
                DiagnosticCode::Missing,
                pair,
                "Adoption needs an exact committed candidate and accepted basis".into(),
                "Prepare the Git adoption attempt",
            )),
        }
    }
    let gate = json!({"outcome":if diagnostics.is_empty(){"permitted"}else{"blocked"},
        "inputs":captured_inputs,"support":support,"diagnostics":diagnostics,
        "canonical_checks":canonical_checks,
        "limits":["Local records do not authenticate reviewers or prove semantic sufficiency.",
                  "This read does not launch work, complete a task, adopt, merge or deploy."]});
    let mut overview = Vec::new();
    for record in records
        .iter()
        .filter(|r| pairs.contains(&r.pair()))
        .take(100)
    {
        let changed = currentness.diagnostics(record)?;
        let finding = finding::supported_blocks(store, record, &currentness)?;
        let state = match &record.content.payload {
            RecordData::Finding(data) => {
                json!({"kind":"finding","status":data.status,"blocking":data.blocking,"summary":data.counterexample})
            }
            RecordData::Task(data) => {
                json!({"kind":"task","status":data.status,"purpose":data.purpose})
            }
            RecordData::TestObservation(data) => {
                json!({"kind":"observation","outcome":data.outcome,"tests":data.tests})
            }
            RecordData::Decision(data) => {
                json!({"kind":"decision","status":data.status,"question":data.question})
            }
            RecordData::Question(data) => {
                json!({"kind":"question","blocking":data.blocking,"question":data.question})
            }
            RecordData::TestReview(data) => json!({"kind":"test_review","verdict":data.verdict}),
            RecordData::ImplementationReview(data) => {
                json!({"kind":"implementation_review","verdict":data.verdict})
            }
            _ => json!({"category":record.content.category}),
        };
        let next = if !finding.is_empty() {
            "Inspect current finding support or record an explicit disposition"
        } else if !changed.is_empty() {
            "Review the changed inputs before relying on this record"
        } else {
            "Use a selected implementation or adoption gate before dependent work"
        };
        overview.push(json!({"record":record.reference(),"subject":record.content.subject,"target":record.content.target,
            "state":state,"current":changed.is_empty(),"diagnostics":changed,"finding_blocks":finding,"next_action":next}));
    }
    let selected_count = records.iter().filter(|r| pairs.contains(&r.pair())).count();
    Ok(
        json!({"schema":store::RESULT_SCHEMA,"store_revision":store.revision,"gate":gate,"records":overview,
        "remaining_records":selected_count.saturating_sub(100),"discovery_is_readiness":false}),
    )
}

/// Exact expanded logical scope is supplied by the canonical frontend, not guessed here.
pub(crate) fn scope_blockers(
    root: &std::path::Path,
    subjects: &[String],
    targets: &[String],
) -> Result<Vec<Value>> {
    let pairs: Vec<_> = subjects
        .iter()
        .flat_map(|subject| {
            targets
                .iter()
                .map(|target| SubjectTarget {
                    subject: subject.clone(),
                    target: Some(target.clone()),
                })
                .chain(std::iter::once(SubjectTarget {
                    subject: subject.clone(),
                    target: None,
                }))
        })
        .collect();
    if root.join("intent-records/HEAD").is_file() {
        canonical_store(root)?;
    }
    let mut issues: Vec<_> = finding::blocking_findings_for_pairs(root,&pairs)?.into_iter().map(|block| json!({
        "code":"blocking_finding","message":block.diagnostic.explanation,"finding":block.record,
        "subject":block.subject,"target":block.target,"next_action":block.diagnostic.next_action
    })).collect();
    if root.join("intent-records/HEAD").is_file() {
        let store = canonical_store(root)?;
        for record in store.records()? {
            if pairs.contains(&record.pair()) {
                if let Some(issue) = record_hold(&store, &record)? {
                    issues.push(issue);
                }
            }
        }
    }
    Ok(issues)
}

fn canonical_store(root: &std::path::Path) -> Result<Store> {
    let store = Store::load(&root.join("intent-records"))?;
    let context = store.context()?;
    store::require(
        context.root == std::fs::canonicalize(root)?,
        "Canonical record authority cannot redirect this snapshot to another root",
    )?;
    store::require(
        context.project.as_ref().is_none_or(|p| {
            p.starts_with(&context.root)
                && !p
                    .components()
                    .any(|part| part == std::path::Component::ParentDir)
        }),
        "Canonical project locator leaves its snapshot",
    )?;
    Ok(store)
}

/// The same current-head hold is retained in immutable queries and consumed by
/// live gates. Freshness itself is supplied by the shared dependency frame.
pub(crate) fn record_hold_diagnostic(record: &Record, current: bool) -> Option<Diagnostic> {
    let (code, message, next) = match &record.content.payload {
        RecordData::Question(data) if data.blocking => (
            DiagnosticCode::Unresolved,
            format!(
                "A retained blocking question requires an explicit current disposition: {}",
                data.question
            ),
            "Retain the scoped decision or explicit question disposition before dependent work",
        ),
        RecordData::Decision(data)
            if data.status == DecisionStatus::Open
                || (data.human_required && data.status != DecisionStatus::Resolved) =>
        {
            (
                DiagnosticCode::Unresolved,
                format!(
                    "A retained intent decision remains unresolved: {}",
                    data.question
                ),
                "Resolve or explicitly defer the decision under its required supplier policy",
            )
        }
        RecordData::Decision(data) if data.status == DecisionStatus::Resolved && !current => (
            DiagnosticCode::Stale,
            "The resolved intent decision has stale inputs".into(),
            "Review the changed inputs and retain a current scoped decision",
        ),
        RecordData::TestReview(data) if data.verdict != Verdict::Approved && current => (
            DiagnosticCode::Contradicted,
            "A current test-design review requires changes or human judgment".into(),
            "Address the review and retain its explicit successor verdict",
        ),
        RecordData::ImplementationReview(data) if data.verdict != Verdict::Approved && current => (
            DiagnosticCode::Contradicted,
            "A current implementation review requires changes or human judgment".into(),
            "Address the review and retain its explicit successor verdict",
        ),
        _ => return None,
    };
    Some(Diagnostic {
        code,
        subject: record.content.subject.clone(),
        target: record.content.target.clone(),
        record: Some(record.reference()),
        input: None,
        expected_digest: None,
        current_digest: None,
        explanation: format!("{}: {message}", record.content.id),
        next_action: next.into(),
    })
}

fn record_hold(store: &Store, record: &Record) -> Result<Option<Value>> {
    let current = inputs::record_diagnostics(store, record)?.is_empty();
    Ok(record_hold_diagnostic(record,current).map(|hold|json!({"code":"retained_decision_hold","message":hold.explanation,
        "record":hold.record,"subject":hold.subject,"target":hold.target,"next_action":hold.next_action})))
}

fn descends(store: &Store, head: &Record, anchor: &RecordReference) -> Result<bool> {
    let mut current = head.clone();
    let mut visited = BTreeSet::new();
    loop {
        if current.reference() == *anchor {
            return Ok(true);
        }
        if !visited.insert(current.revision.clone()) {
            return Err(store::invalid("Cyclic finding history"));
        }
        match &current.content.predecessor {
            Some(previous) => {
                current = store.record(&RecordReference {
                    id: current.content.id.clone(),
                    revision: previous.clone(),
                })?
            }
            None => return Ok(false),
        }
    }
}

/// A candidate cannot discard a hold already retained by its Git authority.
pub(crate) fn inherit_findings(
    accepted: &std::path::Path,
    candidate: &std::path::Path,
    subjects: &[String],
    targets: &[String],
) -> Result<Vec<Value>> {
    if !accepted.join("intent-records/HEAD").is_file() {
        return Ok(vec![]);
    }
    let original = canonical_store(accepted)?;
    let current = if candidate.join("intent-records/HEAD").is_file() {
        Some(canonical_store(candidate)?)
    } else {
        None
    };
    let mut diagnostics = Vec::new();
    for record in original.records()? {
        if !subjects.contains(&record.content.subject)
            || record
                .content
                .target
                .as_ref()
                .is_some_and(|t| !targets.contains(t))
        {
            continue;
        }
        if !matches!(
            record.content.payload,
            RecordData::Finding(_) | RecordData::Decision(_)
        ) && record_hold(&original, &record)?.is_none()
        {
            continue;
        }
        let continued = match &current {
            Some(store) => store
                .head_record(&record.content.id)?
                .as_ref()
                .map(|head| descends(store, head, &record.reference()))
                .transpose()?
                .unwrap_or(false),
            None => false,
        };
        if !continued {
            diagnostics.push(json!({"code":"finding_authority_missing","finding":record.reference(),
            "message":format!("Candidate removed or replaced retained finding {} instead of explicitly disposing of it",record.content.id)}));
        }
    }
    Ok(diagnostics)
}

pub(crate) fn adoption_blockers(
    repo: &std::path::Path,
    candidate_commit: &str,
    state: &Value,
    projection: &Value,
    targets: &Value,
) -> Result<Vec<Value>> {
    let subjects: Vec<_> = projection
        .as_object()
        .ok_or_else(|| store::invalid("Missing adoption projection"))?
        .keys()
        .cloned()
        .collect();
    let target_ids: Vec<_> = targets
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let candidate = crate::git_registry::snapshot(repo, candidate_commit)?;
    let mut issues = scope_blockers(candidate.path(), &subjects, &target_ids)?;
    issues.extend(inherit_findings(
        repo,
        candidate.path(),
        &subjects,
        &target_ids,
    )?);
    issues.extend(accepted_holds(
        repo,
        candidate.path(),
        state,
        &subjects,
        &target_ids,
    )?);
    issues.sort_by_key(digest);
    issues.dedup();
    Ok(issues)
}

/// Preserve the accepted policy floor even when a live checkout drops its metadata.
pub(crate) fn accepted_holds(
    repo: &std::path::Path,
    candidate: &std::path::Path,
    state: &Value,
    subjects: &[String],
    target_ids: &[String],
) -> Result<Vec<Value>> {
    let mut issues = Vec::new();
    let mut cursor = Some(s(&state["basis_id"]).to_owned());
    let mut visited = BTreeSet::new();
    while let Some(id) = cursor {
        store::require(visited.insert(id.clone()), "Cyclic accepted basis history")?;
        let basis = crate::git_registry::revision(repo, &id)?;
        let source = crate::git_registry::snapshot(repo, s(&basis["source_commit"]))?;
        issues.extend(inherit_findings(
            source.path(),
            candidate,
            &subjects,
            &target_ids,
        )?);
        cursor = basis["parent"].as_str().map(str::to_owned);
    }
    issues.sort_by_key(digest);
    issues.dedup();
    Ok(issues)
}
