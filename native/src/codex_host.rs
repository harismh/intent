//! One foreground, local POSIX Codex adapter. Only the spawning supervisor owns
//! signal authority; recovery observes durable identity and never signals a PID.
use crate::{git_registry as git, util::*, work_execution as work, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_codex_host")
}
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
extern "C" fn interrupted(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}
struct Signals {
    term: libc::sighandler_t,
    int: libc::sighandler_t,
}
impl Signals {
    fn install() -> Self {
        INTERRUPTED.store(false, Ordering::SeqCst);
        unsafe {
            Self {
                term: libc::signal(
                    libc::SIGTERM,
                    interrupted as *const () as libc::sighandler_t,
                ),
                int: libc::signal(libc::SIGINT, interrupted as *const () as libc::sighandler_t),
            }
        }
    }
}
impl Drop for Signals {
    fn drop(&mut self) {
        unsafe {
            libc::signal(libc::SIGTERM, self.term);
            libc::signal(libc::SIGINT, self.int);
        }
    }
}

pub fn executable(selected: Option<&str>) -> Result<PathBuf> {
    check(
        cfg!(any(target_os = "macos", target_os = "linux")),
        "The reference host supports local macOS/Linux POSIX processes",
    )?;
    let path = if let Some(path) = selected {
        PathBuf::from(path)
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|p| p.join("codex"))
            .find(|p| p.is_file())
            .ok_or_else(|| {
                IntentError::new(
                    "invalid_codex_host",
                    "Codex host executable was not found on PATH",
                )
            })?
    };
    let path = resolve(&path)?;
    check(path.is_file(), "Codex host executable is unavailable")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        check(
            fs::metadata(&path)?.permissions().mode() & 0o111 != 0,
            "Codex host executable is not executable",
        )?;
    }
    Ok(path)
}
pub fn durable_json(path: &Path, value: &Value) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| IntentError::new("invalid_codex_host", "Artifact has no parent"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".observation-{}", unique_id()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(pretty(value).as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = fs::remove_file(temporary);
    }
    result
}
fn new_log(path: &Path) -> Result<File> {
    Ok(OpenOptions::new().write(true).create_new(true).open(path)?)
}

