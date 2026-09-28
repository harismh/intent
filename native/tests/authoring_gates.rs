//! Reproduce the live Datalevin readiness mismatch without a target-language dependency.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json, Value};
use std::{fs, process::Command};
const SELECTOR: &str = "specs/gate.allium#Contract:Gate";

fn setup(question: bool) -> Fixture {
    let f = Fixture::new(if question { "gate-open" } else { "gate-closed" });
    f.write("specs/gate.allium", &format!("-- allium: 3\ncontract Gate {{\n    @invariant Boundary\n        -- An isolated test boundary used to check workflow gating.\n}}\n{}",
        if question { "open question \"Which rounding policy applies?\"\n" } else { "" }));
    f.write(
        "specs/outside.allium",
        "-- allium: 3\nopen question \"Unrelated delivery policy?\"\n",
    );
    // Sentinel runner must not execute in blocked tests. This is not business evidence.
    f.write("sentinel.sh", "touch unexpectedly-executed\nexit 77\n");
    f.success(
        "setup",
        &[
            "--spec",
            "specs/gate.allium",
            "--target",
            "native",
            "--command",
            "sh",
            "--arg",
            "sentinel.sh",
            "--artifact",
            "sentinel.sh",
            "--adapter",
            "intent_json",
        ],
    );
    f.success(
        "select",
        &[
            "--source",
            SELECTOR,
            "--by",
            "author",
            "--kind",
            "agent",
            "--reason",
            "Synthetic gate regression scope",
        ],
    );
    f.success(
        "tests",
        &[
            "--candidate",
            SELECTOR,
            "--target",
            "native",
            "--test",
            "sentinel.sh",
            "--case",
            "sentinel",
            "--covers",
            "behavior=sentinel",
            "--by",
            "test-author",
            "--kind",
            "agent",
            "--reason",
            "Synthetic reviewed mapping to exercise pre-execution gate",
        ],
    );
    f.success(
        "review",
        &[
            "--candidate",
            SELECTOR,
            "--target",
            "native",
            "--by",
            "reviewer",
            "--kind",
            "agent",
        ],
    );
    f.success(
        "review",
        &[
            "--candidate",
            SELECTOR,
            "--target",
            "native",
            "--by",
            "reviewer",
            "--kind",
            "agent",
            "--verdict",
            "approved",
            "--summary",
            "Synthetic gate fixture only",
            "--expectations",
            "Sentinel detects an unauthorized execution in this test.",
            "--coverage",
            "One synthetic declaration boundary, not business conformance.",
            "--observation",
            "Real shell command writes a sentinel if improperly reached.",
            "--judgment",
            "Open questions remain unresolved; approval cannot unblock source meaning.",
        ],
    );
    f
}

#[test]
fn status_prepare_and_run_share_unresolved_scope_gate_and_explain_its_path() {
    let f = setup(true);
    let status = f.success("status", &[]);
    let entry = &status["details"]["workflow"]["entries"][0];
    assert_eq!(entry["gates"]["implementation"], "blocked");
    assert!(entry["next_command"].is_null());
    let expected = &entry["implementation_check"];
    assert!(expected["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["source"]["file"] == "specs/gate.allium"
            && d["questions"].to_string().contains("Which rounding policy")
            && !d["dependency_path"].as_array().unwrap().is_empty()));
    assert!(expected["scope_context"]["unloaded_sources"]
        .as_array()
        .unwrap()
        .contains(&json!("specs/outside.allium")));
    for (action, args, key) in [
        (
            "run",
            vec!["--candidate", SELECTOR, "--target", "native"],
            "gate",
        ),
        (
            "prepare",
            vec![
                "--goal",
                "Implement boundary",
                "--phase",
                "implementation",
                "--focus",
                SELECTOR,
                "--target",
                "native",
            ],
            "request",
        ),
    ] {
        let output = f.author(action, &args, true);
        assert_eq!(output.status.code(), Some(1));
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            &value["details"][key], expected,
            "{action} gate diverged from status"
        );
        let readable = f.author(action, &args, false);
        let text = String::from_utf8_lossy(&readable.stdout);
        assert!(
            text.contains("Which rounding policy") && text.contains("specs/gate.allium:"),
            "{text}"
        );
    }
    let detailed = f.author("status", &["--verbose"], false);
    assert!(String::from_utf8_lossy(&detailed.stdout).contains("Scope:"));
    assert!(!f.root.join("unexpectedly-executed").exists());
    let human = f.author("status", &[], false);
    assert!(String::from_utf8_lossy(&human.stdout).contains("Which rounding policy"));
    // Preparing meaning work is still allowed; no source question was silently removed.
    let handoff = f.success(
        "prepare",
        &[
            "--goal",
            "Clarify boundary",
            "--phase",
            "elicit",
            "--focus",
            SELECTOR,
        ],
    );
    assert_eq!(handoff["state"], "ready");
    assert!(handoff["details"]["handoff"]["scope_context"]["unresolved"]
        .to_string()
        .contains("Which rounding policy"));
}

#[test]
fn scoped_handoff_submits_real_shaped_results_through_existing_phase_apis() {
    let f = setup(false);
    let status = f.success("status", &[]);
    assert_eq!(
        status["details"]["workflow"]["entries"][0]["gates"]["implementation"],
        "permitted"
    );
    let handoff = f.success(
        "prepare",
        &[
            "--goal",
            "Exercise propagation admission",
            "--phase",
            "propagate",
            "--focus",
            SELECTOR,
            "--target",
            "native",
        ],
    );
    let admission = &handoff["details"]["handoff"]["phase_admission"];
    assert_eq!(admission["provenance"], "request-template-not-evidence");
    let submission = &admission["submissions"][0];
    assert!(std::path::Path::new(submission["result_schema"].as_str().unwrap()).is_file());
    assert!(submission["request"]["subject"]
        .as_str()
        .unwrap()
        .ends_with("#Contract:Gate"));
    assert_eq!(submission["request"]["target"], "native");
    let result_file = f
        .root
        .join(submission["request"]["result_path"].as_str().unwrap());
    fs::create_dir_all(result_file.parent().unwrap()).unwrap();
    // Explicitly synthetic submitted result, not an executed Allium phase or witness.
    let result = json!({"phase":"propagate","obligations":{"total":1,"covered":0,"uncovered":1},
        "uncovered_obligations":[{"obligation":"behavior","classification":"infrastructure-gap","reason":"Synthetic sentinel is not a business test"}],
        "generated_tests":[],"test_paths":["sentinel.sh"],"open_questions":[],"summary":"1 obligations, 0 covered, 1 uncovered"});
    fs::write(&result_file, serde_json::to_vec(&result).unwrap()).unwrap();
    for item in [submission, &admission["projections"][0]] {
        let file = f.root.join(item["request_file"].as_str().unwrap());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, serde_json::to_vec(&item["request"]).unwrap()).unwrap();
        let args: Vec<_> = item["argv"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|v| v.as_str().unwrap())
            .collect();
        let output = Command::new(env!("CARGO_BIN_EXE_intent"))
            .args(args)
            .current_dir(&f.root)
            .env("INTENT_HOME", Fixture::home())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        if item == submission {
            assert_eq!(value["record"]["data"]["provenance"], "submitted_result");
        } else {
            assert_eq!(
                value["complete"], false,
                "submission must not invent host/test evidence"
            );
        }
    }
    let after = f.success("status", &[]);
    assert_eq!(after["details"]["accepted"]["state"], "none");
}
