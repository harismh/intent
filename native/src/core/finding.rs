//! Explicit immutable finding dispositions; observations never mutate findings.
use super::{
    inputs,
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{util, Result};
use serde::Deserialize;
use serde_json::Value;
use std::{path::Path, process::Command};

#[derive(Deserialize)]
#[serde(untagged)]
enum ChangeSelection {
    Commit(String),
    Input(InputSelection),
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Open {
        id: String,
        subject: String,
        target: Option<String>,
        observed_revision: String,
        evidence: Vec<RecordSelection>,
        counterexample: String,
        blocking: Option<bool>,
        decision: Option<RecordSelection>,
        expected_store_revision: Option<String>,
    },
    Defer {
        id: String,
        expected_revision: String,
        reason: String,
        blocking: Option<bool>,
        decision: Option<RecordSelection>,
        expected_store_revision: Option<String>,
    },
    Resolve {
        id: String,
        expected_revision: String,
        resolution_kind: ResolutionKind,
        reason: String,
        correcting_change: ChangeSelection,
        evidence: Vec<RecordSelection>,
        decision: Option<RecordSelection>,
        expected_store_revision: Option<String>,
    },
    Supersede {
        id: String,
        expected_revision: String,
        successor: RecordSelection,
        reason: Option<String>,
        expected_store_revision: Option<String>,
    },
    Reopen {
        id: String,
        expected_revision: String,
        evidence: Vec<RecordSelection>,
        counterexample: String,
        reason: Option<String>,
        expected_store_revision: Option<String>,
    },
}

fn finding<'a>(record: &'a Record) -> Result<&'a FindingData> {
    match &record.content.payload {
        RecordData::Finding(data) => Ok(data),
        _ => Err(store::invalid("Record is not a finding")),
    }
}

fn existing(
    store: &Store,
    id: &str,
    expected: &str,
    store_revision: Option<&str>,
) -> Result<Record> {
    store.check_expected(store_revision)?;
    let record = store
        .head_record(id)?
        .ok_or_else(|| store::invalid("Unknown finding"))?;
    store::require(
        record.revision == expected,
        "Finding successor requires its exact current revision",
    )?;
    finding(&record)?;
    Ok(record)
}

fn scoped_evidence(
    store: &Store,
    selections: &[RecordSelection],
    subject: &str,
    target: Option<&str>,
    current: bool,
) -> Result<Vec<Record>> {
    store::require(!selections.is_empty(), "Finding evidence must not be empty")?;
    let records: Vec<_> = selections
        .iter()
        .map(|s| store.resolve(s))
        .collect::<Result<_>>()?;
    for record in &records {
        store::require(
            record.content.subject == subject && record.content.target.as_deref() == target,
            "Finding evidence must match its exact subject-target pair",
        )?;
        if current {
            store::require(
                inputs::record_diagnostics(store, record)?.is_empty(),
                "Finding evidence is stale or superseded",
            )?;
        }
    }
    Ok(records)
}

fn scoped_decision(
    store: &Store,
    selection: Option<&RecordSelection>,
    subject: &str,
    target: Option<&str>,
) -> Result<Record> {
    let selection = selection.ok_or_else(|| {
        store::invalid("This disposition requires a current scoped policy or intent decision")
    })?;
    let record = store.resolve(selection)?;
    store::require(
        record.content.subject == subject && record.content.target.as_deref() == target,
        "Decision must cover the exact finding scope",
    )?;
    store::require(
        matches!(&record.content.payload,RecordData::Decision(data) if data.status==DecisionStatus::Resolved),
        "Disposition requires a resolved intent decision",
    )?;
    store::require(
        inputs::record_diagnostics(store, &record)?.is_empty(),
        "Disposition decision is not current",
    )?;
    store::require(
        record.content.inputs.iter().any(|i| {
            matches!(
                i.kind,
                InputKind::Definition | InputKind::Source | InputKind::Configuration
            )
        }),
        "Disposition decision must retain its policy or canonical intent basis",
    )?;
    Ok(record)
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git").args(args).current_dir(root).output()?;
    store::require(
        output.status.success(),
        "Correcting change cannot be resolved from this Git authority",
    )?;
    Ok(output.stdout)
}

