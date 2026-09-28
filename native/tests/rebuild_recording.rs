//! Source: DeterministicRecording and TypedDurableRecords in core.allium.
//! These use Python's real unittest runner as an ordinary project framework;
//! Python is a fixture dependency, never the product runtime or assertion oracle.
mod rebuild_support;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rebuild_support::Fixture;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const PASS: &str = "import unittest\nprint('observed-native-output', flush=True)\nclass NativeCase(unittest.TestCase):\n    def test_positive(self): self.assertEqual(2 + 3, 5)\nif __name__ == '__main__': unittest.main(verbosity=2)\n";
const FAIL: &str = "import unittest\nclass NativeCase(unittest.TestCase):\n    def test_counterexample(self): self.assertEqual(2 + 3, 6)\nif __name__ == '__main__': unittest.main(verbosity=2)\n";

fn initialized(label: &str) -> Fixture {
    let f = Fixture::new(label);
    f.core("init", &json!({"root":f.root}));
    f
}
fn body(f: &Fixture, reference: &Value) -> Vec<u8> {
    let result = f.core("body", &json!({"digest":reference["digest"]}));
    assert_eq!(result["digest"], reference["digest"]);
    assert_eq!(result["byte_length"], reference["byte_length"]);
    assert_eq!(result["encoding"], "base64");
    let raw = STANDARD.decode(result["data"].as_str().unwrap()).unwrap();
    assert_eq!(raw.len() as u64, reference["byte_length"].as_u64().unwrap());
    assert_eq!(
        Sha256::digest(&raw)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        reference["digest"]
    );
    raw
}

