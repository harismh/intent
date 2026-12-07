//! Pure three-boundary freshness evaluator, baseline builder, and readiness gate.

use crate::ingest::REQUIRED_WITNESS_CHECKS;
use crate::path_util::{canonical_root, hash_file, resolve_existing_file};
use crate::runners::compute_runner_digest;
use intent_model::{
    AcceptedBasis, AdapterKind, AlliumSnapshot, Blocker, BlockerCode, Boundary, CaseId,
    CaseOutcome, Contributor, CoverageSummary, DecisionStatus, DeclarationKind, Digest,
    FindingStatus, InputPin, InputPinKind, IntentError, MeaningStatus, ObligationId,
    ObligationMapping, ObligationOrigin, ObservationState, PlannedObligation, RecordEnvelope,
    RecordPayload, RecordRef, ResolutionKind, Result, ReviewState, SpecSeverity, SubjectId,
    SupportRow, SupportState, TargetConfig, TargetId, TestBaselineData, Verdict, WitnessVerdict,
    WorkspaceAssessment, WorkspaceConfig,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Build a revision-pinned `TestBaselineData` and its `InputPin`s against the current workspace.
#[allow(clippy::too_many_arguments)]
pub fn build_test_baseline(
    root: &Path,
    config: &WorkspaceConfig,
    spec: &AlliumSnapshot,
    target_id: &TargetId,
    subjects: &[SubjectId],
    cases: &[CaseId],
    explicit_mappings: &[ObligationMapping],
    test_paths: &[String],
    helper_paths: &[String],
    author: Contributor,
    rationale: String,
) -> Result<(TestBaselineData, Vec<InputPin>)> {
    let target = config.targets.get(target_id).ok_or_else(|| {
        IntentError::NotFound(format!(
            "Target '{}' not found in workspace config",
            target_id
        ))
    })?;

    if cases.is_empty() {
        return Err(IntentError::InvalidInput(
            "Test baseline must declare at least one test case".into(),
        ));
    }
    if subjects.is_empty() {
        return Err(IntentError::InvalidInput(
            "Test baseline must cover at least one behavioral subject".into(),
        ));
    }

    let mut dedup_cases = Vec::new();
    let mut case_set = BTreeSet::new();
    for c in cases {
        if case_set.insert(c.clone()) {
            dedup_cases.push(c.clone());
        }
    }

    let mut dedup_subjects = Vec::new();
    let mut subject_closures = BTreeMap::new();
    for s in subjects {
        let decl = spec.declarations.get(s).ok_or_else(|| {
            IntentError::NotFound(format!("Subject '{}' not found in Allium snapshot", s))
        })?;
        if !decl.behavioral || !decl.kind.is_behavioral() {
            return Err(IntentError::InvalidInput(format!(
                "Subject '{}' ({:?}) is not a behavioral declaration",
                s, decl.kind
            )));
        }
        if subject_closures
            .insert(s.clone(), decl.closure_hash.clone())
            .is_none()
        {
            dedup_subjects.push(s.clone());
        }
    }

    let canon_root = canonical_root(root)?;
    let mut test_files = BTreeMap::new();
    for path in test_paths {
        let resolved = resolve_existing_file(root, &canon_root, path)?;
        test_files.insert(path.clone(), hash_file(&resolved)?);
    }

    let mut helper_files = BTreeMap::new();
    for path in helper_paths {
        if test_files.contains_key(path) {
            return Err(IntentError::InvalidInput(format!(
                "Path '{}' cannot be listed as both a test file and a helper file",
                path
            )));
        }
        let resolved = resolve_existing_file(root, &canon_root, path)?;
        helper_files.insert(path.clone(), hash_file(&resolved)?);
    }

    let mappings = if explicit_mappings.is_empty() {
        if dedup_subjects.len() != 1 {
            return Err(IntentError::InvalidInput(
                "explicit_mappings must be provided when baselining multiple subjects".into(),
            ));
        }
        let subj = &dedup_subjects[0];
        let decl = &spec.declarations[subj];
        let behavior_ob = decl
            .obligations
            .iter()
            .find(|o| o.origin == ObligationOrigin::DeclarationReview)
            .map(|o| o.id.clone())
            .unwrap_or_else(|| ObligationId::new("behavior").expect("non-empty"));

        dedup_cases
            .iter()
            .map(|case| ObligationMapping {
                subject: subj.clone(),
                against_closure: decl.closure_hash.clone(),
                obligation: behavior_ob.clone(),
                case: case.clone(),
            })
            .collect()
    } else {
        let mut validated = Vec::new();
        let mut seen = BTreeSet::new();
        for m in explicit_mappings {
            if !subject_closures.contains_key(&m.subject) {
                return Err(IntentError::InvalidInput(format!(
                    "Mapping references subject '{}' not in baseline subjects",
                    m.subject
                )));
            }
            if !case_set.contains(&m.case) {
                return Err(IntentError::InvalidInput(format!(
                    "Mapping references case '{}' not in baseline cases",
                    m.case
                )));
            }
            let decl = &spec.declarations[&m.subject];
            if m.against_closure != decl.closure_hash {
                return Err(IntentError::InvalidInput(format!(
                    "Mapping for '{}' pins stale closure {} (current {})",
                    m.subject, m.against_closure, decl.closure_hash
                )));
            }
            let has_explicit_ob = decl.obligations.iter().any(|o| o.id == m.obligation);
            let is_implicit_behavior = m.obligation.as_str() == "behavior"
                && !decl
                    .obligations
                    .iter()
                    .any(|o| o.origin == ObligationOrigin::DeclarationReview);
            if !has_explicit_ob && !is_implicit_behavior {
                return Err(IntentError::InvalidInput(format!(
                    "Obligation '{}' does not exist on subject '{}'",
                    m.obligation, m.subject
                )));
            }
            if seen.insert(m.clone()) {
                validated.push(m.clone());
            }
        }
        validated
    };

    let runner_digest = compute_runner_digest(target)?;

    let mut input_pins = Vec::new();
    for (subj, digest) in &subject_closures {
        input_pins.push(InputPin {
            kind: InputPinKind::SpecClosure,
            key: subj.as_str().to_string(),
            path: None,
            digest: digest.clone(),
        });
    }
    for (path, digest) in &test_files {
        input_pins.push(InputPin {
            kind: InputPinKind::TestFile,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    for (path, digest) in &helper_files {
        input_pins.push(InputPin {
            kind: InputPinKind::HelperFile,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    input_pins.push(InputPin {
        kind: InputPinKind::RunnerConfig,
        key: target_id.as_str().to_string(),
        path: None,
        digest: runner_digest.clone(),
    });

    let baseline = TestBaselineData {
        target: target_id.clone(),
        subject_closures,
        cases: dedup_cases,
        mappings,
        test_files,
        helper_files,
        runner_digest,
        author,
        rationale,
    };

    Ok((baseline, input_pins))
}

/// Evaluate the workspace across all three freshness boundaries and return a complete readiness assessment.
pub fn assess_workspace(
    root: &Path,
    config: &WorkspaceConfig,
    spec: &AlliumSnapshot,
    records: &[RecordEnvelope],
    store_head: Option<&Digest>,
    accepted: Option<&AcceptedBasis>,
) -> Result<WorkspaceAssessment> {
    let canon_root = canonical_root(root)?;
    let heads = collect_head_records(records);

    let mut blockers: Vec<Blocker> = Vec::new();

    // Module-level parse/analysis errors block discovery.
    for diag in &spec.module_diagnostics {
        if diag.severity == SpecSeverity::Error {
            blockers.push(Blocker {
                code: BlockerCode::SpecDiagnostic,
                boundary: Boundary::Discovery,
                subject: None,
                target: None,
                message: format!("{}:{}: {}", diag.file, diag.line, diag.message),
                next_action: format!("Fix Allium diagnostic in {}", diag.file),
                location: None,
            });
        }
    }

    // Extract active Selection heads.
    let mut selections = Vec::new();
    for rec in &heads {
        if let RecordPayload::Selection(ref sel) = rec.content.payload {
            selections.push(sel.clone());
        }
    }

    let behavioral_ids: Vec<SubjectId> = spec
        .declarations
        .values()
        .filter(|d| d.behavioral && d.kind.is_behavioral())
        .map(|d| d.id.clone())
        .collect();

    if behavioral_ids.is_empty() {
        let mut emitted_starter = false;
        for decl in spec.declarations.values() {
            for diag in &decl.diagnostics {
                if diag.severity == SpecSeverity::Error {
                    emitted_starter = true;
                    blockers.push(Blocker {
                        code: BlockerCode::SpecDiagnostic,
                        boundary: Boundary::Discovery,
                        subject: Some(decl.id.clone()),
                        target: None,
                        message: diag.message.clone(),
                        next_action: format!("Resolve Allium diagnostic in {}", decl.source.file),
                        location: Some(decl.source.clone()),
                    });
                }
            }
            if decl.kind == intent_model::DeclarationKind::OpenQuestion
                || !decl.open_questions.is_empty()
                || decl.meaning == MeaningStatus::Unresolved
            {
                emitted_starter = true;
                let q_msg = if decl.open_questions.is_empty() {
                    format!("Open question in declaration '{}'", decl.name)
                } else {
                    format!(
                        "Open question(s) in '{}': {}",
                        decl.name,
                        decl.open_questions.join("; ")
                    )
                };
                blockers.push(Blocker {
                    code: BlockerCode::OpenQuestion,
                    boundary: Boundary::Discovery,
                    subject: Some(decl.id.clone()),
                    target: None,
                    message: q_msg,
                    next_action: format!(
                        "Resolve open questions and author behavioral declarations in {}",
                        decl.source.file
                    ),
                    location: Some(decl.source.clone()),
                });
            }
        }
        if !emitted_starter {
            blockers.push(Blocker {
                code: BlockerCode::NoBehaviorSelected,
                boundary: Boundary::Discovery,
                subject: None,
                target: None,
                message: "No behavioral Allium declarations exist in workspace".into(),
                next_action: "Author behavioral Allium declarations and record a Selection".into(),
                location: None,
            });
        }
    } else if selections.is_empty() {
        let available: Vec<&str> = behavioral_ids.iter().map(|s| s.as_str()).collect();
        blockers.push(Blocker {
            code: BlockerCode::NoBehaviorSelected,
            boundary: Boundary::Discovery,
            subject: None,
            target: None,
            message: format!(
                "No behavior selected; available behavioral selectors: {}",
                available.join(", ")
            ),
            next_action: format!("Select a behavioral declaration from: {}", available.join(", ")),
            location: None,
        });
    }

    let mut selected_subjects = BTreeSet::new();
    for sel in &selections {
        match &sel.selected {
            None => {
                blockers.push(Blocker {
                    code: BlockerCode::UnselectedChoice,
                    boundary: Boundary::Discovery,
                    subject: Some(sel.intent.clone()),
                    target: None,
                    message: format!("Selection for intent '{}' has no chosen candidate", sel.intent),
                    next_action: format!("Choose a candidate for intent '{}'", sel.intent),
                    location: None,
                });
            }
            Some(chosen) => match spec.declarations.get(chosen) {
                None => {
                    blockers.push(Blocker {
                        code: BlockerCode::SpecDiagnostic,
                        boundary: Boundary::Discovery,
                        subject: Some(chosen.clone()),
                        target: None,
                        message: format!(
                            "Selected subject '{}' is not present in Allium snapshot",
                            chosen
                        ),
                        next_action: format!("Update selection or restore declaration '{}'", chosen),
                        location: None,
                    });
                }
                Some(decl) if !decl.behavioral || !decl.kind.is_behavioral() => {
                    blockers.push(Blocker {
                        code: BlockerCode::SpecDiagnostic,
                        boundary: Boundary::Discovery,
                        subject: Some(chosen.clone()),
                        target: None,
                        message: format!(
                            "Selected subject '{}' ({:?}) is not a behavioral declaration",
                            chosen, decl.kind
                        ),
                        next_action: "Select a behavioral declaration".into(),
                        location: Some(decl.source.clone()),
                    });
                }
                Some(_) => {
                    selected_subjects.insert(chosen.clone());
                }
            },
        }
    }

    // Active closure = union of closure of all selected subjects.
    // Unselected candidates outside active_closure never block readiness.
    let mut active_closure = BTreeSet::new();
    for s in &selected_subjects {
        if let Some(decl) = spec.declarations.get(s) {
            active_closure.insert(s.clone());
            active_closure.extend(decl.closure.iter().cloned());
        }
    }

    // Check spec diagnostics and open questions ONLY within active_closure.
    for subj_id in &active_closure {
        if let Some(decl) = spec.declarations.get(subj_id) {
            for diag in &decl.diagnostics {
                if diag.severity == SpecSeverity::Error {
                    blockers.push(Blocker {
                        code: BlockerCode::SpecDiagnostic,
                        boundary: Boundary::Discovery,
                        subject: Some(subj_id.clone()),
                        target: None,
                        message: diag.message.clone(),
                        next_action: format!("Fix diagnostic on '{}' in {}", decl.name, decl.source.file),
                        location: Some(decl.source.clone()),
                    });
                }
            }
            if decl.meaning == MeaningStatus::Conflicting {
                blockers.push(Blocker {
                    code: BlockerCode::SpecDiagnostic,
                    boundary: Boundary::Discovery,
                    subject: Some(subj_id.clone()),
                    target: None,
                    message: format!("Declaration '{}' has conflicting meaning", decl.name),
                    next_action: format!("Resolve conflicting definition in {}", decl.source.file),
                    location: Some(decl.source.clone()),
                });
            }
            if decl.meaning == MeaningStatus::Unresolved || !decl.open_questions.is_empty() {
                let closure_has_open_question = !decl.open_questions.is_empty()
                    || decl.kind == DeclarationKind::OpenQuestion
                    || decl.closure.iter().any(|cid| {
                        spec.declarations.get(cid).is_some_and(|member| {
                            member.kind == DeclarationKind::OpenQuestion
                                || !member.open_questions.is_empty()
                        })
                    });
                let (code, msg, next) = if !decl.open_questions.is_empty() {
                    (
                        BlockerCode::OpenQuestion,
                        format!(
                            "Declaration '{}' has open question(s): {}",
                            decl.name,
                            decl.open_questions.join("; ")
                        ),
                        format!("Resolve Allium open question(s) in {}", decl.source.file),
                    )
                } else if closure_has_open_question {
                    (
                        BlockerCode::OpenQuestion,
                        format!(
                            "Declaration '{}' is blocked by an open question in its closure",
                            decl.name
                        ),
                        format!("Resolve Allium open question(s) in {}", decl.source.file),
                    )
                } else {
                    (
                        BlockerCode::SpecDiagnostic,
                        format!("Declaration '{}' has unresolved Allium diagnostics", decl.name),
                        format!("Inspect Allium diagnostics in {}", decl.source.file),
                    )
                };
                blockers.push(Blocker {
                    code,
                    boundary: Boundary::Discovery,
                    subject: Some(subj_id.clone()),
                    target: None,
                    message: msg,
                    next_action: next,
                    location: Some(decl.source.clone()),
                });
            }
        }
    }

    // Applicable targets.
    let mut applicable_targets: Vec<TargetId> = Vec::new();
    let mut target_seen = BTreeSet::new();
    if !config.policy.required_targets.is_empty() {
        for t in &config.policy.required_targets {
            if target_seen.insert(t.clone()) {
                applicable_targets.push(t.clone());
            }
        }
    } else {
        for t in config.targets.keys() {
            if target_seen.insert(t.clone()) {
                applicable_targets.push(t.clone());
            }
        }
    }

    if applicable_targets.is_empty() {
        blockers.push(Blocker {
            code: BlockerCode::MissingTarget,
            boundary: Boundary::Implementation,
            subject: None,
            target: None,
            message: "No target configured in workspace".into(),
            next_action: "Configure at least one test target in intent.toml".into(),
            location: None,
        });
    } else {
        for t in &applicable_targets {
            if !config.targets.contains_key(t) {
                blockers.push(Blocker {
                    code: BlockerCode::MissingTarget,
                    boundary: Boundary::Implementation,
                    subject: None,
                    target: Some(t.clone()),
                    message: format!("Required target '{}' is missing from intent.toml", t),
                    next_action: format!("Define target '{}' in intent.toml", t),
                    location: None,
                });
            }
        }
    }

    // Check Open Decisions and Open/Deferred blocking Findings on active_closure.
    let mut open_findings: Vec<RecordRef> = Vec::new();
    for rec in &heads {
        match &rec.content.payload {
            RecordPayload::Decision(dec) => {
                if active_closure.contains(&rec.content.subject)
                    && dec.status == DecisionStatus::Open
                    && dec.blocking
                {
                    blockers.push(Blocker {
                        code: BlockerCode::OpenDecision,
                        boundary: Boundary::Discovery,
                        subject: Some(rec.content.subject.clone()),
                        target: rec.content.target.clone(),
                        message: format!(
                            "Blocking decision '{}' is open: {}",
                            rec.content.id, dec.question
                        ),
                        next_action: format!("Resolve decision '{}'", rec.content.id),
                        location: None,
                    });
                }
            }
            RecordPayload::Finding(finding) => {
                let target_matches = rec
                    .content
                    .target
                    .as_ref()
                    .is_none_or(|t| target_seen.is_empty() || target_seen.contains(t));
                if active_closure.contains(&rec.content.subject) && target_matches {
                    if matches!(
                        finding.status,
                        FindingStatus::Open | FindingStatus::Deferred
                    ) && finding.blocking
                    {
                        open_findings.push(rec.reference());
                        blockers.push(Blocker {
                            code: BlockerCode::OpenFinding,
                            boundary: Boundary::Implementation,
                            subject: Some(rec.content.subject.clone()),
                            target: rec.content.target.clone(),
                            message: format!(
                                "Blocking finding '{}' ({:?}): {}",
                                rec.content.id, finding.status, finding.counterexample
                            ),
                            next_action: format!(
                                "Resolve finding '{}' with a corrective change and disposition",
                                rec.content.id
                            ),
                            location: None,
                        });
                    } else if finding.status == FindingStatus::Resolved {
                        let valid_resolution = match finding.disposition.as_ref() {
                            Some(disp) => match disp.resolution_kind {
                                Some(ResolutionKind::ImplementationCorrection) => {
                                    disp.correcting_change.is_some()
                                        && !rec.content.evidence.is_empty()
                                }
                                Some(ResolutionKind::IntentChange) => {
                                    disp.decision.as_ref().is_some_and(|dec_ref| {
                                        heads.iter().any(|h| {
                                            h.content.id == dec_ref.id
                                                && matches!(
                                                    &h.content.payload,
                                                    RecordPayload::Decision(d)
                                                        if d.status == DecisionStatus::Resolved
                                                )
                                        })
                                    })
                                }
                                None => false,
                            },
                            None => false,
                        };
                        if !valid_resolution {
                            open_findings.push(rec.reference());
                            blockers.push(Blocker {
                                code: BlockerCode::OpenFinding,
                                boundary: Boundary::Implementation,
                                subject: Some(rec.content.subject.clone()),
                                target: rec.content.target.clone(),
                                message: format!(
                                    "Finding '{}' marked resolved without required supporting change/evidence or resolved decision",
                                    rec.content.id
                                ),
                                next_action: format!(
                                    "Update finding '{}' with valid resolution support",
                                    rec.content.id
                                ),
                                location: None,
                            });
                        }
                    } else if finding.status == FindingStatus::Superseded {
                        let has_successor = finding
                            .disposition
                            .as_ref()
                            .and_then(|d| d.successor.as_ref())
                            .is_some_and(|succ_ref| {
                                heads.iter().any(|h| {
                                    h.content.id == succ_ref.id
                                        && matches!(h.content.payload, RecordPayload::Finding(_))
                                })
                            });
                        if !has_successor {
                            open_findings.push(rec.reference());
                            blockers.push(Blocker {
                                code: BlockerCode::OpenFinding,
                                boundary: Boundary::Implementation,
                                subject: Some(rec.content.subject.clone()),
                                target: rec.content.target.clone(),
                                message: format!(
                                    "Finding '{}' marked superseded without an existing successor finding",
                                    rec.content.id
                                ),
                                next_action: format!(
                                    "Link finding '{}' to a valid successor finding",
                                    rec.content.id
                                ),
                                location: None,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Evaluated subjects: selected_subjects + any behavioral declaration in active_closure explicitly
    // covered by a baseline for an applicable target.
    let mut evaluated_subjects: BTreeSet<SubjectId> = selected_subjects.clone();
    for rec in &heads {
        if let RecordPayload::TestBaseline(ref tb) = rec.content.payload {
            if rec
                .content
                .target
                .as_ref()
                .is_some_and(|t| target_seen.contains(t))
            {
                for s in tb
                    .subject_closures
                    .keys()
                    .chain(tb.mappings.iter().map(|m| &m.subject))
                {
                    if active_closure.contains(s)
                        && spec
                            .declarations
                            .get(s)
                            .is_some_and(|d| d.behavioral && d.kind.is_behavioral())
                    {
                        evaluated_subjects.insert(s.clone());
                    }
                }
            }
        }
    }

    // Precompute current runner digests for configured applicable targets.
    let mut runner_digests: BTreeMap<TargetId, Digest> = BTreeMap::new();
    for t in &applicable_targets {
        if let Some(cfg) = config.targets.get(t) {
            runner_digests.insert(t.clone(), compute_runner_digest(cfg)?);
        }
    }

    // Evaluate Three-Boundary Freshness Matrix.
    let mut rows: Vec<SupportRow> = Vec::new();
    let mut disk_cache: BTreeMap<String, Option<Digest>> = BTreeMap::new();
    let mut passing_observations = BTreeSet::new();

    for subj in &evaluated_subjects {
        let Some(decl) = spec.declarations.get(subj) else {
            continue;
        };
        let obligations = obligations_for_declaration(decl);

        for ob in &obligations {
            for target_id in &applicable_targets {
                let Some(target_cfg) = config.targets.get(target_id) else {
                    continue;
                };
                let current_runner = &runner_digests[target_id];

                let baseline_env = find_latest_baseline(&heads, subj, &ob.id, target_id);
                let (mapping, cases) = evaluate_mapping(baseline_env, subj, &ob.id, &decl.closure_hash);

                let review = evaluate_review(
                    root,
                    &canon_root,
                    spec,
                    &heads,
                    baseline_env,
                    mapping,
                    current_runner,
                    &mut disk_cache,
                );

                let obs_env = find_latest_observation(&heads, subj, target_id);
                let observation = evaluate_observation(
                    root,
                    &canon_root,
                    spec,
                    target_cfg,
                    subj,
                    obs_env,
                    baseline_env.and_then(|b| match &b.content.payload {
                        RecordPayload::TestBaseline(tb) => Some(tb),
                        _ => None,
                    }),
                    mapping,
                    &cases,
                    current_runner,
                    &mut disk_cache,
                );

                let passing = mapping == SupportState::Proposed
                    && (!config.policy.require_review || review == ReviewState::Approved)
                    && observation == ObservationState::Passed;
                if config.policy.require_witness && observation == ObservationState::Passed {
                    passing_observations.extend(obs_env.map(|env| &env.revision));
                }

                emit_row_blockers(
                    &mut blockers,
                    subj,
                    &ob.id,
                    target_id,
                    config.policy.require_review,
                    mapping,
                    review,
                    observation,
                );

                rows.push(SupportRow {
                    subject: subj.clone(),
                    obligation: ob.id.clone(),
                    origin: ob.origin,
                    target: target_id.clone(),
                    cases,
                    mapping,
                    review,
                    observation,
                    passing,
                });
            }
        }
    }

    // CoverageSummary across all rows.
    let mut coverage = CoverageSummary {
        planner_total: 0,
        planner_mapped: 0,
        planner_reviewed: 0,
        planner_passing: 0,
        declaration_total: 0,
        declaration_reviewed: 0,
        declaration_passing: 0,
    };
    for row in &rows {
        match row.origin {
            ObligationOrigin::AlliumPlan => {
                coverage.planner_total += 1;
                if row.mapping == SupportState::Proposed {
                    coverage.planner_mapped += 1;
                }
                if row.review == ReviewState::Approved {
                    coverage.planner_reviewed += 1;
                }
                if row.passing {
                    coverage.planner_passing += 1;
                }
            }
            ObligationOrigin::DeclarationReview => {
                coverage.declaration_total += 1;
                if row.review == ReviewState::Approved {
                    coverage.declaration_reviewed += 1;
                }
                if row.passing {
                    coverage.declaration_passing += 1;
                }
            }
        }
    }

    // Witness gate when policy.require_witness is enabled.
    if config.policy.require_witness {
        evaluate_witness_gate(
            &mut blockers,
            &heads,
            spec,
            &evaluated_subjects,
            &applicable_targets,
            &passing_observations,
        );
    }

    let implementation_ready = !selected_subjects.is_empty()
        && !applicable_targets.is_empty()
        && !blockers
            .iter()
            .any(|b| matches!(b.boundary, Boundary::Discovery | Boundary::Implementation));

    let adoption_ready = implementation_ready
        && !rows.is_empty()
        && rows.iter().all(|r| r.passing)
        && blockers.is_empty();

    let next_action = if let Some(first) = blockers.first() {
        first.next_action.clone()
    } else if adoption_ready {
        "Candidate satisfies all readiness gates and is ready for Git adoption.".into()
    } else {
        "Select a behavioral subject and run configured tests.".into()
    };

    Ok(WorkspaceAssessment {
        schema: "intent-assessment/2".into(),
        namespace: config.namespace.clone(),
        spec_fingerprint: spec.fingerprint.clone(),
        store_head: store_head.cloned(),
        selections,
        selected_subjects,
        active_closure,
        coverage,
        rows,
        open_findings,
        implementation_ready,
        adoption_ready,
        blockers,
        next_action,
        accepted: accepted.cloned(),
    })
}

fn collect_head_records(records: &[RecordEnvelope]) -> Vec<&RecordEnvelope> {
    let mut predecessors: BTreeSet<&Digest> = BTreeSet::new();
    for rec in records {
        if let Some(ref pred) = rec.content.predecessor {
            predecessors.insert(pred);
        }
    }

    let mut latest_by_id: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, rec) in records.iter().enumerate() {
        if !predecessors.contains(&rec.revision) {
            latest_by_id.insert(rec.content.id.as_str(), idx);
        }
    }

    let mut indices: Vec<usize> = latest_by_id.into_values().collect();
    indices.sort_unstable();
    indices.into_iter().map(|i| &records[i]).collect()
}

fn obligations_for_declaration(decl: &intent_model::DeclarationInfo) -> Vec<PlannedObligation> {
    let has_decl_review = decl
        .obligations
        .iter()
        .any(|o| o.origin == ObligationOrigin::DeclarationReview);
    if has_decl_review {
        decl.obligations.clone()
    } else {
        let mut list = Vec::with_capacity(decl.obligations.len() + 1);
        list.push(PlannedObligation {
            id: ObligationId::new("behavior").expect("non-empty"),
            origin: ObligationOrigin::DeclarationReview,
            category: "behavior".into(),
            description: format!("Behavioral review of {}", decl.name),
            derivation_hash: decl.closure_hash.clone(),
        });
        list.extend(decl.obligations.iter().cloned());
        list
    }
}

fn find_latest_baseline<'a>(
    heads: &[&'a RecordEnvelope],
    subject: &SubjectId,
    obligation: &ObligationId,
    target: &TargetId,
) -> Option<&'a RecordEnvelope> {
    let mut fallback: Option<&'a RecordEnvelope> = None;
    for rec in heads.iter().rev() {
        if rec.content.target.as_ref() != Some(target) {
            continue;
        }
        if let RecordPayload::TestBaseline(ref tb) = rec.content.payload {
            let covers_subject = tb.subject_closures.contains_key(subject)
                || tb.mappings.iter().any(|m| &m.subject == subject);
            if !covers_subject {
                continue;
            }
            if tb
                .mappings
                .iter()
                .any(|m| &m.subject == subject && &m.obligation == obligation)
            {
                return Some(rec);
            }
            if fallback.is_none() {
                fallback = Some(rec);
            }
        }
    }
    fallback
}

fn evaluate_mapping(
    baseline_env: Option<&RecordEnvelope>,
    subject: &SubjectId,
    obligation: &ObligationId,
    current_closure: &Digest,
) -> (SupportState, Vec<CaseId>) {
    let Some(env) = baseline_env else {
        return (SupportState::Missing, Vec::new());
    };
    let RecordPayload::TestBaseline(ref tb) = env.content.payload else {
        return (SupportState::Missing, Vec::new());
    };

    let mut cases = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stale = tb
        .subject_closures
        .get(subject)
        .is_some_and(|h| h != current_closure);

    for m in &tb.mappings {
        if &m.subject == subject && &m.obligation == obligation {
            if &m.against_closure != current_closure {
                stale = true;
            }
            if seen.insert(m.case.clone()) {
                cases.push(m.case.clone());
            }
        }
    }

    if cases.is_empty() {
        (SupportState::Missing, cases)
    } else if stale {
        (SupportState::Stale, cases)
    } else {
        (SupportState::Proposed, cases)
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_review(
    root: &Path,
    canon_root: &Path,
    spec: &AlliumSnapshot,
    heads: &[&RecordEnvelope],
    baseline_env: Option<&RecordEnvelope>,
    mapping: SupportState,
    current_runner: &Digest,
    disk_cache: &mut BTreeMap<String, Option<Digest>>,
) -> ReviewState {
    if mapping == SupportState::Missing {
        return ReviewState::Missing;
    }
    let Some(b_env) = baseline_env else {
        return ReviewState::Missing;
    };
    let RecordPayload::TestBaseline(ref tb) = b_env.content.payload else {
        return ReviewState::Missing;
    };

    let b_ref = b_env.reference();
    let latest_review = heads.iter().rev().find_map(|rec| match &rec.content.payload {
        RecordPayload::TestReview(tr) if tr.baseline == b_ref => Some(tr),
        _ => None,
    });

    let Some(review) = latest_review else {
        return ReviewState::Missing;
    };

    if review.verdict != Verdict::Approved || review.reviewer.id == tb.author.id {
        return ReviewState::Adverse;
    }

    if mapping == SupportState::Stale {
        return ReviewState::Stale;
    }

    // Check all subject closures pinned by the baseline against current comment-insensitive closure hashes.
    for (subj, pinned_hash) in &tb.subject_closures {
        if spec
            .declarations
            .get(subj)
            .is_none_or(|d| &d.closure_hash != pinned_hash)
        {
            return ReviewState::Stale;
        }
    }

    // Check test_files and helper_files on disk; implementation files are intentionally ignored here.
    for (path, pinned_hash) in tb.test_files.iter().chain(tb.helper_files.iter()) {
        if !disk_file_matches(root, canon_root, path, pinned_hash, disk_cache) {
            return ReviewState::Stale;
        }
    }

    if &tb.runner_digest != current_runner {
        return ReviewState::Stale;
    }

    ReviewState::Approved
}

fn find_latest_observation<'a>(
    heads: &[&'a RecordEnvelope],
    subject: &SubjectId,
    target: &TargetId,
) -> Option<&'a RecordEnvelope> {
    heads.iter().rev().copied().find(|rec| {
        if rec.content.target.as_ref() != Some(target) {
            return false;
        }
        if !matches!(rec.content.payload, RecordPayload::TestObservation(_)) {
            return false;
        }
        &rec.content.subject == subject
            || rec
                .content
                .inputs
                .iter()
                .any(|p| p.kind == InputPinKind::SpecClosure && p.key == subject.as_str())
    })
}

#[allow(clippy::too_many_arguments)]
fn evaluate_observation(
    root: &Path,
    canon_root: &Path,
    spec: &AlliumSnapshot,
    target_cfg: &TargetConfig,
    subject: &SubjectId,
    obs_env: Option<&RecordEnvelope>,
    baseline: Option<&TestBaselineData>,
    mapping: SupportState,
    mapped_cases: &[CaseId],
    current_runner: &Digest,
    disk_cache: &mut BTreeMap<String, Option<Digest>>,
) -> ObservationState {
    let Some(env) = obs_env else {
        return ObservationState::Missing;
    };
    let RecordPayload::TestObservation(ref obs) = env.content.payload else {
        return ObservationState::Missing;
    };

    if obs.adapter == AdapterKind::ExitStatus || !obs.coverage_verified {
        return ObservationState::Unverified;
    }

    // Verify all InputPins on the observation match current spec, disk files, and runner config.
    let mut has_subject_pin = false;
    let mut pinned_files: BTreeMap<&str, &Digest> = BTreeMap::new();
    let mut has_runner_pin = false;

    for pin in &env.content.inputs {
        match pin.kind {
            InputPinKind::SpecClosure => {
                if pin.key == subject.as_str() {
                    has_subject_pin = true;
                }
                let Ok(subj_id) = SubjectId::new(pin.key.clone()) else {
                    return ObservationState::Stale;
                };
                if spec
                    .declarations
                    .get(&subj_id)
                    .is_none_or(|d| d.closure_hash != pin.digest)
                {
                    return ObservationState::Stale;
                }
            }
            InputPinKind::SpecOwn => {
                let Ok(subj_id) = SubjectId::new(pin.key.clone()) else {
                    return ObservationState::Stale;
                };
                if spec
                    .declarations
                    .get(&subj_id)
                    .is_none_or(|d| d.own_hash != pin.digest)
                {
                    return ObservationState::Stale;
                }
            }
            InputPinKind::TestFile | InputPinKind::HelperFile | InputPinKind::ImplementationFile => {
                let path = pin.path.as_deref().unwrap_or(pin.key.as_str());
                pinned_files.insert(path, &pin.digest);
                if !disk_file_matches(root, canon_root, path, &pin.digest, disk_cache) {
                    return ObservationState::Stale;
                }
            }
            InputPinKind::RunnerConfig => {
                has_runner_pin = true;
                if &pin.digest != current_runner {
                    return ObservationState::Stale;
                }
            }
            InputPinKind::RecordRev | InputPinKind::GitCommit | InputPinKind::ToolBinary => {}
        }
    }

    if !has_subject_pin || !has_runner_pin {
        return ObservationState::Stale;
    }

    // Also ensure all current target artifacts and baseline test/helper files are covered by the observation's pins.
    for artifact in &target_cfg.artifacts {
        match pinned_files.get(artifact.as_str()) {
            Some(d) if disk_file_matches(root, canon_root, artifact, d, disk_cache) => {}
            _ => return ObservationState::Stale,
        }
    }
    if let Some(tb) = baseline {
        for (path, hash) in tb.test_files.iter().chain(tb.helper_files.iter()) {
            match pinned_files.get(path.as_str()) {
                Some(d) if *d == hash => {}
                _ => return ObservationState::Stale,
            }
        }
    }

    if mapping == SupportState::Missing || mapped_cases.is_empty() {
        return match obs.outcome {
            intent_model::RunOutcome::Failed => ObservationState::Failed,
            _ => ObservationState::Missing,
        };
    }

    let mut observed_by_id: BTreeMap<&CaseId, CaseOutcome> = BTreeMap::new();
    for c in &obs.cases {
        observed_by_id.insert(&c.id, c.outcome);
    }

    for required_case in mapped_cases {
        match observed_by_id.get(required_case) {
            Some(CaseOutcome::Passed) => {}
            Some(CaseOutcome::Failed) | Some(CaseOutcome::Skipped) | None => {
                return ObservationState::Failed;
            }
        }
    }

    ObservationState::Passed
}

fn disk_file_matches(
    root: &Path,
    canon_root: &Path,
    rel: &str,
    expected: &Digest,
    cache: &mut BTreeMap<String, Option<Digest>>,
) -> bool {
    let actual = cache.entry(rel.to_string()).or_insert_with(|| {
        resolve_existing_file(root, canon_root, rel)
            .ok()
            .and_then(|p| hash_file(&p).ok())
    });
    actual.as_ref() == Some(expected)
}

#[allow(clippy::too_many_arguments)]
fn emit_row_blockers(
    blockers: &mut Vec<Blocker>,
    subject: &SubjectId,
    obligation: &ObligationId,
    target: &TargetId,
    require_review: bool,
    mapping: SupportState,
    review: ReviewState,
    observation: ObservationState,
) {
    match mapping {
        SupportState::Missing => blockers.push(Blocker {
            code: BlockerCode::MissingMapping,
            boundary: Boundary::Implementation,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Obligation '{}' on '{}' has no test mapping for target '{}'",
                obligation, subject, target
            ),
            next_action: format!(
                "Map obligation '{}' on '{}' to test case(s) for target '{}'",
                obligation, subject, target
            ),
            location: None,
        }),
        SupportState::Stale => blockers.push(Blocker {
            code: BlockerCode::StaleMapping,
            boundary: Boundary::Implementation,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Test mapping for obligation '{}' on '{}' (target '{}') targets an older spec closure",
                obligation, subject, target
            ),
            next_action: format!(
                "Update test baseline mapping '{}' on '{}' for target '{}'",
                obligation, subject, target
            ),
            location: None,
        }),
        SupportState::Proposed => {}
    }

    match review {
        ReviewState::Adverse => blockers.push(Blocker {
            code: BlockerCode::AdverseReview,
            boundary: Boundary::Implementation,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Test review for '{}' on target '{}' did not approve the baseline",
                subject, target
            ),
            next_action: format!(
                "Address adverse review feedback and approve a new test baseline for '{}' on '{}'",
                subject, target
            ),
            location: None,
        }),
        ReviewState::Missing if require_review && mapping != SupportState::Missing => {
            blockers.push(Blocker {
                code: BlockerCode::MissingReview,
                boundary: Boundary::Implementation,
                subject: Some(subject.clone()),
                target: Some(target.clone()),
                message: format!(
                    "Test baseline for '{}' on target '{}' has not been independently reviewed",
                    subject, target
                ),
                next_action: format!(
                    "Record an independent TestReview approving the baseline for '{}' on '{}'",
                    subject, target
                ),
                location: None,
            })
        }
        ReviewState::Stale if require_review => blockers.push(Blocker {
            code: BlockerCode::StaleReview,
            boundary: Boundary::Implementation,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Test review for '{}' on target '{}' is stale after spec, test, helper, or runner changes",
                subject, target
            ),
            next_action: format!(
                "Rebuild and independently re-review the test baseline for '{}' on '{}'",
                subject, target
            ),
            location: None,
        }),
        _ => {}
    }

    match observation {
        ObservationState::Missing => blockers.push(Blocker {
            code: BlockerCode::MissingObservation,
            boundary: Boundary::Adoption,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "No passing test observation recorded for '{}' ({}) on target '{}'",
                subject, obligation, target
            ),
            next_action: format!("Run test target '{}'", target),
            location: None,
        }),
        ObservationState::Unverified => blockers.push(Blocker {
            code: BlockerCode::MissingObservation,
            boundary: Boundary::Adoption,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Latest observation for '{}' on target '{}' lacks verified per-case coverage",
                subject, target
            ),
            next_action: format!(
                "Run target '{}' with a structured per-case adapter",
                target
            ),
            location: None,
        }),
        ObservationState::Stale => blockers.push(Blocker {
            code: BlockerCode::StaleObservation,
            boundary: Boundary::Adoption,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Latest test observation for '{}' on target '{}' is stale relative to current inputs",
                subject, target
            ),
            next_action: format!("Re-run test target '{}'", target),
            location: None,
        }),
        ObservationState::Failed => blockers.push(Blocker {
            code: BlockerCode::FailedObservation,
            boundary: Boundary::Adoption,
            subject: Some(subject.clone()),
            target: Some(target.clone()),
            message: format!(
                "Mapped test case(s) for '{}' ({}) failed on target '{}'",
                subject, obligation, target
            ),
            next_action: format!("Fix failing test(s) and re-run target '{}'", target),
            location: None,
        }),
        ObservationState::Passed => {}
    }
}

fn evaluate_witness_gate(
    blockers: &mut Vec<Blocker>,
    heads: &[&RecordEnvelope],
    spec: &AlliumSnapshot,
    evaluated_subjects: &BTreeSet<SubjectId>,
    applicable_targets: &[TargetId],
    passing_observations: &BTreeSet<&Digest>,
) {
    let latest_receipt = heads.iter().rev().find_map(|rec| match &rec.content.payload {
        RecordPayload::LoopReceipt(lr) => Some(lr),
        _ => None,
    });

    let Some(receipt) = latest_receipt else {
        blockers.push(Blocker {
            code: BlockerCode::MissingWitness,
            boundary: Boundary::Adoption,
            subject: None,
            target: None,
            message: "Policy requires a current Allium loop witness receipt".into(),
            next_action: "Run the Allium loop witness and ingest .allium-loop artifacts".into(),
            location: None,
        });
        return;
    };

    let subjects_match = evaluated_subjects.iter().all(|s| {
        spec.declarations
            .get(s)
            .is_some_and(|d| receipt.subject_closures.get(s) == Some(&d.closure_hash))
    });
    let targets_match = applicable_targets
        .iter()
        .all(|t| receipt.targets.contains(t));
    let checks_pass = REQUIRED_WITNESS_CHECKS
        .iter()
        .all(|name| receipt.checks.get(*name) == Some(&true));
    let observations_match = !passing_observations.is_empty()
        && passing_observations
            .iter()
            .all(|revision| receipt.witnessed_observations.contains(*revision));

    if receipt.verdict != WitnessVerdict::WitnessPass
        || !subjects_match
        || !targets_match
        || !checks_pass
        || !observations_match
        || !receipt.blockers.is_empty()
    {
        blockers.push(Blocker {
            code: BlockerCode::StaleWitness,
            boundary: Boundary::Adoption,
            subject: None,
            target: None,
            message: "Allium loop witness receipt is blocked, stale, or missing explicit coverage of current passing test observations".into(),
            next_action: "Run the Allium witness against the current test observations and ingest its receipt".into(),
            location: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runners::execute_target;
    use intent_model::{
        BlobRef, ContributorKind, DecisionData, FindingData, LoopReceiptData,
        RecordPayload, RunOutcome, SelectionData, SourceAnchor, TestReviewData,
        ToolchainProvenance, UnsignedRecord, WorkspacePolicy,
    };
    use std::fs;
    use tempfile::TempDir;

    fn human(id: &str) -> Contributor {
        Contributor {
            id: id.into(),
            kind: ContributorKind::Human,
        }
    }

    fn agent(id: &str) -> Contributor {
        Contributor {
            id: id.into(),
            kind: ContributorKind::Agent,
        }
    }

    fn mem_blob_store() -> impl FnMut(&[u8], &str) -> Result<BlobRef> {
        |bytes: &[u8], media_type: &str| {
            Ok(BlobRef {
                digest: Digest::from_bytes(bytes),
                byte_length: bytes.len() as u64,
                media_type: media_type.to_string(),
            })
        }
    }

    fn seal_record(
        id: &str,
        predecessor: Option<Digest>,
        subject: &SubjectId,
        target: Option<TargetId>,
        inputs: Vec<InputPin>,
        payload: RecordPayload,
    ) -> RecordEnvelope {
        RecordEnvelope::seal(UnsignedRecord {
            schema: "intent-record/2".into(),
            id: id.into(),
            predecessor,
            origin: payload.origin(),
            subject: subject.clone(),
            target,
            inputs,
            evidence: Vec::new(),
            limits: Vec::new(),
            payload,
        })
        .unwrap()
    }

    fn make_decl(
        id: &str,
        closure_seed: &[u8],
        meaning: MeaningStatus,
        open_questions: Vec<String>,
        obligations: Vec<PlannedObligation>,
    ) -> intent_model::DeclarationInfo {
        let subj = SubjectId::new(id).unwrap();
        let mut closure = BTreeSet::new();
        closure.insert(subj.clone());
        let hash = Digest::from_bytes(closure_seed);
        intent_model::DeclarationInfo {
            id: subj,
            locator: format!("spec.allium#Rule:{}", id),
            name: id.into(),
            kind: intent_model::DeclarationKind::Rule,
            behavioral: true,
            source: SourceAnchor {
                file: "spec.allium".into(),
                line: 1,
                column: 1,
                byte_start: 0,
                byte_end: 20,
                selector: id.into(),
            },
            own_hash: hash.clone(),
            direct_dependencies: BTreeSet::new(),
            closure,
            closure_hash: hash,
            meaning,
            open_questions,
            diagnostics: Vec::new(),
            obligations,
        }
    }

    fn setup_python_workspace(dir: &Path) -> (WorkspaceConfig, TargetId, TargetConfig) {
        fs::write(
            dir.join("app.py"),
            "def add(a, b):\n    return a + b\n",
        )
        .unwrap();
        fs::write(
            dir.join("tests.py"),
            "import json, sys, app\nreq = json.load(sys.stdin)\nassert app.add(1, 2) == 3\nres = [{'check_id': c['id'], 'outcome': 'passed'} for c in req['checks']]\nprint(json.dumps({'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}))\n",
        )
        .unwrap();
        let target_id = TargetId::new("python").unwrap();
        let target_cfg = TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["tests.py".into(), "app.py".into()],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let mut targets = BTreeMap::new();
        targets.insert(target_id.clone(), target_cfg.clone());
        let cfg = WorkspaceConfig {
            schema: "intent-config/2".into(),
            namespace: "test.ns".into(),
            specs: vec!["spec.allium".into()],
            aliases: BTreeMap::new(),
            policy: WorkspacePolicy {
                accepted_ref: "refs/heads/intent-accepted".into(),
                require_review: true,
                require_witness: false,
                required_targets: vec![target_id.clone()],
            },
            targets,
        };
        (cfg, target_id, target_cfg)
    }

    fn snapshot_with_decls(decls: Vec<intent_model::DeclarationInfo>, fp: &[u8]) -> AlliumSnapshot {
        let mut declarations = BTreeMap::new();
        for d in decls {
            declarations.insert(d.id.clone(), d);
        }
        AlliumSnapshot {
            toolchain: ToolchainProvenance {
                parser_version: "3.6.1".into(),
                parser_revision: "rev".into(),
                lock_sha256: Digest::from_bytes(b"lock"),
                vendor_sha256: Digest::from_bytes(b"vendor"),
            },
            files: BTreeMap::new(),
            declarations,
            relations: Vec::new(),
            module_diagnostics: Vec::new(),
            unlinked_spec_files: Vec::new(),
            fingerprint: Digest::from_bytes(fp),
        }
    }

    #[test]
    fn three_boundary_freshness_preserves_review_on_impl_edit_and_stales_on_test_edit() {
        let dir = TempDir::new().unwrap();
        let (cfg, target_id, target_cfg) = setup_python_workspace(dir.path());
        let main_id = SubjectId::new("math.add").unwrap();
        let intent_id = SubjectId::new("math.intent").unwrap();
        let case_id = CaseId::new("math.add.basic").unwrap();

        let spec = snapshot_with_decls(
            vec![make_decl(
                "math.add",
                b"add-v1",
                MeaningStatus::Resolved,
                vec![],
                vec![],
            )],
            b"fp1",
        );

        let sel_rec = seal_record(
            "sel-1",
            None,
            &intent_id,
            None,
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![main_id.clone()],
                selected: Some(main_id.clone()),
                rationale: "Pick add".into(),
                contributor: human("alice"),
                relationships: Vec::new(),
            }),
        );

        let (baseline_data, baseline_pins) = build_test_baseline(
            dir.path(),
            &cfg,
            &spec,
            &target_id,
            std::slice::from_ref(&main_id),
            std::slice::from_ref(&case_id),
            &[],
            &["tests.py".into()],
            &[],
            agent("coder"),
            "Baseline add test".into(),
        )
        .unwrap();

        let baseline_rec = seal_record(
            "base-1",
            None,
            &main_id,
            Some(target_id.clone()),
            baseline_pins,
            RecordPayload::TestBaseline(baseline_data.clone()),
        );

        let review_rec = seal_record(
            "rev-1",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: baseline_rec.reference(),
                verdict: Verdict::Approved,
                author: agent("coder"),
                reviewer: human("bob"),
                summary: "Tests faithfully encode math.add".into(),
                expectations: None,
                coverage_notes: None,
            }),
        );

        // Before running tests: implementation_ready == true, adoption_ready == false.
        let pre_run = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[sel_rec.clone(), baseline_rec.clone(), review_rec.clone()],
            None,
            None,
        )
        .unwrap();
        assert!(pre_run.implementation_ready);
        assert!(!pre_run.adoption_ready);
        assert_eq!(pre_run.rows[0].mapping, SupportState::Proposed);
        assert_eq!(pre_run.rows[0].review, ReviewState::Approved);
        assert_eq!(pre_run.rows[0].observation, ObservationState::Missing);

        // Run tests -> everything passes and adoption_ready == true.
        let mut closures = BTreeMap::new();
        closures.insert(main_id.clone(), spec.declarations[&main_id].closure_hash.clone());
        let run = execute_target(
            dir.path(),
            &target_id,
            &target_cfg,
            &closures,
            &baseline_data.test_files,
            &baseline_data.helper_files,
            std::slice::from_ref(&case_id),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Succeeded);
        let obs_rec = seal_record(
            "obs-1",
            None,
            &main_id,
            Some(target_id.clone()),
            run.input_pins,
            RecordPayload::TestObservation(run.observation),
        );

        let records = vec![
            sel_rec.clone(),
            baseline_rec.clone(),
            review_rec.clone(),
            obs_rec.clone(),
        ];
        let ready = assess_workspace(dir.path(), &cfg, &spec, &records, None, None).unwrap();
        assert!(ready.implementation_ready);
        assert!(ready.adoption_ready);
        assert!(ready.rows[0].passing);

        // Comment-only spec edit changes spec.fingerprint while keeping closure_hash identical -> still ready!
        let comment_only_spec = snapshot_with_decls(
            vec![make_decl(
                "math.add",
                b"add-v1",
                MeaningStatus::Resolved,
                vec![],
                vec![],
            )],
            b"fp-comment-edit",
        );
        let after_comment =
            assess_workspace(dir.path(), &cfg, &comment_only_spec, &records, None, None).unwrap();
        assert!(after_comment.adoption_ready);
        assert_eq!(after_comment.rows[0].review, ReviewState::Approved);
        assert_eq!(after_comment.rows[0].observation, ObservationState::Passed);

        // Edit IMPLEMENTATION file (`app.py`): Review MUST stay Approved; Observation MUST become Stale!
        fs::write(
            dir.path().join("app.py"),
            "def add(a, b):\n    return (a + b)\n",
        )
        .unwrap();
        let after_impl =
            assess_workspace(dir.path(), &cfg, &spec, &records, None, None).unwrap();
        assert!(after_impl.implementation_ready);
        assert!(!after_impl.adoption_ready);
        assert_eq!(after_impl.rows[0].mapping, SupportState::Proposed);
        assert_eq!(after_impl.rows[0].review, ReviewState::Approved);
        assert_eq!(after_impl.rows[0].observation, ObservationState::Stale);
        assert!(after_impl
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::StaleObservation));

        // Edit TEST file (`tests.py`): BOTH Review and Observation MUST become Stale!
        fs::write(dir.path().join("tests.py"), "# edited test\n").unwrap();
        let after_test =
            assess_workspace(dir.path(), &cfg, &spec, &records, None, None).unwrap();
        assert!(!after_test.implementation_ready);
        assert!(!after_test.adoption_ready);
        assert_eq!(after_test.rows[0].review, ReviewState::Stale);
        assert_eq!(after_test.rows[0].observation, ObservationState::Stale);
        assert!(after_test
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::StaleReview));
    }

    #[test]
    fn unselected_candidate_ignored_and_open_finding_blocks_despite_green_run() {
        let dir = TempDir::new().unwrap();
        let (cfg, target_id, target_cfg) = setup_python_workspace(dir.path());
        let main_id = SubjectId::new("math.add").unwrap();
        let alt_id = SubjectId::new("math.alt").unwrap();
        let intent_id = SubjectId::new("math.intent").unwrap();
        let case_id = CaseId::new("math.add.basic").unwrap();

        // Unselected candidate has unresolved question & error diagnostic; selected is clean.
        let mut alt_decl = make_decl(
            "math.alt",
            b"alt-v1",
            MeaningStatus::Unresolved,
            vec!["What about overflow?".into()],
            vec![],
        );
        alt_decl.diagnostics.push(intent_model::SpecDiagnostic {
            code: "E001".into(),
            severity: SpecSeverity::Error,
            message: "Broken unselected spec".into(),
            file: "spec.allium".into(),
            line: 50,
            column: 1,
            dependency_path: Vec::new(),
        });

        let spec = snapshot_with_decls(
            vec![
                make_decl("math.add", b"add-v1", MeaningStatus::Resolved, vec![], vec![]),
                alt_decl,
            ],
            b"fp",
        );

        let sel_rec = seal_record(
            "sel-1",
            None,
            &intent_id,
            None,
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![main_id.clone(), alt_id.clone()],
                selected: Some(main_id.clone()),
                rationale: "Use add".into(),
                contributor: human("alice"),
                relationships: Vec::new(),
            }),
        );
        // Blocking decision on UNSELECTED candidate must NOT block readiness!
        let alt_decision = seal_record(
            "dec-alt",
            None,
            &alt_id,
            None,
            vec![],
            RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Open,
                question: "Unselected question".into(),
                options: vec!["a".into(), "b".into()],
                choice: None,
                rationale: "n/a".into(),
                supplier: human("alice"),
                human_required: true,
                blocking: true,
            }),
        );

        let (baseline_data, baseline_pins) = build_test_baseline(
            dir.path(),
            &cfg,
            &spec,
            &target_id,
            std::slice::from_ref(&main_id),
            std::slice::from_ref(&case_id),
            &[],
            &["tests.py".into()],
            &[],
            agent("coder"),
            "Baseline".into(),
        )
        .unwrap();
        let baseline_rec = seal_record(
            "base-1",
            None,
            &main_id,
            Some(target_id.clone()),
            baseline_pins,
            RecordPayload::TestBaseline(baseline_data.clone()),
        );
        let review_rec = seal_record(
            "rev-1",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: baseline_rec.reference(),
                verdict: Verdict::Approved,
                author: agent("coder"),
                reviewer: human("bob"),
                summary: "Approved".into(),
                expectations: None,
                coverage_notes: None,
            }),
        );

        let mut closures = BTreeMap::new();
        closures.insert(main_id.clone(), spec.declarations[&main_id].closure_hash.clone());
        let run = execute_target(
            dir.path(),
            &target_id,
            &target_cfg,
            &closures,
            &baseline_data.test_files,
            &baseline_data.helper_files,
            &[case_id],
            mem_blob_store(),
        )
        .unwrap();
        let obs_rec = seal_record(
            "obs-1",
            None,
            &main_id,
            Some(target_id.clone()),
            run.input_pins,
            RecordPayload::TestObservation(run.observation),
        );

        let clean = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[
                sel_rec.clone(),
                alt_decision.clone(),
                baseline_rec.clone(),
                review_rec.clone(),
                obs_rec.clone(),
            ],
            None,
            None,
        )
        .unwrap();
        assert!(clean.implementation_ready);
        assert!(clean.adoption_ready);
        assert!(!clean.active_closure.contains(&alt_id));

        // Open blocking Finding on selected subject MUST block despite green observation!
        let finding_open = seal_record(
            "find-1",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Open,
                observed_closure: spec.declarations[&main_id].closure_hash.clone(),
                counterexample: "Negative input failed property check".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: None,
            }),
        );
        let blocked = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[
                sel_rec.clone(),
                baseline_rec.clone(),
                review_rec.clone(),
                obs_rec.clone(),
                finding_open.clone(),
            ],
            None,
            None,
        )
        .unwrap();
        assert!(!blocked.implementation_ready);
        assert!(!blocked.adoption_ready);
        assert_eq!(blocked.open_findings.len(), 1);
        assert!(blocked
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::OpenFinding));

        // Unsupported Resolved finding (missing correcting_change & evidence) still blocks!
        let unsupported_resolved = seal_record(
            "find-1",
            Some(finding_open.revision.clone()),
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Resolved,
                observed_closure: spec.declarations[&main_id].closure_hash.clone(),
                counterexample: "Negative input failed property check".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: Some(intent_model::FindingDisposition {
                    rationale: "Fixed guard".into(),
                    resolution_kind: Some(ResolutionKind::ImplementationCorrection),
                    correcting_change: None,
                    decision: None,
                    successor: None,
                }),
            }),
        );
        let still_blocked = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[
                sel_rec.clone(),
                baseline_rec.clone(),
                review_rec.clone(),
                obs_rec.clone(),
                finding_open.clone(),
                unsupported_resolved.clone(),
            ],
            None,
            None,
        )
        .unwrap();
        assert!(!still_blocked.adoption_ready);
        assert!(still_blocked
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::OpenFinding));

        // Resolving the finding with correcting_change + passing observation unblocks it.
        let finding_resolved = RecordEnvelope::seal(UnsignedRecord {
            schema: "intent-record/2".into(),
            id: "find-1".into(),
            predecessor: Some(unsupported_resolved.revision.clone()),
            origin: intent_model::EpistemicOrigin::Decided,
            subject: main_id.clone(),
            target: Some(target_id),
            inputs: vec![],
            evidence: vec![obs_rec.reference()],
            limits: vec![],
            payload: RecordPayload::Finding(FindingData {
                status: FindingStatus::Resolved,
                observed_closure: spec.declarations[&main_id].closure_hash.clone(),
                counterexample: "Negative input failed property check".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: Some(intent_model::FindingDisposition {
                    rationale: "Fixed guard".into(),
                    resolution_kind: Some(ResolutionKind::ImplementationCorrection),
                    correcting_change: Some(InputPin {
                        kind: InputPinKind::ImplementationFile,
                        key: "app.py".into(),
                        path: Some("app.py".into()),
                        digest: Digest::from_bytes(b"fixed"),
                    }),
                    decision: None,
                    successor: None,
                }),
            }),
        })
        .unwrap();
        let unblocked = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[
                sel_rec,
                baseline_rec,
                review_rec,
                obs_rec,
                finding_open,
                unsupported_resolved,
                finding_resolved,
            ],
            None,
            None,
        )
        .unwrap();
        assert!(unblocked.adoption_ready);
    }

    #[test]
    fn planner_obligations_auto_baseline_self_review_and_witness_gate() {
        let dir = TempDir::new().unwrap();
        let (mut cfg, target_id, target_cfg) = setup_python_workspace(dir.path());
        let main_id = SubjectId::new("math.add").unwrap();
        let intent_id = SubjectId::new("math.intent").unwrap();
        let case_id = CaseId::new("math.add.basic").unwrap();
        let plan_ob = ObligationId::new("plan.overflow").unwrap();

        let decl = make_decl(
            "math.add",
            b"add-v1",
            MeaningStatus::Resolved,
            vec![],
            vec![PlannedObligation {
                id: plan_ob.clone(),
                origin: ObligationOrigin::AlliumPlan,
                category: "boundary".into(),
                description: "Check large integer boundary".into(),
                derivation_hash: Digest::from_bytes(b"plan-hash"),
            }],
        );
        let spec = snapshot_with_decls(vec![decl], b"fp");
        let sel_rec = seal_record(
            "sel-1",
            None,
            &intent_id,
            None,
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![main_id.clone()],
                selected: Some(main_id.clone()),
                rationale: "Use add".into(),
                contributor: human("alice"),
                relationships: Vec::new(),
            }),
        );

        // Empty explicit_mappings maps ONLY `"behavior"` so `plan.overflow` stays MissingMapping.
        let (auto_base, auto_pins) = build_test_baseline(
            dir.path(),
            &cfg,
            &spec,
            &target_id,
            std::slice::from_ref(&main_id),
            std::slice::from_ref(&case_id),
            &[],
            &["tests.py".into()],
            &[],
            agent("coder"),
            "Auto behavior only".into(),
        )
        .unwrap();
        assert_eq!(auto_base.mappings.len(), 1);
        assert_eq!(auto_base.mappings[0].obligation.as_str(), "behavior");
        let auto_base_rec = seal_record(
            "base-1",
            None,
            &main_id,
            Some(target_id.clone()),
            auto_pins,
            RecordPayload::TestBaseline(auto_base),
        );
        let partial = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[sel_rec.clone(), auto_base_rec.clone()],
            None,
            None,
        )
        .unwrap();
        assert_eq!(partial.coverage.declaration_total, 1);
        assert_eq!(partial.coverage.planner_total, 1);
        assert_eq!(partial.coverage.planner_mapped, 0);
        assert!(partial
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::MissingMapping));

        // Explicit mapping covering both `behavior` and `plan.overflow`.
        let closure_h = spec.declarations[&main_id].closure_hash.clone();
        let (full_base, full_pins) = build_test_baseline(
            dir.path(),
            &cfg,
            &spec,
            &target_id,
            std::slice::from_ref(&main_id),
            std::slice::from_ref(&case_id),
            &[
                ObligationMapping {
                    subject: main_id.clone(),
                    against_closure: closure_h.clone(),
                    obligation: ObligationId::new("behavior").unwrap(),
                    case: case_id.clone(),
                },
                ObligationMapping {
                    subject: main_id.clone(),
                    against_closure: closure_h.clone(),
                    obligation: plan_ob,
                    case: case_id.clone(),
                },
            ],
            &["tests.py".into()],
            &[],
            agent("coder"),
            "Full baseline".into(),
        )
        .unwrap();
        let full_base_rec = seal_record(
            "base-1",
            Some(auto_base_rec.revision),
            &main_id,
            Some(target_id.clone()),
            full_pins,
            RecordPayload::TestBaseline(full_base.clone()),
        );

        // Self-review (author == reviewer) MUST be rejected as Adverse.
        let self_rev = seal_record(
            "rev-1",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: full_base_rec.reference(),
                verdict: Verdict::Approved,
                author: agent("coder"),
                reviewer: agent("coder"),
                summary: "Self approval".into(),
                expectations: None,
                coverage_notes: None,
            }),
        );
        let self_assess = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[sel_rec.clone(), full_base_rec.clone(), self_rev.clone()],
            None,
            None,
        )
        .unwrap();
        assert!(self_assess
            .rows
            .iter()
            .all(|r| r.review == ReviewState::Adverse));
        assert!(self_assess
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::AdverseReview));

        // Independent review + older stale failure + newer passing observation + require_witness.
        let good_rev = seal_record(
            "rev-1",
            Some(self_rev.revision),
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: full_base_rec.reference(),
                verdict: Verdict::Approved,
                author: agent("coder"),
                reviewer: human("bob"),
                summary: "Independent approval".into(),
                expectations: None,
                coverage_notes: None,
            }),
        );

        // Older failed observation (superseded by obs_rec_2).
        let old_failed = seal_record(
            "obs-old",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestObservation(intent_model::TestObservationData {
                argv: vec!["python3".into(), "tests.py".into()],
                cwd: ".".into(),
                adapter: AdapterKind::IntentJson,
                timeout_ms: 5_000,
                started_at: "2026-11-29T00:00:00Z".into(),
                ended_at: "2026-11-29T00:00:01Z".into(),
                outcome: RunOutcome::Failed,
                exit_code: Some(1),
                counts: None,
                cases: vec![],
                stdout: BlobRef {
                    digest: Digest::from_bytes(b""),
                    byte_length: 0,
                    media_type: "text/plain".into(),
                },
                stderr: BlobRef {
                    digest: Digest::from_bytes(b""),
                    byte_length: 0,
                    media_type: "text/plain".into(),
                },
                coverage_verified: true,
            }),
        );

        let mut closures = BTreeMap::new();
        closures.insert(main_id.clone(), closure_h.clone());
        let run = execute_target(
            dir.path(),
            &target_id,
            &target_cfg,
            &closures,
            &full_base.test_files,
            &full_base.helper_files,
            &[case_id],
            mem_blob_store(),
        )
        .unwrap();
        let new_passed = seal_record(
            "obs-new",
            Some(old_failed.revision.clone()),
            &main_id,
            Some(target_id.clone()),
            run.input_pins,
            RecordPayload::TestObservation(run.observation),
        );

        cfg.policy.require_witness = true;
        let missing_witness = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[
                sel_rec.clone(),
                full_base_rec.clone(),
                good_rev.clone(),
                old_failed.clone(),
                new_passed.clone(),
            ],
            None,
            None,
        )
        .unwrap();
        assert!(missing_witness.implementation_ready);
        assert!(!missing_witness.adoption_ready);
        assert!(missing_witness
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::MissingWitness));

        // Add valid LoopReceipt with WitnessPass.
        let mut checks = BTreeMap::new();
        for c in REQUIRED_WITNESS_CHECKS {
            checks.insert(c.to_string(), true);
        }
        let receipt_rec = seal_record(
            "loop-1",
            None,
            &main_id,
            None,
            vec![],
            RecordPayload::LoopReceipt(LoopReceiptData {
                slug: "math-add".into(),
                goal: "Verify math.add".into(),
                mode: "spec-first".into(),
                verdict: WitnessVerdict::WitnessPass,
                workflow_revision: "4870af97e4d742c66158e82a44fabec00d7a120a".into(),
                subject_closures: closures,
                targets: vec![target_id],
                witnessed_observations: BTreeSet::from([new_passed.revision.clone()]),
                ledger_blob: BlobRef {
                    digest: Digest::from_bytes(b"ledger"),
                    byte_length: 6,
                    media_type: "application/json".into(),
                },
                trace_blob: None,
                witness_blob: BlobRef {
                    digest: Digest::from_bytes(b"witness"),
                    byte_length: 7,
                    media_type: "application/json".into(),
                },
                checks,
                blockers: Vec::new(),
            }),
        );
        let ready = assess_workspace(
            dir.path(),
            &cfg,
            &spec,
            &[sel_rec, full_base_rec, good_rev, old_failed, new_passed, receipt_rec],
            None,
            None,
        )
        .unwrap();
        assert!(ready.adoption_ready);
        assert_eq!(ready.coverage.planner_passing, 1);
        assert_eq!(ready.coverage.declaration_passing, 1);
    }

    #[test]
    fn no_selection_open_question_and_exit_status_unverified() {
        let dir = TempDir::new().unwrap();
        let (cfg, target_id, target_cfg) = setup_python_workspace(dir.path());
        let main_id = SubjectId::new("math.add").unwrap();
        let intent_id = SubjectId::new("math.intent").unwrap();
        let case_id = CaseId::new("math.add.basic").unwrap();

        // 1. Behavioral declaration with zero selections -> NoBehaviorSelected.
        let clean_spec = snapshot_with_decls(
            vec![make_decl(
                "math.add",
                b"add-v1",
                MeaningStatus::Resolved,
                vec![],
                vec![],
            )],
            b"fp1",
        );
        let no_sel = assess_workspace(dir.path(), &cfg, &clean_spec, &[], None, None).unwrap();
        assert!(!no_sel.implementation_ready);
        assert!(no_sel
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::NoBehaviorSelected));

        // 2. Open question on selected declaration -> OpenQuestion blocks implementation.
        let q_spec = snapshot_with_decls(
            vec![make_decl(
                "math.add",
                b"add-v1",
                MeaningStatus::Unresolved,
                vec!["Should overflow wrap or trap?".into()],
                vec![],
            )],
            b"fp2",
        );
        let sel_rec = seal_record(
            "sel-1",
            None,
            &intent_id,
            None,
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![main_id.clone()],
                selected: Some(main_id.clone()),
                rationale: "Pick add".into(),
                contributor: human("alice"),
                relationships: Vec::new(),
            }),
        );
        let q_assess = assess_workspace(
            dir.path(),
            &cfg,
            &q_spec,
            std::slice::from_ref(&sel_rec),
            None,
            None,
        )
        .unwrap();
        assert!(!q_assess.implementation_ready);
        assert!(q_assess
            .blockers
            .iter()
            .any(|b| b.code == BlockerCode::OpenQuestion));

        // 3. ExitStatus observation -> ObservationState::Unverified.
        let (base, pins) = build_test_baseline(
            dir.path(),
            &cfg,
            &clean_spec,
            &target_id,
            std::slice::from_ref(&main_id),
            &[case_id],
            &[],
            &["tests.py".into()],
            &[],
            agent("coder"),
            "Baseline".into(),
        )
        .unwrap();
        let base_rec = seal_record(
            "base-1",
            None,
            &main_id,
            Some(target_id.clone()),
            pins,
            RecordPayload::TestBaseline(base),
        );
        let rev_rec = seal_record(
            "rev-1",
            None,
            &main_id,
            Some(target_id.clone()),
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: base_rec.reference(),
                verdict: Verdict::Approved,
                author: agent("coder"),
                reviewer: human("bob"),
                summary: "Approved".into(),
                expectations: None,
                coverage_notes: None,
            }),
        );
        let mut exit_cfg = target_cfg;
        exit_cfg.adapter = AdapterKind::ExitStatus;
        exit_cfg.command = vec!["python3".into(), "-c".into(), "print('ok')".into()];
        let mut exit_workspace_cfg = cfg.clone();
        exit_workspace_cfg.targets.insert(target_id.clone(), exit_cfg.clone());
        let mut closures = BTreeMap::new();
        closures.insert(main_id.clone(), clean_spec.declarations[&main_id].closure_hash.clone());
        let run = execute_target(
            dir.path(),
            &target_id,
            &exit_cfg,
            &closures,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        let obs_rec = seal_record(
            "obs-1",
            None,
            &main_id,
            Some(target_id),
            run.input_pins,
            RecordPayload::TestObservation(run.observation),
        );
        let unverified = assess_workspace(
            dir.path(),
            &exit_workspace_cfg,
            &clean_spec,
            &[sel_rec, base_rec, rev_rec, obs_rec],
            None,
            None,
        )
        .unwrap();
        assert!(!unverified.adoption_ready);
        assert_eq!(unverified.rows[0].observation, ObservationState::Unverified);
    }
}
