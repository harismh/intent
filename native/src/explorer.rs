//! Local, read-only navigation over the current workspace context graph.
//! The only effect is an explicit user click that opens a declared workspace file.
use crate::{
    context_graph,
    util::{a, resolve, s},
    workspace, IntentError, Result,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const HELP: &str = r#"Explore the current Allium intent graph in a local browser.

Usage: intent explore [--root DIR] [--port PORT] [--no-open]
                      [--editor PROGRAM] [--editor-arg ARG ...]

The explorer binds only to 127.0.0.1. Click a declared spec or target file to
open it with the operating system's default app. To choose an IDE and preserve
line numbers, for example:
  intent explore --editor code --editor-arg=--goto \
    --editor-arg='{file}:{line}'

Use --no-open to start the server without launching a browser.
Without --root, use the nearest configured Intent workspace.
"#;

#[derive(Default)]
struct Options {
    root: Option<PathBuf>,
    port: u16,
    no_open: bool,
    editor: Option<String>,
    editor_args: Vec<String>,
}

fn invalid(message: impl Into<String>) -> IntentError {
    IntentError::new("invalid_input", message)
}

fn options(argv: &[String]) -> Result<Options> {
    let mut parsed = Options::default();
    let mut index = 0;
    while index < argv.len() {
        let (key, inline) = argv[index]
            .split_once('=')
            .map_or((argv[index].as_str(), None), |(key, value)| {
                (key, Some(value))
            });
        match key {
            "--no-open" if inline.is_none() => parsed.no_open = true,
            "--root" | "--port" | "--editor" | "--editor-arg" => {
                let value = if let Some(value) = inline {
                    value.to_string()
                } else {
                    index += 1;
                    argv.get(index)
                        .cloned()
                        .ok_or_else(|| invalid(format!("Missing value for {key}")))?
                };
                if value.is_empty() {
                    return Err(invalid(format!("Empty value for {key}")));
                }
                match key {
                    "--root" => parsed.root = Some(PathBuf::from(value)),
                    "--port" => {
                        parsed.port = value
                            .parse()
                            .map_err(|_| invalid("--port must be between 0 and 65535"))?
                    }
                    "--editor" => parsed.editor = Some(value),
                    _ => parsed.editor_args.push(value),
                }
            }
            _ => return Err(invalid(format!("Unknown explore option: {}", argv[index]))),
        }
        index += 1;
    }
    if parsed.editor.is_none() && !parsed.editor_args.is_empty() {
        return Err(invalid("--editor-arg requires --editor"));
    }
    Ok(parsed)
}

fn root_relative(root: &Path, base: &Path, name: &str) -> Result<String> {
    let candidate = resolve(&base.join(name))?;
    if !candidate.starts_with(root) {
        return Err(invalid("Graph file leaves the workspace"));
    }
    let relative = candidate
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    workspace::relative(root, &relative, false)?;
    Ok(relative)
}

fn excerpt(root: &Path, file: &str, start: u64, end: u64) -> String {
    let Ok(path) = workspace::relative(root, file, true) else {
        return String::new();
    };
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let (start, end) = (start as usize, (end as usize).min(bytes.len()));
    if start >= end || end > bytes.len() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&bytes[start..end]);
    text.chars().take(1800).collect()
}

