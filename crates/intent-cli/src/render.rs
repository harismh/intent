use intent_model::{
    AcceptedBasis, AdapterKind, AdoptionKind, Contributor, DecisionData, FindingData,
    IntentError, LoopReceiptData, ObligationId, RecordEnvelope, RecordRef, Result, RunOutcome,
    SelectionData, StoreOperation, SubjectId, TargetId, TestBaselineData, TestObservationData,
    TestReviewData, VerificationClaimData, WitnessVerdict, WorkspaceAssessment, WorkspaceConfig,
};
use serde::Serialize;
use std::fmt::Write as _;

pub struct CommandOutput {
    pub exit_code: i32,
    pub human: String,
    pub json: serde_json::Value,
}

impl CommandOutput {
    pub fn ok<T: Serialize>(human: String, payload: &T) -> Result<Self> {
        let json = serde_json::to_value(payload)?;
        Ok(Self {
            exit_code: 0,
            human,
            json,
        })
    }

    pub fn with_exit<T: Serialize>(exit_code: i32, human: String, payload: &T) -> Result<Self> {
        let json = serde_json::to_value(payload)?;
        Ok(Self {
            exit_code,
            human,
            json,
        })
    }
}

pub fn format_error_json(err: &IntentError) -> String {
    let kind = match err {
        IntentError::InvalidInput(_) => "invalid_input",
        IntentError::Conflict(_) => "conflict",
        IntentError::Blocked(_) => "blocked",
        IntentError::NotFound(_) => "not_found",
        IntentError::Io(_) => "io",
        IntentError::Json(_) => "json",
        IntentError::Jcs(_) => "jcs",
        IntentError::Git(_) => "git",
        IntentError::Tool(_) => "tool",
    };
    let val = serde_json::json!({
        "error": {
            "code": err.exit_code(),
            "kind": kind,
            "message": err.to_string(),
        }
    });
    intent_jcs::canonical_string(&val).unwrap_or_else(|_| {
        format!(
            r#"{{"error":{{"code":{},"kind":"{}","message":"{}"}}}}"#,
            err.exit_code(),
            kind,
            err.to_string().replace('"', "\\\"")
        )
    })
}

#[derive(Serialize)]
pub struct OnboardingOutput {
    pub initialized: bool,
    pub root: String,
    pub discovered_specs: Vec<String>,
    pub next_action: String,
}

#[derive(Serialize)]
pub struct StatusWithHistoryOutput {
    #[serde(flatten)]
    pub assessment: WorkspaceAssessment,
    pub operations: Vec<StoreOperation>,
}

#[derive(Serialize)]
pub struct RecordPublishedOutput<T> {
    pub operation: StoreOperation,
    pub record: RecordEnvelope,
    pub data: T,
}

#[derive(Serialize)]
pub struct SourceFileView {
    pub path: String,
    pub digest: String,
    pub numbered_lines: Vec<NumberedLine>,
}

#[derive(Serialize)]
pub struct NumberedLine {
    pub line: u32,
    pub text: String,
}

#[derive(Serialize)]
pub struct InspectMappingView {
    pub subject: SubjectId,
    pub obligation: ObligationId,
    pub description: Option<String>,
    pub case: intent_model::CaseId,
    pub against_closure: String,
}

#[derive(Serialize)]
pub struct ReviewInspectOutput {
    pub subject: SubjectId,
    pub target: TargetId,
    pub baseline: RecordRef,
    pub author: Contributor,
    pub declaration_locator: String,
    pub declaration_lines: Vec<NumberedLine>,
    pub test_files: Vec<SourceFileView>,
    pub helper_files: Vec<SourceFileView>,
    pub mappings: Vec<InspectMappingView>,
}

#[derive(Serialize)]
pub struct TargetRunItem {
    pub target: TargetId,
    pub adapter: AdapterKind,
    pub outcome: RunOutcome,
    pub observation: RecordEnvelope,
    pub data: TestObservationData,
}

#[derive(Serialize)]
pub struct RunCommandOutput {
    pub all_succeeded: bool,
    pub operation: StoreOperation,
    pub runs: Vec<TargetRunItem>,
}

#[derive(Serialize)]
pub struct AcceptCommandOutput {
    pub accepted_ref: String,
    pub accepted_commit: String,
    pub basis_digest: String,
    pub kind: AdoptionKind,
    pub basis: AcceptedBasis,
}

