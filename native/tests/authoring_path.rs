//! Independent public CLI tests from EverydayAuthoring and COMMANDS.md.
//! Expectations do not import implementation modules. Local identities are synthetic.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json, Value};
use std::fs;

const INTENT: &str = "specs/invoice.allium#Contract:InvoiceTotals";
const EACH: &str = "specs/round_each.allium#Contract:RoundEachLine";
const AFTER: &str = "specs/round_after.allium#Contract:RoundAfterSum";
const EACH_TEST: &str = "implementations/test_round_each.py";
const AFTER_TEST: &str = "implementations/test_after_sum.py";
const HELPER: &str = "implementations/assertion_support.py";
const IMPLEMENTATION: &str = "implementations/invoice.py";

fn setup(f: &Fixture) -> Value {
    configure(f, "python", "10000")
}
fn configure(f: &Fixture, target: &str, timeout: &str) -> Value {
    f.success(
        "setup",
        &[
            "--namespace",
            "invoice-trial",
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
            timeout,
        ],
    )
}
fn relate(f: &Fixture) -> Value {
    f.success("alternatives", &[
        "--intent", INTENT, "--candidate", EACH, "--candidate", AFTER,
        "--by", "policy-author", "--kind", "agent", "--reason",
        "Both declared rounding stages implement the billable-lines intent; their half-cent results differ.",
    ])
}
fn choose(f: &Fixture, candidate: &str) -> Value {
    f.success(
        "choose",
        &[
            "--intent",
            INTENT,
            "--candidate",
            candidate,
            "--by",
            "policy-reviewer",
            "--kind",
            "human",
            "--reason",
            "Synthetic trial policy choice; this is implementation selection, not adoption.",
        ],
    )
}
fn prepare(f: &Fixture, candidate: &str) -> Value {
    let (path, cases): (&str, &[&str]) = if candidate == EACH {
        (
            EACH_TEST,
            &[
                "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
                "test_round_each.RoundEachLineTests.test_below_half_cents_round_individually",
                "test_round_each.RoundEachLineTests.test_every_line_and_input_order",
                "test_round_each.RoundEachLineTests.test_empty_lines",
                "test_round_each.RoundEachLineTests.test_largest_fixture_precision",
            ],
        )
    } else {
        (
            AFTER_TEST,
            &[
                "test_after_sum.RoundAfterSumTests.test_two_half_cents_sum_exactly_first",
                "test_after_sum.RoundAfterSumTests.test_below_half_cents_sum_exactly_first",
                "test_after_sum.RoundAfterSumTests.test_every_line_and_input_order",
                "test_after_sum.RoundAfterSumTests.test_empty_lines",
                "test_after_sum.RoundAfterSumTests.test_largest_fixture_precision",
            ],
        )
    };
    let mut arguments = vec!["--candidate", candidate, "--target", "python", "--test", path,
        "--helper", HELPER, "--by", "test-author", "--kind", "agent", "--reason",
        "Actual Decimal assertions map this candidate's prose to fixed half-cent, ordinary, duplicate, empty and finite-boundary expectations; exact scale is asserted by the declared helper."];
    for case in cases {
        arguments.extend(["--case", *case]);
    }
    f.success("tests", &arguments)
}
fn inspect(f: &Fixture, candidate: &str, reviewer: &str) -> Value {
    f.success(
        "review",
        &[
            "--candidate",
            candidate,
            "--target",
            "python",
            "--by",
            reviewer,
            "--kind",
            "agent",
        ],
    )
}
fn verdict_arguments<'a>(candidate: &'a str, reviewer: &'a str, verdict: &'a str) -> Vec<&'a str> {
    vec!["--candidate", candidate, "--target", "python", "--by", reviewer, "--kind", "agent",
        "--verdict", verdict, "--summary", "Synthetic local review exercises the authority gate, not reviewer authentication.",
        "--expectations", "Fixed expected amounts and scale match the candidate's authored finite decimal examples.",
        "--coverage", "Two distinguishing inputs, order, repeated lines, empty lines and maximum fixture precision are mapped to five actual cases; no universal proof is claimed.",
        "--observation", "The actual native tests import the target functions; the declared helper checks amount and exponent without computing expected output from the implementation.",
        "--judgment", "Choosing a rounding policy is an explicit separate domain judgment; these bounded examples cannot prove arbitrary monetary arithmetic."]
}
fn approve(f: &Fixture, candidate: &str) -> Value {
    inspect(f, candidate, "independent-reviewer");
    f.success(
        "review",
        &verdict_arguments(candidate, "independent-reviewer", "approved"),
    )
}
fn ready(f: &Fixture, candidate: &str) {
    setup(f);
    relate(f);
    choose(f, candidate);
    prepare(f, candidate);
    approve(f, candidate);
}
fn status(f: &Fixture) -> Value {
    f.success("status", &["--history"])
}
fn selected(value: &Value) -> &Value {
    &value["details"]["choices"][0]["selected"]["selector"]
}
fn review_state<'a>(value: &'a Value, candidate: &str) -> Option<&'a str> {
    value["details"]["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .find(|review| review["candidate"]["selector"] == candidate && review["target"] == "python")
        .and_then(|review| review["state"].as_str())
}
fn inspected_file_matches(entries: &Value, path: &str, contents: &str) {
    let file = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["path"] == path)
        .unwrap_or_else(|| panic!("actual inspection must include {path}"));
    assert_eq!(
        file["content"], contents,
        "inspection must expose exact file bytes, not a summary"
    );
}
fn contains_text(value: &Value, text: &str) -> bool {
    value.to_string().contains(text)
}

