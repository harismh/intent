//! Pinned upstream Allium workflow verification and `.allium-loop/` receipt ingestion.

use crate::path_util::{canonical_root, hash_file, resolve_existing_file};
use intent_model::{
    AlliumSnapshot, BlobRef, Digest, IntentError, LoopReceiptData, Result, SubjectId, TargetId,
    WitnessVerdict,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

pub(crate) const REQUIRED_WITNESS_CHECKS: [&str; 6] = [
    "tests-pass",
    "no-test-weakened",
    "coverage",
    "weed-verdict",
    "open-questions",
    "convergence",
];

#[derive(Deserialize)]
struct WorkflowLock {
    schema: String,
    revision: String,
    path: String,
    files: BTreeMap<String, String>,
}

/// Verify `<harness_root>/allium-workflow.lock.json` against every vendored file under `vendor/allium/`.
pub fn verify_workflow_lock(harness_root: &Path) -> Result<String> {
    let canon_harness = canonical_root(harness_root)?;
    let lock_path = resolve_existing_file(harness_root, &canon_harness, "allium-workflow.lock.json")?;
    let lock_bytes = fs::read(&lock_path)?;
    let lock: WorkflowLock = serde_json::from_slice(&lock_bytes)?;
    if lock.schema != "intent-allium-workflow/1" {
        return Err(IntentError::InvalidInput(format!(
            "Unsupported workflow lock schema '{}'",
            lock.schema
        )));
    }

    let vendor_dir = canon_harness.join(&lock.path);
    let canon_vendor = fs::canonicalize(&vendor_dir).map_err(|e| {
        IntentError::NotFound(format!(
            "Vendored workflow directory '{}' not found: {}",
            lock.path, e
        ))
    })?;
    if !canon_vendor.starts_with(&canon_harness) || !canon_vendor.is_dir() {
        return Err(IntentError::InvalidInput(format!(
            "Vendored workflow path '{}' escapes harness root or is not a directory",
            lock.path
        )));
    }

    let mut seen_rel: BTreeSet<String> = BTreeSet::new();
    for entry in WalkDir::new(&canon_vendor).into_iter() {
        let entry = entry.map_err(|e| IntentError::Io(e.into()))?;
        let rel_path = entry
            .path()
            .strip_prefix(&canon_vendor)
            .map_err(|e| IntentError::InvalidInput(e.to_string()))?;

        if rel_path.as_os_str().is_empty() {
            continue;
        }
        if rel_path
            .components()
            .any(|c| c.as_os_str() == "__pycache__")
        {
            continue;
        }
        if entry.file_type().is_symlink() {
            return Err(IntentError::InvalidInput(format!(
                "Symlink '{}' is not allowed inside vendored workflow",
                rel_path.display()
            )));
        }
        if !entry.file_type().is_file() {
            continue;
        }

        let rel_str = rel_path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if rel_str.ends_with(".pyc") {
            continue;
        }

        let expected = lock.files.get(&rel_str).ok_or_else(|| {
            IntentError::InvalidInput(format!(
                "Unpinned file '{}' found in vendored workflow directory",
                rel_str
            ))
        })?;
        let actual = hash_file(entry.path())?;
        if actual.as_str() != expected {
            return Err(IntentError::InvalidInput(format!(
                "Vendored workflow file '{}' digest mismatch: expected {}, got {}",
                rel_str, expected, actual
            )));
        }
        seen_rel.insert(rel_str);
    }

    for expected_rel in lock.files.keys() {
        if !seen_rel.contains(expected_rel) {
            return Err(IntentError::NotFound(format!(
                "Pinned workflow file '{}' is missing from '{}'",
                expected_rel, lock.path
            )));
        }
    }

    Ok(lock.revision)
}

#[derive(Deserialize)]
struct LoopLedger {
    goal: String,
    mode: String,
    #[allow(dead_code)]
    tick: i64,
    #[serde(default)]
    open_questions: Vec<String>,
    #[serde(default)]
    blocking_questions: Vec<String>,
    #[serde(default)]
    generated_test_hashes: Option<BTreeMap<String, String>>,
    #[serde(default)]
    reconciliation: Option<String>,
    #[serde(default)]
    last_results: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WitnessResult {
    #[serde(default)]
    phase: Option<String>,
    verdict: String,
    checks: Vec<WitnessCheck>,
    violations: Vec<WitnessViolation>,
    #[allow(dead_code)]
    record_path: String,
    #[allow(dead_code)]
    summary: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WitnessCheck {
    name: String,
    result: String,
    ground_truth: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WitnessViolation {
    violation: String,
    routing: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceEntry {
    #[allow(dead_code)]
    tick: i64,
    #[serde(default)]
    #[allow(dead_code)]
    phases: Vec<TracePhase>,
    tests: TraceTests,
    weed: String,
    uncovered_obligations: i64,
    open_questions: TraceQuestions,
    #[serde(default)]
    #[allow(dead_code)]
    durations_s: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TracePhase {
    #[allow(dead_code)]
    name: String,
    #[serde(default)]
    #[allow(dead_code)]
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceTests {
    passed: i64,
    failed: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TraceQuestions {
    blocking: i64,
    #[allow(dead_code)]
    parked: i64,
}

fn validate_slug(slug: &str) -> Result<()> {
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(IntentError::InvalidInput(format!(
            "Loop slug '{}' must match [a-z0-9-]+",
            slug
        )));
    }
    Ok(())
}

/// Validate `.allium-loop/<slug>.*` artifacts against upstream schemas and return a `LoopReceiptData`.
pub fn ingest_loop_artifacts<F>(
    workspace_root: &Path,
    harness_root: &Path,
    spec: &AlliumSnapshot,
    slug: &str,
    subjects: &[SubjectId],
    targets: &[TargetId],
    mut store_blob: F,
) -> Result<LoopReceiptData>
where
    F: FnMut(&[u8], &str) -> Result<BlobRef>,
{
    validate_slug(slug)?;
    if subjects.is_empty() {
        return Err(IntentError::InvalidInput(
            "Loop ingestion requires at least one subject".into(),
        ));
    }

    let workflow_revision = if harness_root.join("allium-workflow.lock.json").exists() {
        verify_workflow_lock(harness_root)?
    } else if cfg!(test) {
        "unpinned-local".to_string()
    } else {
        return Err(IntentError::NotFound(format!(
            "Workflow lock not found at '{}'",
            harness_root.join("allium-workflow.lock.json").display()
        )));
    };

    let canon_ws = canonical_root(workspace_root)?;
    let ledger_rel = format!(".allium-loop/{}.json", slug);
    let witness_rel = format!(".allium-loop/{}.witness.json", slug);
    let trace_rel = format!(".allium-loop/{}.trace.jsonl", slug);

    let ledger_path = resolve_existing_file(workspace_root, &canon_ws, &ledger_rel)?;
    let witness_path = resolve_existing_file(workspace_root, &canon_ws, &witness_rel)?;

    let ledger_bytes = fs::read(&ledger_path)?;
    let witness_bytes = fs::read(&witness_path)?;

    let ledger: LoopLedger = serde_json::from_slice(&ledger_bytes)?;
    if ledger.mode != "spec-first" && ledger.mode != "code-first" {
        return Err(IntentError::InvalidInput(format!(
            "Invalid loop ledger mode '{}'",
            ledger.mode
        )));
    }

    let witness: WitnessResult = serde_json::from_slice(&witness_bytes)?;
    if let Some(ref phase) = witness.phase {
        if phase != "witness" {
            return Err(IntentError::InvalidInput(format!(
                "Witness artifact has unexpected phase '{}'",
                phase
            )));
        }
    }
    if !matches!(witness.verdict.as_str(), "PASS" | "FAIL" | "INCONCLUSIVE") {
        return Err(IntentError::InvalidInput(format!(
            "Invalid witness verdict '{}'",
            witness.verdict
        )));
    }

    let trace_bytes = match resolve_existing_file(workspace_root, &canon_ws, &trace_rel) {
        Ok(p) => Some(fs::read(p)?),
        Err(IntentError::NotFound(_)) => None,
        Err(e) => return Err(e),
    };

    let mut subject_closures = BTreeMap::new();
    for s in subjects {
        let decl = spec.declarations.get(s).ok_or_else(|| {
            IntentError::NotFound(format!("Subject '{}' not found in Allium snapshot", s))
        })?;
        subject_closures.insert(s.clone(), decl.closure_hash.clone());
    }

    let mut blockers: Vec<String> = Vec::new();
    let mut checks: BTreeMap<String, bool> = BTreeMap::new();
    let mut witnessed_observations = BTreeSet::new();

    for c in &witness.checks {
        let passed = match c.result.as_str() {
            "pass" => true,
            "fail" | "inconclusive" => false,
            other => {
                return Err(IntentError::InvalidInput(format!(
                    "Invalid witness check result '{}' for '{}'",
                    other, c.name
                )));
            }
        };
        if checks.insert(c.name.clone(), passed).is_some() {
            blockers.push(format!("Duplicate witness check '{}'", c.name));
        }
        if c.name == "tests-pass" && passed {
            for line in c.ground_truth.lines() {
                if let Some(revision) = line.trim().strip_prefix("intent-observation:") {
                    match Digest::parse(revision.trim()) {
                        Ok(revision) => {
                            witnessed_observations.insert(revision);
                        }
                        Err(_) => blockers.push("Invalid witnessed observation revision".into()),
                    }
                }
            }
        }
    }

    for req in REQUIRED_WITNESS_CHECKS {
        match checks.get(req) {
            Some(true) => {}
            Some(false) => blockers.push(format!("Required witness check '{}' did not pass", req)),
            None => blockers.push(format!("Missing required witness check '{}'", req)),
        }
    }

    if witness.verdict != "PASS" {
        blockers.push(format!("Witness verdict is {}", witness.verdict));
    }
    for v in &witness.violations {
        blockers.push(format!("Witness violation ({}): {}", v.routing, v.violation));
    }

    // Check ledger contradictions.
    if !ledger.blocking_questions.is_empty() {
        blockers.push(format!(
            "Ledger contains blocking questions: {}",
            ledger.blocking_questions.join("; ")
        ));
    }
    if !ledger.open_questions.is_empty() {
        blockers.push(format!(
            "Ledger contains unresolved open questions: {}",
            ledger.open_questions.join("; ")
        ));
    }
    if let Some(ref rec) = ledger.reconciliation {
        if let Some(uncovered) = parse_reconciliation_uncovered(rec) {
            if uncovered > 0 {
                blockers.push(format!(
                    "Ledger reconciliation reports {} uncovered obligation(s)",
                    uncovered
                ));
            }
        }
    }

    if let Some(ref hashes) = ledger.generated_test_hashes {
        for (path, expected_raw) in hashes {
            let expected = expected_raw.strip_prefix("sha256:").unwrap_or(expected_raw);
            match resolve_existing_file(workspace_root, &canon_ws, path)
                .and_then(|p| hash_file(&p))
            {
                Ok(actual) if actual.as_str() == expected => {}
                Ok(actual) => blockers.push(format!(
                    "Generated test '{}' hash changed (expected {}, got {})",
                    path, expected, actual
                )),
                Err(_) => blockers.push(format!(
                    "Generated test '{}' missing or unreadable for hash verification",
                    path
                )),
            }
        }
    }

    if let Some(ref last_results) = ledger.last_results {
        check_last_results_contradictions(last_results, &mut blockers);
    }

    // Check trace contradictions when trace file exists.
    if let Some(ref tb) = trace_bytes {
        let trace_str = std::str::from_utf8(tb).map_err(|_| {
            IntentError::InvalidInput("Loop trace.jsonl is not valid UTF-8".into())
        })?;
        let mut entries = Vec::new();
        for line in trace_str.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let entry: TraceEntry = serde_json::from_str(trimmed)?;
            entries.push(entry);
        }
        if entries.is_empty() {
            blockers.push("Loop trace.jsonl contains no trace entries".into());
        } else {
            let last = entries.last().expect("non-empty");
            if last.tests.failed > 0 || last.tests.passed <= 0 {
                blockers.push(format!(
                    "Trace final tick reports {} passed, {} failed tests",
                    last.tests.passed, last.tests.failed
                ));
            }
            if last.weed != "clean" {
                blockers.push(format!("Trace final tick reports weed '{}'", last.weed));
            }
            if last.uncovered_obligations > 0 {
                blockers.push(format!(
                    "Trace final tick reports {} uncovered obligation(s)",
                    last.uncovered_obligations
                ));
            }
            if last.open_questions.blocking > 0 {
                blockers.push(format!(
                    "Trace final tick reports {} blocking open question(s)",
                    last.open_questions.blocking
                ));
            }
        }
    }

    // Spec open questions on requested subjects also prevent a pass.
    for s in subjects {
        if let Some(decl) = spec.declarations.get(s) {
            if !decl.open_questions.is_empty() {
                blockers.push(format!(
                    "Subject '{}' still has spec open questions: {}",
                    s,
                    decl.open_questions.join("; ")
                ));
            }
        }
    }

    let ledger_blob = store_blob(&ledger_bytes, "application/json")?;
    let trace_blob = match trace_bytes {
        Some(ref tb) => Some(store_blob(tb, "application/x-ndjson")?),
        None => None,
    };
    let witness_blob = store_blob(&witness_bytes, "application/json")?;

    let verdict = if witness.verdict == "PASS" && blockers.is_empty() {
        WitnessVerdict::WitnessPass
    } else {
        WitnessVerdict::Blocked
    };

    Ok(LoopReceiptData {
        slug: slug.to_string(),
        goal: ledger.goal,
        mode: ledger.mode,
        verdict,
        workflow_revision,
        subject_closures,
        targets: targets.to_vec(),
        witnessed_observations,
        ledger_blob,
        trace_blob,
        witness_blob,
        checks,
        blockers,
    })
}

fn parse_reconciliation_uncovered(line: &str) -> Option<u64> {
    let re = regex::Regex::new(r"(\d+)\s+uncovered").ok()?;
    let caps = re.captures(line)?;
    caps[1].parse::<u64>().ok()
}

fn check_last_results_contradictions(last_results: &serde_json::Value, blockers: &mut Vec<String>) {
    let Some(obj) = last_results.as_object() else {
        return;
    };

    if let Some(weed) = obj.get("weed") {
        if weed.get("verdict").and_then(|v| v.as_str()) == Some("dirty") {
            blockers.push("Ledger last_results.weed verdict is dirty".into());
        }
        if weed
            .get("divergences")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty())
        {
            blockers.push("Ledger last_results.weed contains unresolved divergences".into());
        }
        if weed
            .get("open_questions")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty())
        {
            blockers.push("Ledger last_results.weed reports open questions".into());
        }
    }

    if let Some(prop) = obj.get("propagate") {
        if prop
            .get("uncovered_obligations")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty())
        {
            blockers.push("Ledger last_results.propagate has uncovered_obligations".into());
        }
        if prop
            .get("obligations")
            .and_then(|o| o.get("uncovered"))
            .and_then(|u| u.as_i64())
            .is_some_and(|u| u > 0)
        {
            blockers.push("Ledger last_results.propagate reports uncovered > 0".into());
        }
    }

    for phase in ["distill", "tend"] {
        if let Some(res) = obj.get(phase) {
            if res
                .get("blocking_questions")
                .and_then(|v| v.as_array())
                .is_some_and(|arr| !arr.is_empty())
            {
                blockers.push(format!(
                    "Ledger last_results.{} reports blocking_questions",
                    phase
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intent_model::{
        DeclarationInfo, DeclarationKind, Digest, MeaningStatus, SourceAnchor, ToolchainProvenance,
    };
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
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

    fn dummy_snapshot(subj: &str, open_questions: Vec<String>) -> AlliumSnapshot {
        let subj_id = SubjectId::new(subj).unwrap();
        let mut closure = BTreeSet::new();
        closure.insert(subj_id.clone());
        let closure_hash = Digest::from_bytes(subj.as_bytes());
        let mut declarations = BTreeMap::new();
        declarations.insert(
            subj_id.clone(),
            DeclarationInfo {
                id: subj_id,
                locator: format!("spec.allium#Rule:{}", subj),
                name: subj.into(),
                kind: DeclarationKind::Rule,
                behavioral: true,
                source: SourceAnchor {
                    file: "spec.allium".into(),
                    line: 1,
                    column: 1,
                    byte_start: 0,
                    byte_end: 10,
                    selector: subj.into(),
                },
                own_hash: closure_hash.clone(),
                direct_dependencies: BTreeSet::new(),
                closure,
                closure_hash,
                meaning: MeaningStatus::Resolved,
                open_questions,
                diagnostics: Vec::new(),
                obligations: Vec::new(),
            },
        );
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
            fingerprint: Digest::from_bytes(b"fp"),
        }
    }

    #[test]
    fn verify_workflow_lock_passes_repo_and_rejects_tampered_copy() {
        let rev = verify_workflow_lock(&repo_root()).expect("repo workflow lock must verify");
        assert_eq!(rev, "4870af97e4d742c66158e82a44fabec00d7a120a");

        // Tampered vendor copy must fail verification.
        let tmp = TempDir::new().unwrap();
        fs::create_dir_all(tmp.path().join("vendor/allium")).unwrap();
        fs::write(tmp.path().join("vendor/allium/a.txt"), "hello").unwrap();
        let good_hash = Digest::from_bytes(b"hello").as_str().to_string();
        let lock_json = serde_json::json!({
            "schema": "intent-allium-workflow/1",
            "revision": "test-rev",
            "path": "vendor/allium",
            "files": {
                "a.txt": good_hash,
            }
        });
        fs::write(
            tmp.path().join("allium-workflow.lock.json"),
            serde_json::to_vec(&lock_json).unwrap(),
        )
        .unwrap();
        assert_eq!(verify_workflow_lock(tmp.path()).unwrap(), "test-rev");

        // Tamper with vendor file.
        fs::write(tmp.path().join("vendor/allium/a.txt"), "tampered").unwrap();
        let err = verify_workflow_lock(tmp.path()).unwrap_err();
        assert!(matches!(err, IntentError::InvalidInput(_)));
    }

    fn write_loop_files(
        ws: &Path,
        slug: &str,
        ledger: serde_json::Value,
        trace_lines: Option<&[serde_json::Value]>,
        witness: serde_json::Value,
    ) {
        let loop_dir = ws.join(".allium-loop");
        fs::create_dir_all(&loop_dir).unwrap();
        fs::write(
            loop_dir.join(format!("{}.json", slug)),
            serde_json::to_vec_pretty(&ledger).unwrap(),
        )
        .unwrap();
        fs::write(
            loop_dir.join(format!("{}.witness.json", slug)),
            serde_json::to_vec_pretty(&witness).unwrap(),
        )
        .unwrap();
        if let Some(lines) = trace_lines {
            let body = lines
                .iter()
                .map(|l| serde_json::to_string(l).unwrap())
                .collect::<Vec<_>>()
                .join("\n");
            fs::write(loop_dir.join(format!("{}.trace.jsonl", slug)), body).unwrap();
        }
    }

    fn passing_witness(slug: &str) -> serde_json::Value {
        serde_json::json!({
            "phase": "witness",
            "verdict": "PASS",
            "checks": [
                {"name": "tests-pass", "result": "pass", "ground_truth": "exit 0"},
                {"name": "no-test-weakened", "result": "pass", "ground_truth": "hashes match"},
                {"name": "coverage", "result": "pass", "ground_truth": "3/3"},
                {"name": "weed-verdict", "result": "pass", "ground_truth": "clean"},
                {"name": "open-questions", "result": "pass", "ground_truth": "0"},
                {"name": "convergence", "result": "pass", "ground_truth": "converged"}
            ],
            "violations": [],
            "record_path": format!(".allium-loop/{}.witness.json", slug),
            "summary": "All checks passed"
        })
    }

    #[test]
    fn ingest_loop_artifacts_accepts_clean_run_and_blocks_contradictions() {
        let ws = TempDir::new().unwrap();
        let slug = "billing-check";
        let subj = SubjectId::new("billing.issue").unwrap();
        let target = TargetId::new("python").unwrap();
        let spec = dummy_snapshot("billing.issue", vec![]);

        fs::write(ws.path().join("test_billing.py"), "assert True\n").unwrap();
        let test_hash = Digest::from_bytes(b"assert True\n").as_str().to_string();

        let clean_ledger = serde_json::json!({
            "goal": "Implement billing issue",
            "mode": "spec-first",
            "tick": 1,
            "open_questions": [],
            "generated_test_hashes": {
                "test_billing.py": format!("sha256:{}", test_hash)
            },
            "reconciliation": "3 obligations, 3 covered, 0 uncovered",
            "last_results": {
                "weed": {
                    "phase": "weed",
                    "mode": "check",
                    "verdict": "clean",
                    "divergences": [],
                    "summary": "clean"
                },
                "propagate": {
                    "phase": "propagate",
                    "obligations": {"total": 3, "covered": 3, "uncovered": 0},
                    "uncovered_obligations": [],
                    "generated_tests": [],
                    "summary": "3 obligations, 3 covered, 0 uncovered"
                }
            }
        });
        let clean_trace = vec![serde_json::json!({
            "tick": 1,
            "phases": [{"name": "weed", "reason": "initial"}],
            "tests": {"passed": 3, "failed": 0},
            "weed": "clean",
            "uncovered_obligations": 0,
            "open_questions": {"blocking": 0, "parked": 0}
        })];

        write_loop_files(
            ws.path(),
            slug,
            clean_ledger,
            Some(&clean_trace),
            passing_witness(slug),
        );

        let receipt = ingest_loop_artifacts(
            ws.path(),
            &repo_root(),
            &spec,
            slug,
            std::slice::from_ref(&subj),
            std::slice::from_ref(&target),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(receipt.verdict, WitnessVerdict::WitnessPass);
        assert!(receipt.blockers.is_empty());
        assert_eq!(
            receipt.workflow_revision,
            "4870af97e4d742c66158e82a44fabec00d7a120a"
        );
        assert!(receipt.trace_blob.is_some());

        // Contradiction 1: dirty weed in ledger even though witness claims PASS -> Blocked.
        let dirty_ledger = serde_json::json!({
            "goal": "Implement billing issue",
            "mode": "spec-first",
            "tick": 1,
            "last_results": {
                "weed": {
                    "phase": "weed",
                    "verdict": "dirty",
                    "divergences": [{"subject": "billing.issue", "classification": "code-bug", "spec": "a", "code": "b"}],
                    "summary": "1 divergence"
                }
            }
        });
        write_loop_files(
            ws.path(),
            slug,
            dirty_ledger,
            Some(&clean_trace),
            passing_witness(slug),
        );
        let dirty_receipt = ingest_loop_artifacts(
            ws.path(),
            &repo_root(),
            &spec,
            slug,
            std::slice::from_ref(&subj),
            std::slice::from_ref(&target),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(dirty_receipt.verdict, WitnessVerdict::Blocked);
        assert!(!dirty_receipt.blockers.is_empty());

        // Contradiction 2: tampered generated test file -> Blocked.
        fs::write(ws.path().join("test_billing.py"), "assert False\n").unwrap();
        let tamper_ledger = serde_json::json!({
            "goal": "Implement billing issue",
            "mode": "spec-first",
            "tick": 1,
            "generated_test_hashes": {
                "test_billing.py": test_hash
            }
        });
        write_loop_files(
            ws.path(),
            slug,
            tamper_ledger,
            Some(&clean_trace),
            passing_witness(slug),
        );
        let tamper_receipt = ingest_loop_artifacts(
            ws.path(),
            &repo_root(),
            &spec,
            slug,
            std::slice::from_ref(&subj),
            std::slice::from_ref(&target),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(tamper_receipt.verdict, WitnessVerdict::Blocked);

        // Invalid slug rejected.
        let err = ingest_loop_artifacts(
            ws.path(),
            &repo_root(),
            &spec,
            "../escape",
            &[subj],
            &[target],
            mem_blob_store(),
        )
        .unwrap_err();
        assert!(matches!(err, IntentError::InvalidInput(_)));
    }
}