#[cfg(target_os = "macos")]
fn birth(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Usage {
        uuid: [u8; 16],
        fields: [u64; 10],
    }
    #[link(name = "proc")]
    extern "C" {
        fn proc_pid_rusage(
            pid: libc::c_int,
            flavor: libc::c_int,
            buffer: *mut libc::c_void,
        ) -> libc::c_int;
    }
    let mut usage = Usage {
        uuid: [0; 16],
        fields: [0; 10],
    };
    let result =
        unsafe { proc_pid_rusage(pid as i32, 0, &mut usage as *mut Usage as *mut libc::c_void) };
    let mut boot = [0u8; 128];
    let mut length = boot.len();
    let name = b"kern.bootsessionuuid\0";
    let boot_result = unsafe {
        libc::sysctlbyname(
            name.as_ptr() as *const libc::c_char,
            boot.as_mut_ptr() as *mut libc::c_void,
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if result != 0 || usage.fields[8] == 0 || boot_result != 0 {
        None
    } else {
        Some(format!(
            "mach-start:{}:{}",
            String::from_utf8_lossy(&boot[..length]).trim_end_matches('\0'),
            usage.fields[8]
        ))
    }
}
#[cfg(target_os = "linux")]
fn birth(pid: u32) -> Option<String> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat
        .rsplit_once(')')?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let ticks = after.get(19)?;
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(format!("linux-start:{}:{}", boot.trim(), ticks))
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn birth(_: u32) -> Option<String> {
    None
}
fn identity(pid: u32, stage: &str) -> Value {
    json!({"schema":"intent-host-process/2","pid":pid,"birth":birth(pid),"group":pid,"stage":stage,
        "supervisor_pid":std::process::id(),"supervisor_birth":birth(std::process::id()),
        "descendants":{"schema":"intent-observed-descendants/1","observed":false,"incomplete":false,
            "issues":[],"identities":[],"evidence":[],"samples":0}})
}
fn matches_process(value: &Value) -> bool {
    value["pid"].as_u64().is_some_and(|pid| {
        birth(pid as u32).as_deref() == value["birth"].as_str() && value["birth"].is_string()
    })
}
enum SupervisorState {
    Live,
    Ceased,
    Unknown,
}
fn supervisor_state(value: &Value) -> SupervisorState {
    let Some(pid) = value["supervisor_pid"]
        .as_u64()
        .filter(|pid| *pid > 0 && *pid <= i32::MAX as u64)
    else {
        return SupervisorState::Unknown;
    };
    let Some(expected) = value["supervisor_birth"].as_str() else {
        return SupervisorState::Unknown;
    };
    // A malformed saved birth is not evidence that this PID was reused.
    let parts: Vec<_> = expected.split(':').collect();
    if parts.len() != 3
        || !matches!(parts[0], "mach-start" | "linux-start")
        || parts[1].len() != 36
        || !parts[1].bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
        || parts[2].is_empty()
        || !parts[2].bytes().all(|byte| byte.is_ascii_digit())
        || parts[2].parse::<u64>().is_err()
    {
        return SupervisorState::Unknown;
    }
    match birth(pid as u32) {
        Some(actual) if actual == expected => SupervisorState::Live,
        Some(_) => SupervisorState::Ceased,
        None if process_absent(pid as u32) => SupervisorState::Ceased,
        None => SupervisorState::Unknown,
    }
}
const CENSUS_BYTES: usize = 1024 * 1024;
const CENSUS_ROWS: usize = 16_384;
const DESCENDANTS: usize = 512;
const TREE_EVIDENCE: usize = 256;

#[derive(Clone)]
struct ProcessRow {
    pid: u32,
    parent: u32,
    group: u32,
    zombie: bool,
}
struct Census {
    raw: String,
    rows: BTreeMap<u32, ProcessRow>,
}

/// Numeric process metadata only. This separately owned helper is never a
/// descendant of the goal child. Nonblocking bounded pipes share one deadline.
fn census() -> Result<Census> {
    let mut command = Command::new("/bin/ps");
    command
        .args(["-axo", "pid=,ppid=,pgid=,stat="])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    let mut child = command.spawn()?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let result = (|| {
        for fd in [stdout.as_raw_fd(), stderr.as_raw_fd()] {
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            check(
                flags >= 0
                    && unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } == 0,
                "Cannot bound process census pipes",
            )?;
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut out_done = false;
        let mut err_done = false;
        let mut status = None;
        fn read_pipe(pipe: &mut impl Read, bytes: &mut Vec<u8>, done: &mut bool) -> Result<()> {
            let mut buffer = [0; 8192];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) => {
                        *done = true;
                        return Ok(());
                    }
                    Ok(n) => {
                        check(
                            bytes.len() + n <= CENSUS_BYTES,
                            "Process census exceeded byte limit",
                        )?;
                        bytes.extend_from_slice(&buffer[..n]);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        loop {
            read_pipe(&mut stdout, &mut out, &mut out_done)?;
            read_pipe(&mut stderr, &mut err, &mut err_done)?;
            if status.is_none() {
                status = child.try_wait()?;
            }
            if out_done && err_done && status.is_some() {
                break;
            }
            check(Instant::now() < deadline, "Process census timed out")?;
            thread::sleep(Duration::from_millis(2));
        }
        check(
            status.unwrap().success() && err.is_empty(),
            "Process census failed or reported uncertainty",
        )?;
        let raw = String::from_utf8(out).map_err(|_| {
            IntentError::new("invalid_codex_host", "Process census encoding is invalid")
        })?;
        let mut rows = BTreeMap::new();
        for line in raw.lines() {
            check(
                rows.len() < CENSUS_ROWS,
                "Process census exceeded row limit",
            )?;
            let fields: Vec<_> = line.split_whitespace().collect();
            check(fields.len() == 4, "Process census row is incomplete")?;
            let number = |n: usize| {
                fields[n].parse::<u32>().map_err(|_| {
                    IntentError::new("invalid_codex_host", "Process census identity is invalid")
                })
            };
            let row = ProcessRow {
                pid: number(0)?,
                parent: number(1)?,
                group: number(2)?,
                zombie: fields[3].starts_with('Z'),
            };
            check(
                rows.insert(row.pid, row).is_none(),
                "Duplicate process census identity",
            )?;
        }
        check(
            rows.contains_key(&std::process::id()),
            "Process census did not observe its controller",
        )?;
        Ok(Census { raw, rows })
    })();
    if result.is_err() && child.try_wait()?.is_none() {
        // This exact helper Child is owned here. No recovered identity is used.
        let _ = child.kill();
        let deadline = Instant::now() + Duration::from_millis(100);
        while Instant::now() < deadline && child.try_wait()?.is_none() {
            thread::sleep(Duration::from_millis(2));
        }
    }
    result
}

fn tree_issue(tree: &mut Value, issue: &str) {
    tree["incomplete"] = json!(true);
    if !a(&tree["issues"]).iter().any(|v| v == issue) {
        let issues = tree["issues"].as_array_mut().unwrap();
        if issues.len() < 16 {
            issues.push(json!(issue));
        }
    }
}
fn process_absent(pid: u32) -> bool {
    // Signal zero observes existence only; permission failures are not absence.
    (unsafe { libc::kill(pid as i32, 0) == -1 })
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}
struct TreeRead {
    raw: Value,
    changed: bool,
    quiet: bool,
}
fn observe_tree(owned: &mut Value) -> TreeRead {
    observe_tree_with_census(owned, census())
}
fn observe_tree_with_census(owned: &mut Value, observed: Result<Census>) -> TreeRead {
    let mut tree = owned["descendants"].clone();
    let valid = owned["schema"] == "intent-host-process/2"
        && tree["schema"] == "intent-observed-descendants/1"
        && tree["observed"].is_boolean()
        && tree["incomplete"].is_boolean()
        && tree["issues"].is_array()
        && tree["identities"].is_array()
        && tree["evidence"].is_array()
        && tree["samples"].as_u64().is_some()
        && a(&tree["identities"]).len() <= DESCENDANTS
        && a(&tree["evidence"]).len() <= TREE_EVIDENCE;
    if !valid {
        tree = json!({"schema":"intent-observed-descendants/1","observed":false,"incomplete":true,
            "issues":["missing_or_legacy_descendant_inventory"],"identities":[],"evidence":[],"samples":0});
    }
    let before = json!([
        tree["observed"],
        tree["identities"],
        tree["issues"],
        tree["incomplete"]
    ]);
    tree["samples"] = json!(tree["samples"].as_u64().unwrap().saturating_add(1));
    let mut quiet = false;
    let raw = match observed {
        Err(error) => {
            tree_issue(&mut tree, "process_census_failed");
            json!({"error":error.to_string()})
        }
        Ok(snapshot) => {
            tree["observed"] = json!(true);
            let root = owned["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
            let group = owned["group"].as_u64().and_then(|p| u32::try_from(p).ok());
            let mut known = a(&tree["identities"]).to_vec();
            let mut live_parents = BTreeMap::new();
            let mut any_live = false;
            // A reused PID is not the retained process. An unreadable current
            // birth is ambiguous unless its cessation is separately observable.
            for entry in std::iter::once(owned.clone()).chain(known.iter().cloned()) {
                let pid = entry["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
                let expected = entry["birth"].as_str();
                let Some(pid) = pid else {
                    tree_issue(&mut tree, "invalid_descendant_identity");
                    continue;
                };
                if expected.is_none_or(str::is_empty) {
                    tree_issue(&mut tree, "missing_process_birth");
                    continue;
                }
                if let Some(row) = snapshot.rows.get(&pid) {
                    if row.zombie {
                        continue;
                    }
                    let actual = birth(pid);
                    if actual.is_none() && process_absent(pid) {
                        continue;
                    }
                    if expected.is_none() || actual.is_none() {
                        tree_issue(&mut tree, "process_birth_ambiguous");
                    } else if actual.as_deref() == expected {
                        any_live = true;
                        live_parents.insert(pid, actual.unwrap());
                    }
                } else {
                    match birth(pid) {
                        Some(actual) if Some(actual.as_str()) == expected => {
                            any_live = true;
                            live_parents.insert(pid, actual);
                            tree_issue(&mut tree, "retained_process_missing_from_census");
                        }
                        Some(_) => {} // PID reuse is separately observable.
                        None if process_absent(pid) => {}
                        None => tree_issue(&mut tree, "missing_process_cessation_ambiguous"),
                    }
                }
            }
            let mut visited: BTreeSet<u32> = live_parents.keys().copied().collect();
            loop {
                let candidates: Vec<_> = snapshot
                    .rows
                    .values()
                    .filter(|row| {
                        !visited.contains(&row.pid) && live_parents.contains_key(&row.parent)
                    })
                    .cloned()
                    .collect();
                if candidates.is_empty() {
                    break;
                }
                for row in candidates {
                    visited.insert(row.pid);
                    if row.zombie {
                        continue;
                    }
                    let actual = birth(row.pid);
                    if actual.is_none() && process_absent(row.pid) {
                        continue;
                    }
                    let parent_birth = live_parents.get(&row.parent).unwrap().clone();
                    if actual.is_none()
                        || birth(row.parent).as_deref() != Some(parent_birth.as_str())
                    {
                        tree_issue(&mut tree, "descendant_ancestry_ambiguous");
                        continue;
                    }
                    let actual = actual.unwrap();
                    any_live = true;
                    live_parents.insert(row.pid, actual.clone());
                    if Some(row.pid) != root
                        && !known
                            .iter()
                            .any(|v| v["pid"] == row.pid && v["birth"] == actual)
                    {
                        if known.len() >= DESCENDANTS {
                            tree_issue(&mut tree, "descendant_identity_limit");
                        } else {
                            known.push(json!({"pid":row.pid,"birth":actual,"parent_pid":row.parent,
                                "parent_birth":parent_birth,"observed_parent":row.parent,"group":row.group}));
                        }
                    }
                }
            }
            // Only relevant identity/ancestry/group changes enter the retention
            // key. R/S scheduling states and unrelated process churn do not.
            for entry in &mut known {
                if let Some(pid) = entry["pid"].as_u64().and_then(|p| u32::try_from(p).ok()) {
                    if live_parents.get(&pid).map(String::as_str) == entry["birth"].as_str() {
                        if let Some(row) = snapshot.rows.get(&pid) {
                            entry["observed_parent"] = json!(row.parent);
                            entry["group"] = json!(row.group);
                        }
                    }
                }
            }
            tree["identities"] = json!(known);
            if root.is_none() || group.is_none() {
                tree_issue(&mut tree, "invalid_owned_identity");
            }
            quiet = !any_live
                && group
                    .is_some_and(|g| !snapshot.rows.values().any(|r| r.group == g && !r.zombie));
            json!({"stdout":snapshot.raw,"error":null})
        }
    };
    let after = json!([
        tree["observed"],
        tree["identities"],
        tree["issues"],
        tree["incomplete"]
    ]);
    quiet &= tree["observed"] == true && tree["incomplete"] == false;
    owned["descendants"] = tree;
    TreeRead {
        raw,
        changed: !valid || before != after,
        quiet,
    }
}

/// The native command adapter uses the same birth/ancestry observations as the
/// work supervisor. A tracker can only be created from a live owned Child; saved
/// process identities cannot enter this interface or authorize signals.
pub(crate) struct CommandProcessTracker {
    identity: Value,
    last_sample: Option<Instant>,
    quiet: bool,
    observation: Value,
}

/// Check observation capability before creating a command or its descendants.
pub(crate) fn command_process_preflight() -> Result<()> {
    census().map_err(|error| IntentError::new("process_preflight", format!(
        "Cannot observe processes before command launch: {error}. Enable local process census access and retry; no target command was started."
    )))?;
    check(
        birth(std::process::id()).is_some(),
        "Cannot establish process birth identity before command launch",
    )
}

/// Read-only recovery. Retained identities never authorize signals, and a
/// missing/incomplete inventory is never repaired by observing an empty group.
pub(crate) fn recover_command_process(saved: &Value) -> Result<Value> {
    check(
        saved["schema"] == "intent-command-process-observation/1",
        "Unsupported command process evidence",
    )?;
    let mut identity = saved["process"].clone();
    // A moved store or different boot cannot establish facts about the saved
    // host. Missing birth identity is not PID reuse evidence.
    let local_birth = birth(std::process::id());
    let same_boot = identity["supervisor_birth"]
        .as_str()
        .zip(local_birth.as_deref())
        .is_some_and(|(saved, local)| {
            saved.rsplit_once(':').map(|p| p.0) == local.rsplit_once(':').map(|p| p.0)
        });
    let controller_ceased =
        same_boot && matches!(supervisor_state(&identity), SupervisorState::Ceased);
    let identities_valid = std::iter::once(&identity)
        .chain(a(&identity["descendants"]["identities"]).iter())
        .all(|entry| {
            entry["pid"]
                .as_u64()
                .is_some_and(|pid| pid > 0 && pid <= i32::MAX as u64)
                && entry["birth"]
                    .as_str()
                    .zip(local_birth.as_deref())
                    .is_some_and(|(saved, local)| {
                        saved
                            .rsplit_once(':')
                            .zip(local.rsplit_once(':'))
                            .is_some_and(|((prefix, ticks), (local_prefix, _))| {
                                prefix == local_prefix
                                    && ticks.parse::<u64>().is_ok_and(|ticks| ticks > 0)
                            })
                    })
        })
        && identity["group"]
            .as_u64()
            .is_some_and(|group| group > 0 && group <= i32::MAX as u64);
    let observed = observe_tree(&mut identity);
    Ok(
        json!({"schema":"intent-command-process-recovery/1", "process":identity,
        "observation":observed.raw, "same_boot":same_boot, "controller_ceased":controller_ceased,
        "identities_valid":identities_valid,
        "quiescent":identities_valid && controller_ceased && observed.quiet}),
    )
}

/// Host restart evidence is an OS observation plus an explicitly retained human
/// same-host attestation, not a reconstruction of missing process identities.
pub(crate) fn recover_after_host_restart(saved: &Value, ended_at: &str) -> Result<Value> {
    check(
        saved["schema"] == "intent-command-process-observation/1",
        "Unsupported command process evidence",
    )?;
    let local = birth(std::process::id()).ok_or_else(|| {
        IntentError::new(
            "invalid_codex_host",
            "Cannot establish current boot identity",
        )
    })?;
    let boot_id = local
        .rsplit_once(':')
        .ok_or_else(|| IntentError::new("invalid_codex_host", "Invalid current boot identity"))?
        .0;
    #[cfg(target_os = "macos")]
    let seconds = {
        let mut value = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut length = std::mem::size_of::<libc::timeval>();
        let name = b"kern.boottime\0";
        let result = unsafe {
            libc::sysctlbyname(
                name.as_ptr() as *const libc::c_char,
                &mut value as *mut _ as *mut libc::c_void,
                &mut length,
                std::ptr::null_mut(),
                0,
            )
        };
        check(
            result == 0 && length == std::mem::size_of::<libc::timeval>() && value.tv_sec > 0,
            "Cannot observe host boot time",
        )?;
        value.tv_sec as u64
    };
    #[cfg(target_os = "linux")]
    let seconds = {
        let stat = fs::read_to_string("/proc/stat")?;
        stat.lines()
            .find_map(|line| {
                line.strip_prefix("btime ")
                    .and_then(|v| v.parse::<u64>().ok())
            })
            .filter(|v| *v > 0)
            .ok_or_else(|| {
                IntentError::new("invalid_codex_host", "Cannot observe host boot time")
            })?
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let seconds = return Err(IntentError::new(
        "invalid_codex_host",
        "Host restart recovery is unsupported on this OS",
    ));
    let boundary = json!({"boot_id":boot_id,"boot_started_at":crate::util::timestamp_duration(Duration::from_secs(seconds)),"captured_at":crate::util::timestamp()});
    restart_boundary_result(saved, ended_at, boundary)
}

fn restart_boundary_result(saved: &Value, ended_at: &str, boundary: Value) -> Result<Value> {
    // Observations generated by the native runner use fixed-width UTC timestamps.
    // Other formats are rejected rather than compared with timezone ambiguity.
    let utc =
        regex_lite::Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{6}\+00:00$").unwrap();
    check(
        utc.is_match(ended_at),
        "Observation has no comparable native UTC end timestamp",
    )?;
    let started = s(&boundary["boot_started_at"]);
    let captured = s(&boundary["captured_at"]);
    let boot = s(&boundary["boot_id"]);
    check(
        utc.is_match(started) && utc.is_match(captured) && !boot.is_empty(),
        "Invalid observed host boot boundary",
    )?;
    let after_observation = ended_at < started && started <= captured;
    let previous = &saved["process"];
    let changed_known_boot = std::iter::once(&previous["supervisor_birth"])
        .chain(std::iter::once(&previous["birth"]))
        .chain(
            a(&previous["descendants"]["identities"])
                .iter()
                .map(|entry| &entry["birth"]),
        )
        .all(|value| value.as_str().and_then(|v| v.rsplit_once(':').map(|p| p.0)) != Some(boot));
    Ok(
        json!({"schema":"intent-command-process-recovery/1","method":"host_restart",
        "process":saved["process"],"boundary":boundary,"original_ended_at":ended_at,
        "same_host_attested":true,"full_os_restart_attested":true,
        "after_observation":after_observation,"changed_known_boot":changed_known_boot,
        "quiescent":after_observation && changed_known_boot}),
    )
}

impl CommandProcessTracker {
    pub(crate) fn new(child: &Child) -> Self {
        Self {
            identity: identity(child.id(), "native-command"),
            last_sample: None,
            quiet: false,
            observation: Value::Null,
        }
    }

    pub(crate) fn sample(&mut self, force: bool) -> bool {
        if !force
            && self
                .last_sample
                .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return self.quiet;
        }
        let observed = observe_tree(&mut self.identity);
        self.last_sample = Some(Instant::now());
        self.quiet = observed.quiet;
        self.observation = observed.raw;
        self.quiet
    }

    pub(crate) fn verified(&self, child: &Child) -> bool {
        self.identity["pid"] == child.id() && matches_process(&self.identity)
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        canonical(
            &json!({"schema":"intent-command-process-observation/1", "process":self.identity,
            "observation":self.observation,"quiescent":self.quiet}),
        )
        .into_bytes()
    }
}

fn group_alive(group: u32) -> Result<bool> {
    Ok(census()?
        .rows
        .values()
        .any(|row| row.group == group && !row.zombie))
}

#[cfg(test)]
pub(crate) fn recovery_test_fixture() -> (Child, Child, Value) {
    // Synthetic retention fixture with real independently owned OS identities.
    let mut command = Command::new("/bin/sleep");
    command.arg("60").process_group(0);
    let child = command.spawn().unwrap();
    let supervisor = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let mut saved = identity(child.id(), "native-command");
    saved["supervisor_pid"] = json!(supervisor.id());
    saved["supervisor_birth"] = json!(birth(supervisor.id()));
    let sample = observe_tree(&mut saved);
    assert!(!sample.quiet);
    (
        child,
        supervisor,
        json!({"schema":"intent-command-process-observation/1", "process":saved,
        "observation":sample.raw,"quiescent":false}),
    )
}

#[cfg(test)]
mod command_recovery_tests {
    use super::*;

    fn stop(child: &mut Child) {
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn restart_boundary_requires_later_boot_and_preserves_missing_inventory() {
        let saved = json!({"schema":"intent-command-process-observation/1", "process":{"birth":null,"supervisor_birth":null,"descendants":{"incomplete":true}}});
        let boundary = json!({"boot_id":"mach-start:new-boot","boot_started_at":"2026-09-30T00:00:00.000000+00:00","captured_at":"2026-10-03T00:00:00.000000+00:00"});
        let prior = "2026-09-29T00:00:00.000000+00:00";
        let result = restart_boundary_result(&saved, prior, boundary.clone()).unwrap();
        assert_eq!(result["quiescent"], true);
        assert_eq!(result["process"], saved["process"]);
        for end in [
            "2026-09-30T00:00:00.000000+00:00",
            "2026-10-01T00:00:00.000000+00:00",
        ] {
            assert_eq!(
                restart_boundary_result(&saved, end, boundary.clone()).unwrap()["quiescent"],
                false
            );
        }
        assert!(restart_boundary_result(&saved, "not-a-timestamp", boundary.clone()).is_err());
        let mut same = saved.clone();
        same["process"]["supervisor_birth"] = json!("mach-start:new-boot:123");
        assert_eq!(
            restart_boundary_result(&same, prior, boundary.clone()).unwrap()["quiescent"],
            false
        );
        same["process"]["supervisor_birth"] = Value::Null;
        same["process"]["birth"] = json!("mach-start:new-boot:456");
        assert_eq!(
            restart_boundary_result(&same, prior, boundary.clone()).unwrap()["quiescent"],
            false
        );
        let mut future = boundary.clone();
        future["captured_at"] = json!(prior);
        assert_eq!(
            restart_boundary_result(&saved, prior, future).unwrap()["quiescent"],
            false
        );
    }

    #[test]
    fn recovery_requires_controller_and_owned_process_to_cease() {
        let (mut child, mut controller, saved) = recovery_test_fixture();
        assert_eq!(recover_command_process(&saved).unwrap()["quiescent"], false);
        stop(&mut controller);
        assert_eq!(recover_command_process(&saved).unwrap()["quiescent"], false);
        stop(&mut child);
        let result = recover_command_process(&saved).unwrap();
        assert_eq!(result["controller_ceased"], true);
        assert_eq!(result["quiescent"], true);
        let mut incomplete = saved.clone();
        incomplete["process"]["descendants"]["incomplete"] = json!(true);
        assert_eq!(
            recover_command_process(&incomplete).unwrap()["quiescent"],
            false
        );
        let mut missing = saved.clone();
        missing["process"]["birth"] = Value::Null;
        assert_eq!(
            recover_command_process(&missing).unwrap()["quiescent"],
            false
        );
        missing["process"]["birth"] = json!("not-a-birth");
        assert_eq!(
            recover_command_process(&missing).unwrap()["quiescent"],
            false
        );
        let mut foreign = saved;
        foreign["process"]["supervisor_birth"] =
            json!("linux-start:00000000-0000-0000-0000-000000000000:123");
        assert_eq!(
            recover_command_process(&foreign).unwrap()["quiescent"],
            false
        );
    }

    #[test]
    fn recovery_keeps_fence_for_retained_live_descendant_outside_old_group() {
        let (mut child, mut controller, mut saved) = recovery_test_fixture();
        let mut descendant = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        saved["process"]["descendants"]["identities"] = json!([{
            "pid":descendant.id(),"birth":birth(descendant.id())
        }]);
        stop(&mut controller);
        stop(&mut child);
        assert_eq!(recover_command_process(&saved).unwrap()["quiescent"], false);
        stop(&mut descendant);
        assert_eq!(recover_command_process(&saved).unwrap()["quiescent"], true);
    }

    #[test]
    fn census_omission_is_not_process_cessation() {
        let (mut child, mut controller, mut saved) = recovery_test_fixture();
        let mut descendant = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        saved["process"]["descendants"]["identities"] =
            json!([{"pid":descendant.id(),"birth":birth(descendant.id())}]);
        stop(&mut controller);
        stop(&mut child);
        let mut snapshot = census().unwrap();
        snapshot.rows.remove(&descendant.id()); // Simulate limited census visibility.
        let result = observe_tree_with_census(&mut saved["process"], Ok(snapshot));
        assert!(
            !result.quiet,
            "A live retained process omitted by ps is not ceased"
        );
        assert_eq!(saved["process"]["descendants"]["incomplete"], true);
        stop(&mut descendant);
        assert_eq!(
            recover_command_process(&saved).unwrap()["quiescent"],
            false,
            "Earlier visibility uncertainty remains retained"
        );
    }
}
fn group_quiescent(group: u32) -> Result<bool> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if !group_alive(group)? {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(25));
    }
}
fn revocation_reason() -> &'static str {
    if INTERRUPTED.load(Ordering::SeqCst) {
        "supervisor_interrupted"
    } else {
        "launch_revoked"
    }
}
fn spawn(
    executable: &Path,
    argv: &[String],
    cwd: &Path,
    stdout: File,
    stderr: File,
    stdin: bool,
) -> Result<Child> {
    let mut command = Command::new(executable);
    command
        .args(argv)
        .current_dir(cwd)
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .stdin(if stdin { Stdio::piped() } else { Stdio::null() });
    #[cfg(unix)]
    command.process_group(0);
    command.spawn().map_err(|e| {
        IntentError::new(
            "invalid_codex_host",
            format!("Cannot launch Codex host: {e}"),
        )
    })
}
struct OwnedChild {
    child: Child,
    identity: Value,
    last_census: Option<Instant>,
    tree_quiet: bool,
}
impl OwnedChild {
    fn new(child: Child, stage: &str) -> Self {
        let identity = identity(child.id(), stage);
        Self {
            child,
            identity,
            last_census: None,
            tree_quiet: false,
        }
    }
}
impl std::ops::Deref for OwnedChild {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}
impl std::ops::DerefMut for OwnedChild {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        // Even a failed Git observation or artifact write retains the live
        // Child handle until bounded cleanup has been attempted.
        if self.child.try_wait().is_ok_and(|s| s.is_none()) {
            let _ = stop_owned(&mut self.child, &self.identity);
        }
    }
}
fn refresh_owned(
    child: &mut OwnedChild,
    authority: &work::Authority,
    work_id: &str,
    attempt: &mut Value,
    artifacts: &Path,
    boundary: Option<&str>,
) -> Result<()> {
    if boundary.is_none()
        && child
            .last_census
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
    {
        return Ok(());
    }
    let read = observe_tree(&mut child.identity);
    child.last_census = Some(Instant::now());
    child.tree_quiet = read.quiet;
    if read.changed || boundary.is_some() {
        let count = a(&attempt["artifacts"])
            .iter()
            .filter(|p| {
                Path::new(s(p))
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("process-observation-"))
            })
            .count();
        let tree = &mut child.identity["descendants"];
        if count >= TREE_EVIDENCE {
            tree_issue(tree, "process_evidence_limit");
            child.tree_quiet = false;
        } else {
            let path = artifacts.join(format!(
                "process-observation-{count:04}-{}.json",
                unique_id()
            ));
            let evidence = json!({"schema":"intent-host-process-observation/1","attempt_id":attempt["id"],
                "fence":attempt["fence"],"boundary":boundary,"process":child.identity,"raw":read.raw});
            match durable_json(&path, &evidence) {
                Ok(()) => {
                    child.identity["descendants"]["evidence"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"path":path,"sha256":sha256(pretty(&evidence).as_bytes())}));
                    attempt["artifacts"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(path));
                }
                Err(_) => {
                    tree_issue(
                        &mut child.identity["descendants"],
                        "process_evidence_retention_failed",
                    );
                    child.tree_quiet = false;
                }
            }
        }
        attempt["observation"]["process_identity"] = json!(canonical(&child.identity));
        work::observe(authority, work_id, attempt)?;
    }
    Ok(())
}
fn settle_owned(
    child: &mut OwnedChild,
    authority: &work::Authority,
    work_id: &str,
    attempt: &mut Value,
    artifacts: &Path,
) -> Result<bool> {
    refresh_owned(
        child,
        authority,
        work_id,
        attempt,
        artifacts,
        Some("after-exit"),
    )?;
    let deadline = Instant::now() + Duration::from_secs(2);
    while !child.tree_quiet && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(25));
        refresh_owned(child, authority, work_id, attempt, artifacts, None)?;
        if child.identity["descendants"]["incomplete"] == true {
            break;
        }
    }
    refresh_owned(
        child,
        authority,
        work_id,
        attempt,
        artifacts,
        Some("quiescence"),
    )?;
    Ok(child.tree_quiet)
}
fn stop_observed(
    child: &mut OwnedChild,
    authority: &work::Authority,
    work_id: &str,
    attempt: &mut Value,
    artifacts: &Path,
) -> Result<Exit> {
    // Publish the live ancestry inventory before the original group can exit
    // and its separate-session descendants can be reparented.
    refresh_owned(
        child,
        authority,
        work_id,
        attempt,
        artifacts,
        Some("before-stop"),
    )?;
    let owned = child.identity.clone();
    let mut exit = match stop_owned(child, &owned) {
        Ok(exit) => exit,
        Err(error) => {
            tree_issue(
                &mut child.identity["descendants"],
                "owned_cleanup_observation_failed",
            );
            child.identity["descendants"]["cleanup_error"] = json!(error.to_string());
            refresh_owned(
                child,
                authority,
                work_id,
                attempt,
                artifacts,
                Some("stop-failed"),
            )?;
            return Err(error);
        }
    };
    let tree_quiet = settle_owned(child, authority, work_id, attempt, artifacts)?;
    exit.quiescent &= tree_quiet;
    Ok(exit)
}
fn revoked(authority: &work::Authority, id: &str, attempt: &Value) -> Result<bool> {
    let state = work::Store::load(authority)?.work(id)?;
    Ok(state["current_attempt"] != attempt["id"]
        || state["fence"] != attempt["fence"]
        || state["status"] != "active"
        || work::current(&state)?["cancellation_requested"] == true)
}
struct Exit {
    code: i32,
    quiescent: bool,
}
fn exit_code(status: std::process::ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}
/// A Child is held until it exits. A durable PID alone never enters this path.
fn stop_owned(child: &mut Child, owned: &Value) -> Result<Exit> {
    if let Some(status) = child.try_wait()? {
        return Ok(Exit {
            code: exit_code(status),
            quiescent: group_quiescent(child.id())?,
        });
    }
    check(
        matches_process(owned),
        "Owned child identity could not be verified; refusing to signal",
    )?;
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGTERM);
    }
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Exit {
                code: exit_code(status),
                quiescent: group_quiescent(child.id())?,
            });
        }
        if started.elapsed() >= Duration::from_secs(2) {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    check(
        matches_process(owned),
        "Owned child identity changed during cleanup",
    )?;
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(2) {
        if let Some(status) = child.try_wait()? {
            return Ok(Exit {
                code: exit_code(status),
                quiescent: group_quiescent(child.id())?,
            });
        }
        thread::sleep(Duration::from_millis(25));
    }
    Ok(Exit {
        code: 137,
        quiescent: false,
    })
}

