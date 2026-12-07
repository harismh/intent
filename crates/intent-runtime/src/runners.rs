//! Bounded process-group runner, 6 native test adapters, and pluggable verification claims.

use crate::path_util::{
    canonical_root, hash_file, resolve_contained_path, resolve_existing_dir, resolve_existing_file,
};
use intent_model::{
    AdapterKind, BlobRef, CaseId, CaseOutcome, ClaimOutcome, Digest, InputPin, InputPinKind,
    IntentError, ObligationId, ObservedCase, Result, RunOutcome, SubjectId, TargetConfig, TargetId,
    TestCounts, TestObservationData, VerificationClaimData,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Result of executing a configured test target with captured output blobs and input pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedRun {
    pub observation: TestObservationData,
    pub stdout_bytes: Vec<u8>,
    pub stderr_bytes: Vec<u8>,
    pub input_pins: Vec<InputPin>,
}

/// Specification for running an external proof or static verification checker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalClaimSpec {
    pub method_name: String,
    pub method_version: String,
    pub claim_symbol: String,
    pub claim_file: String,
    pub against_closure: Digest,
    pub obligations: Vec<ObligationId>,
    pub assumptions: Vec<String>,
    pub input_files: Vec<String>,
    pub subject: Option<SubjectId>,
}

/// Compute the deterministic RFC 8785 JCS digest over a target's runner configuration.
pub fn compute_runner_digest(target: &TargetConfig) -> Result<Digest> {
    Ok(intent_jcs::digest_of(&(
        &target.command,
        &target.cwd,
        &target.adapter,
        &target.junit_path,
        target.timeout_ms,
    ))?)
}

fn next_request_id() -> String {
    let seq = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = jiff::Timestamp::now().as_nanosecond();
    let pid = std::process::id();
    let seed = format!("{}:{}:{}", pid, nanos, seq);
    Digest::from_bytes(seed.as_bytes()).as_str()[..32].to_string()
}

struct ProcessResult {
    stdout_bytes: Vec<u8>,
    stderr_bytes: Vec<u8>,
    exit_code: Option<i32>,
    timed_out: bool,
    spawn_error: Option<String>,
    started_at: String,
    ended_at: String,
}

fn run_bounded_process(
    command: &[String],
    cwd: &Path,
    timeout_ms: u64,
    stdin_payload: Option<&[u8]>,
) -> Result<ProcessResult> {
    if command.is_empty() {
        return Err(IntentError::InvalidInput(
            "Runner command must not be empty".into(),
        ));
    }

    let started_at = jiff::Timestamp::now().to_string();
    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin_payload.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Safety: only calls async-signal-safe libc::setpgid before exec.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setpgid(0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let ended_at = jiff::Timestamp::now().to_string();
            return Ok(ProcessResult {
                stdout_bytes: Vec::new(),
                stderr_bytes: format!("Failed to spawn '{}': {}", command[0], e).into_bytes(),
                exit_code: None,
                timed_out: false,
                spawn_error: Some(e.to_string()),
                started_at,
                ended_at,
            });
        }
    };

    if let Some(payload) = stdin_payload {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload);
            let _ = stdin.flush();
            // Dropping `stdin` closes the child's stdin pipe cleanly.
        }
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let timeout = Duration::from_millis(timeout_ms.max(1));
    let start = Instant::now();
    let mut timed_out = false;
    let mut exit_status: Option<ExitStatus> = None;

    let (stdout_bytes, stderr_bytes) = std::thread::scope(|scope| {
        let out_handle = scope.spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(mut out) = stdout {
                let _ = out.read_to_end(&mut buf);
            }
            buf
        });
        let err_handle = scope.spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(mut err) = stderr {
                let _ = err.read_to_end(&mut buf);
            }
            buf
        });

        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_status = Some(status);
                    break;
                }
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        timed_out = true;
                        terminate_process_group(&mut child, &mut exit_status);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    exit_status = child.wait().ok();
                    break;
                }
            }
        }

        (
            out_handle.join().unwrap_or_default(),
            err_handle.join().unwrap_or_default(),
        )
    });

    let ended_at = jiff::Timestamp::now().to_string();
    Ok(ProcessResult {
        stdout_bytes,
        stderr_bytes,
        exit_code: exit_status.and_then(|s| s.code()),
        timed_out,
        spawn_error: None,
        started_at,
        ended_at,
    })
}

