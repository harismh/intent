//! Public regressions from the two Datalevin authoring trials.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::Value;
use std::fs;

fn project(f: &Fixture) -> Value {
    serde_json::from_slice(&fs::read(f.root.join("project.json")).unwrap()).unwrap()
}

#[test]
fn one_contract_can_be_selected_and_sent_to_independent_test_review() {
    let f = Fixture::new("single-contract");
    f.success("setup", &[
        "--namespace", "single-invoice", "--target", "python", "--command", "python3",
        "--arg=-B", "--arg=-m", "--arg", "unittest", "--arg", "discover",
        "--arg=-s", "--arg", "implementations", "--arg=-p", "--arg", "test_*.py",
        "--arg=-v", "--artifact", "implementations/invoice.py",
        "--artifact", "implementations/test_round_each.py",
        "--artifact", "implementations/assertion_support.py", "--adapter", "unittest",
    ]);
    let selector = "specs/round_each.allium#Contract:RoundEachLine";
    let selected = f.success("select", &[
        "--source", selector, "--by", "policy-author", "--kind", "agent",
        "--reason", "One explicit authored behavior is the selected implementation interpretation.",
    ]);
    assert_eq!(selected["details"]["selected"]["selector"], selector);
    assert!(selected["details"]["previous"].is_null());
    assert_eq!(selected["details"]["adopted"], false);
    let status = f.success("status", &["--history"]);
    assert_eq!(status["details"]["choices"][0]["candidates"].as_array().unwrap().len(), 1);
    assert_eq!(status["details"]["choices"][0]["selected"]["selector"], selector);
    assert!(status["next_action"].as_str().unwrap().contains("Prepare or independently review"));
    let history = status["details"]["history"].clone();
    f.success("select", &[
        "--source", selector, "--by", "policy-author", "--kind", "agent",
        "--reason", "One explicit authored behavior is the selected implementation interpretation.",
    ]);
    assert_eq!(f.success("status", &["--history"])["details"]["history"], history);
    let tests = f.success("tests", &[
        "--candidate", selector, "--target", "python", "--test",
        "implementations/test_round_each.py", "--helper", "implementations/assertion_support.py",
        "--case", "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
        "--by", "test-author", "--kind", "agent", "--reason",
        "The named native assertion distinguishes per-line rounding on two half-cent lines.",
    ]);
    assert_eq!(tests["state"], "needs-review");
    let inspection = f.success("review", &[
        "--candidate", selector, "--target", "python", "--by", "other-reviewer", "--kind", "agent",
    ]);
    assert!(inspection["details"]["tests"][0]["content"].as_str().unwrap().contains("test_two_half_cents"));
    let verdict = f.success("review", &[
        "--candidate", selector, "--target", "python", "--by", "other-reviewer", "--kind", "agent",
        "--verdict", "approved", "--summary", "The selected source and native assertion were inspected.",
        "--expectations", "Two half-cent lines must total two cents under per-line rounding.",
        "--coverage", "The named case covers the distinguishing example; broader arithmetic remains unproven.",
        "--observation", "The test imports the target function and checks a fixed expected Decimal value.",
        "--judgment", "This approval covers one finite counterexample, not every possible amount.",
    ]);
    assert_eq!(verdict["details"]["review_state"], "approved");
    assert_eq!(f.success("status", &[])["details"]["accepted"]["state"], "none");
}

