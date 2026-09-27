//! Source: CurrentHeadsAndPolicyFloor, ExistingWorkflowUsesTheSameCore, PreserveHostFencing.
//! Authority judgments reach continuation without copying the owning checkout.
mod rebuild_support;
#[path = "support/review_fixture.rs"]
mod review_fixture;
#[path = "support/work_fixture.rs"]
mod work_fixture;
use rebuild_support::strings;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::PathBuf};
use work_fixture::{WorkFixture, FOCUS, RECONCILIATION, TEST};

fn successor(value: &Value, changes: &[(&str, Value)]) -> Value {
    let mut next = value.clone();
    next.as_object_mut().unwrap().remove("fingerprint");
    next["revision"] = json!(value["revision"].as_u64().unwrap() + 1);
    next["previous"] = value["fingerprint"].clone();
    for (key, value) in changes {
        next[*key] = value.clone();
    }
    next
}

fn codes(value: &Value) -> BTreeSet<String> {
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str().map(str::to_owned))
        .collect()
}

fn ordinary(work: &WorkFixture, focus: &[&str], expected: i32) -> Value {
    let mut args = strings(&[
        "review-check",
        "--root",
        work.repo.root.to_str().unwrap(),
        "--phase",
        "implementation",
    ]);
    for name in focus {
        args.extend(["--focus".to_owned(), (*name).to_owned()]);
    }
    args.extend(strings(&["--target", "python", "--target", "javascript"]));
    let value = work.repo.cli(&args, expected);
    assert_eq!(
        value["status"],
        if expected == 0 {
            "permitted"
        } else {
            "blocked"
        }
    );
    value
}

fn decision(work: &WorkFixture, identity: &str, focus: &[&str]) -> Value {
    let mut scope = focus.to_vec();
    scope.sort_unstable();
    review_fixture::record(
        &work.repo,
        json!({"schema":"intent-decision-revision/1","id":identity,
        "revision":1,"previous":null,"scope":scope,"definitions":review_fixture::pins(&work.repo,focus),
        "question":"Synthetic fixture policy requires an explicit choice.","options":["retain","replace"],
        "requires_human":true,"blocking":true,"status":"open","resolution":null,
        "reason":"Locally asserted test metadata, not an authenticated human judgment."}),
    )
}

fn actual_launch(work: &WorkFixture, attempt: &str, previous: Option<&str>) -> PathBuf {
    work.configure_host(attempt);
    work.launch("work", attempt, previous);
    let captured = work.captured(attempt);
    assert!(!captured["stdin"].as_str().unwrap().trim().is_empty());
    if previous.is_some() {
        assert!(captured["argv"].to_string().contains("resume"));
        assert!(captured["argv"]
            .to_string()
            .contains("fixture-session-0001"));
    }
    let status = work.show("work");
    let current = work.current(&status);
    assert_eq!(current["id"], attempt);
    assert_eq!(current["observation"]["outcome"], "succeeded");
    PathBuf::from(current["workspace"].as_str().unwrap())
}