fn correction(
    store: &Store,
    selection: &ChangeSelection,
    evidence: &[Record],
    original_inputs: &[RetainedInput],
) -> Result<RetainedInput> {
    match selection {
        ChangeSelection::Input(input) => {
            store::require(
                matches!(
                    input.kind,
                    InputKind::Implementation
                        | InputKind::Candidate
                        | InputKind::Source
                        | InputKind::Definition
                ),
                "Correcting input has no change authority",
            )?;
            let input = inputs::capture(store, std::slice::from_ref(input))?.remove(0);
            store::require(
                !original_inputs.contains(&input),
                "Correcting change must identify a revised retained input",
            )?;
            Ok(input)
        }
        ChangeSelection::Commit(commit) => {
            store::nonempty(commit, "Correcting commit")?;
            let context = store.context()?;
            let resolved = String::from_utf8(git(
                &context.root,
                &["rev-parse", "--verify", &format!("{commit}^{{commit}}")],
            )?)
            .map_err(|e| store::invalid(e.to_string()))?
            .trim()
            .to_owned();
            store::require(
                resolved == *commit,
                "Correcting change must be the exact full Git commit identity",
            )?;
            git(
                &context.root,
                &["merge-base", "--is-ancestor", commit, "HEAD"],
            )?;
            let changed: Vec<_> = evidence
                .iter()
                .flat_map(|r| &r.content.inputs)
                .filter(|input| {
                    matches!(
                        input.kind,
                        InputKind::Implementation | InputKind::Source | InputKind::Definition
                    ) && input.resolver == "workspace"
                        && original_inputs.iter().any(|old| {
                            old.kind == input.kind
                                && old.key == input.key
                                && old.digest != input.digest
                        })
                })
                .collect();
            store::require(!changed.is_empty(),"Correcting commit needs evidence of a changed input addressing the original finding")?;
            for input in changed {
                let path = input
                    .path
                    .as_deref()
                    .ok_or_else(|| store::invalid("Correcting file input has no path"))?;
                let bytes = git(&context.root, &["show", &format!("{commit}:{path}")])?;
                store::require(
                    util::sha256(&bytes) == input.digest,
                    "Correcting commit differs from the current observed correction",
                )?;
            }
            Ok(RetainedInput {
                kind: InputKind::Candidate,
                key: commit.clone(),
                path: None,
                digest: resolved,
                resolver: "correction:workspace".into(),
            })
        }
    }
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    let content = match request {
        Request::Open {
            id,
            subject,
            target,
            observed_revision,
            evidence,
            counterexample,
            blocking,
            decision,
            expected_store_revision,
        } => {
            store.check_expected(expected_store_revision.as_deref())?;
            store::nonempty(&counterexample, "Counterexample")?;
            store::require(
                store.head_record(&id)?.is_none(),
                "Finding identity already exists",
            )?;
            let observations =
                scoped_evidence(store, &evidence, &subject, target.as_deref(), false)?;
            let captured = inputs::normalize(
                observations
                    .iter()
                    .flat_map(|r| r.content.inputs.clone())
                    .collect(),
            )?;
            store::require(
                captured.iter().any(|i| i.digest == observed_revision),
                "Observed revision must identify an exact input retained by the scoped evidence",
            )?;
            let references = observations
                .iter()
                .map(Record::reference)
                .collect::<Vec<_>>();
            let blocking = blocking.unwrap_or(true);
            let disposition = if !blocking {
                let decision =
                    scoped_decision(store, decision.as_ref(), &subject, target.as_deref())?;
                Some(FindingDisposition {
                    reason: "Explicit scoped nonblocking classification".into(),
                    resolution_kind: None,
                    correcting_change: None,
                    decision: Some(decision.reference()),
                    successor: None,
                })
            } else {
                None
            };
            let data = FindingData {
                status: FindingStatus::Open,
                observed_revision,
                counterexample,
                blocking,
                disposition,
            };
            RecordContent {
                schema: RECORD_SCHEMA.into(),
                id,
                predecessor: None,
                category: Category::Decided,
                subject,
                target,
                inputs: captured,
                evidence: references,
                limits: vec![],
                payload: RecordData::Finding(data),
            }
        }
        Request::Defer {
            id,
            expected_revision,
            reason,
            blocking,
            decision,
            expected_store_revision,
        } => {
            let old = existing(
                store,
                &id,
                &expected_revision,
                expected_store_revision.as_deref(),
            )?;
            let mut data = finding(&old)?.clone();
            store::require(
                data.status == FindingStatus::Open,
                "Only an open finding can be deferred",
            )?;
            store::nonempty(&reason, "Deferral reason")?;
            let next_blocking = blocking.unwrap_or(data.blocking);
            let decision = if !next_blocking {
                Some(
                    scoped_decision(
                        store,
                        decision.as_ref(),
                        &old.content.subject,
                        old.content.target.as_deref(),
                    )?
                    .reference(),
                )
            } else {
                None
            };
            data.status = FindingStatus::Deferred;
            data.blocking = next_blocking;
            data.disposition = Some(FindingDisposition {
                reason,
                resolution_kind: None,
                correcting_change: None,
                decision,
                successor: None,
            });
            RecordContent {
                predecessor: Some(old.revision.clone()),
                payload: RecordData::Finding(data),
                ..old.content
            }
        }
        Request::Resolve {
            id,
            expected_revision,
            resolution_kind,
            reason,
            correcting_change,
            evidence,
            decision,
            expected_store_revision,
        } => {
            let old = existing(
                store,
                &id,
                &expected_revision,
                expected_store_revision.as_deref(),
            )?;
            let mut data = finding(&old)?.clone();
            store::require(
                matches!(data.status, FindingStatus::Open | FindingStatus::Deferred),
                "Only an open or deferred finding can be resolved",
            )?;
            store::nonempty(&reason, "Resolution reason")?;
            let evidence = scoped_evidence(
                store,
                &evidence,
                &old.content.subject,
                old.content.target.as_deref(),
                true,
            )?;
            let runs:Vec<_>=evidence.iter().filter(|r|matches!(&r.content.payload,RecordData::TestObservation(d) if d.outcome==RunOutcome::Succeeded&&d.cessation==Cessation::Proven&&d.tests.as_ref().is_some_and(|c|c.total>0&&c.failed==0&&c.skipped==0))).collect();
            store::require(
                !runs.is_empty(),
                "Resolution requires a current successful native test observation",
            )?;
            let reviewed=evidence.iter().any(|record|matches!(&record.content.payload,RecordData::ImplementationReview(review) if review.verdict==Verdict::Approved&&review.resolved_findings.contains(&id)&&runs.iter().any(|run|record.content.evidence.contains(&run.reference()))));
            store::require(reviewed,"Resolution requires an explicit current implementation review naming this finding and pinning the new run")?;
            let mut original = old.clone();
            while let Some(previous) = &original.content.predecessor {
                original = store.record(&RecordReference {
                    id: original.content.id.clone(),
                    revision: previous.clone(),
                })?;
            }
            let original_inputs = &original.content.inputs;
            let change = correction(store, &correcting_change, &evidence, original_inputs)?;
            let intent = if resolution_kind == ResolutionKind::IntentChange {
                let decision = scoped_decision(
                    store,
                    decision.as_ref(),
                    &old.content.subject,
                    old.content.target.as_deref(),
                )?;
                store::require(decision.content.inputs.iter().any(|input|input.kind==InputKind::Definition && input.resolver=="canonical:workspace" && original_inputs.iter().any(|old|old.kind==input.kind&&old.key==input.key&&old.resolver==input.resolver&&old.digest!=input.digest)),"Intent-change resolution requires the revised canonical Allium definition basis")?;
                Some(decision.reference())
            } else {
                None
            };
            data.status = FindingStatus::Resolved;
            data.disposition = Some(FindingDisposition {
                reason,
                resolution_kind: Some(resolution_kind),
                correcting_change: Some(change.clone()),
                decision: intent,
                successor: None,
            });
            let mut captured = evidence
                .iter()
                .flat_map(|r| r.content.inputs.clone())
                .collect::<Vec<_>>();
            captured.push(change);
            RecordContent {
                predecessor: Some(old.revision.clone()),
                inputs: inputs::normalize(captured)?,
                evidence: evidence.iter().map(Record::reference).collect(),
                payload: RecordData::Finding(data),
                ..old.content
            }
        }
        Request::Reopen {
            id,
            expected_revision,
            evidence,
            counterexample,
            reason,
            expected_store_revision,
        } => {
            let old = existing(
                store,
                &id,
                &expected_revision,
                expected_store_revision.as_deref(),
            )?;
            let mut data = finding(&old)?.clone();
            store::require(
                matches!(
                    data.status,
                    FindingStatus::Deferred | FindingStatus::Resolved
                ),
                "Only a deferred or resolved finding can reopen",
            )?;
            store::nonempty(&counterexample, "New counterexample")?;
            if let Some(reason) = &reason {
                store::nonempty(reason, "Reopening reason")?;
            }
            let evidence = scoped_evidence(
                store,
                &evidence,
                &old.content.subject,
                old.content.target.as_deref(),
                true,
            )?;
            for record in &evidence {
                store::require(
                    store.introduced_after(&record.reference(), &old.reference())?,
                    "Reopening requires new evidence created after the current disposition",
                )?;
            }
            let counterevidence = evidence.iter().any(|record| match &record.content.payload {
                RecordData::TestObservation(data) => data.outcome == RunOutcome::Failed,
                RecordData::ImplementationReview(data) => data.verdict == Verdict::ChangesRequested,
                _ => false,
            });
            store::require(counterevidence,"Reopening requires a fresh counterexample observation or current adverse implementation review")?;
            let captured = inputs::normalize(
                evidence
                    .iter()
                    .flat_map(|r| r.content.inputs.clone())
                    .collect(),
            )?;
            data.status = FindingStatus::Open;
            data.blocking = true;
            data.counterexample = counterexample;
            data.disposition = None;
            if let Some(input) = captured
                .iter()
                .find(|i| matches!(i.kind, InputKind::Definition | InputKind::Source))
            {
                data.observed_revision = input.digest.clone();
            }
            RecordContent {
                predecessor: Some(old.revision.clone()),
                inputs: captured,
                evidence: evidence.iter().map(Record::reference).collect(),
                payload: RecordData::Finding(data),
                ..old.content
            }
        }
        Request::Supersede {
            id,
            expected_revision,
            successor,
            reason,
            expected_store_revision,
        } => {
            let old = existing(
                store,
                &id,
                &expected_revision,
                expected_store_revision.as_deref(),
            )?;
            let mut data = finding(&old)?.clone();
            store::require(
                data.status != FindingStatus::Superseded,
                "Superseded findings are terminal",
            )?;
            let successor = store.resolve(&successor)?;
            let next = finding(&successor)?;
            store::require(
                successor.content.id != id
                    && successor.pair() == old.pair()
                    && store.current_head(&successor),
                "Successor must be a distinct current finding for the exact affected scope",
            )?;
            store::require(
                matches!(next.status, FindingStatus::Open | FindingStatus::Deferred)
                    && (!data.blocking || next.blocking),
                "Successor must retain the active obligation and hold",
            )?;
            data.status = FindingStatus::Superseded;
            data.disposition = Some(FindingDisposition {
                reason: reason.unwrap_or_else(|| "Obligation retained by successor".into()),
                resolution_kind: None,
                correcting_change: None,
                decision: None,
                successor: Some(successor.reference()),
            });
            RecordContent {
                predecessor: Some(old.revision.clone()),
                payload: RecordData::Finding(data),
                ..old.content
            }
        }
    };
    store.response(store.publish(content)?)
}

