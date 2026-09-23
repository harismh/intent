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
    assert_eq!(result["details"]["workflow"]["activity"], "not_configured");
    assert_eq!(result["details"]["workflow"]["entries"], json!([]));
    assert!(result["details"]["workflow"]["next_action"]
        .as_str()
        .unwrap()
        .contains("author setup"));
    let expected = format!("intent author setup --root '{}'", f.root.canonicalize().unwrap().display());
    assert_eq!(result["details"]["next_command"], expected);
    assert_eq!(result["details"]["workflow"]["next_command"], expected);
    let executable_dir = std::path::Path::new(env!("CARGO_BIN_EXE_intent")).parent().unwrap();
    let path = format!("{}:{}", executable_dir.display(), std::env::var("PATH").unwrap_or_default());
    let invoked = std::process::Command::new("sh").args(["-c", &expected]).current_dir(&f.root)
        .env("PATH", path).env("INTENT_HOME", Fixture::home()).output().unwrap();
    assert!(invoked.status.success(), "emitted setup command failed: {}", String::from_utf8_lossy(&invoked.stderr));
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
        "intent author prepare --root '{}' --goal 'Implement RoundEachLine' --phase implementation --focus '{}' --target 'python'",
        f.root.canonicalize().unwrap().display(), EACH);
    assert_eq!(selected["next_command"], expected_command);
    assert_eq!(status(&f)["details"]["next_command"], expected_command);
    let human = f.author("status", &[], false);
    assert!(String::from_utf8_lossy(&human.stdout).contains(&format!("Command: {expected_command}")));
    assert!(selected["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "No test observation is recorded."));
}