struct Events {
    session: Option<String>,
    complete: bool,
    diagnostic: Option<String>,
}
fn session(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        !s.trim().is_empty()
            && s.len() <= 512
            && !s.starts_with('-')
            && !s.chars().any(|c| c.is_control())
    })
}
fn events(path: &Path, expected: Option<&str>, final_read: bool) -> Result<Events> {
    let mut result = Events {
        session: expected.map(str::to_string),
        complete: false,
        diagnostic: None,
    };
    if fs::metadata(path)?.len() > 64 * 1024 * 1024 {
        result.diagnostic = Some("host_output_limit".into());
        return Ok(result);
    }
    let bytes = fs::read(path)?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        result.diagnostic = Some("invalid_host_encoding".into());
        return Ok(result);
    };
    let mut saw_session = false;
    for line in text.split_inclusive('\n') {
        if !line.ends_with('\n') && !final_read {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let Ok(event) = parse_json(line) else {
            result.diagnostic = Some("malformed_host_json".into());
            continue;
        };
        if !event.is_object() || !text_value(&event["type"]) {
            result.diagnostic = Some("malformed_host_event".into());
            continue;
        }
        match s(&event["type"]) {
            "thread.started" => {
                if !session(&event["thread_id"]) {
                    result.diagnostic = Some("malformed_host_session".into());
                } else if result
                    .session
                    .as_ref()
                    .is_some_and(|id| *id != s(&event["thread_id"]))
                {
                    result.diagnostic = Some("conflicting_host_session".into());
                } else {
                    result.session = Some(s(&event["thread_id"]).into());
                    saw_session = true;
                }
            }
            "turn.completed" => {
                if result.complete {
                    result.diagnostic = Some("duplicate_host_terminal".into());
                }
                result.complete = true;
            }
            "turn.failed" | "error" => result.diagnostic = Some("host_reported_failure".into()),
            _ => {} // Forward-compatible event types are retained raw, not interpreted.
        }
    }
    if final_read && result.diagnostic.is_none() {
        if !saw_session {
            result.diagnostic = Some("host_session_missing".into());
        } else if !result.complete {
            result.diagnostic = Some("host_terminal_missing".into());
        }
    }
    Ok(result)
}
fn text_value(value: &Value) -> bool {
    crate::util::text(value)
}
fn archive_native(workspace: &Path, artifacts: &Path) -> Result<()> {
    let tree = workspace.join(".allium-loop");
    if tree.exists() {
        for source in files(&tree)? {
            let relative = source.strip_prefix(&tree).map_err(|_| {
                IntentError::new(
                    "invalid_codex_host",
                    "Native artifact escaped its workspace",
                )
            })?;
            check(
                !fs::symlink_metadata(&source)?.file_type().is_symlink(),
                "Native artifact must not be a symlink",
            )?;
            let destination = artifacts.join("prior-native").join(relative);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::copy(&source, &destination)?;
            File::open(&destination)?.sync_all()?;
        }
    }
    Ok(())
}
fn finish(
    authority: &work::Authority,
    work_id: &str,
    attempt: &mut Value,
    artifacts: &Path,
    outcome: &str,
    diagnostic: Option<&str>,
    exit: Option<&Exit>,
) -> Result<(i32, Value)> {
    let quiescent = exit.is_some_and(|e| e.quiescent);
    attempt["status"] = json!(if quiescent { "stopped" } else { "uncertain" });
    attempt["observation"]["outcome"] = json!(if quiescent { outcome } else { "unknown" });
    attempt["observation"]["quiescent"] = json!(quiescent);
    attempt["observation"]["diagnostic"] = json!(diagnostic);
    if let Some(exit) = exit {
        let path = artifacts.join("exit.json");
        let mut evidence = json!({"schema":"intent-host-exit/1","attempt_id":attempt["id"],"fence":attempt["fence"],"exit_code":exit.code,
            "quiescent":exit.quiescent,"outcome":attempt["observation"]["outcome"],"diagnostic":diagnostic,"files":{}});
        for name in ["stdout.jsonl", "stderr.log", "invocation.json"] {
            let file = artifacts.join(name);
            if file.is_file() {
                File::open(&file)?.sync_all()?;
                evidence["files"][name] = json!(sha256(&fs::read(file)?));
            }
        }
        durable_json(&path, &evidence)?;
        if !a(&attempt["artifacts"]).contains(&json!(path)) {
            attempt["artifacts"]
                .as_array_mut()
                .unwrap()
                .push(json!(path));
        }
    }
    let result = work::observe(authority, work_id, attempt)?;
    Ok((i32::from(outcome != "succeeded" || !quiescent), result))
}