#[test]
fn native_unittest_success_captures_actual_command_inputs_counts_and_exact_output() {
    let f = initialized("run");
    let request = f.command_request("native-pass", PASS);
    let result = f.core("run", &request);
    let record = &result["record"];
    assert_eq!(result["schema"], "intent-core-result/1");
    assert_eq!(record["kind"], "test_observation");
    assert_eq!(record["category"], "observed");
    assert_eq!(record["data"]["argv"], request["argv"]);
    assert_eq!(
        record["data"]["cwd"],
        json!(std::fs::canonicalize(&f.root).unwrap())
    );
    assert_eq!(record["data"]["timeout_ms"], 10000);
    assert_eq!(record["data"]["adapter"], "unittest");
    assert!(
        record["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|input| input["kind"] == "tool"
                && !input["digest"].as_str().unwrap_or("").is_empty()),
        "The executed tool identity is a mandatory captured input"
    );
    assert_eq!(record["data"]["exit_code"], 0);
    assert_eq!(record["data"]["outcome"], "succeeded");
    assert_eq!(
        record["data"]["tests"],
        json!({"passed":1,"failed":0,"skipped":0,"total":1})
    );
    assert_eq!(record["data"]["cessation"], "proven");
    assert!(!record["data"]["started_at"].as_str().unwrap().is_empty());
    assert!(!record["data"]["ended_at"].as_str().unwrap().is_empty());
    let captured = record["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "native-pass")
        .unwrap();
    assert_eq!(
        captured["digest"],
        Sha256::digest(PASS.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    assert_eq!(
        body(&f, &record["data"]["stdout"]),
        b"observed-native-output\n"
    );
    let stderr = body(&f, &record["data"]["stderr"]);
    assert!(String::from_utf8_lossy(&stderr).contains("Ran 1 test"));
    // A second public process obtains the same immutable bytes; no in-memory replay shortcut.
    assert_eq!(body(&f, &record["data"]["stderr"]), stderr);
}

#[test]
fn native_failures_zero_tests_skips_and_malformed_summaries_do_not_become_success() {
    let f = initialized("runner-negatives");
    for (name, source, expected) in [
        ("failure", FAIL, "failed"),
        (
            "zero",
            "import unittest\nif __name__ == '__main__': unittest.main(exit=False)\n",
            "no_tests",
        ),
        (
            "malformed",
            "print('process exited normally without any runner summary')\n",
            "malformed",
        ),
    ] {
        let record = f.core("run", &f.command_request(name, source))["record"].clone();
        assert_eq!(record["data"]["outcome"], expected, "{name}");
        if name == "failure" {
            assert_ne!(record["data"]["exit_code"], 0);
            assert_eq!(record["data"]["tests"]["failed"], 1);
        }
        if name == "zero" {
            assert_eq!(record["data"]["exit_code"], 0);
            assert_eq!(record["data"]["tests"]["total"], 0);
        }
    }
    let skipped = "import unittest\nclass Case(unittest.TestCase):\n    @unittest.skip('required behavior deliberately not executed')\n    def test_required(self): pass\nif __name__ == '__main__': unittest.main()\n";
    let record = f.core("run", &f.command_request("skipped", skipped))["record"].clone();
    assert_ne!(record["data"]["outcome"], "succeeded");
    assert_eq!(record["data"]["tests"]["skipped"], 1);
}

#[test]
fn configurable_process_timeout_keeps_partial_evidence_and_cannot_relabel_history() {
    let f = initialized("timeout");
    // This waits inside the owned subprocess to test cancellation, not to position a domain clock.
    let source = "import time, unittest\nprint('started-before-timeout', flush=True)\nclass Case(unittest.TestCase):\n    def test_slow(self): time.sleep(2.0)\nif __name__ == '__main__': unittest.main()\n";
    let mut request = f.command_request("bounded", source);
    request["timeout_ms"] = json!(1000);
    let timed_out = f.core("run", &request)["record"].clone();
    assert_eq!(timed_out["data"]["outcome"], "timed_out");
    assert_eq!(timed_out["data"]["timeout_ms"], 1000);
    assert_eq!(
        body(&f, &timed_out["data"]["stdout"]),
        b"started-before-timeout\n"
    );
    assert_eq!(timed_out["data"]["cessation"], "proven");
    request["id"] = json!("larger-limit");
    request["timeout_ms"] = json!(5000);
    let completed = f.core("run", &request)["record"].clone();
    assert_eq!(completed["data"]["outcome"], "succeeded");
    assert_ne!(completed["revision"], timed_out["revision"]);
    assert_eq!(
        body(&f, &timed_out["data"]["stdout"]),
        b"started-before-timeout\n"
    );
    let mut zero_limit = request;
    zero_limit["id"] = json!("invalid-limit");
    zero_limit["timeout_ms"] = json!(0);
    f.reject("run", &zero_limit);
}

#[test]
fn execution_facts_cannot_be_submitted_as_judgment_or_forged_input_digest() {
    let f = initialized("forgery");
    let success = f.core("run", &f.command_request("control", PASS));
    assert_eq!(success["record"]["data"]["outcome"], "succeeded");
    for kind in ["test_observation", "phase_result", "adoption"] {
        f.reject("record", &json!({"id":format!("forged-{kind}"),"kind":kind,
            "subject":"billing.issue","target":"python","inputs":[],"evidence":[],"limits":[],
            "data":{"outcome":"succeeded","exit_code":0,"tests":{"passed":50,"failed":0,"skipped":0,"total":50}}}));
    }
    let mut forged = f.command_request("forged-dependency", PASS);
    forged["inputs"][0]["digest"] = json!("0".repeat(64));
    f.reject("run", &forged);
    let marker = f.root.join("forged-command-launched");
    let source = format!(
        "from pathlib import Path\nPath({:?}).write_text('launched')\n",
        marker.to_str().unwrap()
    );
    let mut spoofed = f.command_request("forged-exit", &source);
    spoofed["exit_code"] = json!(0);
    spoofed["outcome"] = json!("succeeded");
    f.reject("run", &spoofed);
    assert!(
        !marker.exists(),
        "Rejected caller-claimed execution facts must not launch a command"
    );
    for malformed in [
        json!([]),
        json!("scalar"),
        json!({"id":"unknown-variant","kind":"imaginary"}),
    ] {
        f.reject("record", &malformed);
    }
}

#[test]
fn exit_status_command_success_keeps_counts_unknown_and_spawn_failure_distinct() {
    let f = initialized("command-boundary");
    let request = json!({"id":"ordinary-command","subject":"experiment","argv":["python3","-c","print('real command')"],
        "cwd":f.root,"timeout_ms":5000,"adapter":"exit_status","inputs":[]});
    let record = f.core("run", &request)["record"].clone();
    assert_eq!(record["data"]["outcome"], "succeeded");
    assert!(
        record["data"]["tests"].is_null(),
        "Unknown counts must not become zero or invented passing cases"
    );
    let mut missing = request;
    missing["id"] = json!("missing-command");
    missing["argv"] = json!([f.root.join("does-not-exist")]);
    let failed = f.core("run", &missing)["record"].clone();
    assert_eq!(failed["data"]["outcome"], "spawn_failed");
    assert!(failed["data"]["exit_code"].is_null());
}

#[test]
fn interrupt_retains_cancelled_observation_and_stops_owned_process() {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    for signal in [libc::SIGINT, libc::SIGTERM] {
        let f = initialized("interrupt");
        let request = f.command_request("interrupt", "import time\nfrom pathlib import Path\nprint('before-interrupt', flush=True)\nPath('ready').write_text('ready')\ntime.sleep(30)\nPath('must-not-exist').write_text('late')\n");
        let input = f.json("request.json", &request);
        let invocation: &[&str] = if signal == libc::SIGINT {
            &["advanced", "core", "run", "--store"]
        } else {
            &["advanced", "core", "--operation", "run", "--store"]
        };
        let mut child = Command::new(env!("CARGO_BIN_EXE_intent"))
            .args(invocation)
            .arg(&f.store)
            .arg("--input")
            .arg(input)
            .env("INTENT_HOME", Fixture::home())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while !f.root.join("ready").exists() && Instant::now() < until {
            assert!(
                child.try_wait().unwrap().is_none(),
                "runner exited before ready"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(f.root.join("ready").exists());
        assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
        let until = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
            panic!("interrupt did not finish");
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(128 + signal));
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let data = &result["record"]["data"];
        assert_eq!(data["outcome"], "cancelled");
        assert_eq!(data["cessation"], "proven");
        assert_eq!(body(&f, &data["stdout"]), b"before-interrupt\n");
        assert!(!f.root.join("must-not-exist").exists());
        let progress = String::from_utf8_lossy(&output.stderr);
        assert!(progress.contains("Running native target"));
        assert!(progress.contains("Stopping owned target"));
    }
}