pub fn render_init(root: &str, cfg: &WorkspaceConfig) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Initialized Intent workspace at {root}");
    let _ = writeln!(out, "  namespace: {}", cfg.namespace);
    let _ = writeln!(out, "  specs:     {}", cfg.specs.join(", "));
    if !cfg.targets.is_empty() {
        let targets: Vec<&str> = cfg.targets.keys().map(|t| t.as_str()).collect();
        let _ = writeln!(out, "  targets:   {}", targets.join(", "));
    }
    let _ = writeln!(out, "Next: run `intent status` to inspect workspace readiness.");
    out
}

pub fn render_onboarding(info: &OnboardingOutput) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Intent workspace not initialized at {}", info.root);
    if info.discovered_specs.is_empty() {
        let _ = writeln!(out, "  discovered specs: (none; `intent init` will create specs/main.allium)");
    } else {
        let _ = writeln!(out, "  discovered specs:");
        for spec in &info.discovered_specs {
            let _ = writeln!(out, "    - {spec}");
        }
    }
    let _ = writeln!(out, "Next: {}", info.next_action);
    out
}

pub fn render_status(assessment: &WorkspaceAssessment, ops: Option<&[StoreOperation]>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Workspace: {} (schema {})", assessment.namespace, assessment.schema);
    let _ = writeln!(out, "  spec fingerprint: {}", &assessment.spec_fingerprint.as_str()[..12]);
    if let Some(ref head) = assessment.store_head {
        let _ = writeln!(out, "  store head:       {}", &head.as_str()[..12]);
    } else {
        let _ = writeln!(out, "  store head:       (empty)");
    }
    if let Some(ref acc) = assessment.accepted {
        let _ = writeln!(
            out,
            "  accepted basis:   rev {} ({:?}) @ {}",
            acc.revision,
            acc.kind,
            &acc.source_commit[..acc.source_commit.len().min(12)]
        );
    } else {
        let _ = writeln!(out, "  accepted basis:   (none)");
    }
    let _ = writeln!(
        out,
        "  readiness:        implementation={} adoption={}",
        if assessment.implementation_ready { "ready" } else { "blocked" },
        if assessment.adoption_ready { "ready" } else { "blocked" }
    );

    if !assessment.selections.is_empty() {
        let _ = writeln!(out, "\nSelections:");
        for sel in &assessment.selections {
            let chosen = sel
                .selected
                .as_ref()
                .map(|s| s.as_str())
                .unwrap_or("(unselected)");
            let _ = writeln!(
                out,
                "  - {} -> {} [candidates: {}]",
                sel.intent,
                chosen,
                sel.candidates
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }

    let _ = writeln!(
        out,
        "\nCoverage: planner {}/{} passing ({} mapped, {} reviewed) | declarations {}/{} passing ({} reviewed)",
        assessment.coverage.planner_passing,
        assessment.coverage.planner_total,
        assessment.coverage.planner_mapped,
        assessment.coverage.planner_reviewed,
        assessment.coverage.declaration_passing,
        assessment.coverage.declaration_total,
        assessment.coverage.declaration_reviewed
    );

    if !assessment.rows.is_empty() {
        let _ = writeln!(out, "\nSupport Matrix:");
        for row in &assessment.rows {
            let cases_str = if row.cases.is_empty() {
                "-".to_string()
            } else {
                row.cases
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let _ = writeln!(
                out,
                "  - {} :: {} [{}] => mapping={:?} review={:?} obs={:?} cases=[{}] ({})",
                row.subject,
                row.obligation,
                row.target,
                row.mapping,
                row.review,
                row.observation,
                cases_str,
                if row.passing { "PASS" } else { "NOT READY" }
            );
        }
    }

    if !assessment.open_findings.is_empty() {
        let _ = writeln!(out, "\nOpen Blocking Findings:");
        for f in &assessment.open_findings {
            let _ = writeln!(out, "  - {} ({})", f.id, &f.revision.as_str()[..12]);
        }
    }

    if !assessment.blockers.is_empty() {
        let _ = writeln!(out, "\nBlockers ({}):", assessment.blockers.len());
        for b in &assessment.blockers {
            let scope = match (&b.subject, &b.target) {
                (Some(s), Some(t)) => format!(" [{s} @ {t}]"),
                (Some(s), None) => format!(" [{s}]"),
                (None, Some(t)) => format!(" [@ {t}]"),
                (None, None) => String::new(),
            };
            let _ = writeln!(out, "  - [{:?} / {:?}]{} {}", b.boundary, b.code, scope, b.message);
        }
    }

    if let Some(ops_list) = ops {
        let _ = writeln!(out, "\nStore History ({} operations):", ops_list.len());
        for op in ops_list {
            let recs: Vec<&str> = op.op.published.iter().map(|r| r.id.as_str()).collect();
            let _ = writeln!(
                out,
                "  gen {:>3} | {} | {} | by {} ({:?}) | [{}]",
                op.op.generation,
                op.op.timestamp,
                op.op.action,
                op.op.actor.id,
                op.op.actor.kind,
                recs.join(", ")
            );
        }
    }

    let _ = writeln!(out, "\nNext: {}", assessment.next_action);
    out
}

pub fn render_select(rec: &RecordEnvelope, sel: &SelectionData) -> String {
    let chosen = sel
        .selected
        .as_ref()
        .map(|s| s.as_str())
        .unwrap_or("(unselected)");
    format!(
        "Recorded selection {} ({})\n  intent:     {}\n  candidates: {}\n  selected:   {}\n  by:         {} ({:?})\n",
        rec.content.id,
        &rec.revision.as_str()[..12],
        sel.intent,
        sel.candidates
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        chosen,
        sel.contributor.id,
        sel.contributor.kind
    )
}

pub fn render_decision(rec: &RecordEnvelope, dec: &DecisionData) -> String {
    format!(
        "Recorded decision {} ({})\n  subject:  {}\n  status:   {:?}\n  question: {}\n  choice:   {}\n  blocking: {}\n",
        rec.content.id,
        &rec.revision.as_str()[..12],
        rec.content.subject,
        dec.status,
        dec.question,
        dec.choice.as_deref().unwrap_or("(none)"),
        dec.blocking
    )
}

pub fn render_tests(rec: &RecordEnvelope, tb: &TestBaselineData) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Recorded test baseline {} ({})",
        rec.content.id,
        &rec.revision.as_str()[..12]
    );
    let _ = writeln!(out, "  target:   {}", tb.target);
    let _ = writeln!(
        out,
        "  subjects: {}",
        tb.subject_closures
            .keys()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        out,
        "  cases:    {}",
        tb.cases
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(out, "  mappings: {}", tb.mappings.len());
    for m in &tb.mappings {
        let _ = writeln!(out, "    - {} :: {} => {}", m.subject, m.obligation, m.case);
    }
    out
}

pub fn render_review_inspect(view: &ReviewInspectOutput) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Inspecting baseline {}@{} for {} on target {}",
        view.baseline.id,
        &view.baseline.revision.as_str()[..12],
        view.subject,
        view.target
    );
    let _ = writeln!(
        out,
        "Baseline author: {} ({:?})",
        view.author.id, view.author.kind
    );
    let _ = writeln!(out, "\n--- Authored Allium ({}) ---", view.declaration_locator);
    for l in &view.declaration_lines {
        let _ = writeln!(out, "{:>4} | {}", l.line, l.text);
    }

    for tf in &view.test_files {
        let _ = writeln!(out, "\n--- Test file: {} ({}) ---", tf.path, &tf.digest[..12]);
        for l in &tf.numbered_lines {
            let _ = writeln!(out, "{:>4} | {}", l.line, l.text);
        }
    }
    for hf in &view.helper_files {
        let _ = writeln!(out, "\n--- Helper file: {} ({}) ---", hf.path, &hf.digest[..12]);
        for l in &hf.numbered_lines {
            let _ = writeln!(out, "{:>4} | {}", l.line, l.text);
        }
    }

    let _ = writeln!(out, "\n--- Mapped Obligations & Cases ({}) ---", view.mappings.len());
    for m in &view.mappings {
        let desc = m.description.as_deref().unwrap_or("");
        if desc.is_empty() {
            let _ = writeln!(out, "  - {} :: {} => {}", m.subject, m.obligation, m.case);
        } else {
            let _ = writeln!(
                out,
                "  - {} :: {} => {} ({})",
                m.subject, m.obligation, m.case, desc
            );
        }
    }
    out
}