/// Project existing graph edges and reviewed target metadata into a small navigation view.
/// This does not infer test coverage or implementation semantics from filenames.
pub fn snapshot(root: &Path) -> Result<(Value, BTreeSet<String>)> {
    let root = resolve(root)?;
    let (workspace, _module, linked, targets) = workspace::load(&root, None, None, None)?;
    let graph =
        context_graph::build_with_workspace(&linked, &targets, None, Some((&workspace, &root)))?;
    context_graph::validate(&graph)?;
    let support_assessment = a(&graph["nodes"])
        .iter()
        .find(|n| n["kind"] == "support_assessment")
        .map(|n| n["data"].clone())
        .unwrap_or(Value::Null);
    let nodes: BTreeMap<&str, &Value> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let definitions: BTreeMap<&str, &str> = nodes
        .iter()
        .filter(|(_, node)| node["kind"] == "definition")
        .map(|(id, node)| (*id, s(&node["data"]["intent_id"])))
        .collect();
    let mut sources: BTreeMap<&str, &Value> = BTreeMap::new();
    let mut bindings: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    let mut assessments: BTreeMap<(&str, &str), &Value> = BTreeMap::new();
    let mut relations = Vec::new();
    for edge in a(&graph["edges"]) {
        let (from, to, relation) = (s(&edge["from"]), s(&edge["to"]), s(&edge["relation"]));
        match relation {
            "authored-at" if definitions.contains_key(from) => {
                if let Some(source) = nodes.get(to) {
                    sources.insert(from, &source["data"]);
                }
            }
            "implements" if definitions.contains_key(to) => {
                if let Some(binding) = nodes.get(from) {
                    bindings.entry(to).or_default().push(&binding["data"]);
                }
            }
            "assesses" if definitions.contains_key(to) => {
                if let Some(assessment) = nodes.get(from) {
                    let data = &assessment["data"];
                    assessments.insert((definitions[to], s(&data["target_id"])), data);
                }
            }
            _ if context_graph::semantic(relation)
                && definitions.contains_key(from)
                && definitions.contains_key(to) =>
            {
                relations.push(
                    json!({"from":definitions[from],"to":definitions[to],"relation":relation}),
                );
            }
            _ => {}
        }
    }
    relations.sort_by_key(|edge| {
        (
            s(&edge["from"]).to_owned(),
            s(&edge["to"]).to_owned(),
            s(&edge["relation"]).to_owned(),
        )
    });
    relations.dedup();

    let manifest = s(&workspace["manifest"]);
    let manifest_base = if manifest.is_empty() {
        root.clone()
    } else {
        root.join(manifest)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| root.clone())
    };
    let mut allowed = BTreeSet::new();
    let mut target_views = BTreeMap::new();
    for target in a(&targets) {
        let mut files = Vec::new();
        for artifact in a(&target["artifacts"]) {
            let raw = s(artifact);
            let path = root_relative(&root, &manifest_base, raw)?;
            let exists = workspace::relative(&root, &path, false)?.is_file();
            if exists {
                allowed.insert(path.clone());
            }
            let runner = a(&target["command"]).iter().any(|arg| s(arg) == raw);
            files.push(json!({"path":path,"exists":exists,"role":if runner {"runner entry"} else {"declared artifact"}}));
        }
        target_views.insert(
            s(&target["id"]).to_owned(),
            json!({
                "id":target["id"], "command":target["command"], "files":files,
                "missing_artifacts":target["missing_artifacts"]
            }),
        );
    }
    let mut specs = Vec::new();
    for (definition_id, intent_id) in &definitions {
        let definition = &nodes[definition_id]["data"];
        let source = sources
            .get(definition_id)
            .ok_or_else(|| invalid("Graph definition has no source anchor"))?;
        let location = &source["location"];
        let file = root_relative(&root, &root, s(&location["file"]))?;
        if workspace::relative(&root, &file, false)?.is_file() {
            allowed.insert(file.clone());
        }
        let line = location["line"].as_u64().unwrap_or(1);
        let mut attached = Vec::new();
        for binding in bindings.get(definition_id).into_iter().flatten() {
            let target_id = s(&binding["target_id"]);
            let links = a(&binding["artifact_links"]);
            let mut location = |link: &Value| -> Result<Value> {
                let path = root_relative(&root, &manifest_base, s(&link["path"]))?;
                let exists = workspace::relative(&root, &path, false)?.is_file();
                if exists {
                    allowed.insert(path.clone());
                }
                Ok(json!({"path":path,"line":link["line"],"exists":exists}))
            };
            let implementation_links = links
                .iter()
                .filter(|link| link["role"] == "implementation")
                .map(&mut location)
                .collect::<Result<Vec<_>>>()?;
            let mut checks = Vec::new();
            for check in a(&targets)
                .iter()
                .filter(|target| target["id"] == target_id)
                .flat_map(|target| a(&target["checks"]).iter())
                .filter(|check| check["intent_id"] == *intent_id)
            {
                let test_links = links
                    .iter()
                    .filter(|link| link["role"] == "test" && link["check_id"] == check["id"])
                    .map(&mut location)
                    .collect::<Result<Vec<_>>>()?;
                checks.push(json!({"id":check["id"],"covers":check["covers"],
                    "cases":check.get("cases").cloned().unwrap_or(Value::Null),"links":test_links}));
            }
            let assessment = assessments.get(&(*intent_id, target_id));
            attached.push(
                json!({"target_id":target_id,"symbol":binding["symbol"],"implementation_links":implementation_links,"checks":checks,
                "evidence":assessment.map(|a| &a["evidence"]).unwrap_or(&Value::Null),
                "freshness":assessment.map(|a| &a["freshness"]).unwrap_or(&Value::Null),
                "support":a(&support_assessment["rows"]).iter().filter(|r|r["reference"]["subject"] == *intent_id && r["target"] == target_id).collect::<Vec<_>>()}),
            );
        }
        attached.sort_by_key(|item| s(&item["target_id"]).to_owned());
        specs.push(json!({
            "id":intent_id,"name":source["name"],"kind":definition["body"]["kind"],
            "meaning":definition["body"]["meaning"],"questions":definition["body"]["questions"],
            "source":{"path":file,"line":line,"column":location["column"]},
            "excerpt":excerpt(&root, &file, location["byte_start"].as_u64().unwrap_or(0), location["byte_end"].as_u64().unwrap_or(0)),
            "bindings":attached
        }));
    }
    specs.sort_by_key(|item| s(&item["id"]).to_owned());
    let mut targets: Vec<_> = target_views.into_values().collect();
    targets.sort_by_key(|item| s(&item["id"]).to_owned());
    Ok((
        json!({"schema":"intent-explorer/1","project":workspace["namespace"],
        "fingerprint":graph["fingerprint"],"assessment":support_assessment,"specs":specs,"relations":relations,"targets":targets,
        "note":"Code and test locations are explicit manifest declarations. Other files are declared only at target scope."}),
        allowed,
    ))
}

