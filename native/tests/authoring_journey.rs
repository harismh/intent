//! The workflow view summarizes existing author authorities without upgrading their claims.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json, Value};

const INTENT: &str = "specs/invoice.allium#Contract:InvoiceTotals";
const EACH: &str = "specs/round_each.allium#Contract:RoundEachLine";
const AFTER: &str = "specs/round_after.allium#Contract:RoundAfterSum";
const IMPLEMENTATION: &str = "implementations/invoice.py";
const EACH_TEST: &str = "implementations/test_round_each.py";
const AFTER_TEST: &str = "implementations/test_after_sum.py";
const HELPER: &str = "implementations/assertion_support.py";

fn configure(f: &Fixture, targets: &[&str]) {
    let mut args = vec!["--namespace", "journey-trial"];
    for target in targets {
        args.extend([
            "--target",
            target,
            "--command",
            "python3",
            "--arg=-B",
            "--arg=-m",
            "--arg",
            "unittest",
            "--arg",
            "discover",
            "--arg=-s",
            "--arg",
            "implementations",
            "--arg=-p",
            "--arg",
            "test_*.py",
            "--arg=-v",
            "--artifact",
            IMPLEMENTATION,
            "--artifact",
            EACH_TEST,
            "--artifact",
            AFTER_TEST,
            "--artifact",
            HELPER,
            "--adapter",
            "unittest",
            "--timeout-ms",
            "10000",
        ]);
    }
    f.success("setup", &args);
}
fn relate(f: &Fixture) {
    f.success(
        "alternatives",
        &[
            "--intent",
            INTENT,
            "--candidate",
            EACH,
            "--candidate",
            AFTER,
            "--by",
            "author",
            "--kind",
            "human",
            "--reason",
            "Keep both declared interpretations visible.",
        ],
    );
}
fn status(f: &Fixture) -> Value {
    f.success("status", &[])
}

#[test]
fn unconfigured_status_has_actionable_workflow_guidance() {
    let f = Fixture::new("journey-unconfigured");
    let result = status(&f);
    assert_eq!(result["state"], "needs-setup");
    assert_eq!(result["details"]["workflow"]["activity"], "not_configured");
    assert_eq!(result["details"]["workflow"]["entries"], json!([]));
    assert!(result["details"]["workflow"]["next_action"]
        .as_str()
        .unwrap()
        .contains("intent setup"));
    let expected = "intent setup";
    assert_eq!(result["details"]["next_command"], expected);
    assert_eq!(result["details"]["workflow"]["next_command"], expected);
    let from_elsewhere = std::process::Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["status", "--root", f.root.to_str().unwrap(), "--json"])
        .current_dir(std::env::temp_dir())
        .env("INTENT_HOME", Fixture::home())
        .output()
        .unwrap();
    assert!(from_elsewhere.status.success());
    let from_elsewhere: Value = serde_json::from_slice(&from_elsewhere.stdout).unwrap();
    assert_eq!(
        from_elsewhere["details"]["next_command"],
        format!("intent setup --root '{}'", f.root.canonicalize().unwrap().display())
    );
    let executable_dir = std::path::Path::new(env!("CARGO_BIN_EXE_intent")).parent().unwrap();
    let path = format!("{}:{}", executable_dir.display(), std::env::var("PATH").unwrap_or_default());
    let invoked = std::process::Command::new("sh").args(["-c", &expected]).current_dir(&f.root)
        .env("PATH", path).env("INTENT_HOME", Fixture::home()).output().unwrap();
    assert!(invoked.status.success(), "emitted setup command failed: {}", String::from_utf8_lossy(&invoked.stderr));
}