pub fn render_review_verdict(rec: &RecordEnvelope, rev: &TestReviewData) -> String {
    format!(
        "Recorded review {} ({})\n  baseline: {}@{}\n  verdict:  {:?}\n  reviewer: {} ({:?})\n  summary:  {}\n",
        rec.content.id,
        &rec.revision.as_str()[..12],
        rev.baseline.id,
        &rev.baseline.revision.as_str()[..12],
        rev.verdict,
        rev.reviewer.id,
        rev.reviewer.kind,
        rev.summary
    )
}

pub fn render_run(runs: &[TargetRunItem]) -> String {
    let mut out = String::new();
    for item in runs {
        let counts_str = item
            .data
            .counts
            .as_ref()
            .map(|c| format!("passed={} failed={} skipped={} total={}", c.passed, c.failed, c.skipped, c.total))
            .unwrap_or_else(|| format!("exit={:?}", item.data.exit_code));
        let _ = writeln!(
            out,
            "Target {} ({:?}): {:?} [{}] -> {} ({})",
            item.target,
            item.adapter,
            item.outcome,
            counts_str,
            item.observation.content.id,
            &item.observation.revision.as_str()[..12]
        );
        for c in &item.data.cases {
            let detail = c
                .details
                .as_deref()
                .map(|d| format!(" — {d}"))
                .unwrap_or_default();
            let _ = writeln!(out, "  - {}: {:?}{}", c.id, c.outcome, detail);
        }
    }
    out
}