fn token() -> Result<String> {
    let mut bytes = [0u8; 24];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

struct State {
    root: PathBuf,
    model: Value,
    allowed: BTreeSet<String>,
    token: String,
    url: String,
    editor: Option<String>,
    editor_args: Vec<String>,
}

fn launch(program: &str, args: &[String]) -> Result<()> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| invalid(format!("Could not launch {program}: {error}")))
}

fn open_file(state: &State, path: &str, line: u64) -> Result<()> {
    if !state.allowed.contains(path) {
        return Err(invalid(
            "File is not a declared graph source or target artifact",
        ));
    }
    let file = workspace::relative(&state.root, path, true)?;
    if !file.is_file() {
        return Err(invalid("File is no longer available"));
    }
    let file = file.to_string_lossy().to_string();
    if let Some(editor) = &state.editor {
        let mut used_file = false;
        let mut args = Vec::new();
        for template in &state.editor_args {
            if template.contains("{file}") {
                used_file = true;
            }
            args.push(
                template
                    .replace("{file}", &file)
                    .replace("{line}", &line.to_string()),
            );
        }
        if !used_file {
            args.push(file);
        }
        launch(editor, &args)
    } else if cfg!(target_os = "macos") {
        launch("open", &[file])
    } else if cfg!(target_os = "linux") {
        launch("xdg-open", &[file])
    } else {
        Err(invalid("Set --editor PROGRAM on this platform"))
    }
}

fn response(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

fn header_end(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|at| at + 4)
}