#[test]
fn unconfigured_workspace_without_allium_source_does_not_emit_a_failing_command() {
    use std::{fs, process::Command};
    let root = std::env::temp_dir().join(format!("intent-no-allium-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["status", "--root", root.to_str().unwrap(), "--json"])
        .env("INTENT_HOME", Fixture::home())
        .output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["state"], "needs-source");
    assert!(value["details"]["next_command"].is_null());
    assert!(value["details"]["workflow"]["next_command"].is_null());
    assert!(value["next_action"].as_str().unwrap().contains("--spec PATH"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scaffold_points_to_first_behavior_before_setup() {
    use std::{fs, process::Command};
    let root = std::env::temp_dir().join(format!("intent-starter-{}", std::process::id()));
    if root.exists() { fs::remove_dir_all(&root).unwrap(); }
    let create = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["advanced", "workspace-init", "--root", root.to_str().unwrap(), "--namespace", "starter"])
        .env("INTENT_HOME", Fixture::home()).output().unwrap();
    assert!(create.status.success(), "{}", String::from_utf8_lossy(&create.stderr));
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("specs/main.allium"));
    assert!(readme.contains("intent setup\n"));
    assert!(readme.contains("intent --help"));
    let status = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["status", "--root", root.to_str().unwrap(), "--json"])
        .env("INTENT_HOME", Fixture::home()).output().unwrap();
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    let value: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(value["state"], "needs-behavior");
    assert!(value["details"]["next_command"].is_null());
    assert!(value["next_action"].as_str().unwrap().contains("specs/main.allium"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn source_setup_without_a_target_reports_what_is_ready() {
    let f = Fixture::new("journey-needs-target");
    let setup = f.success("setup", &[]);
    assert_eq!(setup["details"]["targets"], json!([]));
    assert!(setup["summary"].as_str().unwrap().contains("no implementation target"));
    f.success("select", &[
        "--source", EACH, "--by", "trial-agent", "--kind", "agent",
        "--reason", "Exercise one declared behavior without inventing a target.",
    ]);
    let result = status(&f);
    assert_eq!(result["state"], "needs-target");
    assert_eq!(result["details"]["workflow"]["activity"], "needs_target");
    assert!(result["summary"].as_str().unwrap().contains("no implementation target"));
}

#[test]
fn elicitation_handoff_names_the_host_action_and_example_inputs() {
    let f = Fixture::new("journey-elicit-handoff");
    let path = f.root.join("allium-handoff.json");
    let value = f.success("prepare", &[
        "--goal", "Describe invoice rounding", "--phase", "elicit",
        "--output", path.to_str().unwrap(),
    ]);
    assert_eq!(value["state"], "ready");
    assert_eq!(value["details"]["handoff"]["request_file"], path.to_str().unwrap());
    let action = value["details"]["handoff"]["host_action"].as_str().unwrap();
    assert!(action.contains(path.to_str().unwrap()));
    assert!(action.contains("skills/allium/SKILL.md"));
    assert!(action.contains("has not run the skill"));
    assert!(value["details"]["handoff"]["host_contract"].to_string().contains("expected result"));
    assert!(value["details"]["handoff"]["elicitation_focus"].as_array().unwrap().iter().any(|item| item.as_str().is_some_and(|text| text.contains("rounding") && text.contains("error"))));
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap(), value);
    let human = f.author("prepare", &[
        "--goal", "Describe invoice rounding", "--phase", "elicit",
    ], false);
    assert!(human.status.success());
    let human = String::from_utf8_lossy(&human.stdout);
    assert!(human.contains("Host action"));
    assert!(human.contains("Give one concrete input and expected result"));
}

#[test]
fn status_exposes_each_retained_allium_phase_without_treating_it_as_adoption() {
    use std::{fs, process::Command};
    let f = Fixture::new("journey-phase-evidence");
    configure(&f, &["python"]);
    f.success("select", &[
        "--source", EACH, "--by", "trial-agent", "--kind", "agent",
        "--reason", "Exercise native phase provenance for one target.",
    ]);
    let before = status(&f);
    let subject = before["details"]["workflow"]["entries"][0]["candidate"]["id"]
        .as_str().unwrap();
    for (phase, value) in [
        ("propagate", json!({"phase":"propagate", "obligations":{"total":0,"covered":0,"uncovered":0},
            "uncovered_obligations":[],"generated_tests":[],"test_paths":[],"open_questions":[],
            "summary":"0 obligations, 0 covered, 0 uncovered"})),
        ("weed", json!({"phase":"weed","mode":"check","verdict":"clean",
            "divergences":[],"open_questions":[],"artefacts":[],"summary":"Synthetic source-alignment record"})),
    ] {
        let result_path = f.root.join(format!("{phase}-result.json"));
        fs::write(&result_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let request_path = f.root.join(format!("{phase}-request.json"));
        let request = json!({"id":format!("trial-{phase}"),"run_id":"phase-projection-trial",
            "goal":"Project native Allium records","mode":"spec-first","tick":1,
            "phase":phase,"reason":"Inspect retained phase results","subject":subject,
            "target":"python","result_path":result_path,"evidence":[]});
        fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_intent"))
            .args(["advanced", "core", "phase", "--store", f.root.join("intent-records").to_str().unwrap(),
                "--input", request_path.to_str().unwrap()])
            .env("INTENT_HOME", Fixture::home()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
    let result = status(&f);
    let entry = &result["details"]["workflow"]["entries"][0];
    let phases = entry["phases"].as_array().unwrap();
    assert_eq!(phases.len(), 2);
    assert!(phases.iter().any(|item| item["phase"] == "propagate" &&
        item["obligations"]["total"] == 0 && item["result"]["digest"].is_string()));
    assert!(phases.iter().any(|item| item["phase"] == "weed" && item["verdict"] == "clean"));
    assert!(phases.iter().all(|item| item["target"] == "python" && item["current"] == true));
    assert_eq!(entry["gates"]["adoption"], "not_accepted");
    let human = f.author("status", &[], false);
    assert!(human.status.success());
    let human = String::from_utf8_lossy(&human.stdout);
    assert!(human.contains("propagate:"));
    assert!(human.contains("weed:"));
    fs::write(f.root.join("propagate-result.json"), "{}\n").unwrap();
    let changed = status(&f);
    let phases = changed["details"]["workflow"]["entries"][0]["phases"].as_array().unwrap();
    assert!(phases.iter().any(|item| item["phase"] == "propagate" && item["current"] == false));
    assert!(phases.iter().any(|item| item["phase"] == "weed" && item["current"] == true));
}

#[test]
fn raw_exit_status_is_visible_but_cannot_fill_the_mapped_test_gate() {
    use std::{fs, process::Command};
    let f = Fixture::new("journey-raw-command");
    f.success("setup", &[]);
    f.success("select", &[
        "--source", EACH, "--by", "trial-agent", "--kind", "agent",
        "--reason", "Observe a native command without claiming case coverage.",
    ]);
    let before = status(&f);
    let subject = before["details"]["workflow"]["entries"][0]["candidate"]["id"]
        .as_str().unwrap();
    let request_path = f.root.join("raw-request.json");
    let request = json!({"id":"raw-native-probe","subject":subject,"target":"native-smoke",
        "argv":["python3","-c","print('process ran')"],"cwd":f.root,
        "timeout_ms":5000,"adapter":"exit_status",
        "inputs":[{"kind":"test","key":"named-native-test",
            "path":"implementations/test_round_each.py"}]});
    fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["advanced", "core", "run", "--store", f.root.join("intent-records").to_str().unwrap(),
            "--input", request_path.to_str().unwrap()])
        .env("INTENT_HOME", Fixture::home()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let retained: Value = serde_json::from_slice(&output.stdout).unwrap();
    let cessation = retained["record"]["data"]["cessation"].as_str().unwrap();
    let after = status(&f);
    match cessation {
        "proven" => assert_eq!(after["state"], "needs-target"),
        "unknown" => {
            assert_eq!(after["state"], "blocked");
            assert!(after["details"]["next_actions"].to_string().contains("Execution fence"));
        }
        other => panic!("unexpected command cessation: {other}"),
    }
    let raw = &after["details"]["workflow"]["raw_observations"][0];
    assert_eq!(raw["target"], "native-smoke");
    assert_eq!(
        raw["outcome"],
        if cessation == "proven" { "succeeded" } else { "failed" }
    );
    assert_eq!(raw["coverage"], "unverified");
    assert_eq!(raw["captured_inputs_current"], true);
    assert_eq!(after["details"]["workflow"]["entries"][0]["gates"]["adoption"], "not_accepted");
    let human = f.author("status", &[], false);
    assert!(String::from_utf8_lossy(&human.stdout).contains("case coverage unverified"));
}

#[test]
fn native_phase_results_stay_separate_for_two_targets_of_one_behavior() {
    use std::{fs, process::Command};
    let f = Fixture::new("journey-two-target-phases");
    configure(&f, &["alpha"]);
    configure(&f, &["beta"]);
    f.success("select", &[
        "--source", EACH, "--by", "trial-agent", "--kind", "agent",
        "--reason", "Check independent target phase provenance.",
    ]);
    let before = status(&f);
    let subject = before["details"]["workflow"]["entries"][0]["candidate"]["id"]
        .as_str().unwrap();
    for target in ["alpha", "beta"] {
        let result_path = f.root.join(format!("{target}-weed.json"));
        let result = json!({"phase":"weed","mode":"check","verdict":"clean",
            "divergences":[],"open_questions":[],"artefacts":[],
            "summary":format!("Reviewed {target} target")});
        fs::write(&result_path, serde_json::to_vec(&result).unwrap()).unwrap();
        let request_path = f.root.join(format!("{target}-request.json"));
        let request = json!({"id":format!("weed-{target}"),"run_id":format!("run-{target}"),
            "goal":"Inspect one behavior in two targets","mode":"spec-first","tick":1,
            "phase":"weed","reason":"Retain each native verdict","subject":subject,
            "target":target,"result_path":result_path,"evidence":[]});
        fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_intent"))
            .args(["advanced", "core", "phase", "--store", f.root.join("intent-records").to_str().unwrap(),
                "--input", request_path.to_str().unwrap()])
            .env("INTENT_HOME", Fixture::home()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
    let after = status(&f);
    let entries = after["details"]["workflow"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for target in ["alpha", "beta"] {
        let entry = entries.iter().find(|entry| entry["target"] == target).unwrap();
        let phases = entry["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 1);
        assert_eq!(phases[0]["target"], target);
        assert_eq!(phases[0]["summary"], format!("Reviewed {target} target"));
        assert_eq!(entry["gates"]["adoption"], "not_accepted");
    }
}

#[test]
fn alternatives_expand_per_configured_target_without_inventing_selection_or_approval() {
    let f = Fixture::new("journey-alternatives");
    configure(&f, &["python"]);
    relate(&f);
    let result = status(&f);
    let workflow = &result["details"]["workflow"];
    let entries = workflow["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry["selected"] == false));
    assert!(entries
        .iter()
        .all(|entry| entry["activity"] == "alternative"));
    assert!(entries.iter().all(|entry| entry["phase"]["name"].is_null()));
    assert!(entries
        .iter()
        .all(|entry| entry["gates"]["implementation"] == "blocked"));
    assert!(entries
        .iter()
        .all(|entry| entry["gates"]["adoption"] == "not_accepted"));
    assert!(entries.iter().all(|entry| entry["target"] == "python"));
    assert!(entries.iter().all(|entry| entry["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b == "Candidate is an unselected alternative; no choice is inferred.")));
    let scoped = f.success(
        "status",
        &["--candidate", "RoundEachLine", "--target", "python"],
    );
    assert_eq!(
        scoped["details"]["workflow"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        scoped["details"]["workflow"]["entries"][0]["candidate"]["name"],
        "RoundEachLine"
    );
}

#[test]
fn choosing_candidate_does_not_satisfy_review_or_observation_gates() {
    let f = Fixture::new("journey-selected");
    configure(&f, &["python"]);
    relate(&f);
    f.success(
        "choose",
        &[
            "--intent",
            INTENT,
            "--candidate",
            EACH,
            "--by",
            "decider",
            "--kind",
            "human",
            "--reason",
            "Select this interpretation for the synthetic trial.",
        ],
    );
    let entries = status(&f)["details"]["workflow"]["entries"]
        .as_array()
        .unwrap()
        .clone();
    let selected = entries
        .iter()
        .find(|entry| entry["selected"] == true)
        .unwrap();
    assert_eq!(selected["activity"], "in_progress");
    assert_eq!(selected["gates"]["implementation"], "blocked");
    assert_eq!(selected["gates"]["adoption"], "not_accepted");
    assert!(selected["next_command"].is_null(), "status must not invent reviewer identity or test setup inputs");
    assert!(selected["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "Implementation review is missing."));
    assert!(selected["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "No test observation is recorded."));
}

#[test]
fn reviewed_implementation_can_proceed_while_adoption_waits_for_observation() {
    let f = Fixture::new("journey-awaiting-run");
    configure(&f, &["python"]);
    relate(&f);
    f.success(
        "choose",
        &[
            "--intent",
            INTENT,
            "--candidate",
            EACH,
            "--by",
            "decider",
            "--kind",
            "human",
            "--reason",
            "Select this interpretation for the synthetic trial.",
        ],
    );
    let mut args = vec![
        "--candidate",
        EACH,
        "--target",
        "python",
        "--test",
        EACH_TEST,
        "--helper",
        HELPER,
        "--by",
        "test-author",
        "--kind",
        "agent",
        "--reason",
        "Map these actual tests to the selected candidate.",
    ];
    for case in [
        "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
        "test_round_each.RoundEachLineTests.test_below_half_cents_round_individually",
        "test_round_each.RoundEachLineTests.test_every_line_and_input_order",
        "test_round_each.RoundEachLineTests.test_empty_lines",
        "test_round_each.RoundEachLineTests.test_largest_fixture_precision",
    ] {
        args.extend(["--case", case]);
    }
    f.success("tests", &args);
    f.success(
        "review",
        &[
            "--candidate",
            EACH,
            "--target",
            "python",
            "--by",
            "reviewer",
            "--kind",
            "human",
        ],
    );
    f.success(
        "review",
        &[
            "--candidate",
            EACH,
            "--target",
            "python",
            "--by",
            "reviewer",
            "--kind",
            "human",
            "--verdict",
            "approved",
            "--summary",
            "Reviewed the exact test baseline.",
            "--expectations",
            "Expected values are explicit.",
            "--coverage",
            "The mapped cases cover the declared examples.",
            "--observation",
            "The assertions inspect actual outputs.",
            "--judgment",
            "This review does not select a policy.",
        ],
    );
    let entries = status(&f)["details"]["workflow"]["entries"]
        .as_array()
        .unwrap()
        .clone();
    let selected = entries
        .iter()
        .find(|entry| entry["selected"] == true)
        .unwrap();
    assert_eq!(selected["gates"]["implementation"], "permitted");
    assert_eq!(selected["activity"], "awaiting_observation");
    assert_eq!(selected["gates"]["adoption"], "not_accepted");
    let expected_command = format!(
        "intent prepare --goal 'Implement RoundEachLine' --phase implementation --focus '{}' --target 'python'",
        EACH);
    assert_eq!(selected["next_command"], expected_command);
    assert_eq!(status(&f)["details"]["next_command"], expected_command);
    let human = f.author("status", &[], false);
    assert!(String::from_utf8_lossy(&human.stdout).contains(&expected_command));
    assert!(selected["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "No test observation is recorded."));
}

#[test]
fn authored_diagnostics_and_unselected_behaviors_are_not_reported_as_missing_behavior() {
    let f = Fixture::new("authored-source-guidance");
    let spec = "-- allium: 3\nvalue Unused {\n  amount: Integer\n}\nvalue Result {\n  amount: Integer\n}\ncontract Calculate {\n  calculate: (input: Integer) -> Result\n  @invariant Exact\n    -- Return the exact result.\n}\n";
    f.write("specs/guidance.allium", spec);
    f.success("setup", &["--spec", "specs/guidance.allium", "--namespace", "guidance"]);
    let result = f.success("status", &[]);
    assert_eq!(result["state"], "blocked");
    assert_eq!(result["details"]["workflow"]["activity"], "source_blocked");
    assert!(result["details"]["workflow"]["source_diagnostics"].as_array().unwrap().iter().any(|d|
        d["code"] == "allium.definition.unused" && d["source"]["file"] == "specs/guidance.allium" && d["source"]["line"] == 2));
    let human = f.author("status", &[], false);
    let human = String::from_utf8(human.stdout).unwrap();
    assert!(human.contains("specs/guidance.allium:2 [allium.definition.unused]"), "{human}");
    assert!(!human.contains("author a selectable behavior"));
    f.write("specs/guidance.allium", &spec.replace("calculate: (input: Integer)", "calculate: (input: Unused)"));
    let ready = f.success("status", &[]);
    assert_eq!(ready["state"], "needs-choice");
    assert!(ready["details"]["workflow"]["available_sources"].as_array().unwrap().iter().any(|s| s["selector"] == "specs/guidance.allium#Contract:Calculate"));
    assert!(ready["next_action"].as_str().unwrap().contains("intent select"));
}