#[test]
fn ordinary_setup_discovers_allium_without_json_or_execution_and_reuses_configuration() {
    let f = Fixture::new("setup");
    let before_source = f.read("specs/invoice.allium");
    let initial = status(&f);
    assert_eq!(initial["details"]["accepted"]["state"], "none");
    assert_eq!(initial["details"]["choices"], json!([]));
    let configured = setup(&f);
    assert_eq!(configured["details"]["executed_commands"], 0);
    assert_eq!(configured["details"]["project"], "project.json");
    assert_eq!(configured["details"]["manifest"], "targets.json");
    assert_eq!(configured["details"]["targets"], json!(["python"]));
    let project = fs::read(f.root.join("project.json")).unwrap();
    let manifest = fs::read(f.root.join("targets.json")).unwrap();
    let repeated = f.success("setup", &[]);
    assert_eq!(repeated["details"]["executed_commands"], 0);
    assert_eq!(fs::read(f.root.join("project.json")).unwrap(), project);
    assert_eq!(fs::read(f.root.join("targets.json")).unwrap(), manifest);
    assert_eq!(status(&f)["details"]["observations"], json!([]));
    assert_eq!(f.read("specs/invoice.allium"), before_source);
    assert!(
        !f.root.join(".git").exists(),
        "inspection/setup must not initialize Git adoption"
    );
    relate(&f);
    choose(&f, EACH);
    let retained = status(&f);
    // Test-controller injection of an absent generated manifest models a finite
    // partial supporting-file state. This is not an observed process crash, and
    // the caller recovers solely through the ordinary explicit setup recipe.
    fs::remove_file(f.root.join("targets.json")).unwrap();
    let recovered = setup(&f);
    assert_eq!(recovered["details"]["executed_commands"], 0);
    assert_eq!(fs::read(f.root.join("targets.json")).unwrap(), manifest);
    let after_recovery = status(&f);
    for field in ["choices", "history", "reviews", "observations", "accepted"] {
        assert_eq!(
            after_recovery["details"][field], retained["details"][field],
            "mechanical reconstruction cannot rewrite canonical {field}"
        );
    }
    f.ordinary_inputs_only();
}