pub fn render_finding(rec: &RecordEnvelope, f: &FindingData) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Recorded finding {} ({})",
        rec.content.id,
        &rec.revision.as_str()[..12]
    );
    let _ = writeln!(out, "  subject:        {}", rec.content.subject);
    let _ = writeln!(out, "  status:         {:?}", f.status);
    let _ = writeln!(out, "  blocking:       {}", f.blocking);
    let _ = writeln!(out, "  counterexample: {}", f.counterexample);
    if let Some(ref disp) = f.disposition {
        let _ = writeln!(out, "  rationale:      {}", disp.rationale);
    }
    out
}

pub fn render_claim(rec: &RecordEnvelope, c: &VerificationClaimData) -> String {
    format!(
        "Recorded verification claim {} ({})\n  method:  {} {}\n  symbol:  {} ({})\n  outcome: {:?}\n",
        rec.content.id,
        &rec.revision.as_str()[..12],
        c.method_name,
        c.method_version,
        c.claim_symbol,
        c.claim_file,
        c.outcome
    )
}

pub fn render_ingest(rec: &RecordEnvelope, lr: &LoopReceiptData) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Ingested loop receipt {} ({})",
        rec.content.id,
        &rec.revision.as_str()[..12]
    );
    let _ = writeln!(out, "  slug:    {}", lr.slug);
    let _ = writeln!(out, "  mode:    {}", lr.mode);
    let _ = writeln!(out, "  verdict: {:?}", lr.verdict);
    let _ = writeln!(out, "  rev:     {}", lr.workflow_revision);
    if !lr.blockers.is_empty() {
        let _ = writeln!(out, "  blockers:");
        for b in &lr.blockers {
            let _ = writeln!(out, "    - {b}");
        }
    }
    if matches!(lr.verdict, WitnessVerdict::WitnessPass) {
        let _ = writeln!(out, "Loop witness passed.");
    }
    out
}

pub fn render_accept(out_data: &AcceptCommandOutput) -> String {
    format!(
        "Adopted commit {} onto {} (rev {}, kind {:?})\n  accepted commit: {}\n  basis digest:    {}\n  store head:      {}\n",
        &out_data.basis.source_commit[..out_data.basis.source_commit.len().min(12)],
        out_data.accepted_ref,
        out_data.basis.revision,
        out_data.kind,
        &out_data.accepted_commit[..out_data.accepted_commit.len().min(12)],
        &out_data.basis_digest[..12],
        &out_data.basis.store_head.as_str()[..12],
    )
}

pub fn number_lines_slice(text: &str, byte_start: usize, byte_end: usize) -> Vec<NumberedLine> {
    let mut result = Vec::new();
    let mut offset = 0usize;
    for (idx, line) in text.lines().enumerate() {
        let line_len = line.len();
        let line_end = offset + line_len;
        if line_end >= byte_start && offset <= byte_end {
            result.push(NumberedLine {
                line: (idx + 1) as u32,
                text: line.to_string(),
            });
        }
        offset = line_end + 1;
        if text.as_bytes().get(line_end) == Some(&b'\r')
            && text.as_bytes().get(line_end + 1) == Some(&b'\n')
        {
            offset += 1;
        }
    }
    result
}

pub fn number_all_lines(text: &str) -> Vec<NumberedLine> {
    text.lines()
        .enumerate()
        .map(|(idx, line)| NumberedLine {
            line: (idx + 1) as u32,
            text: line.to_string(),
        })
        .collect()
}