fn terminate_process_group(
    child: &mut std::process::Child,
    exit_status: &mut Option<ExitStatus>,
) {
    #[cfg(unix)]
    {
        let pgid = child.id() as libc::pid_t;
        unsafe {
            libc::kill(-pgid, libc::SIGTERM);
        }
        let grace_start = Instant::now();
        let grace = Duration::from_millis(250);
        while grace_start.elapsed() < grace {
            if let Ok(Some(status)) = child.try_wait() {
                *exit_status = Some(status);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
        *exit_status = child.wait().ok();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        *exit_status = child.wait().ok();
    }
}

/// Execute a configured test target, verify artifact immutability, parse adapter output, and pin inputs.
#[allow(clippy::too_many_arguments)]
pub fn execute_target<F>(
    root: &Path,
    target_id: &TargetId,
    target: &TargetConfig,
    spec_closures: &BTreeMap<SubjectId, Digest>,
    test_files: &BTreeMap<String, Digest>,
    helper_files: &BTreeMap<String, Digest>,
    requested_cases: &[CaseId],
    mut store_blob: F,
) -> Result<CapturedRun>
where
    F: FnMut(&[u8], &str) -> Result<BlobRef>,
{
    let canon_root = canonical_root(root)?;
    let canon_cwd = resolve_existing_dir(root, &canon_root, &target.cwd)?;
    let runner_digest = compute_runner_digest(target)?;

    // Capture pre-run SHA-256 of all declared artifacts plus test/helper files inside workspace.
    let mut watched_files: BTreeMap<String, (PathBuf, Digest)> = BTreeMap::new();
    for rel in &target.artifacts {
        let resolved = resolve_existing_file(root, &canon_root, rel)?;
        let digest = hash_file(&resolved)?;
        watched_files.insert(rel.clone(), (resolved, digest));
    }
    for rel in test_files.keys().chain(helper_files.keys()) {
        if !watched_files.contains_key(rel) {
            let resolved = resolve_existing_file(root, &canon_root, rel)?;
            let digest = hash_file(&resolved)?;
            watched_files.insert(rel.clone(), (resolved, digest));
        }
    }

    // Deduplicate requested cases preserving deterministic order.
    let mut dedup_cases: Vec<CaseId> = Vec::new();
    let mut seen_cases: BTreeSet<CaseId> = BTreeSet::new();
    for case in requested_cases {
        if seen_cases.insert(case.clone()) {
            dedup_cases.push(case.clone());
        }
    }

    // Remove any stale JUnit XML file before spawning so old outputs are never misread.
    let resolved_junit_path = if target.adapter == AdapterKind::JunitXml {
        if let Some(ref p) = target.junit_path {
            let path = resolve_contained_path(root, &canon_root, p)?;
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if meta.is_dir() {
                    return Err(IntentError::InvalidInput(format!(
                        "junit_path '{}' is a directory",
                        p
                    )));
                }
                fs::remove_file(&path)?;
            }
            Some(path)
        } else {
            None
        }
    } else {
        None
    };

    // Prepare IntentJson request payload if needed.
    let (request_id, stdin_bytes) = if target.adapter == AdapterKind::IntentJson {
        let req_id = next_request_id();
        let checks: Vec<serde_json::Value> = dedup_cases
            .iter()
            .map(|c| serde_json::json!({ "id": c.as_str() }))
            .collect();
        let body = serde_json::json!({
            "schema": "intent-test-request/1",
            "request_id": req_id,
            "checks": checks,
        });
        let encoded = serde_json::to_vec(&body)?;
        (Some(req_id), Some(encoded))
    } else {
        (None, None)
    };

    let proc_res = run_bounded_process(
        &target.command,
        &canon_cwd,
        target.timeout_ms,
        stdin_bytes.as_deref(),
    )?;

    // Check whether any watched artifact mutated during execution.
    let mut artifact_mutated = false;
    for (resolved, pre_digest) in watched_files.values() {
        match hash_file(resolved) {
            Ok(post_digest) if &post_digest == pre_digest => {}
            _ => {
                artifact_mutated = true;
                break;
            }
        }
    }

    let stdout_blob = store_blob(&proc_res.stdout_bytes, "text/plain; charset=utf-8")?;
    let stderr_blob = store_blob(&proc_res.stderr_bytes, "text/plain; charset=utf-8")?;

    let (outcome, counts, cases, coverage_verified) = if proc_res.spawn_error.is_some() {
        (RunOutcome::SpawnFailed, None, Vec::new(), false)
    } else if proc_res.timed_out {
        (RunOutcome::TimedOut, None, Vec::new(), false)
    } else if artifact_mutated {
        (RunOutcome::Malformed, None, Vec::new(), false)
    } else {
        parse_adapter_output(
            target.adapter,
            proc_res.exit_code,
            &proc_res.stdout_bytes,
            &proc_res.stderr_bytes,
            resolved_junit_path.as_deref(),
            request_id.as_deref(),
            &dedup_cases,
        )
    };

    // Assemble InputPins deterministically.
    let mut input_pins = Vec::new();
    for (subject, digest) in spec_closures {
        input_pins.push(InputPin {
            kind: InputPinKind::SpecClosure,
            key: subject.as_str().to_string(),
            path: None,
            digest: digest.clone(),
        });
    }
    for path in test_files.keys() {
        let (_, digest) = &watched_files[path];
        input_pins.push(InputPin {
            kind: InputPinKind::TestFile,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    for path in helper_files.keys() {
        if test_files.contains_key(path) {
            continue;
        }
        let (_, digest) = &watched_files[path];
        input_pins.push(InputPin {
            kind: InputPinKind::HelperFile,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    for path in &target.artifacts {
        if test_files.contains_key(path) || helper_files.contains_key(path) {
            continue;
        }
        let (_, digest) = &watched_files[path];
        input_pins.push(InputPin {
            kind: InputPinKind::ImplementationFile,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    input_pins.push(InputPin {
        kind: InputPinKind::RunnerConfig,
        key: target_id.as_str().to_string(),
        path: None,
        digest: runner_digest,
    });

    let observation = TestObservationData {
        argv: target.command.clone(),
        cwd: target.cwd.clone(),
        adapter: target.adapter,
        timeout_ms: target.timeout_ms,
        started_at: proc_res.started_at,
        ended_at: proc_res.ended_at,
        outcome,
        exit_code: proc_res.exit_code,
        counts,
        cases,
        stdout: stdout_blob,
        stderr: stderr_blob,
        coverage_verified,
    };

    Ok(CapturedRun {
        observation,
        stdout_bytes: proc_res.stdout_bytes,
        stderr_bytes: proc_res.stderr_bytes,
        input_pins,
    })
}

fn parse_adapter_output(
    adapter: AdapterKind,
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
    stderr_bytes: &[u8],
    junit_path: Option<&Path>,
    request_id: Option<&str>,
    dedup_cases: &[CaseId],
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    match adapter {
        AdapterKind::CargoTest => parse_cargo_test(exit_code, stdout_bytes),
        AdapterKind::JunitXml => parse_junit_xml(exit_code, stdout_bytes, junit_path),
        AdapterKind::VitestJson => parse_vitest_json(exit_code, stdout_bytes),
        AdapterKind::Unittest => parse_unittest(exit_code, stdout_bytes, stderr_bytes),
        AdapterKind::IntentJson => {
            parse_intent_json(exit_code, stdout_bytes, request_id.unwrap_or(""), dedup_cases)
        }
        AdapterKind::ExitStatus => {
            let outcome = if exit_code == Some(0) {
                RunOutcome::Succeeded
            } else {
                RunOutcome::Failed
            };
            (outcome, None, Vec::new(), false)
        }
    }
}

fn finalize_case_run(
    exit_code: Option<i32>,
    cases: Vec<ObservedCase>,
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    if cases.is_empty() {
        return (RunOutcome::NoTests, Some(TestCounts { passed: 0, failed: 0, skipped: 0, total: 0 }), cases, false);
    }
    let mut passed = 0u64;
    let mut failed = 0u64;
    let mut skipped = 0u64;
    for c in &cases {
        match c.outcome {
            CaseOutcome::Passed => passed += 1,
            CaseOutcome::Failed => failed += 1,
            CaseOutcome::Skipped => skipped += 1,
        }
    }
    let counts = TestCounts {
        passed,
        failed,
        skipped,
        total: passed + failed + skipped,
    };
    let outcome = if failed > 0 {
        RunOutcome::Failed
    } else if exit_code != Some(0) {
        RunOutcome::Malformed
    } else {
        RunOutcome::Succeeded
    };
    let coverage_verified = matches!(outcome, RunOutcome::Succeeded | RunOutcome::Failed) && !cases.is_empty();
    (outcome, Some(counts), cases, coverage_verified)
}

fn parse_cargo_test(
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    let text = String::from_utf8_lossy(stdout_bytes);
    let re = Regex::new(r"^test\s+(.+?)\s+\.\.\.\s+(ok|FAILED|ignored)(?:\s.*)?$")
        .expect("valid cargo test regex");
    let mut cases = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_end_matches('\r').trim();
        if let Some(caps) = re.captures(trimmed) {
            let name = caps[1].trim();
            let status = &caps[2];
            let Ok(id) = CaseId::new(name) else {
                return (RunOutcome::Malformed, None, Vec::new(), false);
            };
            let outcome = match status {
                "ok" => CaseOutcome::Passed,
                "FAILED" => CaseOutcome::Failed,
                "ignored" => CaseOutcome::Skipped,
                _ => unreachable!(),
            };
            cases.push(ObservedCase {
                id,
                outcome,
                details: None,
            });
        }
    }
    finalize_case_run(exit_code, cases)
}

fn parse_junit_xml(
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
    junit_path: Option<&Path>,
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    let xml_bytes = if let Some(path) = junit_path {
        match fs::read(path) {
            Ok(bytes) => bytes,
            Err(_) => return (RunOutcome::Malformed, None, Vec::new(), false),
        }
    } else {
        stdout_bytes.to_vec()
    };

    let xml_str = match std::str::from_utf8(&xml_bytes) {
        Ok(s) => s,
        Err(_) => return (RunOutcome::Malformed, None, Vec::new(), false),
    };

    struct ActiveCase {
        id: CaseId,
        outcome: CaseOutcome,
        details: Option<String>,
        capturing_detail: bool,
        detail_buf: String,
    }

    let mut reader = Reader::from_str(xml_str);
    reader.config_mut().trim_text(true);
    let mut cases = Vec::new();
    let mut active: Option<ActiveCase> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = e.local_name();
                if tag.as_ref() == "testcase" {
                    match extract_testcase_id(&e) {
                        Some(id) => {
                            active = Some(ActiveCase {
                                id,
                                outcome: CaseOutcome::Passed,
                                details: None,
                                capturing_detail: false,
                                detail_buf: String::new(),
                            });
                        }
                        None => return (RunOutcome::Malformed, None, Vec::new(), false),
                    }
                } else if let Some(ref mut cur) = active {
                    if tag.as_ref() == "failure" || tag.as_ref() == "error" {
                        cur.outcome = CaseOutcome::Failed;
                        cur.capturing_detail = true;
                        if let Some(msg) = extract_attr(&e, "message") {
                            cur.detail_buf = msg;
                        }
                    } else if tag.as_ref() == "skipped" {
                        if cur.outcome != CaseOutcome::Failed {
                            cur.outcome = CaseOutcome::Skipped;
                        }
                        cur.capturing_detail = true;
                        if let Some(msg) = extract_attr(&e, "message") {
                            cur.detail_buf = msg;
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = e.local_name();
                if tag.as_ref() == "testcase" {
                    match extract_testcase_id(&e) {
                        Some(id) => {
                            cases.push(ObservedCase {
                                id,
                                outcome: CaseOutcome::Passed,
                                details: None,
                            });
                        }
                        None => return (RunOutcome::Malformed, None, Vec::new(), false),
                    }
                } else if let Some(ref mut cur) = active {
                    if tag.as_ref() == "failure" || tag.as_ref() == "error" {
                        cur.outcome = CaseOutcome::Failed;
                        if let Some(msg) = extract_attr(&e, "message") {
                            cur.details = Some(msg);
                        }
                    } else if tag.as_ref() == "skipped" {
                        if cur.outcome != CaseOutcome::Failed {
                            cur.outcome = CaseOutcome::Skipped;
                        }
                        if let Some(msg) = extract_attr(&e, "message") {
                            cur.details = Some(msg);
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(ref mut cur) = active {
                    if cur.capturing_detail {
                        let decoded = t.xml_content(quick_xml::XmlVersion::Implicit1_0);
                        let s = decoded.trim();
                        if !s.is_empty() {
                            if !cur.detail_buf.is_empty() {
                                cur.detail_buf.push_str(": ");
                            }
                            cur.detail_buf.push_str(s);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = e.local_name();
                if tag.as_ref() == "testcase" {
                    if let Some(cur) = active.take() {
                        cases.push(ObservedCase {
                            id: cur.id,
                            outcome: cur.outcome,
                            details: cur.details,
                        });
                    }
                } else if tag.as_ref() == "failure"
                    || tag.as_ref() == "error"
                    || tag.as_ref() == "skipped"
                {
                    if let Some(ref mut cur) = active {
                        cur.capturing_detail = false;
                        if !cur.detail_buf.is_empty() {
                            cur.details = Some(std::mem::take(&mut cur.detail_buf));
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return (RunOutcome::Malformed, None, Vec::new(), false),
            _ => {}
        }
    }

    if active.is_some() {
        return (RunOutcome::Malformed, None, Vec::new(), false);
    }

    finalize_case_run(exit_code, cases)
}

fn extract_attr(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            if let Ok(val) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn extract_testcase_id(e: &quick_xml::events::BytesStart<'_>) -> Option<CaseId> {
    let name = extract_attr(e, "name")?;
    let classname = extract_attr(e, "classname");
    let full = match classname {
        Some(cn) if !cn.is_empty() => format!("{}::{}", cn, name),
        _ => name,
    };
    CaseId::new(full).ok()
}

#[derive(Deserialize)]
struct VitestReport {
    #[serde(rename = "testResults")]
    test_results: Vec<VitestFileResult>,
}

#[derive(Deserialize)]
struct VitestFileResult {
    #[serde(rename = "assertionResults", default)]
    assertion_results: Vec<VitestAssertionResult>,
}

#[derive(Deserialize)]
struct VitestAssertionResult {
    #[serde(rename = "fullName", default)]
    full_name: Option<String>,
    #[serde(rename = "ancestorTitles", default)]
    ancestor_titles: Vec<String>,
    #[serde(default)]
    title: Option<String>,
    status: String,
    #[serde(rename = "failureMessages", default)]
    failure_messages: Vec<String>,
}

fn parse_vitest_json(
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    let report: VitestReport = match serde_json::from_slice(stdout_bytes) {
        Ok(r) => r,
        Err(_) => return (RunOutcome::Malformed, None, Vec::new(), false),
    };

    let mut cases = Vec::new();
    for file_res in report.test_results {
        for assertion in file_res.assertion_results {
            let id_str = match assertion.full_name.as_deref().map(str::trim) {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => {
                    let mut parts: Vec<String> = assertion
                        .ancestor_titles
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if let Some(title) = assertion.title.as_deref().map(str::trim) {
                        if !title.is_empty() {
                            parts.push(title.to_string());
                        }
                    }
                    parts.join(" ")
                }
            };
            let Ok(id) = CaseId::new(id_str) else {
                return (RunOutcome::Malformed, None, Vec::new(), false);
            };
            let outcome = match assertion.status.as_str() {
                "passed" => CaseOutcome::Passed,
                "failed" => CaseOutcome::Failed,
                "pending" | "skipped" | "todo" | "disabled" => CaseOutcome::Skipped,
                _ => return (RunOutcome::Malformed, None, Vec::new(), false),
            };
            let details = if assertion.failure_messages.is_empty() {
                None
            } else {
                Some(assertion.failure_messages.join("\n"))
            };
            cases.push(ObservedCase {
                id,
                outcome,
                details,
            });
        }
    }

    finalize_case_run(exit_code, cases)
}

fn parse_unittest(
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
    stderr_bytes: &[u8],
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    let re = Regex::new(
        r"^(\S+)\s+\(([^)]+)\)\s+\.\.\.\s+(ok|FAIL|ERROR|skipped(?:\s+.*)?|expected failure|unexpected success)\s*$",
    )
    .expect("valid unittest regex");

    let mut combined = String::from_utf8_lossy(stderr_bytes).into_owned();
    let stdout_str = String::from_utf8_lossy(stdout_bytes);
    if !stdout_str.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stdout_str);
    }

    let mut cases = Vec::new();
    for line in combined.lines() {
        let trimmed = line.trim_end_matches('\r').trim();
        if let Some(caps) = re.captures(trimmed) {
            let method = caps[1].trim();
            let qual = caps[2].trim();
            let status = caps[3].trim();
            let id_str = if qual == method || qual.ends_with(&format!(".{}", method)) {
                qual.to_string()
            } else {
                format!("{}.{}", qual, method)
            };
            let Ok(id) = CaseId::new(id_str) else {
                return (RunOutcome::Malformed, None, Vec::new(), false);
            };
            let (outcome, details) = if status == "ok" || status == "expected failure" {
                (CaseOutcome::Passed, None)
            } else if status == "FAIL" || status == "ERROR" || status == "unexpected success" {
                (CaseOutcome::Failed, Some(status.to_string()))
            } else if status.starts_with("skipped") {
                let reason = status.strip_prefix("skipped").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                (CaseOutcome::Skipped, reason)
            } else {
                return (RunOutcome::Malformed, None, Vec::new(), false);
            };
            cases.push(ObservedCase {
                id,
                outcome,
                details,
            });
        }
    }

    finalize_case_run(exit_code, cases)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentJsonResponse {
    schema: String,
    request_id: String,
    results: Vec<IntentJsonCaseResult>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentJsonCaseResult {
    check_id: CaseId,
    outcome: String,
    #[serde(default)]
    details: Option<String>,
}

fn parse_intent_json(
    exit_code: Option<i32>,
    stdout_bytes: &[u8],
    expected_request_id: &str,
    dedup_cases: &[CaseId],
) -> (RunOutcome, Option<TestCounts>, Vec<ObservedCase>, bool) {
    let resp: IntentJsonResponse = match serde_json::from_slice(stdout_bytes) {
        Ok(r) => r,
        Err(_) => return (RunOutcome::Malformed, None, Vec::new(), false),
    };
    if resp.schema != "intent-test-results/1" || resp.request_id != expected_request_id {
        return (RunOutcome::Malformed, None, Vec::new(), false);
    }

    let expected_set: BTreeSet<&CaseId> = dedup_cases.iter().collect();
    let mut seen: BTreeSet<CaseId> = BTreeSet::new();
    let mut cases = Vec::with_capacity(resp.results.len());

    for item in resp.results {
        if !seen.insert(item.check_id.clone()) {
            return (RunOutcome::Malformed, None, Vec::new(), false);
        }
        if !expected_set.contains(&item.check_id) {
            return (RunOutcome::Malformed, None, Vec::new(), false);
        }
        let outcome = match item.outcome.as_str() {
            "passed" => CaseOutcome::Passed,
            "failed" => CaseOutcome::Failed,
            "skipped" => CaseOutcome::Skipped,
            _ => return (RunOutcome::Malformed, None, Vec::new(), false),
        };
        cases.push(ObservedCase {
            id: item.check_id,
            outcome,
            details: item.details,
        });
    }

    if seen.len() != expected_set.len() {
        return (RunOutcome::Malformed, None, Vec::new(), false);
    }

    finalize_case_run(exit_code, cases)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ExternalClaimReport {
    schema: String,
    claim_symbol: String,
    outcome: String,
    #[serde(default)]
    assumptions: Vec<String>,
    #[serde(default)]
    diagnostics: Vec<String>,
}

/// Run an external formal verification / static checker command and capture typed claim evidence.
pub fn verify_external_claim<F>(
    root: &Path,
    command: &[String],
    cwd: &str,
    timeout_ms: u64,
    claim_meta: ExternalClaimSpec,
    mut store_blob: F,
) -> Result<(VerificationClaimData, Vec<InputPin>)>
where
    F: FnMut(&[u8], &str) -> Result<BlobRef>,
{
    let canon_root = canonical_root(root)?;
    let canon_cwd = resolve_existing_dir(root, &canon_root, cwd)?;

    let mut watched: BTreeMap<String, (PathBuf, Digest)> = BTreeMap::new();
    let resolved_claim = resolve_existing_file(root, &canon_root, &claim_meta.claim_file)?;
    watched.insert(
        claim_meta.claim_file.clone(),
        (resolved_claim.clone(), hash_file(&resolved_claim)?),
    );
    for rel in &claim_meta.input_files {
        if !watched.contains_key(rel) {
            let resolved = resolve_existing_file(root, &canon_root, rel)?;
            watched.insert(rel.clone(), (resolved.clone(), hash_file(&resolved)?));
        }
    }

    let proc_res = run_bounded_process(command, &canon_cwd, timeout_ms, None)?;

    let mut mutated = false;
    for (resolved, pre_digest) in watched.values() {
        match hash_file(resolved) {
            Ok(post) if &post == pre_digest => {}
            _ => {
                mutated = true;
                break;
            }
        }
    }

    let mut assumptions = claim_meta.assumptions.clone();
    let mut diagnostics = Vec::new();
    let stderr_str = String::from_utf8_lossy(&proc_res.stderr_bytes).trim().to_string();
    if !stderr_str.is_empty() {
        diagnostics.push(stderr_str);
    }

    let outcome = if proc_res.spawn_error.is_some() || mutated {
        if mutated {
            diagnostics.push("Verification input artifact modified during execution".into());
        }
        ClaimOutcome::Error
    } else if proc_res.timed_out {
        diagnostics.push("Verification checker timed out before completion".into());
        ClaimOutcome::Inconclusive
    } else if let Ok(report) = serde_json::from_slice::<ExternalClaimReport>(&proc_res.stdout_bytes)
    {
        if report.schema != "intent-claim-result/1"
            || report.claim_symbol != claim_meta.claim_symbol
        {
            diagnostics.push("External claim report schema or symbol mismatch".into());
            ClaimOutcome::Error
        } else {
            for a in report.assumptions {
                if !assumptions.contains(&a) {
                    assumptions.push(a);
                }
            }
            diagnostics.extend(report.diagnostics);
            match report.outcome.as_str() {
                "accepted" if proc_res.exit_code == Some(0) => ClaimOutcome::Accepted,
                "accepted" => {
                    diagnostics.push("Checker exited non-zero despite accepted report".into());
                    ClaimOutcome::Error
                }
                "rejected" => ClaimOutcome::Rejected,
                "inconclusive" => ClaimOutcome::Inconclusive,
                _ => ClaimOutcome::Error,
            }
        }
    } else if proc_res.exit_code == Some(0) {
        diagnostics.push(
            "Zero exit code without structured intent-claim-result/1 report cannot establish claim acceptance"
                .into(),
        );
        ClaimOutcome::Inconclusive
    } else {
        diagnostics.push(format!(
            "External checker exited with status {:?}",
            proc_res.exit_code
        ));
        ClaimOutcome::Error
    };

    let (report_bytes, media_type) = if !proc_res.stdout_bytes.is_empty() {
        let mt = if serde_json::from_slice::<serde_json::Value>(&proc_res.stdout_bytes).is_ok() {
            "application/json"
        } else {
            "text/plain; charset=utf-8"
        };
        (proc_res.stdout_bytes.as_slice(), mt)
    } else {
        (proc_res.stderr_bytes.as_slice(), "text/plain; charset=utf-8")
    };
    let report_blob = store_blob(report_bytes, media_type)?;

    let runner_digest = intent_jcs::digest_of(&(
        command,
        cwd,
        timeout_ms,
        &claim_meta.method_name,
        &claim_meta.method_version,
        &claim_meta.claim_symbol,
    ))?;

    let mut input_pins = Vec::new();
    let closure_key = claim_meta
        .subject
        .as_ref()
        .map(|s| s.as_str().to_string())
        .unwrap_or_else(|| claim_meta.claim_symbol.clone());
    input_pins.push(InputPin {
        kind: InputPinKind::SpecClosure,
        key: closure_key,
        path: None,
        digest: claim_meta.against_closure.clone(),
    });
    for (path, (_, digest)) in &watched {
        let kind = if path == &claim_meta.claim_file {
            InputPinKind::ImplementationFile
        } else {
            InputPinKind::HelperFile
        };
        input_pins.push(InputPin {
            kind,
            key: path.clone(),
            path: Some(path.clone()),
            digest: digest.clone(),
        });
    }
    input_pins.push(InputPin {
        kind: InputPinKind::RunnerConfig,
        key: format!("{}:{}", claim_meta.method_name, claim_meta.claim_symbol),
        path: None,
        digest: runner_digest,
    });

    Ok((
        VerificationClaimData {
            method_name: claim_meta.method_name,
            method_version: claim_meta.method_version,
            claim_symbol: claim_meta.claim_symbol,
            claim_file: claim_meta.claim_file,
            against_closure: claim_meta.against_closure,
            obligations: claim_meta.obligations,
            assumptions,
            outcome,
            report_blob,
            diagnostics,
        },
        input_pins,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn mem_blob_store() -> impl FnMut(&[u8], &str) -> Result<BlobRef> {
        |bytes: &[u8], media_type: &str| {
            Ok(BlobRef {
                digest: Digest::from_bytes(bytes),
                byte_length: bytes.len() as u64,
                media_type: media_type.to_string(),
            })
        }
    }

    fn billing_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/billing")
    }

    #[test]
    fn billing_python_intent_json_passes_and_deduplicates_cases() {
        let root = billing_root();
        let target_id = TargetId::new("python").unwrap();
        let subj = SubjectId::new("billing.refinement.issue").unwrap();
        let mut closures = BTreeMap::new();
        closures.insert(subj.clone(), Digest::from_bytes(b"billing-closure"));

        let mut test_files = BTreeMap::new();
        test_files.insert(
            "implementations/python/python_tests.py".to_string(),
            Digest::from_bytes(b"placeholder"),
        );

        let target = TargetConfig {
            command: vec!["python3".into(), "python_tests.py".into()],
            cwd: "implementations/python".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 10_000,
            artifacts: vec![
                "implementations/python/python_tests.py".into(),
                "implementations/python/python_app.py".into(),
            ],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };

        let requested = vec![
            CaseId::new("money.value").unwrap(),
            CaseId::new("billing.create").unwrap(),
            CaseId::new("billing.issue").unwrap(),
            CaseId::new("billing.invoice").unwrap(),
            CaseId::new("billing.surface").unwrap(),
            CaseId::new("arithmetic.sum").unwrap(),
            CaseId::new("arithmetic.total").unwrap(),
            CaseId::new("arithmetic.surface").unwrap(),
            CaseId::new("telemetry.record").unwrap(),
            CaseId::new("telemetry.metric").unwrap(),
            CaseId::new("telemetry.surface").unwrap(),
            // Duplicate should run only once.
            CaseId::new("money.value").unwrap(),
        ];

        let run = execute_target(
            &root,
            &target_id,
            &target,
            &closures,
            &test_files,
            &BTreeMap::new(),
            &requested,
            mem_blob_store(),
        )
        .expect("python billing runner should succeed");

        assert_eq!(run.observation.outcome, RunOutcome::Succeeded);
        assert!(run.observation.coverage_verified);
        assert_eq!(
            run.observation.counts,
            Some(TestCounts {
                passed: 11,
                failed: 0,
                skipped: 0,
                total: 11,
            })
        );
        assert_eq!(run.observation.cases.len(), 11);
        assert!(run
            .input_pins
            .iter()
            .any(|p| p.kind == InputPinKind::TestFile
                && p.path.as_deref() == Some("implementations/python/python_tests.py")));
        assert!(run
            .input_pins
            .iter()
            .any(|p| p.kind == InputPinKind::ImplementationFile
                && p.path.as_deref() == Some("implementations/python/python_app.py")));
        assert!(run
            .input_pins
            .iter()
            .any(|p| p.kind == InputPinKind::RunnerConfig && p.key == "python"));
    }

    #[test]
    fn billing_javascript_intent_json_runs_when_node_available() {
        if Command::new("node").arg("--version").output().is_err() {
            return;
        }
        let root = billing_root();
        let target_id = TargetId::new("javascript").unwrap();
        let mut closures = BTreeMap::new();
        closures.insert(
            SubjectId::new("billing.refinement.issue").unwrap(),
            Digest::from_bytes(b"js"),
        );
        let target = TargetConfig {
            command: vec!["node".into(), "javascript_tests.mjs".into()],
            cwd: "implementations/javascript".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 10_000,
            artifacts: vec![
                "implementations/javascript/javascript_tests.mjs".into(),
                "implementations/javascript/javascript_app.mjs".into(),
            ],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let requested = vec![
            CaseId::new("money.value").unwrap(),
            CaseId::new("billing.issue").unwrap(),
            CaseId::new("arithmetic.sum").unwrap(),
        ];
        let run = execute_target(
            &root,
            &target_id,
            &target,
            &closures,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &requested,
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Succeeded);
        assert_eq!(run.observation.cases.len(), 3);
    }

    #[test]
    fn intent_json_rejects_mismatches_duplicates_and_false_zero_failures() {
        let dir = TempDir::new().unwrap();
        let target_id = TargetId::new("py").unwrap();
        let c1 = CaseId::new("c1").unwrap();
        let c2 = CaseId::new("c2").unwrap();

        // 1. Mismatched request_id -> Malformed.
        fs::write(
            dir.path().join("bad_id.py"),
            "import json,sys; json.load(sys.stdin); print(json.dumps({'schema':'intent-test-results/1','request_id':'wrong','results':[{'check_id':'c1','outcome':'passed'}]}))",
        )
        .unwrap();
        let t_bad_id = TargetConfig {
            command: vec!["python3".into(), "bad_id.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["bad_id.py".into()],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let run = execute_target(
            dir.path(),
            &target_id,
            &t_bad_id,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            std::slice::from_ref(&c1),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Malformed);
        assert!(!run.observation.coverage_verified);

        // 2. Duplicate check_id -> Malformed.
        fs::write(
            dir.path().join("dup.py"),
            "import json,sys; req=json.load(sys.stdin); print(json.dumps({'schema':'intent-test-results/1','request_id':req['request_id'],'results':[{'check_id':'c1','outcome':'passed'},{'check_id':'c1','outcome':'passed'}]}))",
        )
        .unwrap();
        let mut t_dup = t_bad_id.clone();
        t_dup.command = vec!["python3".into(), "dup.py".into()];
        t_dup.artifacts = vec!["dup.py".into()];
        let run = execute_target(
            dir.path(),
            &target_id,
            &t_dup,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            std::slice::from_ref(&c1),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Malformed);

        // 3. Missing case -> Malformed.
        fs::write(
            dir.path().join("missing.py"),
            "import json,sys; req=json.load(sys.stdin); print(json.dumps({'schema':'intent-test-results/1','request_id':req['request_id'],'results':[{'check_id':'c1','outcome':'passed'}]}))",
        )
        .unwrap();
        let mut t_miss = t_bad_id.clone();
        t_miss.command = vec!["python3".into(), "missing.py".into()];
        t_miss.artifacts = vec!["missing.py".into()];
        let run = execute_target(
            dir.path(),
            &target_id,
            &t_miss,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[c1.clone(), c2.clone()],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Malformed);

        // 4. Non-zero exit when all cases say passed -> Malformed.
        fs::write(
            dir.path().join("nz.py"),
            "import json,sys; req=json.load(sys.stdin); print(json.dumps({'schema':'intent-test-results/1','request_id':req['request_id'],'results':[{'check_id':'c1','outcome':'passed'}]})); sys.exit(2)",
        )
        .unwrap();
        let mut t_nz = t_bad_id;
        t_nz.command = vec!["python3".into(), "nz.py".into()];
        t_nz.artifacts = vec!["nz.py".into()];
        let run = execute_target(
            dir.path(),
            &target_id,
            &t_nz,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[c1],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Malformed);
        assert!(!run.observation.coverage_verified);
    }

    #[test]
    fn cargo_test_adapter_parses_outcomes() {
        let dir = TempDir::new().unwrap();
        let target_id = TargetId::new("rust").unwrap();

        fs::write(
            dir.path().join("cargo_pass.py"),
            "print('running 3 tests')\nprint('test a::one ... ok')\nprint('test a::two ... ignored')\nprint('test a::three ... ok')\n",
        )
        .unwrap();
        let target = TargetConfig {
            command: vec!["python3".into(), "cargo_pass.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::CargoTest,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec![],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let run = execute_target(
            dir.path(),
            &target_id,
            &target,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Succeeded);
        assert!(run.observation.coverage_verified);
        assert_eq!(
            run.observation.counts,
            Some(TestCounts {
                passed: 2,
                failed: 0,
                skipped: 1,
                total: 3,
            })
        );

        // Non-zero exit with 0 failed -> Malformed.
        fs::write(
            dir.path().join("cargo_malformed.py"),
            "import sys\nprint('test a::one ... ok')\nsys.exit(101)\n",
        )
        .unwrap();
        let mut t2 = target.clone();
        t2.command = vec!["python3".into(), "cargo_malformed.py".into()];
        let run2 = execute_target(
            dir.path(),
            &target_id,
            &t2,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run2.observation.outcome, RunOutcome::Malformed);
        assert!(!run2.observation.coverage_verified);

        // Zero tests -> NoTests.
        fs::write(dir.path().join("cargo_empty.py"), "print('running 0 tests')\n").unwrap();
        let mut t3 = target;
        t3.command = vec!["python3".into(), "cargo_empty.py".into()];
        let run3 = execute_target(
            dir.path(),
            &target_id,
            &t3,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run3.observation.outcome, RunOutcome::NoTests);
        assert!(!run3.observation.coverage_verified);
    }

    #[test]
    fn junit_xml_adapter_cleans_stale_file_and_parses_cases() {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("reports")).unwrap();
        let target_id = TargetId::new("junit").unwrap();

        // Write stale junit file; script fails without writing new XML.
        fs::write(
            dir.path().join("reports/junit.xml"),
            "<testsuite><testcase name=\"stale\"/></testsuite>",
        )
        .unwrap();
        fs::write(dir.path().join("fail.py"), "import sys; sys.exit(1)").unwrap();
        let target = TargetConfig {
            command: vec!["python3".into(), "fail.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::JunitXml,
            junit_path: Some("reports/junit.xml".into()),
            timeout_ms: 5_000,
            artifacts: vec![],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let run_stale = execute_target(
            dir.path(),
            &target_id,
            &target,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_stale.observation.outcome, RunOutcome::Malformed);
        assert!(!dir.path().join("reports/junit.xml").exists());

        // Now write real XML with passed, failed, and skipped cases.
        fs::write(
            dir.path().join("write_xml.py"),
            r#"import sys
with open('reports/junit.xml', 'w') as f:
    f.write('<testsuite><testcase classname="pkg.Suite" name="test_ok"/><testcase classname="pkg.Suite" name="test_fail"><failure message="boom">trace</failure></testcase><testcase name="solo_skip"><skipped message="todo"/></testcase></testsuite>')
sys.exit(1)
"#,
        )
        .unwrap();
        let mut t2 = target;
        t2.command = vec!["python3".into(), "write_xml.py".into()];
        let run = execute_target(
            dir.path(),
            &target_id,
            &t2,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run.observation.outcome, RunOutcome::Failed);
        assert!(run.observation.coverage_verified);
        assert_eq!(run.observation.cases.len(), 3);
        assert_eq!(run.observation.cases[0].id.as_str(), "pkg.Suite::test_ok");
        assert_eq!(run.observation.cases[0].outcome, CaseOutcome::Passed);
        assert_eq!(run.observation.cases[1].id.as_str(), "pkg.Suite::test_fail");
        assert_eq!(run.observation.cases[1].outcome, CaseOutcome::Failed);
        assert_eq!(
            run.observation.cases[1].details.as_deref(),
            Some("boom: trace")
        );
        assert_eq!(run.observation.cases[2].id.as_str(), "solo_skip");
        assert_eq!(run.observation.cases[2].outcome, CaseOutcome::Skipped);
    }

    #[test]
    fn vitest_json_and_unittest_and_exit_status_adapters() {
        let dir = TempDir::new().unwrap();
        let target_id = TargetId::new("suite").unwrap();

        // VitestJson
        fs::write(
            dir.path().join("vitest.py"),
            r#"import json
print(json.dumps({
    "testResults": [{
        "assertionResults": [
            {"fullName": "billing issue works", "status": "passed", "failureMessages": []},
            {"ancestorTitles": ["billing", "create"], "title": "sets draft", "status": "todo", "failureMessages": []}
        ]
    }]
}))
"#,
        )
        .unwrap();
        let t_vitest = TargetConfig {
            command: vec!["python3".into(), "vitest.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::VitestJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec![],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let run_v = execute_target(
            dir.path(),
            &target_id,
            &t_vitest,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_v.observation.outcome, RunOutcome::Succeeded);
        assert!(run_v.observation.coverage_verified);
        assert_eq!(run_v.observation.cases[0].id.as_str(), "billing issue works");
        assert_eq!(
            run_v.observation.cases[1].id.as_str(),
            "billing create sets draft"
        );
        assert_eq!(run_v.observation.cases[1].outcome, CaseOutcome::Skipped);

        // Unittest (both Python 3.11+ qualified and legacy class-only format on stderr)
        fs::write(
            dir.path().join("unit.py"),
            "import sys\nsys.stderr.write('test_ok (mod.Cls.test_ok) ... ok\\n')\nsys.stderr.write('test_old (mod.Cls) ... FAIL\\n')\nsys.stderr.write(\"test_skip (mod.Cls.test_skip) ... skipped 'not yet'\\n\")\nsys.exit(1)\n",
        )
        .unwrap();
        let mut t_unit = t_vitest.clone();
        t_unit.command = vec!["python3".into(), "unit.py".into()];
        t_unit.adapter = AdapterKind::Unittest;
        let run_u = execute_target(
            dir.path(),
            &target_id,
            &t_unit,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_u.observation.outcome, RunOutcome::Failed);
        assert!(run_u.observation.coverage_verified);
        assert_eq!(run_u.observation.cases[0].id.as_str(), "mod.Cls.test_ok");
        assert_eq!(run_u.observation.cases[1].id.as_str(), "mod.Cls.test_old");
        assert_eq!(run_u.observation.cases[1].outcome, CaseOutcome::Failed);
        assert_eq!(run_u.observation.cases[2].id.as_str(), "mod.Cls.test_skip");
        assert_eq!(run_u.observation.cases[2].outcome, CaseOutcome::Skipped);

        // ExitStatus is always coverage_verified = false.
        let mut t_exit = t_vitest;
        t_exit.command = vec!["python3".into(), "-c".into(), "print('ok')".into()];
        t_exit.adapter = AdapterKind::ExitStatus;
        let run_e = execute_target(
            dir.path(),
            &target_id,
            &t_exit,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_e.observation.outcome, RunOutcome::Succeeded);
        assert!(!run_e.observation.coverage_verified);
        assert!(run_e.observation.counts.is_none());
    }

    #[test]
    fn timeout_artifact_mutation_large_output_and_path_guards() {
        let dir = TempDir::new().unwrap();
        let target_id = TargetId::new("guard").unwrap();

        // 1. Timeout kills process group.
        fs::write(
            dir.path().join("slow.py"),
            "import subprocess, time\nsubprocess.Popen(['python3', '-c', 'import time; time.sleep(30)'])\ntime.sleep(30)\n",
        )
        .unwrap();
        let t_slow = TargetConfig {
            command: vec!["python3".into(), "slow.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::ExitStatus,
            junit_path: None,
            timeout_ms: 120,
            artifacts: vec![],
            bindings: BTreeMap::new(),
            links: Vec::new(),
        };
        let start = Instant::now();
        let run_to = execute_target(
            dir.path(),
            &target_id,
            &t_slow,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_to.observation.outcome, RunOutcome::TimedOut);
        assert!(!run_to.observation.coverage_verified);
        assert!(start.elapsed() < Duration::from_secs(5));

        // 2. Artifact mutation during run -> Malformed.
        fs::write(dir.path().join("data.txt"), "before").unwrap();
        fs::write(
            dir.path().join("mutate.py"),
            "with open('data.txt', 'w') as f: f.write('after')\nprint('test a ... ok')\n",
        )
        .unwrap();
        let mut t_mut = t_slow.clone();
        t_mut.command = vec!["python3".into(), "mutate.py".into()];
        t_mut.adapter = AdapterKind::CargoTest;
        t_mut.timeout_ms = 5_000;
        t_mut.artifacts = vec!["data.txt".into()];
        let run_mut = execute_target(
            dir.path(),
            &target_id,
            &t_mut,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_mut.observation.outcome, RunOutcome::Malformed);
        assert!(!run_mut.observation.coverage_verified);

        // 3. Large concurrent stdout + stderr never deadlock pipes.
        fs::write(
            dir.path().join("flood.py"),
            "import sys\nsys.stdout.write('x' * 300000 + '\\ntest flood::ok ... ok\\n')\nsys.stderr.write('e' * 300000 + '\\n')\n",
        )
        .unwrap();
        let mut t_flood = t_mut.clone();
        t_flood.command = vec!["python3".into(), "flood.py".into()];
        t_flood.artifacts = vec![];
        let run_flood = execute_target(
            dir.path(),
            &target_id,
            &t_flood,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(run_flood.observation.outcome, RunOutcome::Succeeded);
        assert!(run_flood.stdout_bytes.len() > 300_000);
        assert!(run_flood.stderr_bytes.len() > 300_000);

        // 4. Path escape rejected.
        let mut t_escape = t_flood;
        t_escape.cwd = "..".into();
        let err = execute_target(
            dir.path(),
            &target_id,
            &t_escape,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            mem_blob_store(),
        )
        .unwrap_err();
        assert!(matches!(err, IntentError::InvalidInput(_)));
    }

    #[test]
    fn verify_external_claim_requires_structured_report() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("proof.lean"), "theorem ok : True := trivial\n").unwrap();
        let spec = ExternalClaimSpec {
            method_name: "lean4".into(),
            method_version: "4.12".into(),
            claim_symbol: "Billing.ok".into(),
            claim_file: "proof.lean".into(),
            against_closure: Digest::from_bytes(b"closure"),
            obligations: vec![ObligationId::new("behavior").unwrap()],
            assumptions: vec!["propext".into()],
            input_files: vec![],
            subject: Some(SubjectId::new("billing.ok").unwrap()),
        };

        // Bare exit 0 without report -> Inconclusive.
        let (claim_bare, _) = verify_external_claim(
            dir.path(),
            &["python3".into(), "-c".into(), "print('done')".into()],
            ".",
            5_000,
            spec.clone(),
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(claim_bare.outcome, ClaimOutcome::Inconclusive);

        // Structured intent-claim-result/1 -> Accepted.
        let (claim_ok, pins) = verify_external_claim(
            dir.path(),
            &[
                "python3".into(),
                "-c".into(),
                "import json; print(json.dumps({'schema':'intent-claim-result/1','claim_symbol':'Billing.ok','outcome':'accepted','assumptions':['Quot.sound']}))".into(),
            ],
            ".",
            5_000,
            spec,
            mem_blob_store(),
        )
        .unwrap();
        assert_eq!(claim_ok.outcome, ClaimOutcome::Accepted);
        assert!(claim_ok.assumptions.contains(&"propext".to_string()));
        assert!(claim_ok.assumptions.contains(&"Quot.sound".to_string()));
        assert!(pins.iter().any(|p| p.kind == InputPinKind::SpecClosure));
        assert!(pins.iter().any(|p| p.kind == InputPinKind::ImplementationFile));
    }
}