pub fn launch(
    authority: &work::Authority,
    store: &work::Store,
    state: &Value,
    id: &str,
    from: Option<&str>,
    executable: &Path,
) -> Result<(i32, Value)> {
    check(work::valid_id(id), "Invalid attempt ID")?;
    work::permitted(
        state["status"] == "pending"
            || (from.is_some() && state["status"] == "awaiting_acceptance"),
        "Work is held, cancelled, complete or already active",
    )?;
    check(
        !store
            .works
            .values()
            .any(|w| a(&w["attempts"]).iter().any(|t| t["id"] == id)),
        "Attempt IDs are unique in this authority",
    )?;
    let definition = &state["definition"];
    let work_id = s(&definition["id"]);
    work::permitted(
        a(&definition["dependencies"]).iter().all(|id| {
            store
                .works
                .get(s(id))
                .is_some_and(|w| w["status"] == "completed" && !w["completion"].is_null())
        }),
        "Work dependencies have not observed required adoption",
    )?;
    work::permitted(
        work::all_quiescent(state),
        "Every earlier invocation must be proven quiescent",
    )?;
    let (workspace, expected_session) = if let Some(previous) = from {
        let prior = work::current(state)?;
        check(
            prior["id"] == previous
                && work::quiescent(state)
                && session(&prior["observation"]["session_id"]),
            "Continuation requires this work's current stopped explicit session",
        )?;
        (
            PathBuf::from(s(&prior["workspace"])),
            Some(s(&prior["observation"]["session_id"]).to_string()),
        )
    } else {
        (authority.worktrees.join(work_id).join(id), None)
    };
    authority.managed_paths()?;
    check(
        workspace.starts_with(&authority.worktrees),
        "Attempt workspace is outside managed worktrees",
    )?;
    let artifacts = authority.artifacts(work_id, id);
    authority.owned_path(&artifacts, true)?;
    check(
        !artifacts.exists(),
        "Attempt control directory already exists",
    )?;
    if from.is_some() {
        authority.workspace(&workspace)?;
        work::prepare(authority, definition, &workspace)?;
    } else {
        check(
            !workspace.exists(),
            "Managed initial workspace already exists",
        )?;
        let snapshot = git::snapshot(&authority.repo, s(&definition["base_revision"]))?;
        work::prepare(authority, definition, snapshot.path())?;
    }
    // No child, control artifact, or worktree exists before the single CAS claim.
    let _signals = Signals::install();
    let fence = state["fence"]
        .as_u64()
        .and_then(|f| f.checked_add(1))
        .ok_or_else(|| IntentError::new("invalid_codex_host", "Work fence overflow"))?;
    let mut attempt = json!({"id":id,"work_id":work_id,"fence":fence,"parent_attempt":from,"workspace":workspace,"status":"starting",
        "observation":{"invocation_id":id,"process_identity":null,"session_id":expected_session,"outcome":"pending","quiescent":false,"evidence":[],"diagnostic":null},
        "cancellation_requested":false,"artifacts":[]});
    store.publish(authority, work_id, "attempt", attempt.clone())?;
    let run = (|| -> Result<(i32, Value)> {
        fs::create_dir_all(artifacts.parent().unwrap())?;
        fs::create_dir(&artifacts)?;
        let stdout_path = artifacts.join("stdout.jsonl");
        let stderr_path = artifacts.join("stderr.log");
        let stdout = new_log(&stdout_path)?;
        let stderr = new_log(&stderr_path)?;
        let invocation_path = artifacts.join("invocation.json");
        let request_path = artifacts.join("request.json");
        attempt["artifacts"] = json!([invocation_path, stdout_path, stderr_path]);
        let argv = if let Some(session) = &expected_session {
            vec![
                "exec".into(),
                "--sandbox".into(),
                "workspace-write".into(),
                "-C".into(),
                workspace.to_string_lossy().into_owned(),
                "resume".into(),
                "--json".into(),
                session.clone(),
                "-".into(),
            ]
        } else {
            vec![
                "exec".into(),
                "--json".into(),
                "--sandbox".into(),
                "workspace-write".into(),
                "-C".into(),
                workspace.to_string_lossy().into_owned(),
                "-".into(),
            ]
        };
        let mut invocation = json!({"schema":"intent-host-invocation/1","work_id":work_id,"attempt_id":id,"fence":fence,"parent_attempt":from,
            "argv":std::iter::once(executable.to_string_lossy().into_owned()).chain(argv.clone()).collect::<Vec<_>>(),"executable":executable,
            "executable_sha256":sha256(&fs::read(executable)?),"version":null,"cwd":workspace,"request":request_path,"sandbox":"workspace-write"});
        durable_json(&invocation_path, &invocation)?;
        if revoked(authority, work_id, &attempt)? || INTERRUPTED.load(Ordering::SeqCst) {
            return finish(
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                "cancelled",
                Some(revocation_reason()),
                Some(&Exit {
                    code: 1,
                    quiescent: true,
                }),
            );
        }
        // Capability probing belongs to the claimed invocation and is bounded.
        let version_out = artifacts.join("version.stdout");
        let version_err = artifacts.join("version.stderr");
        let mut probe = OwnedChild::new(
            spawn(
                executable,
                &["--version".into()],
                &authority.repo,
                new_log(&version_out)?,
                new_log(&version_err)?,
                false,
            )?,
            "version",
        );
        refresh_owned(
            &mut probe,
            authority,
            work_id,
            &mut attempt,
            &artifacts,
            Some("spawn"),
        )?;
        let started = Instant::now();
        let probe_exit = loop {
            refresh_owned(
                &mut probe,
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                None,
            )?;
            if let Some(status) = probe.try_wait()? {
                break Exit {
                    code: exit_code(status),
                    quiescent: settle_owned(
                        &mut probe,
                        authority,
                        work_id,
                        &mut attempt,
                        &artifacts,
                    )?,
                };
            }
            if revoked(authority, work_id, &attempt)? || INTERRUPTED.load(Ordering::SeqCst) {
                let stopped =
                    stop_observed(&mut probe, authority, work_id, &mut attempt, &artifacts)?;
                let diagnostic = if INTERRUPTED.load(Ordering::SeqCst) {
                    "supervisor_interrupted"
                } else {
                    "launch_revoked"
                };
                return finish(
                    authority,
                    work_id,
                    &mut attempt,
                    &artifacts,
                    "cancelled",
                    Some(diagnostic),
                    Some(&stopped),
                );
            }
            if started.elapsed() > Duration::from_secs(30) {
                let stopped =
                    stop_observed(&mut probe, authority, work_id, &mut attempt, &artifacts)?;
                return finish(
                    authority,
                    work_id,
                    &mut attempt,
                    &artifacts,
                    "failed",
                    Some("host_version_timeout"),
                    Some(&stopped),
                );
            }
            thread::sleep(Duration::from_millis(50));
        };
        check(
            probe_exit.code == 0 && probe_exit.quiescent,
            "Codex host version probe failed or did not become quiescent",
        )?;
        let version = fs::read_to_string(&version_out)?;
        check(!version.trim().is_empty(), "Codex host version was empty")?;
        invocation["version"] = json!(version.trim());
        if revoked(authority, work_id, &attempt)? || INTERRUPTED.load(Ordering::SeqCst) {
            return finish(
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                "cancelled",
                Some(revocation_reason()),
                Some(&Exit {
                    code: 1,
                    quiescent: true,
                }),
            );
        }
        if from.is_none() {
            fs::create_dir_all(workspace.parent().unwrap())?;
            git::command(
                &authority.repo,
                &[
                    "worktree",
                    "add",
                    "--detach",
                    workspace.to_str().unwrap(),
                    s(&definition["base_revision"]),
                ],
            )?;
        } else {
            authority.owned_path(&workspace.join(".allium-loop"), false)?;
            archive_native(&workspace, &artifacts)?;
        }
        authority.workspace(&workspace)?;
        let request = work::prepare(authority, definition, &workspace)?;
        durable_json(&request_path, &request)?;
        attempt["artifacts"]
            .as_array_mut()
            .unwrap()
            .push(json!(request_path));
        durable_json(&invocation_path, &invocation)?;
        let prompt=format!("Run work {work_id}, attempt {id}, fence {fence}, using the pinned Allium skill at {}. Read the saved intent loop request at {} and use its native routing and retained ledger. Immutable work definition: {}. Host success does not complete work or grant adoption authority. Report blockers explicitly; preserve partial evidence.\n",s(&request["entrypoint"]),request_path.display(),canonical(definition));
        // Recheck both fence and disposition immediately before goal exec, then
        // again before delivering stdin. A claim is not continuing permission.
        if revoked(authority, work_id, &attempt)? || INTERRUPTED.load(Ordering::SeqCst) {
            return finish(
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                "cancelled",
                Some(revocation_reason()),
                Some(&Exit {
                    code: 1,
                    quiescent: true,
                }),
            );
        }
        let mut child = OwnedChild::new(
            spawn(executable, &argv, &workspace, stdout, stderr, true)?,
            "goal",
        );
        attempt["status"] = json!("running");
        attempt["observation"]["outcome"] = json!("running");
        refresh_owned(
            &mut child,
            authority,
            work_id,
            &mut attempt,
            &artifacts,
            Some("spawn"),
        )?;
        if revoked(authority, work_id, &attempt)? || INTERRUPTED.load(Ordering::SeqCst) {
            drop(child.stdin.take());
            let stopped = stop_observed(&mut child, authority, work_id, &mut attempt, &artifacts)?;
            return finish(
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                "cancelled",
                Some(revocation_reason()),
                Some(&stopped),
            );
        }
        let stdin_result = child.stdin.take().unwrap().write_all(prompt.as_bytes());
        if let Err(error) = stdin_result {
            let stopped = stop_observed(&mut child, authority, work_id, &mut attempt, &artifacts)?;
            return finish(
                authority,
                work_id,
                &mut attempt,
                &artifacts,
                "failed",
                Some(&format!("host_stdin_failed: {error}")),
                Some(&stopped),
            );
        }
        if let Err(error) = work::observe(authority, work_id, &attempt) {
            let _ = stop_observed(&mut child, authority, work_id, &mut attempt, &artifacts);
            return Err(error);
        }
        let supervised = (|| -> Result<(Exit, bool)> {
            loop {
                refresh_owned(
                    &mut child,
                    authority,
                    work_id,
                    &mut attempt,
                    &artifacts,
                    None,
                )?;
                let parsed = events(&stdout_path, expected_session.as_deref(), false)?;
                let observed = json!(parsed.session);
                if attempt["observation"]["session_id"] != observed {
                    File::open(&stdout_path)?.sync_all()?;
                    attempt["observation"]["session_id"] = observed;
                    work::observe(authority, work_id, &attempt)?;
                }
                if let Some(status) = child.try_wait()? {
                    return Ok((
                        Exit {
                            code: exit_code(status),
                            quiescent: settle_owned(
                                &mut child,
                                authority,
                                work_id,
                                &mut attempt,
                                &artifacts,
                            )?,
                        },
                        false,
                    ));
                }
                if INTERRUPTED.load(Ordering::SeqCst) || revoked(authority, work_id, &attempt)? {
                    return Ok((
                        stop_observed(&mut child, authority, work_id, &mut attempt, &artifacts)?,
                        true,
                    ));
                }
                thread::sleep(Duration::from_millis(50));
            }
        })();
        let (exit, cancelled) = match supervised {
            Ok(result) => result,
            Err(error) => {
                let _ = stop_observed(&mut child, authority, work_id, &mut attempt, &artifacts);
                return Err(error);
            }
        };
        let parsed = events(&stdout_path, expected_session.as_deref(), true)?;
        attempt["observation"]["session_id"] = json!(parsed.session);
        attempt["observation"]["evidence"] = json!([
            format!("stdout-sha256:{}", sha256(&fs::read(&stdout_path)?)),
            format!("stderr-sha256:{}", sha256(&fs::read(&stderr_path)?))
        ]);
        let (outcome, diagnostic) = if cancelled || INTERRUPTED.load(Ordering::SeqCst) {
            (
                "cancelled",
                Some(if INTERRUPTED.load(Ordering::SeqCst) {
                    "supervisor_interrupted".to_string()
                } else {
                    "work_execution_revoked".to_string()
                }),
            )
        } else if parsed.diagnostic.is_some() {
            ("failed", parsed.diagnostic)
        } else if exit.code != 0 {
            ("failed", Some(format!("host_exit_{}", exit.code)))
        } else if !exit.quiescent {
            ("unknown", Some("host_process_tree_not_quiescent".into()))
        } else {
            ("succeeded", None)
        };
        finish(
            authority,
            work_id,
            &mut attempt,
            &artifacts,
            outcome,
            diagnostic.as_deref(),
            Some(&exit),
        )
    })();
    match run {
        Ok(result) => Ok(result),
        Err(error) => {
            // Failure after a claim is retained. Never infer quiescence from a
            // lost controller or spawn window, and never retry the invocation.
            let uncertain = attempt["observation"]["process_identity"].is_string();
            if let Some(mut identity) = attempt["observation"]["process_identity"]
                .as_str()
                .and_then(|value| parse_json(value).ok())
            {
                if identity["descendants"]["issues"].is_array() {
                    tree_issue(
                        &mut identity["descendants"],
                        "supervision_failed_before_final_observation",
                    );
                    attempt["observation"]["process_identity"] = json!(canonical(&identity));
                }
            }
            let exit = Exit {
                code: 1,
                quiescent: !uncertain,
            };
            if artifacts.is_dir() {
                finish(
                    authority,
                    work_id,
                    &mut attempt,
                    &artifacts,
                    "failed",
                    Some(&format!("host_failure: {error}")),
                    Some(&exit),
                )
            } else {
                attempt["status"] = json!("uncertain");
                attempt["observation"]["diagnostic"] = json!(format!("host_failure: {error}"));
                Ok((1, work::observe(authority, work_id, &attempt)?))
            }
        }
    }
}

