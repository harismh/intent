//! Independent status feedback regression from EverydayAuthoring and COMMANDS.md.
//! A retained failure is history, not a new execution obligation once current support exists.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::Value;

const EACH: &str = "specs/round_each.allium#Contract:RoundEachLine";
const TEST: &str = "implementations/test_round_each.py";
const HELPER: &str = "implementations/assertion_support.py";
const IMPLEMENTATION: &str = "implementations/invoice.py";
const CASES: [&str; 5] = [
    "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
    "test_round_each.RoundEachLineTests.test_below_half_cents_round_individually",
    "test_round_each.RoundEachLineTests.test_every_line_and_input_order",
    "test_round_each.RoundEachLineTests.test_empty_lines",
    "test_round_each.RoundEachLineTests.test_largest_fixture_precision",
];

fn prepare_reviewed_candidate(f: &Fixture) {
    f.success("setup", &[
        "--namespace", "invoice-feedback", "--target", "python", "--command", "python3",
        "--arg=-B", "--arg=-m", "--arg", "unittest", "--arg", "discover",
        "--arg=-s", "--arg", "implementations", "--arg=-p", "--arg", "test_round_each.py",
        "--arg=-v", "--artifact", IMPLEMENTATION, "--artifact", TEST, "--artifact", HELPER,
        "--adapter", "unittest", "--timeout-ms", "10000",
    ]);
    f.success("alternatives", &[
        "--intent", "InvoiceTotals", "--candidate", "RoundEachLine", "--candidate", "RoundAfterSum",
        "--by", "feedback-policy-author", "--kind", "agent", "--reason",
        "The two declared rounding stages are competing interpretations of the same billable-lines intent.",
    ]);
    f.success("choose", &[
        "--intent", "InvoiceTotals", "--candidate", EACH, "--by", "feedback-policy-reviewer",
        "--kind", "human", "--reason", "Synthetic domain choice selects per-line rounding without adoption.",
    ]);
    let mut arguments = vec![
        "--candidate", EACH, "--target", "python", "--test", TEST, "--helper", HELPER,
        "--by", "feedback-test-author", "--kind", "agent", "--reason",
        "Five fixed Decimal cases discriminate the finite authored rounding policy; the helper also asserts exact decimal scale.",
    ];
    for case in CASES {
        arguments.extend(["--case", case]);
    }
    f.success("tests", &arguments);
    f.success("review", &[
        "--candidate", EACH, "--target", "python", "--by", "feedback-independent-reviewer", "--kind", "agent",
    ]);
    f.success("review", &[
        "--candidate", EACH, "--target", "python", "--by", "feedback-independent-reviewer", "--kind", "agent",
        "--verdict", "approved", "--summary", "Independent synthetic review of this exact finite test basis.",
        "--expectations", "Fixed half-cent, below-half, ordinary, empty and finite-boundary amounts match per-line half-up rounding.",
        "--coverage", "The five actual case identities cover selected finite examples and exact scale, not universal monetary behavior.",
        "--observation", "Real unittest assertions import target functions; expected amounts are fixed independently of implementation.",
        "--judgment", "Policy selection remains a distinct synthetic human judgment and review does not grant adoption.",
    ]);
}

fn status(f: &Fixture) -> Value {
    f.success("status", &["--candidate", EACH, "--target", "python", "--history"])
}

fn matching_observations(value: &Value) -> Vec<&Value> {
    value["details"]["observations"]
        .as_array().unwrap().iter()
        .filter(|item| item["candidate"]["selector"] == EACH && item["target"] == "python")
        .collect()
}

fn has_observation(value: &Value, outcome: &str, current: bool) -> bool {
    matching_observations(value).iter().any(|item| {
        item["outcome"] == outcome
            && if current {
                item["currentness"] == "current"
            } else {
                ["stale", "historical"].contains(&item["currentness"].as_str().unwrap())
            }
    })
}

fn next_actions(value: &Value) -> Vec<&str> {
    let mut actions: Vec<&str> = value["details"]["next_actions"]
        .as_array().unwrap().iter().map(|item| item.as_str().unwrap()).collect();
    if let Some(action) = value["next_action"].as_str() {
        actions.push(action);
    }
    actions
}

fn asks_for_execution(action: &str) -> bool {
    // Detect an instruction, not a noun such as "review the passing run".
    // No particular sentence or display layout is required by this finite check.
    let lowercase = action.to_lowercase();
    let normalized = lowercase.split(|character: char| !character.is_ascii_alphabetic())
        .filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    if ["no need to", "do not run", "do not rerun", "not required", "not necessary"]
        .iter().any(|negative| normalized.contains(negative)) {
        return false;
    }
    let directive = normalized.strip_prefix("please ").unwrap_or(&normalized);
    let verbs = ["run", "rerun", "re run", "execute", "reexecute", "re execute", "retest"];
    verbs.iter().any(|verb| directive == *verb || directive.starts_with(&format!("{verb} ")))
        || ["must", "need to", "needs to", "should"].iter().any(|modal|
            verbs.iter().any(|verb| normalized.contains(&format!("{modal} {verb}"))))
        || ["execution is required", "another run is required", "new run is needed"]
            .iter().any(|required| normalized.contains(required))
}

fn assert_review_and_selection_unchanged(value: &Value) {
    assert!(value["details"]["reviews"].as_array().unwrap().iter().any(|review|
        review["candidate"]["selector"] == EACH
            && review["target"] == "python" && review["state"] == "approved"),
        "implementation-only edits must preserve this independent test review");
    assert!(value["details"]["choices"].as_array().unwrap().iter().any(|choice|
        choice["selected"]["selector"] == EACH));
    assert_eq!(value["details"]["accepted"]["state"], "none");
}

