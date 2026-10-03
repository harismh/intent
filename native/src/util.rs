use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct IntentError {
    pub detail: Value,
}
pub type Result<T> = std::result::Result<T, IntentError>;
impl IntentError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            detail: json!({"code":code,"message":message.into(),"source":null}),
        }
    }
    pub fn with_source(code: &str, message: impl Into<String>, source: Value) -> Self {
        Self {
            detail: json!({"code":code,"message":message.into(),"source":source}),
        }
    }
}
impl std::fmt::Display for IntentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            self.detail["message"].as_str().unwrap_or("Intent error")
        )
    }
}
impl std::error::Error for IntentError {}
impl From<std::io::Error> for IntentError {
    fn from(error: std::io::Error) -> Self {
        Self::new("invalid_input", error.to_string())
    }
}
impl From<serde_json::Error> for IntentError {
    fn from(error: serde_json::Error) -> Self {
        Self::new("invalid_input", error.to_string())
    }
}
pub fn require(condition: bool, message: &str, code: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(IntentError::new(code, message))
    }
}
pub fn text(value: &Value) -> bool {
    value.as_str().is_some_and(|s| !s.trim().is_empty())
}
pub fn strings(value: &Value, nonempty: bool) -> bool {
    value.as_array().is_some_and(|a| {
        (!nonempty || !a.is_empty())
            && a.iter().all(text)
            && a.iter()
                .filter_map(Value::as_str)
                .collect::<BTreeSet<_>>()
                .len()
                == a.len()
    })
}
pub fn exact_keys(value: &Value, keys: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.len() == keys.len() && keys.iter().all(|k| o.contains_key(*k)))
}
pub fn integer(value: &Value) -> bool {
    value
        .as_number()
        .is_some_and(|n| !n.to_string().contains(['.', 'e', 'E']))
}
pub fn positive_integer(value: &Value) -> bool {
    integer(value) && {
        let s = value.to_string();
        !s.starts_with('-') && s.bytes().any(|b| b != b'0')
    }
}
pub fn nonnegative_integer(value: &Value) -> bool {
    integer(value) && {
        let raw = value.to_string();
        !raw.starts_with('-') || raw[1..].bytes().all(|b| b == b'0')
    }
}
pub fn increment_integer(value: &Value) -> Result<Value> {
    require(
        nonnegative_integer(value),
        "Expected a nonnegative integer",
        "invalid_input",
    )?;
    let mut digits = value
        .to_string()
        .trim_start_matches('-')
        .as_bytes()
        .to_vec();
    let mut carry = true;
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit += 1;
            carry = false;
            break;
        }
    }
    if carry {
        digits.insert(0, b'1');
    }
    parse_json(std::str::from_utf8(&digits).unwrap())
}
pub fn hash_string(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
pub fn s(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
pub fn a(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn argument(args: &[Value], kwargs: &Value, index: usize, key: &str, default: Value) -> Value {
    kwargs
        .get(key)
        .or_else(|| args.get(index))
        .cloned()
        .unwrap_or(default)
}
pub fn path_arg(value: &Value) -> Result<PathBuf> {
    value
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| IntentError::new("invalid_input", "Expected a path string"))
}
pub fn optional_path(value: &Value) -> Result<Option<PathBuf>> {
    if value.is_null() {
        Ok(None)
    } else {
        path_arg(value).map(Some)
    }
}
pub fn optional_usize(value: &Value, code: &str) -> Result<Option<usize>> {
    if value.is_null() {
        return Ok(None);
    }
    require(integer(value), "Expected an integer", code)?;
    value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .map(Some)
        .ok_or_else(|| IntentError::new(code, "Expected a nonnegative integer"))
}
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn quoted(value: &str, ascii: bool) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' || (ascii && c > '~') => {
                let n = c as u32;
                if n <= 0xffff {
                    out.push_str(&format!("\\u{n:04x}"));
                } else {
                    let n = n - 0x10000;
                    out.push_str(&format!(
                        "\\u{:04x}\\u{:04x}",
                        0xd800 + (n >> 10),
                        0xdc00 + (n & 1023)
                    ));
                }
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
fn number_text(value: &serde_json::Number) -> String {
    let raw = value.to_string();
    if !raw.contains(['.', 'e', 'E']) {
        return if raw == "-0" { "0".into() } else { raw };
    }
    let Some(n) = value.as_f64().filter(|n| n.is_finite()) else {
        return raw;
    };
    if n == 0.0 {
        return if n.is_sign_negative() {
            "-0.0".into()
        } else {
            "0.0".into()
        };
    }
    if n.abs() >= 1e16 || n.abs() < 1e-4 {
        let scientific = format!("{n:e}");
        let (mantissa, exponent) = scientific.split_once('e').unwrap();
        let exponent: i32 = exponent.parse().unwrap();
        format!(
            "{mantissa}e{}{:02}",
            if exponent < 0 { "-" } else { "+" },
            exponent.abs()
        )
    } else {
        let mut value = n.to_string();
        if !value.contains('.') {
            value.push_str(".0");
        }
        value
    }
}
fn encode(value: &Value, ascii: bool, indent: Option<usize>, depth: usize) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(v) => v.to_string(),
        Value::Number(v) => number_text(v),
        Value::String(v) => quoted(v, ascii),
        Value::Array(values) => {
            if values.is_empty() {
                return "[]".into();
            }
            if let Some(width) = indent {
                let pad = " ".repeat((depth + 1) * width);
                format!(
                    "[\n{pad}{}\n{}]",
                    values
                        .iter()
                        .map(|v| encode(v, ascii, indent, depth + 1))
                        .collect::<Vec<_>>()
                        .join(&format!(",\n{pad}")),
                    " ".repeat(depth * width)
                )
            } else {
                format!(
                    "[{}]",
                    values
                        .iter()
                        .map(|v| encode(v, ascii, None, depth + 1))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
        }
        Value::Object(values) => {
            if values.is_empty() {
                return "{}".into();
            }
            let mut keys: Vec<_> = values.keys().collect();
            keys.sort();
            let entries = keys
                .iter()
                .map(|k| {
                    format!(
                        "{}:{}{}",
                        quoted(k, ascii),
                        if indent.is_some() { " " } else { "" },
                        encode(&values[*k], ascii, indent, depth + 1)
                    )
                })
                .collect::<Vec<_>>();
            if let Some(width) = indent {
                let pad = " ".repeat((depth + 1) * width);
                format!(
                    "{{\n{pad}{}\n{}}}",
                    entries.join(&format!(",\n{pad}")),
                    " ".repeat(depth * width)
                )
            } else {
                format!("{{{}}}", entries.join(","))
            }
        }
    }
}
pub fn canonical(value: &Value) -> String {
    encode(value, true, None, 0)
}
pub fn literal_json(value: &Value) -> String {
    encode(value, false, None, 0)
}
pub fn pretty(value: &Value) -> String {
    encode(value, true, Some(2), 0) + "\n"
}
pub fn digest(value: &Value) -> String {
    sha256(canonical(value).as_bytes())
}

pub fn parse_json(input: &str) -> Result<Value> {
    // Check duplicate object members before serde discards their earlier values.
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut frames: Vec<(bool, bool, BTreeSet<String>)> = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'{' => frames.push((true, true, BTreeSet::new())),
            b'[' => frames.push((false, false, BTreeSet::new())),
            b'}' | b']' => {
                frames.pop();
            }
            b',' => {
                if let Some(f) = frames.last_mut() {
                    f.1 = f.0;
                }
            }
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        break;
                    }
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err(IntentError::new(
                        "invalid_input",
                        "Unterminated JSON string",
                    ));
                }
                if let Some(f) = frames.last_mut().filter(|f| f.0 && f.1) {
                    let key: String = serde_json::from_str(&input[start..=i])?;
                    require(
                        f.2.insert(key.clone()),
                        &format!("Duplicate JSON key: {key}"),
                        "invalid_input",
                    )?;
                    f.1 = false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(serde_json::from_str(input)?)
}
pub fn read_json(path: &Path) -> Result<Value> {
    parse_json(&fs::read_to_string(path)?)
}
pub fn write_json(path: &Path, value: &Value) -> Result<()> {
    let path = resolve(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| IntentError::new("invalid_input", "Output has no parent"))?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".intent-{}", unique_id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(pretty(value).as_bytes())?;
        fs::rename(&temporary, &path)?;
        Ok(())
    })();
    if temporary.exists() {
        let _ = fs::remove_file(temporary);
    }
    result
}
pub fn resolve(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    if let Ok(value) = fs::canonicalize(&absolute) {
        return Ok(value);
    }
    enum Step {
        Part(std::ffi::OsString),
        Finish(PathBuf),
    }
    let mut pending: std::collections::VecDeque<_> = absolute
        .components()
        .map(|c| Step::Part(c.as_os_str().to_owned()))
        .collect();
    let mut resolved = PathBuf::new();
    let mut active = BTreeSet::new();
    while let Some(step) = pending.pop_front() {
        let part = match step {
            Step::Part(part) => part,
            Step::Finish(path) => {
                active.remove(&path);
                continue;
            }
        };
        match Path::new(&part).components().next() {
            Some(Component::RootDir) | Some(Component::Prefix(_)) => resolved.push(&part),
            Some(Component::CurDir) | None => {}
            Some(Component::ParentDir) => {
                resolved.pop();
            }
            Some(Component::Normal(_)) => {
                let candidate = resolved.join(&part);
                match fs::read_link(&candidate) {
                    Ok(target) => {
                        require(
                            active.insert(candidate.clone()),
                            &format!("Symlink cycle at {}", candidate.display()),
                            "invalid_input",
                        )?;
                        pending.push_front(Step::Finish(candidate));
                        if target.is_absolute() {
                            resolved.clear();
                        }
                        for component in target.components().rev() {
                            pending.push_front(Step::Part(component.as_os_str().to_owned()));
                        }
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::InvalidInput
                                | std::io::ErrorKind::NotFound
                                | std::io::ErrorKind::NotADirectory
                        ) =>
                    {
                        resolved = candidate
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }
    Ok(resolved)
}
pub fn root_path() -> Result<PathBuf> {
    if let Some(root) = std::env::var_os("INTENT_HOME") {
        return resolve(Path::new(&root));
    }
    if let Ok(executable) = std::env::current_exe() {
        for root in executable.ancestors().skip(1) {
            if root.join("allium-tools.lock.json").is_file() {
                return Ok(root.to_path_buf());
            }
        }
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf())
}
static NEXT: AtomicU64 = AtomicU64::new(0);
pub fn unique_id() -> String {
    let mut bytes = [0u8; 16];
    if fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok()
    {
        return bytes.iter().map(|b| format!("{b:02x}")).collect();
    }
    sha256(
        format!(
            "{}:{}:{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
        .as_bytes(),
    )[..32]
        .into()
}
pub struct TempDir {
    path: PathBuf,
}
impl TempDir {
    pub fn new(prefix: &str) -> Result<Self> {
        let path = resolve(&std::env::temp_dir())?.join(format!("{prefix}{}", unique_id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self { path })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
pub fn files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    if !root.is_dir() {
        return Ok(out);
    }
    for item in fs::read_dir(root)? {
        let item = item?;
        let kind = item.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            out.extend(files(&item.path())?);
        } else if kind.is_file() {
            out.push(item.path());
        }
    }
    out.sort();
    Ok(out)
}
pub fn timestamp() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    timestamp_duration(d)
}
pub(crate) fn timestamp_duration(d: std::time::Duration) -> String {
    let seconds = d.as_secs() as i64;
    let z = seconds / 86400 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}+00:00",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60,
        d.subsec_micros()
    )
}
pub fn byte_value(bytes: &[u8]) -> Value {
    json!({"__intent_bytes__":STANDARD.encode(bytes)})
}
pub fn value_bytes(value: &Value) -> Result<Vec<u8>> {
    if let Some(s) = value.as_str() {
        return Ok(s.as_bytes().to_vec());
    }
    if value.is_null() {
        return Ok(Vec::new());
    }
    let encoded = value["__intent_bytes__"]
        .as_str()
        .ok_or_else(|| IntentError::new("invalid_input", "Expected transport bytes"))?;
    STANDARD
        .decode(encoded)
        .map_err(|e| IntentError::new("invalid_input", e.to_string()))
}
thread_local! {static CALLBACKS:RefCell<BTreeSet<String>>=RefCell::new(BTreeSet::new());}
pub fn set_callbacks(names: &Value) {
    CALLBACKS.with(|c| {
        *c.borrow_mut() = a(names)
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    });
}
pub fn callback(name: &str, args: Value, kwargs: Value) -> Option<Result<Value>> {
    if !CALLBACKS.with(|c| c.borrow().contains(name)) {
        return None;
    }
    Some((|| {
        let id = unique_id();
        let frame = json!({"callback":name,"id":id,"args":args,"kwargs":kwargs});
        println!("{}", canonical(&frame));
        std::io::stdout().flush()?;
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        let response = parse_json(&line)?;
        require(
            response["callback_result"] == id,
            "Mismatched test callback",
            "invalid_callback",
        )?;
        if response["ok"] == true {
            return Ok(response["result"].clone());
        }
        if response["error"]["type"] == "IntentError" {
            return Err(IntentError {
                detail: json!({"code":response["error"]["code"],"message":response["error"]["message"],"source":response["error"]["source"]}),
            });
        }
        Err(IntentError::new(
            if response["error"]["type"] == "TimeoutExpired" {
                "process_timeout"
            } else {
                "invalid_callback"
            },
            s(&response["error"]["message"]),
        ))
    })())
}
#[derive(Debug)]
pub struct ProcessResult {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    pub stdout_bytes: Vec<u8>,
    pub stderr_bytes: Vec<u8>,
}
impl ProcessResult {
    pub fn from_value(value: &Value) -> Result<Self> {
        let out = value_bytes(&value["stdout"])?;
        let err = value_bytes(&value["stderr"])?;
        Ok(Self {
            status: value["returncode"].as_i64().unwrap_or(-1) as i32,
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
            stdout_bytes: out,
            stderr_bytes: err,
        })
    }
    pub fn value(&self, command: &[String], binary: bool) -> Value {
        json!({"args":command,"returncode":self.status,"stdout":if binary {byte_value(&self.stdout_bytes)} else {json!(self.stdout)},"stderr":if binary {byte_value(&self.stderr_bytes)} else {json!(self.stderr)}})
    }
}
pub fn run(
    command: &[String],
    cwd: Option<&Path>,
    input: Option<&[u8]>,
    timeout: u64,
) -> Result<ProcessResult> {
    run_env(command, cwd, input, timeout, &BTreeMap::new())
}
pub fn run_env(
    command: &[String],
    cwd: Option<&Path>,
    input: Option<&[u8]>,
    timeout: u64,
    env: &BTreeMap<String, String>,
) -> Result<ProcessResult> {
    require(!command.is_empty(), "Empty command", "invalid_input")?;
    if let Some(result) = callback(
        "subprocess.run",
        json!([command]),
        json!({"cwd":cwd.map(|p|p.to_string_lossy()),"input":input.map(byte_value),"capture_output":true,"timeout":timeout}),
    ) {
        return ProcessResult::from_value(&result?);
    }
    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..])
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let start = Instant::now();
    let deadline = Duration::from_secs(timeout);
    let mut child = cmd.spawn()?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    enum Pipe {
        Out(std::io::Result<Vec<u8>>),
        Err(std::io::Result<Vec<u8>>),
        Input,
    }
    let (send, receive) = std::sync::mpsc::channel();
    let out = send.clone();
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let r = stdout.read_to_end(&mut b).map(|_| b);
        let _ = out.send(Pipe::Out(r));
    });
    let err = send.clone();
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let r = stderr.read_to_end(&mut b).map(|_| b);
        let _ = err.send(Pipe::Err(r));
    });
    let mut stdin = child.stdin.take().unwrap();
    let bytes = input.unwrap_or(&[]).to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
        drop(stdin);
        let _ = send.send(Pipe::Input);
    });
    let mut status = None;
    let mut output = None;
    let mut errors = None;
    let mut input_done = false;
    let outcome = (|| -> Result<ProcessResult> {
        loop {
            while let Ok(event) = receive.try_recv() {
                match event {
                    Pipe::Out(value) => output = Some(value?),
                    Pipe::Err(value) => errors = Some(value?),
                    Pipe::Input => input_done = true,
                }
            }
            if status.is_none() {
                status = child.try_wait()?;
            }
            if status.is_some() && output.is_some() && errors.is_some() && input_done {
                let stdout_bytes = output.take().unwrap();
                let stderr_bytes = errors.take().unwrap();
                return Ok(ProcessResult {
                    status: status.unwrap().code().unwrap_or(-1),
                    stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
                    stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
                    stdout_bytes,
                    stderr_bytes,
                });
            }
            if start.elapsed() >= deadline {
                return Err(IntentError::new(
                    "process_timeout",
                    format!("Command timed out after {timeout} seconds"),
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    })();
    if outcome.is_err() {
        // Every spawned child owns its process group. Kill inherited pipe holders too,
        // and never join pipe threads after the shared operation deadline expires.
        #[cfg(unix)]
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.kill();
        let cleanup = Instant::now();
        while cleanup.elapsed() < Duration::from_millis(100) {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }
    outcome
}