#[test]
fn open_alternatives_are_source_anchored_and_invalid_choice_cannot_change_history() {
    let f = Fixture::new("alternatives");
    setup(&f);
    let relation = relate(&f);
    assert_eq!(relation["details"]["decision_status"], "open");
    assert_eq!(relation["details"]["selected"], Value::Null);
    assert_eq!(
        relation["details"]["candidates"].as_array().unwrap().len(),
        2
    );
    let initial = status(&f);
    assert_eq!(selected(&initial), &Value::Null);
    assert_eq!(initial["state"], "needs-choice");
    assert!(initial["next_action"]
        .as_str()
        .is_some_and(|s| !s.is_empty()));
    let ordinary = f.author("status", &[], false);
    assert!(ordinary.status.success());
    let plain = String::from_utf8(ordinary.stdout).unwrap();
    assert!(
        !plain.trim_start().starts_with('{'),
        "ordinary view is human-readable"
    );
    for meaning in ["RoundEachLine", "RoundAfterSum", "specs/"] {
        assert!(
            plain.contains(meaning),
            "ordinary view missing policy meaning {meaning}: {plain}"
        );
    }
    let verbose = f.author("status", &["--verbose"], false);
    let details = String::from_utf8_lossy(&verbose.stdout);
    assert!(details.contains("0.02") && details.contains("0.01"));
    let proposed = prepare(&f, EACH);
    assert_eq!(
        proposed["details"]["review_state"], "pending",
        "preparation can proceed before policy choice"
    );
    let before = status(&f);
    f.rejected(
        "choose",
        &[
            "--intent",
            INTENT,
            "--candidate",
            INTENT,
            "--by",
            "policy-reviewer",
            "--kind",
            "human",
            "--reason",
            "This desired intent is not a registered alternative.",
        ],
    );
    let after = status(&f);
    assert_eq!(before["details"]["choices"], after["details"]["choices"]);
    assert_eq!(before["details"]["history"], after["details"]["history"]);
    f.rejected("run", &[]);
    assert_eq!(status(&f)["details"]["observations"], json!([]));
    let chosen = choose(&f, EACH);
    assert_eq!(chosen["details"]["adopted"], false);
    assert_eq!(chosen["details"]["selected"]["selector"], EACH);
    let current = status(&f);
    assert_eq!(
        current["details"]["choices"][0]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(current["details"]["accepted"]["state"], "none");
    let history = current["details"]["history"].clone();
    choose(&f, EACH);
    assert_eq!(
        status(&f)["details"]["history"],
        history,
        "identical choice is idempotent"
    );
    f.ordinary_inputs_only();
}

#[test]
fn review_exposes_real_source_assertions_helper_and_runner_before_independent_verdict() {
    let f = Fixture::new("review-meaning");
    setup(&f);
    relate(&f);
    choose(&f, EACH);
    let proposed = prepare(&f, EACH);
    assert_eq!(proposed["details"]["coverage"]["claim"], "proposed");
    assert_eq!(proposed["details"]["coverage"]["machine"]["total"], 0);
    assert!(
        proposed["details"]["coverage"]["declaration_review"]["total"]
            .as_u64()
            .unwrap()
            > 0
    );
    f.rejected(
        "review",
        &verdict_arguments(EACH, "independent-reviewer", "approved"),
    );
    let inspection = inspect(&f, EACH, "independent-reviewer");
    assert_eq!(
        inspection["details"]["author"],
        json!({"id":"test-author","kind":"agent"})
    );
    assert_eq!(
        inspection["details"]["reviewer"],
        json!({"id":"independent-reviewer","kind":"agent"})
    );
    assert_eq!(inspection["details"]["runner"]["adapter"], "unittest");
    assert_eq!(
        inspection["details"]["runner"]["argv"],
        json!([
            "python3",
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            "implementations",
            "-p",
            "test_*.py",
            "-v"
        ])
    );
    let cwd = std::path::Path::new(
        inspection["details"]["runner"]["cwd"]
            .as_str()
            .expect("runner cwd must be a path string"),
    );
    assert!(
        cwd.is_absolute(),
        "runner cwd must be an absolute directory"
    );
    assert_eq!(
        fs::canonicalize(cwd).expect("reviewed runner directory must exist"),
        fs::canonicalize(&f.root).unwrap(),
        "runner cwd must be the actual manifest-parent directory"
    );
    assert_eq!(inspection["details"]["runner"]["timeout_ms"], 10000);
    let allium = f.read("specs/round_each.allium");
    let declaration = allium[allium.find("contract RoundEachLine").unwrap()..].trim_end();
    assert_eq!(
        inspection["details"]["candidate"]["text"]
            .as_str()
            .unwrap()
            .trim_end(),
        declaration
    );
    assert_eq!(
        inspection["details"]["candidate"]["path"],
        "specs/round_each.allium"
    );
    assert_eq!(inspection["details"]["candidate"]["line"], 3);
    let source = inspection["details"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["path"] == "specs/round_each.allium")
        .unwrap();
    let shown_source = source["content"].as_str().unwrap();
    assert!(
        shown_source == allium || shown_source.trim_end() == declaration,
        "source inspection must expose authored declaration, not paraphrase or partial excerpt"
    );
    inspected_file_matches(
        &inspection["details"]["tests"],
        EACH_TEST,
        &f.read(EACH_TEST),
    );
    inspected_file_matches(&inspection["details"]["helpers"], HELPER, &f.read(HELPER));
    assert!(inspection["details"]["runner"]["argv"]
        .as_array()
        .unwrap()
        .contains(&json!("-m")));
    assert!(contains_text(
        &inspection["details"]["sources"],
        "RoundThenSum"
    ));
    assert!(contains_text(&inspection["details"]["tests"], "0.02"));
    assert!(contains_text(&inspection["details"]["helpers"], "as_tuple"));
    assert_eq!(inspection["details"]["cases"].as_array().unwrap().len(), 5);
    for field in ["mapping", "assumptions", "uncovered"] {
        assert!(
            inspection["details"].get(field).is_some(),
            "review needs {field}"
        );
    }
    let mut missing_judgment = verdict_arguments(EACH, "independent-reviewer", "approved");
    missing_judgment.truncate(missing_judgment.len() - 2);
    f.rejected("review", &missing_judgment);
    inspect(&f, EACH, "test-author");
    f.rejected(
        "review",
        &verdict_arguments(EACH, "test-author", "approved"),
    );
    let mut changed_kind = verdict_arguments(EACH, "test-author", "approved");
    let kind_index = changed_kind
        .iter()
        .position(|value| *value == "--kind")
        .unwrap()
        + 1;
    changed_kind[kind_index] = "human";
    f.rejected("review", &changed_kind);
    let approved = f.success(
        "review",
        &verdict_arguments(EACH, "independent-reviewer", "approved"),
    );
    assert_eq!(approved["details"]["review_state"], "approved");
    assert_eq!(review_state(&status(&f), EACH), Some("approved"));
    assert_eq!(status(&f)["details"]["accepted"]["state"], "none");
    f.ordinary_inputs_only();
}

#[test]
fn changed_source_test_helper_runner_or_baseline_never_approves_unseen_inputs() {
    for change in ["source", "test", "helper", "runner", "baseline", "decision"] {
        let f = Fixture::new(change);
        setup(&f);
        relate(&f);
        choose(&f, EACH);
        prepare(&f, EACH);
        inspect(&f, EACH, "independent-reviewer");
        match change {
            "source" => f.write(
                "specs/round_each.allium",
                &f.read("specs/round_each.allium")
                    .replace("have total 0.02", "have total 0.03"),
            ),
            "test" => f.append(
                EACH_TEST,
                "\n# A changed actual test file requires review of its new bytes.\n",
            ),
            "helper" => f.append(
                HELPER,
                "\n# A changed declared helper requires review of its new bytes.\n",
            ),
            "decision" => {
                choose(&f, AFTER);
            }
            "runner" => {
                configure(&f, "python", "10001");
            }
            "baseline" => {
                f.append(
                    EACH_TEST,
                    "\n# New baseline bytes require this reviewer to inspect again.\n",
                );
                prepare(&f, EACH);
            }
            _ => unreachable!(),
        }
        f.rejected(
            "review",
            &verdict_arguments(EACH, "independent-reviewer", "approved"),
        );
        let current = status(&f);
        if change == "decision" {
            assert_eq!(review_state(&current, EACH), Some("stale"));
        }
        assert_ne!(
            review_state(&current, EACH),
            Some("approved"),
            "{change} was silently approved"
        );
        assert!(
            current["details"]["next_actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item
                    .as_str()
                    .is_some_and(|text| text.to_lowercase().contains("review")
                        || text.to_lowercase().contains("test"))),
            "stale {change} must give an actionable re-review/preparation direction"
        );
    }
}

#[test]
fn adverse_review_never_becomes_positive_execution_support() {
    for verdict in ["changes-requested", "human-decision-required"] {
        let f = Fixture::new(verdict);
        setup(&f);
        relate(&f);
        choose(&f, EACH);
        prepare(&f, EACH);
        inspect(&f, EACH, "independent-reviewer");
        let recorded = f.success(
            "review",
            &verdict_arguments(EACH, "independent-reviewer", verdict),
        );
        assert_eq!(recorded["details"]["review_state"], verdict);
        f.rejected("run", &[]);
        assert_eq!(status(&f)["details"]["observations"], json!([]));
    }
}

#[test]
fn implementation_changes_preserve_design_review_but_require_new_observation() {
    let f = Fixture::new("implementation-currentness");
    ready(&f, EACH);
    let result = f.success("run", &[]);
    assert_eq!(result["details"]["adopted"], false);
    assert_eq!(result["details"]["observation"]["outcome"], "passed");
    assert!(
        result["details"]["observation"]["tests"]["passed"]
            .as_u64()
            .unwrap()
            >= 5
    );
    let observed = status(&f);
    assert!(observed["details"]["observations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["candidate"]["selector"] == EACH
            && item["outcome"] == "passed"
            && item["currentness"] == "current"));
    f.append(
        IMPLEMENTATION,
        "\n# Candidate implementation bytes changed; reviewed test meaning did not.\n",
    );
    let changed = status(&f);
    assert_eq!(review_state(&changed, EACH), Some("approved"));
    assert!(changed["details"]["observations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["candidate"]["selector"] == EACH
            && item["outcome"] == "passed"
            && item["currentness"] == "stale"));
    assert_eq!(changed["details"]["accepted"]["state"], "none");
    assert_eq!(
        f.success("run", &[])["details"]["observation"]["outcome"],
        "passed"
    );
    f.ordinary_inputs_only();
}

#[test]
fn wrong_policy_fails_real_cases_and_green_process_without_cases_cannot_prove_coverage() {
    let f = Fixture::new("wrong-policy");
    ready(&f, EACH);
    f.write(
        IMPLEMENTATION,
        &f.read(IMPLEMENTATION).replace(
            "return sum((line.quantize(CENT, rounding=ROUND_HALF_UP) for line in lines), ZERO)",
            "return sum(lines, ZERO).quantize(CENT, rounding=ROUND_HALF_UP)",
        ),
    );
    let output = f.author("run", &[], true);
    assert_eq!(
        output.status.code(),
        Some(1),
        "wrong policy must fail: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let observed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(observed["details"]["observation"]["outcome"], "failed");
    assert!(
        observed["details"]["observation"]["tests"]["failed"]
            .as_u64()
            .unwrap()
            >= 2
    );
    assert_eq!(status(&f)["details"]["accepted"]["state"], "none");

    let empty = Fixture::new("empty-runner");
    setup(&empty);
    relate(&empty);
    choose(&empty, EACH);
    empty.success(
        "setup",
        &[
            "--target",
            "python",
            "--command",
            "true",
            "--adapter",
            "unittest",
            "--artifact",
            IMPLEMENTATION,
            "--artifact",
            EACH_TEST,
            "--artifact",
            AFTER_TEST,
            "--artifact",
            HELPER,
        ],
    );
    prepare(&empty, EACH);
    approve(&empty, EACH);
    let empty_output = empty.author("run", &[], true);
    assert_eq!(empty_output.status.code(), Some(1));
    let empty_result: Value = serde_json::from_slice(&empty_output.stdout).unwrap();
    assert_eq!(empty_result["details"]["observation"]["outcome"], "error");
    let empty_counts = &empty_result["details"]["observation"]["tests"];
    assert!(
        empty_counts.is_null() || empty_counts["total"] == 0,
        "actual empty runner has no native case observations"
    );
    assert!(
        !status(&empty)["details"]["observations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["outcome"] == "passed"),
        "zero native observed cases cannot count as passing mapped evidence"
    );
}

#[test]
fn one_passing_native_case_cannot_fill_other_missing_mapped_cases() {
    let f = Fixture::new("partial-runner");
    setup(&f);
    relate(&f);
    choose(&f, EACH);
    f.success("setup", &["--target", "python", "--command", "python3", "--arg=-B", "--arg=-c",
        "--arg", "import sys; sys.path.insert(0, 'implementations'); import unittest; unittest.main(module='test_round_each', argv=['runner','RoundEachLineTests.test_empty_lines'], verbosity=2)",
        "--adapter", "unittest", "--artifact", IMPLEMENTATION, "--artifact", EACH_TEST,
        "--artifact", AFTER_TEST, "--artifact", HELPER]);
    prepare(&f, EACH);
    approve(&f, EACH);
    let output = f.author("run", &[], true);
    assert_eq!(
        output.status.code(),
        Some(1),
        "four mapped cases are missing despite one true observed pass: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_ne!(result["details"]["observation"]["outcome"], "passed");
    assert_eq!(result["details"]["observation"]["tests"]["passed"], 1);
    assert_eq!(result["details"]["observation"]["tests"]["failed"], 0);
    assert_eq!(result["details"]["observation"]["tests"]["total"], 1);
    assert!(!status(&f)["details"]["observations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["outcome"] == "passed"));
}

#[test]
fn changed_choice_explains_impacts_and_preserves_passing_observations_without_adoption() {
    let f = Fixture::new("choice-impact");
    ready(&f, EACH);
    f.success("run", &[]);
    let old = status(&f);
    let changed = choose(&f, AFTER);
    assert_eq!(changed["details"]["previous"]["selector"], EACH);
    assert_eq!(changed["details"]["selected"]["selector"], AFTER);
    assert_eq!(changed["details"]["adopted"], false);
    let impact = changed["details"]["impact"].as_array().unwrap();
    for kind in ["tests", "review", "target"] {
        assert!(
            impact.iter().any(|item| item["kind"] == kind
                && item["reason"].as_str().is_some_and(|s| !s.is_empty())),
            "missing actual affected {kind}"
        );
    }
    assert!(
        !impact.iter().any(|item| item["kind"] == "work"),
        "no pending work exists in this fixture"
    );
    let current = status(&f);
    assert_eq!(selected(&current), AFTER);
    assert_eq!(review_state(&current, EACH), Some("stale"));
    assert_eq!(current["details"]["accepted"], old["details"]["accepted"]);
    assert!(current["details"]["observations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["candidate"]["selector"] == EACH
            && item["outcome"] == "passed"
            && item["currentness"] != "current"));
    assert!(
        current["details"]["history"].as_array().unwrap().len()
            > old["details"]["history"].as_array().unwrap().len()
    );
    f.rejected("run", &[]);
    prepare(&f, AFTER);
    approve(&f, AFTER);
    assert_eq!(
        f.success("run", &[])["details"]["observation"]["outcome"],
        "passed"
    );
    let final_state = status(&f);
    for candidate in [EACH, AFTER] {
        assert!(final_state["details"]["observations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["candidate"]["selector"] == candidate && item["outcome"] == "passed"));
    }
    f.ordinary_inputs_only();
}

#[test]
fn explicit_git_acceptance_preserves_prior_basis_until_second_candidate_is_ready() {
    let f = Fixture::new("acceptance");
    f.init_git();
    ready(&f, EACH);
    let before_evidence = f.commit("Reviewed trial inputs without observed target evidence");
    f.rejected(
        "accept",
        &[
            "--commit",
            &before_evidence,
            "--reason",
            "No actual evidence yet.",
        ],
    );
    assert_eq!(status(&f)["details"]["accepted"]["state"], "none");
    f.success("run", &[]);
    let first = f.commit("Observed selected per-line policy");
    let index_before = f.git(&["write-tree"]);
    let accepted = f.success(
        "accept",
        &[
            "--commit",
            &first,
            "--reason",
            "Explicitly accept the observed and independently reviewed trial policy.",
        ],
    );
    assert_eq!(accepted["details"]["adoption"], "adopted");
    assert_eq!(accepted["details"]["source_commit"], first);
    assert_eq!(f.git(&["rev-parse", "HEAD"]), first);
    assert_eq!(f.git(&["write-tree"]), index_before);
    let adopted = status(&f)["details"]["accepted"].clone();
    assert_eq!(adopted["state"], "accepted");
    assert_eq!(adopted["source_commit"], first);
    choose(&f, AFTER);
    assert_eq!(
        status(&f)["details"]["accepted"],
        adopted,
        "new choice cannot relabel old acceptance"
    );
    let unready = f.commit("Choose another policy before fresh review and evidence");
    f.rejected(
        "accept",
        &[
            "--commit",
            &unready,
            "--reason",
            "Blocked pending current support.",
        ],
    );
    assert_eq!(status(&f)["details"]["accepted"], adopted);
    prepare(&f, AFTER);
    approve(&f, AFTER);
    f.success("run", &[]);
    let second = f.commit("Observed selected sum-before-round policy");
    f.success(
        "accept",
        &[
            "--commit",
            &second,
            "--reason",
            "Explicitly accept the second reviewed candidate with fresh actual evidence.",
        ],
    );
    let current = status(&f);
    assert_eq!(current["details"]["accepted"]["source_commit"], second);
    assert!(
        contains_text(&current["details"]["history"], &first),
        "first accepted revision remains history"
    );
    assert!(contains_text(&current["details"]["history"], &second));
    assert_eq!(
        current["details"]["choices"][0]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    f.ordinary_inputs_only();
}

#[test]
fn ambiguous_sources_targets_and_unsafe_output_require_concrete_choices_without_effects() {
    let f = Fixture::new("ambiguous-source");
    f.write("specs/duplicate.allium", &f.read("specs/round_each.allium"));
    setup(&f);
    let rejection = f.rejected(
        "alternatives",
        &[
            "--intent",
            "InvoiceTotals",
            "--candidate",
            "RoundEachLine",
            "--candidate",
            "RoundAfterSum",
            "--by",
            "policy-reviewer",
            "--kind",
            "human",
            "--reason",
            "Ambiguous source requires choice.",
        ],
    );
    assert!(
        rejection.contains("specs/round_each.allium")
            && rejection.contains("specs/duplicate.allium"),
        "show full ambiguous source options: {rejection}"
    );
    assert!(status(&f)["details"]["choices"]
        .as_array()
        .unwrap()
        .is_empty());
    relate(&f);
    choose(&f, EACH);
    prepare(&f, EACH);
    approve(&f, EACH);
    configure(&f, "other-python", "10000");
    f.rejected("run", &[]);
    let before = status(&f);
    let source = f.read("specs/round_after.allium");
    f.rejected(
        "choose",
        &[
            "--intent",
            INTENT,
            "--candidate",
            AFTER,
            "--by",
            "policy-reviewer",
            "--kind",
            "human",
            "--reason",
            "The protected output must reject before this choice.",
            "--output",
            "specs/round_after.allium",
        ],
    );
    assert_eq!(f.read("specs/round_after.allium"), source);
    let after = status(&f);
    assert_eq!(before["details"]["choices"], after["details"]["choices"]);
    assert_eq!(before["details"]["history"], after["details"]["history"]);
    assert_eq!(
        before["details"]["observations"],
        after["details"]["observations"]
    );
}

#[test]
fn invalid_setup_has_no_publication_and_existing_authored_catalog_survives_setup() {
    let invalid = Fixture::new("invalid-setup");
    invalid.rejected(
        "setup",
        &[
            "--target",
            "python",
            "--command",
            "python3",
            "--artifact",
            "../outside.py",
            "--adapter",
            "unittest",
        ],
    );
    assert!(!invalid.root.join("project.json").exists());
    assert!(!invalid.root.join("targets.json").exists());
    invalid.write("specs/broken.allium", "contract {\n");
    invalid.rejected("setup", &[]);
    assert!(!invalid.root.join("project.json").exists());

    // Explicit existing-layout boundary fixture, distinct from the no-JSON ordinary path.
    let existing = Fixture::new("authored-catalog");
    setup(&existing);
    let catalog = json!({"schema":"intent-catalog/1", "goals":[{"id":"retained.organization.goal","revision":1,"name":"Accounting policy","meaning":"Existing reviewed organizational meaning; do not replace with inferred Allium prose."}],"refinements":[]});
    let bytes = serde_json::to_vec_pretty(&catalog).unwrap();
    fs::write(existing.root.join("authored-catalog.json"), &bytes).unwrap();
    let mut project: Value =
        serde_json::from_slice(&fs::read(existing.root.join("project.json")).unwrap()).unwrap();
    project["catalogs"]
        .as_array_mut()
        .unwrap()
        .push(json!("authored-catalog.json"));
    fs::write(
        existing.root.join("project.json"),
        serde_json::to_vec_pretty(&project).unwrap(),
    )
    .unwrap();
    existing.success("setup", &[]);
    relate(&existing);
    assert_eq!(
        fs::read(existing.root.join("authored-catalog.json")).unwrap(),
        bytes
    );
    let current: Value =
        serde_json::from_slice(&fs::read(existing.root.join("project.json")).unwrap()).unwrap();
    assert!(current["catalogs"]
        .as_array()
        .unwrap()
        .contains(&json!("authored-catalog.json")));
}

#[test]
fn explicit_source_move_preserves_justified_identity_and_ambiguous_move_never_guesses() {
    let f = Fixture::new("source-move");
    ready(&f, EACH);
    let project: Value =
        serde_json::from_slice(&fs::read(f.root.join("project.json")).unwrap()).unwrap();
    let identity = project["identities"][EACH].clone();
    assert!(
        identity.is_string(),
        "supporting identity is generated without caller bookkeeping"
    );
    fs::rename(
        f.root.join("specs/round_each.allium"),
        f.root.join("specs/per_line.allium"),
    )
    .unwrap();
    f.success(
        "setup",
        &[
            "--spec",
            "specs/invoice.allium",
            "--spec",
            "specs/per_line.allium",
            "--spec",
            "specs/round_after.allium",
        ],
    );
    let moved: Value =
        serde_json::from_slice(&fs::read(f.root.join("project.json")).unwrap()).unwrap();
    assert_eq!(
        moved["identities"]["specs/per_line.allium#Contract:RoundEachLine"],
        identity
    );
    assert!(moved["identities"].get(EACH).is_none());
    let current = status(&f);
    assert!(contains_text(
        &current["details"]["choices"],
        "specs/per_line.allium"
    ));
    assert_ne!(
        review_state(&current, "specs/per_line.allium#Contract:RoundEachLine"),
        Some("approved"),
        "source navigation change still invalidates prior inspection/review scope"
    );
    f.ordinary_inputs_only();

    let ambiguous = Fixture::new("ambiguous-move");
    setup(&ambiguous);
    relate(&ambiguous);
    let before = fs::read(ambiguous.root.join("project.json")).unwrap();
    let source = ambiguous.read("specs/round_each.allium");
    fs::remove_file(ambiguous.root.join("specs/round_each.allium")).unwrap();
    ambiguous.write("specs/one.allium", &source);
    ambiguous.write("specs/two.allium", &source);
    let output = ambiguous.author(
        "setup",
        &[
            "--spec",
            "specs/invoice.allium",
            "--spec",
            "specs/one.allium",
            "--spec",
            "specs/two.allium",
            "--spec",
            "specs/round_after.allium",
        ],
        true,
    );
    assert!(
        !output.status.success(),
        "ambiguous identity move is a blocked mutation"
    );
    let explanation = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        explanation.contains("specs/one.allium") && explanation.contains("specs/two.allium"),
        "name concrete move options: {explanation}"
    );
    assert_eq!(
        fs::read(ambiguous.root.join("project.json")).unwrap(),
        before,
        "ambiguous source must not publish guessed scope/identity"
    );
}

#[test]
fn changed_selection_blocks_review_with_ordered_repair_guidance() {
    let f = Fixture::new("stale-selection");
    setup(&f);
    relate(&f);
    choose(&f, EACH);
    prepare(&f, EACH);
    let original = f.read("specs/round_each.allium");
    f.write(
        "specs/round_each.allium",
        &original.replace("Return zero for no lines.", "Return zero for empty input."),
    );
    let output = f.author(
        "review",
        &[
            "--candidate",
            EACH,
            "--target",
            "python",
            "--by",
            "independent-reviewer",
            "--kind",
            "agent",
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["details"]["gate"]["diagnostics"][0]["code"],
        "selection_stale"
    );
    let repairs = value["details"]["repair_commands"].as_array().unwrap();
    assert!(repairs
        .iter()
        .all(|r| r.as_str().unwrap().contains("--root")));
    assert!(repairs[0].as_str().unwrap().starts_with("intent choose"));
    assert!(repairs[1].as_str().unwrap().starts_with("intent tests"));
    assert!(repairs[2].as_str().unwrap().starts_with("intent review"));
    let status = f.author("status", &[], false);
    assert!(status.status.success());
    assert!(String::from_utf8_lossy(&status.stdout).contains("intent choose"));
}
