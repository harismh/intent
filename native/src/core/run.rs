//! One owned subprocess boundary for native verification and retained observations.
use super::{
    authority, inputs,
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{util, Result};
use regex_lite::Regex;
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct CommandCapture {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: Option<i32>,
    pub started_at: String,
    pub ended_at: String,
    pub timed_out: bool,
    pub cancelled: bool,
    pub spawn_error: Option<String>,
    pub cessation: Cessation,
    pub process_observation: Vec<u8>,
}

struct OwnedCommand {
    child: std::process::Child,
    tracker: crate::codex_host::CommandProcessTracker,
}
impl std::ops::Deref for OwnedCommand {
    type Target = std::process::Child;
    fn deref(&self) -> &Self::Target {
        &self.child
    }
}
impl std::ops::DerefMut for OwnedCommand {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.child
    }
}
impl OwnedCommand {
    fn signal(&self, signal: i32) -> bool {
        if !self.tracker.verified(&self.child) {
            return false;
        }
        unsafe { libc::kill(-(self.child.id() as i32), signal) == 0 }
    }
}
impl Drop for OwnedCommand {
    fn drop(&mut self) {
        if self.child.try_wait().is_ok_and(|s| s.is_none()) {
            self.signal(libc::SIGKILL);
            let until = Instant::now() + Duration::from_millis(150);
            while Instant::now() < until && self.child.try_wait().is_ok_and(|s| s.is_none()) {
                std::thread::sleep(Duration::from_millis(3));
            }
        }
    }
}
#[derive(Clone, Debug)]
pub struct AdapterResult {
    pub outcome: RunOutcome,
    pub tests: Option<TestCounts>,
    pub cases: Vec<NativeCase>,
}