pub fn recover(authority: &work::Authority, state: &Value) -> Result<Value> {
    let mut attempt = work::current(state)?.clone();
    if attempt["status"] == "stopped" {
        return Ok(attempt);
    }
    let identity = attempt["observation"]["process_identity"]
        .as_str()
        .and_then(|s| parse_json(s).ok())
        .filter(Value::is_object);
    let artifacts = authority.artifacts(s(&state["definition"]["id"]), s(&attempt["id"]));
    authority.owned_path(&artifacts, true)?;
    // The owner may have discovered descendants before publishing them. Only
    // proved cessation permits reconciling its saved inventory; uncertainty
    // preserves that exact inventory and takes the ordinary uncertain path.
    let identity = match identity {
        Some(identity) => match supervisor_state(&identity) {
            SupervisorState::Live => return Ok(attempt),
            SupervisorState::Ceased => Some(identity),
            SupervisorState::Unknown => None,
        },
        None => None,
    };
    if let Some(mut identity) = identity {
        // The identity comes from the Git record, never mutable invocation.json.
        let live = matches_process(&identity);
        let read = observe_tree(&mut identity);
        let evidence = a(&identity["descendants"]["evidence"]).to_vec();
        for item in evidence {
            let path = Path::new(s(&item["path"]));
            let retained = path.starts_with(&artifacts)
                && authority.owned_path(path, true).is_ok()
                && fs::metadata(path).is_ok_and(|m| m.len() <= (2 * CENSUS_BYTES) as u64)
                && fs::read(path).is_ok_and(|bytes| item["sha256"] == sha256(&bytes));
            if !retained {
                tree_issue(
                    &mut identity["descendants"],
                    "process_evidence_missing_or_changed",
                );
            }
        }
        identity["descendants"]["last_recovery"] = read.raw;
        attempt["observation"]["process_identity"] = json!(canonical(&identity));
        if s(&identity["stage"]) == "goal" {
            let log = artifacts.join("stdout.jsonl");
            authority.owned_path(&log, true)?;
            if log.is_file() {
                let parsed = events(&log, attempt["observation"]["session_id"].as_str(), false)?;
                if attempt["observation"]["session_id"].is_null() {
                    attempt["observation"]["session_id"] = json!(parsed.session);
                }
            }
            if !live && read.quiet && identity["descendants"]["incomplete"] == false {
                attempt["status"] = json!("stopped");
                attempt["observation"]["quiescent"] = json!(true);
                attempt["observation"]["outcome"] = json!("unknown");
                attempt["observation"]["diagnostic"] = json!("recovered_without_exit_observation");
                return Ok(attempt);
            }
        }
    }
    attempt["status"] = json!("uncertain");
    attempt["observation"]["quiescent"] = json!(false);
    attempt["observation"]["outcome"] = json!("unknown");
    attempt["observation"]["diagnostic"] = json!("controller_or_process_ownership_uncertain");
    Ok(attempt)
}