#[test]
fn a_rule_or_surface_can_be_selected_without_a_contract_wrapper() {
    for (kind, selector) in [
        ("rule", "specs/replay.allium#Rule:CompleteEntry"),
        ("surface", "specs/replay.allium#Surface:ReplayCache"),
    ] {
        let f = Fixture::new(kind);
        f.write("specs/replay.allium", "-- allium: 3\nentity Entry { status: pending | done }\nrule CompleteEntry {\n    when: CompleteEntry(entry)\n    requires: entry.status = pending\n    ensures: entry.status = done\n}\nsurface ReplayCache {\n    provides: CompleteEntry(entry: Entry)\n}\n");
        f.write("implementations/replay.py", "def complete(entry):\n    return {**entry, 'status': 'done'}\n");
        f.write("implementations/test_replay.py", "import unittest\nfrom replay import complete\n\nclass ReplayTests(unittest.TestCase):\n    def test_completion(self):\n        self.assertEqual(complete({'status': 'pending'}), {'status': 'done'})\n");
        f.success("setup", &[
            "--spec", "specs/replay.allium", "--namespace", "replay", "--target", "python",
            "--command", "python3", "--arg=-B", "--arg=-m", "--arg", "unittest",
            "--arg", "discover", "--arg=-s", "--arg", "implementations", "--arg=-p",
            "--arg", "test_replay.py", "--arg=-v", "--artifact", "implementations/replay.py",
            "--artifact", "implementations/test_replay.py", "--adapter", "unittest",
        ]);
        let selected = f.success("select", &[
            "--source", selector, "--by", "author", "--kind", "agent",
            "--reason", "Review this one authored behavior directly.",
        ]);
        assert_eq!(selected["details"]["selected"]["selector"], selector);
        let status = f.success("status", &[]);
        assert_eq!(status["details"]["choices"][0]["selected"]["selector"], selector);
        if kind == "rule" {
            let proposed = f.success("tests", &[
                "--candidate", selector, "--target", "python", "--test",
                "implementations/test_replay.py", "--case", "test_replay.ReplayTests.test_completion",
                "--by", "test-author", "--kind", "agent", "--reason",
                "The native assertion checks the rule's pending-to-done transition.",
            ]);
            assert_eq!(proposed["state"], "needs-review");
            let inspection = f.success("review", &[
                "--candidate", selector, "--target", "python", "--by", "reviewer", "--kind", "agent",
            ]);
            assert!(inspection["details"]["sources"][0]["content"].as_str().unwrap().contains("CompleteEntry"));
        }
    }
}

#[test]
fn selected_behavior_without_a_target_points_to_target_setup() {
    let f = Fixture::new("single-no-target");
    f.success("setup", &["--spec", "specs/round_each.allium", "--namespace", "single-invoice"]);
    f.success("select", &[
        "--source", "RoundEachLine", "--by", "author", "--kind", "agent",
        "--reason", "This one behavior is ready for test design.",
    ]);
    let status = f.success("status", &[]);
    assert!(status["next_action"].as_str().unwrap().contains("Configure an implementation target"));
    assert_eq!(status["details"]["workflow"]["activity"], "needs_target");
}

fn questions(a: &str, b: &str, c: Option<&str>) -> String {
    let mut result = format!("-- allium: 3\nopen question \"{a}\"\nopen question \"{b}\"\n");
    if let Some(c) = c {
        result.push_str(&format!("open question \"{c}\"\n"));
    }
    result
}

#[test]
fn removing_a_named_rule_retires_only_that_locator() {
    let f = Fixture::new("named-delete");
    let first = "-- allium: 3\nentity Entry { status: pending | done }\nrule First {\n    when: First(entry)\n    requires: entry.status = pending\n    ensures: entry.status = done\n}\n";
    let second = "rule Second {\n    when: Second(entry)\n    requires: entry.status = pending\n    ensures: entry.status = done\n}\n";
    f.write("specs/rules.allium", &format!("{first}{second}"));
    f.success("setup", &["--spec", "specs/rules.allium", "--namespace", "rules"]);
    let before = project(&f);
    f.write("specs/rules.allium", first);
    f.success("setup", &[]);
    let after = project(&f);
    assert_eq!(after["identities"]["specs/rules.allium#Rule:First"], before["identities"]["specs/rules.allium#Rule:First"]);
    assert!(after["identities"].get("specs/rules.allium#Rule:Second").is_none());
    f.success("status", &[]);
}

#[test]
fn deleting_a_middle_question_preserves_survivor_identity_and_history() {
    let f = Fixture::new("question-delete");
    f.write("specs/questions.allium", &questions("First?", "Removed?", Some("Survivor?")));
    f.success("setup", &["--spec", "specs/questions.allium", "--namespace", "questions"]);
    let before = project(&f);
    let old_removed = before["identities"]["specs/questions.allium#OpenQuestion:1"].clone();
    let old_survivor = before["identities"]["specs/questions.allium#OpenQuestion:2"].clone();
    f.write("specs/questions.allium", &questions("First?", "Survivor?", None));
    f.success("setup", &[]);
    let after = project(&f);
    assert_eq!(after["identities"]["specs/questions.allium#OpenQuestion:1"], old_survivor);
    assert!(after["identities"].get("specs/questions.allium#OpenQuestion:2").is_none());
    assert!(!after["identities"].as_object().unwrap().values().any(|id| id == &old_removed));
    f.success("status", &[]);
    f.success("setup", &[]);
    assert_eq!(project(&f), after);
    let revision = fs::read_to_string(f.root.join("intent-records/HEAD")).unwrap();
    let head: Value = serde_json::from_slice(&fs::read(f.root.join("intent-records/heads").join(format!("{}.json", revision.trim()))).unwrap()).unwrap();
    assert!(head["initial_identities"].get(old_removed.as_str().unwrap()).is_some(), "retired question history remains retained");
}