pub(crate) fn block(record: &Record) -> Option<FindingBlock> {
    let RecordData::Finding(data) = &record.content.payload else {
        return None;
    };
    if !data.blocking || !matches!(data.status, FindingStatus::Open | FindingStatus::Deferred) {
        return None;
    }
    Some(FindingBlock{record:record.reference(),subject:record.content.subject.clone(),target:record.content.target.clone(),status:data.status.clone(),blocking:true,diagnostic:Diagnostic{code:DiagnosticCode::Unresolved,subject:record.content.subject.clone(),target:record.content.target.clone(),record:Some(record.reference()),input:None,expected_digest:None,current_digest:None,explanation:format!("Finding {} remains {:?}: {}",record.content.id,data.status,data.counterexample),next_action:"Resolve the finding with its correcting change and current scoped review evidence, or explicitly retain a permitted disposition".into()}})
}

pub(crate) fn supported_blocks(
    store: &Store,
    record: &Record,
    currentness: &inputs::Currentness<'_>,
) -> Result<Vec<FindingBlock>> {
    if let Some(block) = block(record) {
        return Ok(vec![block]);
    }
    let RecordData::Finding(data) = &record.content.payload else {
        return Ok(vec![]);
    };
    let diagnostics = if data.status == FindingStatus::Resolved {
        currentness.diagnostics(record)?
    } else if !data.blocking && matches!(data.status, FindingStatus::Open | FindingStatus::Deferred)
    {
        if let Some(reference) = data.disposition.as_ref().and_then(|d| d.decision.as_ref()) {
            currentness.diagnostics(&store.record(reference)?)?
        } else {
            return Err(store::invalid(
                "Nonblocking finding is missing its decision authority",
            ));
        }
    } else {
        return Ok(vec![]);
    };
    Ok(diagnostics.into_iter().map(|mut diagnostic| {
        let support = diagnostic.record.as_ref().map(|r|r.id.as_str()).unwrap_or("retained input").to_owned();
        diagnostic.explanation=format!("Finding {} has {:?} historical disposition, but support {} is no longer current: {}",record.content.id,data.status,support,diagnostic.explanation);
        diagnostic.subject=record.content.subject.clone();
        diagnostic.target=record.content.target.clone();
        diagnostic.record=Some(record.reference());
        diagnostic.next_action="Refresh and review the finding disposition against its exact counterexample and current scoped evidence".into();
        FindingBlock{record:record.reference(),subject:record.content.subject.clone(),target:record.content.target.clone(),status:data.status.clone(),blocking:true,diagnostic}
    }).collect())
}