fn nonblocking(stream: &impl AsRawFd) -> Result<()> {
    let fd = stream.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
fn drain(pipe: &mut Option<impl Read>, out: &mut Vec<u8>) -> Result<()> {
    let Some(reader) = pipe.as_mut() else {
        return Ok(());
    };
    let mut buffer = [0u8; 16384];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => {
                *pipe = None;
                break;
            }
            Ok(n) => out.extend_from_slice(&buffer[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Process group identity comes only from this live owned Child. Never from disk.
pub fn capture_command(
    argv: &[String],
    cwd: &Path,
    timeout_ms: u64,
    stdin: Option<&[u8]>,
) -> Result<CommandCapture> {
    store::require(
        !argv.is_empty() && !argv[0].trim().is_empty(),
        "A command requires an executable",
    )?;
    store::require(timeout_ms > 0, "timeout_ms must be positive")?;
    let mut capture = CommandCapture {
        stdout: Vec::new(),
        stderr: Vec::new(),
        exit_code: None,
        started_at: util::timestamp(),
        ended_at: String::new(),
        timed_out: false,
        cancelled: false,
        spawn_error: None,
        cessation: Cessation::Proven,
        process_observation: Vec::new(),
    };
    if crate::cli_runtime::signal() != 0 {
        capture.cancelled = true;
        capture.ended_at = util::timestamp();
        return Ok(capture);
    }
    // Resolve relative PATH entries against the declared child cwd, exactly as
    // the recorded execution context and protected-output preflight do. Passing
    // the original bare name can make the OS search from the harness cwd.
    let Some(executable) = crate::execution_context::executable(&argv[0], cwd) else {
        let error = format!("No executable {} found from declared command cwd", argv[0]);
        capture.spawn_error = Some(error.clone());
        capture.stderr = error.into_bytes();
        capture.ended_at = util::timestamp();
        return Ok(capture);
    };
    let mut command = Command::new(executable);
    command
        .arg0(&argv[0])
        .args(&argv[1..])
        .current_dir(cwd)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    crate::cli_runtime::progress(&format!(
        "Running native target · timeout {} ms · {}",
        timeout_ms,
        cwd.display()
    ));
    let start = Instant::now();
    let mut notified_at = start;
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            capture.spawn_error = Some(error.to_string());
            capture.stderr = error.to_string().into_bytes();
            capture.ended_at = util::timestamp();
            return Ok(capture);
        }
    };
    let tracker = crate::codex_host::CommandProcessTracker::new(&child);
    let mut child = OwnedCommand { child, tracker };
    child.tracker.sample(true);
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let mut input = child.stdin.take();
    if let Some(stream) = &stdout {
        nonblocking(stream)?;
    }
    if let Some(stream) = &stderr {
        nonblocking(stream)?;
    }
    if let Some(stream) = &input {
        nonblocking(stream)?;
    }
    let mut written = 0;
    let bytes = stdin.unwrap_or(&[]);
    let mut status = None;
    let mut stopped_at = None;
    let mut signalled_at = None;
    let mut killed = false;
    loop {
        child.tracker.sample(false);
        drain(&mut stdout, &mut capture.stdout)?;
        drain(&mut stderr, &mut capture.stderr)?;
        if let Some(writer) = input.as_mut() {
            if written == bytes.len() {
                input = None;
            } else {
                match writer.write(&bytes[written..]) {
                    Ok(n) => written += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => input = None,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        if status.is_none() {
            if let Some(exited) = child.try_wait()? {
                status = Some(exited);
                stopped_at = Some(Instant::now());
            }
        }
        if status.is_some() && stdout.is_none() && stderr.is_none() {
            if child.tracker.sample(true) {
                break;
            }
        }
        if notified_at.elapsed() >= Duration::from_secs(5) {
            crate::cli_runtime::progress(&format!(
                "Still running · {}s elapsed · output is being retained",
                start.elapsed().as_secs()
            ));
            notified_at = Instant::now();
        }
        let interrupted = crate::cli_runtime::signal() != 0;
        if interrupted {
            capture.cancelled = true;
        }
        let expired = start.elapsed() >= Duration::from_millis(timeout_ms);
        if (expired || interrupted) && signalled_at.is_none() && status.is_none() {
            capture.timed_out = expired && !interrupted;
            if interrupted {
                crate::cli_runtime::progress(
                    "Stopping owned target · retaining output and checking process cessation",
                );
            }
            child.tracker.sample(true);
            if !child.signal(libc::SIGTERM) {
                capture.cessation = Cessation::Unknown;
            }
            signalled_at = Some(Instant::now());
            input = None;
        }
        // The tracker observes escaped descendants as well as inherited pipes.
        // A reaped child no longer authorizes a signal; retain uncertainty.
        if status.is_some()
            && signalled_at.is_none()
            && stopped_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(50))
        {
            signalled_at = Some(Instant::now());
        }
        if signalled_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(100)) && !killed {
            if status.is_none() {
                child.signal(libc::SIGKILL);
            }
            killed = true;
        }
        if signalled_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(600)) {
            capture.cessation = if status.is_some()
                && stdout.is_none()
                && stderr.is_none()
                && child.tracker.sample(true)
            {
                Cessation::Proven
            } else {
                Cessation::Unknown
            };
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    capture.exit_code = status.and_then(|s| s.code());
    capture.process_observation = child.tracker.bytes();
    capture.ended_at = util::timestamp();
    Ok(capture)
}

fn malformed() -> AdapterResult {
    AdapterResult {
        outcome: RunOutcome::Malformed,
        tests: None,
        cases: vec![],
    }
}

pub fn classify(adapter: &Adapter, capture: &CommandCapture) -> AdapterResult {
    if capture.spawn_error.is_some() {
        return AdapterResult {
            outcome: RunOutcome::SpawnFailed,
            tests: None,
            cases: vec![],
        };
    }
    if capture.cancelled {
        return AdapterResult {
            outcome: RunOutcome::Cancelled,
            tests: None,
            cases: vec![],
        };
    }
    if capture.timed_out {
        return AdapterResult {
            outcome: RunOutcome::TimedOut,
            tests: None,
            cases: vec![],
        };
    }
    if *adapter == Adapter::ExitStatus {
        return AdapterResult {
            outcome: if capture.exit_code == Some(0) && capture.cessation == Cessation::Proven {
                RunOutcome::Succeeded
            } else {
                RunOutcome::Failed
            },
            tests: None,
            cases: vec![],
        };
    }
    let Ok(stdout) = std::str::from_utf8(&capture.stdout) else {
        return malformed();
    };
    let Ok(stderr) = std::str::from_utf8(&capture.stderr) else {
        return malformed();
    };
    let text = format!("{stdout}\n{stderr}");
    let (counts, cases) = match adapter {
        Adapter::Unittest => {
            let summary = Regex::new(r"(?m)^Ran ([0-9]+) tests? in [^\r\n]+$").unwrap();
            let matches: Vec<_> = summary.captures_iter(&text).collect();
            if matches.len() != 1 {
                return malformed();
            }
            let Ok(total) = matches[0][1].parse::<u64>() else {
                return malformed();
            };
            let status =
                Regex::new(r"(?m)^(OK(?: \([^\r\n]*\))?|FAILED \([^\r\n]*\)|NO TESTS RAN)$")
                    .unwrap();
            let statuses: Vec<_> = status.captures_iter(&text).collect();
            if statuses.len() != 1 {
                return malformed();
            }
            let ending = &statuses[0][1];
            if ending == "NO TESTS RAN" && total != 0 {
                return malformed();
            }
            let count = Regex::new(
                r"(failures|errors|skipped|expected failures|unexpected successes)=([0-9]+)",
            )
            .unwrap();
            let mut failed = 0u64;
            let mut skipped = 0u64;
            for item in count.captures_iter(ending) {
                let Ok(n) = item[2].parse::<u64>() else {
                    return malformed();
                };
                if &item[1] == "skipped" || &item[1] == "expected failures" {
                    skipped = match skipped.checked_add(n) {
                        Some(n) => n,
                        None => return malformed(),
                    };
                } else {
                    failed = match failed.checked_add(n) {
                        Some(n) => n,
                        None => return malformed(),
                    };
                }
            }
            if failed.saturating_add(skipped) > total
                || (ending.starts_with("FAILED") && failed == 0)
                || (ending.starts_with("OK") && failed > 0)
            {
                return malformed();
            }
            let case=Regex::new(r"(?m)^(\S+) \(([^)]+)\) \.\.\. (ok|FAIL|ERROR|skipped[^\r\n]*|expected failure|unexpected success)$").unwrap();
            let mut cases = Vec::new();
            for found in case.captures_iter(&text) {
                let id = if found[2].ends_with(&format!(".{}", &found[1])) {
                    found[2].to_owned()
                } else {
                    format!("{}.{}", &found[2], &found[1])
                };
                let outcome = match &found[3] {
                    "ok" => "passed",
                    "FAIL" | "ERROR" | "unexpected success" => "failed",
                    _ => "skipped",
                };
                cases.push(NativeCase {
                    id,
                    outcome: outcome.into(),
                });
            }
            (
                TestCounts {
                    passed: total - failed - skipped,
                    failed,
                    skipped,
                    total,
                },
                cases,
            )
        }
        Adapter::Cargo => {
            let summary=Regex::new(r"(?m)^test result: (?:ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored; [^\r\n]*$").unwrap();
            let mut counts = TestCounts {
                passed: 0,
                failed: 0,
                skipped: 0,
                total: 0,
            };
            let mut found = false;
            for item in summary.captures_iter(&text) {
                found = true;
                let Ok(passed) = item[1].parse::<u64>() else {
                    return malformed();
                };
                let Ok(failed) = item[2].parse::<u64>() else {
                    return malformed();
                };
                let Ok(skipped) = item[3].parse::<u64>() else {
                    return malformed();
                };
                counts.passed = counts.passed.saturating_add(passed);
                counts.failed = counts.failed.saturating_add(failed);
                counts.skipped = counts.skipped.saturating_add(skipped);
            }
            if !found {
                return malformed();
            }
            counts.total = counts
                .passed
                .saturating_add(counts.failed)
                .saturating_add(counts.skipped);
            let case = Regex::new(r"(?m)^test (\S+) \.\.\. (ok|FAILED|ignored[^\r\n]*)$").unwrap();
            let cases = case
                .captures_iter(&text)
                .map(|c| NativeCase {
                    id: c[1].into(),
                    outcome: match &c[2] {
                        "ok" => "passed",
                        "FAILED" => "failed",
                        _ => "skipped",
                    }
                    .into(),
                })
                .collect();
            (counts, cases)
        }
        Adapter::IntentJson => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Response {
                schema: String,
                request_id: String,
                results: Vec<Case>,
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Case {
                check_id: String,
                outcome: String,
                details: String,
            }
            let Ok(response) = serde_json::from_str::<Response>(stdout) else {
                return malformed();
            };
            if response.schema != "intent-test-results/1" || response.request_id.is_empty() {
                return malformed();
            }
            let mut counts = TestCounts {
                passed: 0,
                failed: 0,
                skipped: 0,
                total: response.results.len() as u64,
            };
            let mut cases = Vec::new();
            for case in response.results {
                if case.check_id.is_empty() {
                    return malformed();
                }
                match case.outcome.as_str() {
                    "passed" => counts.passed += 1,
                    "failed" => counts.failed += 1,
                    "skipped" => counts.skipped += 1,
                    _ => return malformed(),
                };
                let _ = case.details;
                cases.push(NativeCase {
                    id: case.check_id,
                    outcome: case.outcome,
                });
            }
            (counts, cases)
        }
        Adapter::ExitStatus => unreachable!(),
    };
    let unique: std::collections::BTreeSet<_> = cases.iter().map(|c| &c.id).collect();
    if unique.len() != cases.len() || (!cases.is_empty() && cases.len() as u64 != counts.total) {
        return malformed();
    }
    let outcome = if counts.total == 0 {
        RunOutcome::NoTests
    } else if counts.failed > 0
        || counts.skipped > 0
        || capture.exit_code != Some(0)
        || capture.cessation != Cessation::Proven
    {
        RunOutcome::Failed
    } else {
        RunOutcome::Succeeded
    };
    AdapterResult {
        outcome,
        tests: Some(counts),
        cases,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    subject: String,
    target: Option<String>,
    argv: Vec<String>,
    cwd: String,
    timeout_ms: u64,
    adapter: Adapter,
    #[serde(default)]
    inputs: Vec<InputSelection>,
    expected_store_revision: Option<String>,
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    match request.adapter {
        Adapter::IntentJson => return Err(store::invalid("core run does not generate the intent_json request protocol; use verify with a target manifest")),
        Adapter::Cargo => return Err(store::invalid("Cargo mapped/count adapter is not yet supported; use exit_status for command-only capture")),
        Adapter::ExitStatus | Adapter::Unittest => {},
    }
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::require(request.timeout_ms > 0, "timeout_ms must be positive")?;
    store::nonempty(&request.id, "Run id")?;
    store::nonempty(&request.subject, "Run subject")?;
    store::require(
        !request.argv.is_empty() && !request.argv[0].is_empty(),
        "Command argv must name an executable",
    )?;
    let _invocation = store::lock(
        &store
            .path
            .join("invocations")
            .join(util::sha256(request.id.as_bytes())),
        false,
    )?;
    store::require(!store.records()?.iter().any(|record|matches!(&record.content.payload,RecordData::TestObservation(data) if data.cessation==Cessation::Unknown)),"A previous command has uncertain cessation; independently establish quiescence before reusing this execution authority")?;
    store::require(
        store.head_record(&request.id)?.is_none(),
        "Run identity is already retained; use a new invocation id",
    )?;
    store::require(
        fs::read_to_string(store.path.join("HEAD"))? == store.revision,
        "Store changed before command launch",
    )?;
    let context = store.context()?;
    let cwd = fs::canonicalize(if Path::new(&request.cwd).is_absolute() {
        PathBuf::from(&request.cwd)
    } else {
        context.root.join(&request.cwd)
    })?;
    store::require(
        cwd.is_dir() && cwd.starts_with(&context.root),
        "Run working directory must be within configured root",
    )?;
    let mut captured = inputs::capture(store, &request.inputs)?;
    captured.extend(authority::mandatory_inputs(
        &context,
        &request.subject,
        request.target.as_deref(),
        "run",
    )?);
    if let Some(tool) = crate::execution_context::executable(&request.argv[0], &cwd) {
        captured.push(inputs::file_input(
            &context,
            InputKind::Tool,
            "executed-tool".into(),
            &tool,
        )?);
    }
    captured.push(inputs::file_input(
        &context,
        InputKind::Tool,
        "recording-method".into(),
        &std::env::current_exe()?,
    )?);
    let execution =
        crate::execution_context::capture(&cwd, &serde_json::json!(request.argv), None)?;
    let invocation = serde_json::json!({"method":"native-command/1","argv":request.argv,"cwd":cwd.strip_prefix(&context.root).unwrap_or(&cwd),"timeout_ms":request.timeout_ms,"adapter":request.adapter,"execution_context":execution});
    let method = store.put_body(&store::canonical(&invocation)?, "application/json")?;
    captured.push(RetainedInput {
        kind: InputKind::Runner,
        key: format!("invocation:{}", request.id),
        path: None,
        digest: method.digest,
        resolver: "invocation:workspace".into(),
    });
    let captured = inputs::normalize(captured)?;
    let observed = capture_command(&request.argv, &cwd, request.timeout_ms, None)?;
    let adapter = classify(&request.adapter, &observed);
    let stdout = store.put_body(&observed.stdout, "application/octet-stream")?;
    let stderr = store.put_body(&observed.stderr, "application/octet-stream")?;
    let mut limits = Vec::new();
    if context.project.is_none() {
        limits.push("Standalone command experiment: undeclared external dependencies are unknown; this observation cannot supply project governance".into());
    }
    let recaptured = inputs::recapture_all(&context, Some(store), &captured);
    for input in &captured {
        if !recaptured.contains(input) {
            limits.push(format!(
                "Input changed during execution: {:?}:{}",
                input.kind, input.key
            ));
        }
    }
    let process = if observed.process_observation.is_empty() {
        None
    } else {
        Some(store.put_body(&observed.process_observation, "application/json")?)
    };
    let payload = RecordData::TestObservation(ObservationData {
        argv: request.argv,
        cwd: cwd.to_string_lossy().into_owned(),
        timeout_ms: request.timeout_ms,
        adapter: request.adapter,
        started_at: observed.started_at,
        ended_at: observed.ended_at,
        outcome: adapter.outcome,
        exit_code: observed.exit_code,
        tests: adapter.tests,
        stdout,
        stderr,
        cessation: observed.cessation,
        cases: adapter.cases,
        process,
    });
    store.response(store.publish(RecordContent {
        schema: RECORD_SCHEMA.into(),
        id: request.id,
        predecessor: None,
        category: Category::Observed,
        subject: request.subject,
        target: request.target,
        inputs: captured,
        evidence: vec![],
        limits,
        payload,
    })?)
}