fn retained_event(value: &Value, outcome: &str) -> Value {
    value["details"]["history"].as_array().unwrap().iter()
        .find(|event| event["summary"].as_str().is_some_and(|summary|
            summary.to_lowercase().contains(outcome)) && !event["record"].is_null())
        .unwrap_or_else(|| panic!("history must retain the actual {outcome} event and its record provenance"))
        .clone()
}

fn assert_event_retained(value: &Value, event: &Value) {
    assert!(value["details"]["history"].as_array().unwrap().contains(event),
        "preserve the earlier event's exact outcome, summary and record provenance: {event}");
}

#[test]
fn historical_stale_failure_does_not_require_rerun_when_current_passing_support_exists() {
    let f = Fixture::new("feedback-mixed-currentness");
    let source = f.read("specs/round_each.allium");
    let tests = f.read(TEST);
    let helper = f.read(HELPER);
    let correct = f.read(IMPLEMENTATION);
    let wrong = correct.replace(
        "return sum((line.quantize(CENT, rounding=ROUND_HALF_UP) for line in lines), ZERO)",
        "return sum(lines, ZERO).quantize(CENT, rounding=ROUND_HALF_UP)",
    );
    assert_ne!(wrong, correct, "the control must actually install the wrong rounding policy");
    f.write(IMPLEMENTATION, &wrong);
    prepare_reviewed_candidate(&f);

    let failed = f.author("run", &["--candidate", EACH, "--target", "python"], true);
    assert_eq!(failed.status.code(), Some(1));
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(failed["details"]["observation"]["outcome"], "failed");
    assert_eq!(failed["details"]["observation"]["tests"]["total"], 5);
    assert!(failed["details"]["observation"]["tests"]["failed"].as_u64().unwrap() > 0,
        "the initial failure must be actual assertions, not an unrelated preflight error");
    let failed_status = status(&f);
    assert!(has_observation(&failed_status, "failed", true));
    let failed_event = retained_event(&failed_status, "failed");

    f.write(IMPLEMENTATION, &correct);
    let needs_execution = status(&f);
    assert!(has_observation(&needs_execution, "failed", false));
    assert!(!matching_observations(&needs_execution).iter().any(|item| item["currentness"] == "current"));
    assert_event_retained(&needs_execution, &failed_event);
    assert_review_and_selection_unchanged(&needs_execution);
    assert!(next_actions(&needs_execution).iter().any(|action| asks_for_execution(action)),
        "implementation repair without current evidence must still request execution: {needs_execution}");

    let passed = f.success("run", &["--candidate", EACH, "--target", "python"]);
    assert_eq!(passed["details"]["observation"]["outcome"], "passed");
    assert_eq!(passed["details"]["observation"]["tests"]["passed"], 5);
    assert_eq!(passed["details"]["observation"]["tests"]["failed"], 0);
    assert_eq!(passed["details"]["observation"]["tests"]["total"], 5);
    let supported = status(&f);
    assert!(has_observation(&supported, "passed", true));
    assert!(has_observation(&supported, "failed", false));
    assert_event_retained(&supported, &failed_event);
    assert!(supported["details"]["next_command"].is_null(),
        "a real current passing observation awaiting adoption must not suggest prepare or run: {supported}");
    let supported_entry = supported["details"]["workflow"]["entries"].as_array().unwrap()
        .iter().find(|entry| entry["selected"] == true).unwrap();
    assert!(supported_entry["next_command"].is_null());
    assert!(supported_entry["next_action"].as_str().unwrap().contains("explicitly accept"));
    let passed_event = retained_event(&supported, "passed");
    assert_ne!(failed_event["record"], passed_event["record"]);
    assert_review_and_selection_unchanged(&supported);
    let human = f.author("status", &["--candidate", EACH, "--target", "python", "--history"], false);
    assert!(human.status.success());
    println!("CURRENT_SUPPORT_STATUS={supported}");
    println!("CURRENT_SUPPORT_HUMAN={}END_CURRENT_SUPPORT_HUMAN", String::from_utf8_lossy(&human.stdout));

    // Exercise the negative control before the final guidance assertion so a
    // failing old binary still demonstrates that the newest pass can go stale.
    f.append(IMPLEMENTATION, "\n# A subsequent implementation revision needs new execution evidence.\n");
    let invalidated = status(&f);
    assert!(has_observation(&invalidated, "passed", false));
    assert!(has_observation(&invalidated, "failed", false));
    assert!(!matching_observations(&invalidated).iter().any(|item| item["currentness"] == "current"));
    assert_event_retained(&invalidated, &failed_event);
    assert_event_retained(&invalidated, &passed_event);
    assert_review_and_selection_unchanged(&invalidated);
    assert!(next_actions(&invalidated).iter().any(|action| asks_for_execution(action)),
        "invalidating the current passing basis must restore execution guidance: {invalidated}");
    assert_eq!(f.read("specs/round_each.allium"), source);
    assert_eq!(f.read(TEST), tests);
    assert_eq!(f.read(HELPER), helper);
    f.ordinary_inputs_only();
    println!("INVALIDATED_STATUS={invalidated}");

    assert!(next_actions(&supported).iter().all(|action| !asks_for_execution(action)),
        "a current passing observation for this candidate and target already satisfies execution; retained older stale history must not invent a rerun: {:?}", next_actions(&supported));
}
