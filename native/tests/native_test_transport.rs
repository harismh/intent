//! Executable checks for the documented host-side JSON transport example.
#[allow(dead_code)]
#[path = "../examples/native_test_transport.rs"]
mod transport;
use serde_json::json;
use transport::{respond, Counts};

fn request(ids: &[&str]) -> String {
    json!({"schema":"intent-test-request/1","request_id":"fresh-request",
        "checks":ids.iter().map(|id| json!({"id":id})).collect::<Vec<_>>()})
    .to_string()
}

#[test]
fn native_outcomes_preserve_requested_identity_and_reject_vacuous_success() {
    let reply = respond(
        &request(&["pass", "fail", "empty", "unknown", "load", "panic", "skip"]),
        |id| {
            Ok(match id {
                "pass" => Counts {
                    passed: 3,
                    ..Counts::default()
                },
                "fail" => Counts {
                    passed: 2,
                    failed: 1,
                    ..Counts::default()
                },
                "empty" => Counts::default(),
                "load" => return Err("Native fixture could not load".into()),
                "panic" => {
                    assert_eq!(1, 2, "actual failing assertion");
                    unreachable!()
                }
                "skip" => Counts {
                    skipped: 1,
                    ..Counts::default()
                },
                _ => return Err("Unknown native case".into()),
            })
        },
    )
    .unwrap();
    assert_eq!(reply["request_id"], "fresh-request");
    let rows = reply["results"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r["outcome"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["passed", "failed", "failed", "failed", "failed", "failed", "skipped"]
    );
    assert_eq!(rows[3]["check_id"], "unknown");
    assert!(rows[2]["details"]
        .as_str()
        .unwrap()
        .contains("No native assertions"));
    // Exactly one JSON value; stderr chatter does not belong in this input protocol.
    assert!(respond(
        &format!("framework noise\n{}", request(&["pass"])),
        |_| unreachable!()
    )
    .is_err());
}

#[test]
fn invalid_requests_never_dispatch_tests() {
    for input in [request(&[]), request(&["a", "a"]), "{}".into()] {
        assert!(respond(&input, |_| panic!(
            "invalid request dispatched a native test"
        ))
        .is_err());
    }
}

#[test]
fn actual_failing_reporter_keeps_subprocess_stdout_valid_json() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = manifest.join("target");
    let build = Command::new(env!("CARGO"))
        .args([
            "build",
            "--locked",
            "--offline",
            "--example",
            "native_test_transport",
            "--manifest-path",
        ])
        .arg(manifest.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    for fail in [false, true, false] {
        let mut command = Command::new(target.join("debug/examples/native_test_transport"));
        if fail {
            command.arg("--smoke-failure");
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(request(&["collection.empty", "collection.duplicates"]).as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output.stdout)
            .expect("entire stdout must be one JSON value, including on failure");
        assert_eq!(output.status.code(), Some(if fail { 1 } else { 0 }));
        assert_eq!(value["request_id"], "fresh-request");
        assert_eq!(
            value["results"][0]["outcome"],
            if fail { "failed" } else { "passed" }
        );
        assert_eq!(value["results"][1]["outcome"], "passed");
        if fail {
            assert!(String::from_utf8_lossy(&output.stderr).contains("transport smoke assertion"));
        }
    }
}