fn handle(mut stream: TcpStream, state: &State) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(end) = header_end(&data) {
            break end;
        }
        if data.len() > 16384 {
            return response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain",
                b"Header too large",
            );
        }
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Ok(());
        }
        data.extend_from_slice(&chunk[..count]);
    };
    let header = match std::str::from_utf8(&data[..end]) {
        Ok(value) => value,
        Err(_) => {
            return response(
                &mut stream,
                "400 Bad Request",
                "text/plain",
                b"Invalid headers",
            )
        }
    };
    let mut lines = header.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split(' ');
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let headers: BTreeMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let host = state.url.trim_start_matches("http://");
    if headers.get("host").is_none_or(|value| value != host) {
        return response(&mut stream, "403 Forbidden", "text/plain", b"Invalid host");
    }
    match (method, path) {
        ("GET", "/") => response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            include_bytes!("explorer/index.html"),
        ),
        ("GET", "/app.css") => response(
            &mut stream,
            "200 OK",
            "text/css; charset=utf-8",
            include_bytes!("explorer/app.css"),
        ),
        ("GET", "/app.js") => response(
            &mut stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            include_bytes!("explorer/app.js"),
        ),
        ("GET", "/data") => {
            let body =
                serde_json::to_vec(&json!({"model":state.model,"token":state.token})).unwrap();
            response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                &body,
            )
        }
        ("POST", "/open") => {
            if headers.get("origin") != Some(&state.url)
                || headers
                    .get("content-type")
                    .is_none_or(|kind| !kind.starts_with("application/json"))
            {
                return response(
                    &mut stream,
                    "403 Forbidden",
                    "application/json",
                    br#"{"error":"Invalid origin or content type"}"#,
                );
            }
            let length = headers
                .get("content-length")
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);
            if length == 0 || length > 4096 {
                return response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    br#"{"error":"Invalid body length"}"#,
                );
            }
            while data.len() - end < length {
                let count = stream.read(&mut chunk)?;
                if count == 0 {
                    break;
                }
                data.extend_from_slice(&chunk[..count]);
            }
            let body: Value = serde_json::from_slice(data.get(end..end + length).unwrap_or(&[]))
                .unwrap_or(Value::Null);
            if body["token"] != state.token {
                return response(
                    &mut stream,
                    "403 Forbidden",
                    "application/json",
                    br#"{"error":"Invalid token"}"#,
                );
            }
            let path = s(&body["path"]);
            let line = body["line"]
                .as_u64()
                .filter(|line| (1..=1_000_000).contains(line))
                .unwrap_or(1);
            match open_file(state, path, line) {
                Ok(()) => response(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    br#"{"opened":true}"#,
                ),
                Err(error) => {
                    let body = serde_json::to_vec(&json!({"error":error.to_string()})).unwrap();
                    response(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        _ => response(&mut stream, "404 Not Found", "text/plain", b"Not found"),
    }
}

pub fn run_cli(argv: &[String]) -> i32 {
    if argv.len() == 1 && matches!(argv[0].as_str(), "--help" | "-h") {
        print!("{HELP}");
        return 0;
    }
    let result = (|| -> Result<()> {
        let options = options(argv)?;
        let root = if let Some(explicit) = options.root {
            resolve(&explicit)?
        } else {
            workspace::default_root(Path::new("."))?
        };
        let (model, allowed) = snapshot(&root)?;
        let listener = TcpListener::bind(("127.0.0.1", options.port))?;
        let url = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let state = State {
            root,
            model,
            allowed,
            token: token()?,
            url: url.clone(),
            editor: options.editor,
            editor_args: options.editor_args,
        };
        println!("Explorer ready: {url}/");
        std::io::stdout().flush()?;
        if !options.no_open {
            let opener = if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            if let Err(error) = launch(opener, &[format!("{url}/")]) {
                eprintln!("{error}");
            }
        }
        for client in listener.incoming() {
            match client {
                Ok(stream) => {
                    if let Err(error) = handle(stream, &state) {
                        eprintln!("Explorer request: {error}");
                    }
                }
                Err(error) => eprintln!("Explorer connection: {error}"),
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&json!({"error":error.detail})).unwrap()
            );
            2
        }
    }
}