pub(crate) fn blocks_in_store(store: &Store, pairs: &[SubjectTarget]) -> Result<Vec<FindingBlock>> {
    let records: Vec<_> = store
        .records()?
        .into_iter()
        .filter(|r| pairs.contains(&r.pair()))
        .collect();
    let currentness = inputs::Currentness::new(store, &records)?;
    let mut blocks = Vec::new();
    for record in &records {
        blocks.extend(supported_blocks(store, record, &currentness)?);
    }
    Ok(blocks)
}

pub fn blocking_findings_for_pairs(
    root: &Path,
    pairs: &[SubjectTarget],
) -> Result<Vec<FindingBlock>> {
    let path = root.join("intent-records");
    if !path.join("HEAD").exists() {
        return Ok(vec![]);
    }
    blocks_in_store(&Store::load(&path)?, pairs)
}

pub fn blocking_findings(
    root: &Path,
    subjects: &[String],
    targets: &[String],
) -> Result<Vec<FindingBlock>> {
    let path = root.join("intent-records");
    if !path.join("HEAD").exists() {
        return Ok(vec![]);
    }
    let store = Store::load(&path)?;
    let pairs = store
        .records()?
        .into_iter()
        .filter(|record| {
            (subjects.is_empty() || subjects.contains(&record.content.subject))
                && (targets.is_empty()
                    || record
                        .content
                        .target
                        .as_ref()
                        .is_some_and(|t| targets.contains(t)))
        })
        .map(|r| r.pair())
        .collect::<Vec<_>>();
    blocks_in_store(&store, &pairs)
}