fn scenario(review_case: bool) {
    let mut work = WorkFixture::new(if review_case {
        "imported-review"
    } else {
        "imported-decision"
    });
    work.repo.core(
        "init",
        &json!({"root":work.repo.root,"project":"project.json"}),
    );
    work.prepare_repository();
    work.create("work");
    let original_requirements = ordinary(&work, &FOCUS, 0)["requirements"].clone();
    let workspace = actual_launch(&work, "initial-approved", None);
    let workspace_head = work.git(&workspace, &["rev-parse", "HEAD"]);
    let workspace_governance = fs::read(workspace.join("review-governance.json")).unwrap();
    let telemetry = ["telemetry.record"];
    let telemetry_pins = review_fixture::pins(&work.repo, &telemetry);
    let work_pins = review_fixture::pins(&work.repo, &FOCUS);
    assert!(telemetry_pins
        .as_object()
        .unwrap()
        .keys()
        .all(|k| !work_pins.as_object().unwrap().contains_key(k)));
    let unrelated = decision(&work, "decision.telemetry", &telemetry);
    if review_case {
        let mut requirement = work.requirement.clone();
        requirement.as_object_mut().unwrap().remove("fingerprint");
        requirement["id"] = json!("need.telemetry");
        requirement["revision"] = json!(1);
        requirement["previous"] = Value::Null;
        requirement["scope"] = json!(telemetry);
        requirement["definitions"] = telemetry_pins;
        requirement["outcome"] = json!("Synthetic unrelated telemetry requirement.");
        review_fixture::record(&work.repo, requirement);
        let (baseline, _) = work.output(&strings(&[
            "review-baseline",
            "--root",
            work.repo.root.to_str().unwrap(),
            "--focus",
            telemetry[0],
            "--target",
            "python",
            "--target",
            "javascript",
            "--test",
            TEST,
            "--test",
            review_fixture::JAVASCRIPT_TEST,
            "--reconciliation",
            RECONCILIATION,
            "--test-author",
            "telemetry-test-author",
            "--test-author-kind",
            "agent",
        ]));
        let baseline = review_fixture::record(&work.repo, baseline);
        let mut telemetry_review = work.review.clone();
        telemetry_review
            .as_object_mut()
            .unwrap()
            .remove("fingerprint");
        telemetry_review["id"] = json!("review.telemetry");
        telemetry_review["revision"] = json!(1);
        telemetry_review["previous"] = Value::Null;
        telemetry_review["baseline"] = baseline["id"].clone();
        telemetry_review["verdict"] = json!("changes-requested");
        telemetry_review["summary"] =
            json!("Synthetic current adverse judgment about unrelated telemetry.");
        review_fixture::record(&work.repo, telemetry_review);
        work.review = review_fixture::record(&work.repo,successor(&work.review,&[
            ("verdict",json!("approved")),("summary",json!("Synthetic current approved successor on the same unchanged work baseline."))]));
    }
    let unrelated_gate = ordinary(&work, &telemetry, 1);
    let unrelated_codes = codes(&unrelated_gate);
    assert_eq!(
        unrelated_gate["decisions"][unrelated["id"].as_str().unwrap()],
        unrelated["fingerprint"]
    );
    assert!(unrelated_codes.contains("human_decision_required"));
    assert!(!unrelated_codes.contains("decision_stale"));
    if review_case {
        assert!(unrelated_codes.contains("review_not_approved"));
        assert!(!unrelated_codes.contains("review_stale"));
    }
    assert_eq!(
        ordinary(&work, &FOCUS, 0)["requirements"],
        original_requirements
    );
    let owning_test = work.repo.root.join(TEST);
    let owning_bytes = fs::read(&owning_test).unwrap();
    let workspace_test_bytes = fs::read(workspace.join(TEST)).unwrap();
    let mut changed = owning_bytes.clone();
    changed.extend_from_slice(
        b"\n# Uncommitted owning-checkout comment; isolated work inputs are unchanged.\n",
    );
    fs::write(&owning_test, changed).unwrap();
    let owning_gate = ordinary(&work, &FOCUS, 1);
    assert!(codes(&owning_gate).contains("review_stale"));
    assert_eq!(
        actual_launch(&work, "scoped-positive", Some("initial-approved")),
        workspace
    );
    assert_eq!(
        fs::read(workspace.join(TEST)).unwrap(),
        workspace_test_bytes
    );
    fs::write(&owning_test, owning_bytes).unwrap();
    work.git(&work.repo.root, &["status", "--porcelain"]);
    assert_eq!(
        fs::read(workspace.join("review-governance.json")).unwrap(),
        workspace_governance
    );
    let (adverse, needed) = if review_case {
        let adverse = review_fixture::record(
            &work.repo,
            successor(
                &work.review,
                &[
                    ("verdict", json!("changes-requested")),
                    (
                        "summary",
                        json!("Synthetic current adverse judgment for the same work baseline."),
                    ),
                ],
            ),
        );
        assert_eq!(adverse["baseline"], work.review["baseline"]);
        (adverse, "review_not_approved")
    } else {
        (
            decision(&work, "decision.current-work", &FOCUS),
            "human_decision_required",
        )
    };
    let blocked = ordinary(&work, &FOCUS, 1);
    assert_eq!(blocked["requirements"], original_requirements);
    let blocked_codes = codes(&blocked);
    assert!(blocked_codes.contains(needed), "{blocked}");
    if review_case {
        assert!(!blocked_codes.contains("review_stale"));
    }
    let before = work.show("work");
    work.configure_host("must-not-launch");
    let rejected =
        work.reject(&work.launch_args("work", "blocked-negative", Some("scoped-positive")));
    assert!(rejected.to_string().contains(needed));
    assert!(rejected
        .to_string()
        .contains(adverse["id"].as_str().unwrap()));
    assert_eq!(work.show("work"), before);
    assert_eq!(work.git(&workspace, &["rev-parse", "HEAD"]), workspace_head);
    assert_eq!(
        fs::read(workspace.join("review-governance.json")).unwrap(),
        workspace_governance
    );
    assert!(!work.captured_path("must-not-launch").exists());
}

#[test]
fn current_imported_adverse_review_blocks_continuation_while_unrelated_and_approved_heads_do_not() {
    scenario(true);
}

#[test]
fn current_imported_blocking_decision_reaches_continuation_without_copying_the_authority_checkout()
{
    scenario(false);
}
