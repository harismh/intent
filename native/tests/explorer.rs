//! The browser explorer presents graph relations and opens only declared local files.
use intent_harness::{context_graph, explorer, verification, workspace};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn billing() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("examples/billing")
}

fn temp(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "intent-explorer-{label}-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn request(
    port: u16,
    method: &str,
    route: &str,
    body: Option<&Value>,
    origin: Option<&str>,
) -> (u16, Vec<u8>) {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let encoded = body
        .map(serde_json::to_vec)
        .transpose()
        .unwrap()
        .unwrap_or_default();
    let mut head =
        format!("{method} {route} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(origin) = origin {
        head.push_str(&format!("Origin: {origin}\r\n"));
    }
    if body.is_some() {
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            encoded.len()
        ));
    }
    head.push_str("\r\n");
    connection.write_all(head.as_bytes()).unwrap();
    connection.write_all(&encoded).unwrap();
    let mut response = Vec::new();
    connection.read_to_end(&mut response).unwrap();
    let end = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap()
        + 4;
    let status = std::str::from_utf8(&response[..end])
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, response[end..].to_vec())
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn projection_follows_existing_source_binding_and_semantic_edges() {
    let (model, allowed) = explorer::snapshot(&billing()).unwrap();
    assert_eq!(model["schema"], "intent-explorer/1");
    assert_eq!(model["targets"].as_array().unwrap().len(), 2);
    let issue = model["specs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == "billing.issue")
        .unwrap();
    assert_eq!(issue["source"]["path"], "specs/billing/invoices.allium");
    assert!(issue["source"]["line"].as_u64().unwrap() > 1);
    assert!(issue["excerpt"]
        .as_str()
        .unwrap()
        .contains("rule IssueInvoice"));
    let bindings = issue["bindings"].as_array().unwrap();
    assert_eq!(bindings.len(), 2);
    assert!(bindings
        .iter()
        .any(|item| item["target_id"] == "python" && item["checks"][0]["id"] == "billing.issue"));
    let python_binding = bindings
        .iter()
        .find(|item| item["target_id"] == "python")
        .unwrap();
    assert_eq!(
        python_binding["implementation_links"][0]["path"],
        "implementations/python/python_app.py"
    );
    assert_eq!(python_binding["implementation_links"][0]["line"], 18);
    assert_eq!(
        python_binding["checks"][0]["links"][0]["path"],
        "implementations/python/python_tests.py"
    );
    assert_eq!(python_binding["checks"][0]["links"][0]["line"], 29);
    let python = model["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == "python")
        .unwrap();
    assert!(python["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|file| file["path"] == "implementations/python/python_app.py"));
    assert!(python["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(
            |file| file["path"] == "implementations/python/python_tests.py"
                && file["role"] == "runner entry"
        ));
    assert!(allowed.contains("specs/billing/invoices.allium"));
    assert!(allowed.contains("implementations/python/python_tests.py"));
    assert!(model["relations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|edge| edge["from"] == "billing.issue" && edge["relation"] == "depends-on"));

    let (workspace, _, linked, targets) = workspace::load(&billing(), None, None, None).unwrap();
    let graph = context_graph::build_with_workspace(
        &linked,
        &targets,
        None,
        Some((&workspace, &billing())),
    )
    .unwrap();
    context_graph::validate(&graph).unwrap();
    assert!(graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|node| node["kind"] == "binding"
            && node["data"]["intent_id"] == "billing.issue"
            && node["data"]["target_id"] == "python"
            && node["data"]["artifact_links"].as_array().unwrap().len() == 2));
}

#[test]
fn artifact_links_require_declared_files_matching_checks_and_real_lines() {
    let directory = temp("links");
    let original: Value =
        serde_json::from_slice(&fs::read(billing().join("targets.json")).unwrap()).unwrap();
    for target in original["targets"].as_array().unwrap() {
        for artifact in target["artifacts"].as_array().unwrap() {
            let name = artifact.as_str().unwrap();
            let destination = directory.join(name);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::copy(billing().join(name), destination).unwrap();
        }
    }
    let (_, _, linked, _) = workspace::load(&billing(), None, None, None).unwrap();
    let manifest = directory.join("targets.json");
    fs::write(&manifest, serde_json::to_vec(&original).unwrap()).unwrap();
    verification::load_manifest(&manifest, &linked).unwrap();
    let test_lines = fs::read_to_string(directory.join("implementations/python/python_tests.py"))
        .unwrap()
        .lines()
        .count() as u64;
    for (key, value) in [
        ("path", json!("../outside.py")),
        ("check_id", json!("another.check")),
        ("line", json!(test_lines + 1)),
    ] {
        let mut changed = original.clone();
        changed["targets"][0]["artifact_links"][11][key] = value;
        fs::write(&manifest, serde_json::to_vec(&changed).unwrap()).unwrap();
        assert!(
            verification::load_manifest(&manifest, &linked).is_err(),
            "{key} must be rejected"
        );
    }
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn localhost_server_opens_only_declared_paths_after_a_same_origin_click() {
    let directory = temp("click");
    let marker = directory.join("opened.txt");
    let editor = directory.join("editor.sh");
    fs::write(
        &editor,
        format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", marker.display()),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args([
            "explore",
            "--root",
            billing().to_str().unwrap(),
            "--no-open",
            "--editor",
            editor.to_str().unwrap(),
            "--editor-arg={file}:{line}",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let server = Server(child);
    let url = line
        .trim()
        .strip_prefix("Explorer ready: ")
        .expect("server URL")
        .trim_end_matches('/');
    let port: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
    let (status, html) = request(port, "GET", "/", None, None);
    assert_eq!(status, 200);
    assert!(std::str::from_utf8(&html)
        .unwrap()
        .contains("Intent graph explorer"));
    let (status, data) = request(port, "GET", "/data", None, None);
    assert_eq!(status, 200);
    let data: Value = serde_json::from_slice(&data).unwrap();
    let token = data["token"].as_str().unwrap();
    assert_eq!(data["model"]["schema"], "intent-explorer/1");
    let spec = json!({"token":token,"path":"specs/billing/invoices.allium","line":15});
    let (status, _) = request(port, "POST", "/open", Some(&spec), Some(url));
    assert_eq!(status, 200);
    for _ in 0..30 {
        if marker.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(
        fs::read_to_string(&marker).unwrap(),
        format!(
            "{}:15",
            billing().join("specs/billing/invoices.allium").display()
        )
    );
    let code = json!({"token":token,"path":"implementations/python/python_app.py","line":18});
    assert_eq!(
        request(port, "POST", "/open", Some(&code), Some(url)).0,
        200
    );
    let expected = format!(
        "{}:18",
        billing()
            .join("implementations/python/python_app.py")
            .display()
    );
    for _ in 0..30 {
        if fs::read_to_string(&marker).ok().as_deref() == Some(expected.as_str()) {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(fs::read_to_string(&marker).unwrap(), expected);
    let test = json!({"token":token,"path":"implementations/python/python_tests.py","line":1});
    assert_eq!(
        request(port, "POST", "/open", Some(&test), Some(url)).0,
        200
    );
    let outside = json!({"token":token,"path":"../../.ssh/id_rsa","line":1});
    assert_eq!(
        request(port, "POST", "/open", Some(&outside), Some(url)).0,
        400
    );
    assert_eq!(
        request(
            port,
            "POST",
            "/open",
            Some(&spec),
            Some("http://evil.invalid")
        )
        .0,
        403
    );
    assert_eq!(
        request(
            port,
            "POST",
            "/open",
            Some(&json!({"token":"wrong","path":"specs/billing/invoices.allium"})),
            Some(url)
        )
        .0,
        403
    );
    assert_eq!(request(port, "GET", "/open", None, None).0, 404);
    drop(server);
    let _ = fs::remove_dir_all(directory);
}

#[test]
fn omitted_root_finds_the_nearest_workspace_for_explorer() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["explore", "--no-open"])
        .current_dir(billing().join("implementations/python"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let server = Server(child);
    assert!(
        line.starts_with("Explorer ready: http://127.0.0.1:"),
        "{line}"
    );
    drop(server);
}