#[test]
fn reordering_questions_preserves_each_identity_without_guessing_by_index() {
    let f = Fixture::new("question-reorder");
    f.write("specs/questions.allium", &questions("First?", "Second?", Some("Third?")));
    f.success("setup", &["--spec", "specs/questions.allium", "--namespace", "questions"]);
    let before = project(&f);
    f.write("specs/questions.allium", &questions("Third?", "First?", Some("Second?")));
    f.success("setup", &[]);
    let after = project(&f);
    for (new, old) in [(0, 2), (1, 0), (2, 1)] {
        assert_eq!(
            after["identities"][format!("specs/questions.allium#OpenQuestion:{new}")],
            before["identities"][format!("specs/questions.allium#OpenQuestion:{old}")],
        );
    }
    f.success("status", &[]);
    f.success("setup", &[]);
    assert_eq!(project(&f), after);
}

#[test]
fn inserting_a_question_gives_it_a_fresh_identity_without_reusing_shifted_history() {
    let f = Fixture::new("question-insert");
    f.write("specs/questions.allium", &questions("First?", "Second?", None));
    f.success("setup", &["--spec", "specs/questions.allium", "--namespace", "questions"]);
    let before = project(&f);
    f.write("specs/questions.allium", &questions("New?", "First?", Some("Second?")));
    f.success("setup", &[]);
    let after = project(&f);
    assert_eq!(after["identities"]["specs/questions.allium#OpenQuestion:1"], before["identities"]["specs/questions.allium#OpenQuestion:0"]);
    assert_eq!(after["identities"]["specs/questions.allium#OpenQuestion:2"], before["identities"]["specs/questions.allium#OpenQuestion:1"]);
    let inserted = &after["identities"]["specs/questions.allium#OpenQuestion:0"];
    assert_ne!(inserted, &before["identities"]["specs/questions.allium#OpenQuestion:0"]);
    assert_ne!(inserted, &before["identities"]["specs/questions.allium#OpenQuestion:1"]);
    f.success("setup", &[]);
    assert_eq!(project(&f), after, "unchanged setup preserves the new identity");
    f.success("status", &[]);
}

#[test]
fn unreviewed_insert_does_not_attach_its_identity_to_a_different_question() {
    let f = Fixture::new("question-insert-reorder");
    f.write("specs/questions.allium", &questions("First?", "Second?", None));
    f.success("setup", &["--spec", "specs/questions.allium", "--namespace", "questions"]);
    f.write("specs/questions.allium", &questions("New?", "First?", Some("Second?")));
    f.success("setup", &[]);
    let inserted = project(&f)["identities"]["specs/questions.allium#OpenQuestion:0"].clone();
    f.write("specs/questions.allium", &questions("Second?", "New?", Some("First?")));
    f.success("setup", &[]);
    let after = project(&f);
    assert!(!after["identities"].as_object().unwrap().values().any(|id| id == &inserted));
    f.success("status", &[]);
}

#[test]
fn ambiguous_positional_match_blocks_without_changing_identity_map() {
    let f = Fixture::new("question-ambiguous");
    f.write("specs/questions.allium", &questions("First?", "Second?", None));
    f.success("setup", &["--spec", "specs/questions.allium", "--namespace", "questions"]);
    let before = fs::read(f.root.join("project.json")).unwrap();
    f.write("specs/questions.allium", &questions("First?", "First?", Some("Second?")));
    let error = f.rejected("setup", &[]);
    assert!(error.contains("Ambiguous positional identity"), "{error}");
    assert_eq!(fs::read(f.root.join("project.json")).unwrap(), before);
}
