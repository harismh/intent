//! Source: DurableFindingsAndCompletion.CompletionMatchesPurpose and ReferencedGreenfieldWork.
//! Passing a task is a statement about its deliverable; these tests never substitute it for adoption.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::json;

fn authored(
    f: &Fixture,
    id: &str,
    kind: &str,
    subject: &str,
    data: serde_json::Value,
) -> serde_json::Value {
    f.core("record",&json!({"id":id,"kind":kind,"subject":subject,"inputs":[],"evidence":[],"limits":[],"data":data}))["record"].clone()
}

#[test]
fn targetless_elicitation_completes_with_retained_question_but_does_not_permit_implementation() {
    let f = Fixture::new("greenfield");
    f.cli(&strings(&["init", "--root", f.root.to_str().unwrap()]), 0);
    let need = authored(
        &f,
        "need",
        "requirement",
        "unknown-feature",
        json!({"summary":"Clarify the desired outcome before selecting a target","references":[]}),
    );
    let question = authored(
        &f,
        "open-question",
        "question",
        "unknown-feature",
        json!({"question":"Which observable outcome is wanted?","blocking":true}),
    );
    let task = f.core(
        "task",
        &json!({"id":"clarify","purpose":"elicitation","subject":"unknown-feature",
        "requirements":[need["id"]],"findings":[],"dependencies":[]}),
    )["record"]
        .clone();
    let discovery = f.core(
        "gate",
        &json!({"boundary":"discovery","subject":"unknown-feature"}),
    );
    assert_eq!(discovery["gate"]["outcome"], "permitted");
    let implementation = f.core(
        "gate",
        &json!({"boundary":"implementation","subject":"unknown-feature"}),
    );
    assert_eq!(implementation["gate"]["outcome"], "blocked");
    assert!(!implementation["gate"]["diagnostics"]
        .as_array()
        .unwrap()
        .is_empty());
    f.reject(
        "complete",
        &json!({"id":"clarify","expected_revision":task["revision"],"done":true,"summary":"Done"}),
    );
    let request = f.json(
        "complete-request.json",
        &json!({"id":"clarify","expected_revision":task["revision"],"deliverable":question["id"],
        "limits":["The question remains unresolved; no implementation or adoption is claimed."]}),
    );
    let complete = f.cli(
        &strings(&[
            "complete",
            "--root",
            f.root.to_str().unwrap(),
            "--input",
            request.to_str().unwrap(),
        ]),
        0,
    );
    assert_eq!(complete["record"]["data"]["status"], "completed");
    let after = f.core(
        "gate",
        &json!({"boundary":"implementation","subject":"unknown-feature"}),
    );
    assert_eq!(
        after["gate"]["outcome"], "blocked",
        "Elicitation completion cannot resolve the question or map a target"
    );
    assert!(
        !f.root.join(".git").exists(),
        "Preparatory work must not invent Git adoption authority"
    );
}

#[test]
fn failed_experiment_completes_from_actual_observation_and_rejects_wrong_scope_or_kind() {
    let f = Fixture::new("experiment-completion");
    f.cli(&strings(&["init", "--root", f.root.to_str().unwrap()]), 0);
    let task = f.core(
        "task",
        &json!({"id":"experiment","purpose":"experiment","subject":"latency-idea",
        "requirements":[],"findings":[],"dependencies":[]}),
    )["record"]
        .clone();
    let question = authored(
        &f,
        "question",
        "question",
        "latency-idea",
        json!({"question":"Will it work?","blocking":false}),
    );
    f.reject("complete",&json!({"id":"experiment","expected_revision":task["revision"],"deliverable":question["id"],"limits":["Wrong purpose"]}));
    let mut observation = serde_json::Value::Null;
    for (id, subject) in [("other-run", "unrelated"), ("failed-run", "latency-idea")] {
        let request=f.json(&format!("{id}.json"),&json!({"id":id,"subject":subject,
            "argv":["python3","-c","import sys; print('negative experimental result'); sys.exit(7)"],
            "cwd":f.root,"timeout_ms":5000,"adapter":"exit_status","inputs":[]}));
        let result = f.cli(
            &strings(&[
                "run",
                "--root",
                f.root.to_str().unwrap(),
                "--input",
                request.to_str().unwrap(),
            ]),
            0,
        );
        assert_eq!(result["record"]["data"]["outcome"], "failed");
        assert_eq!(result["record"]["data"]["exit_code"], 7);
        if subject == "unrelated" {
            f.reject("complete",&json!({"id":"experiment","expected_revision":task["revision"],"deliverable":id,"limits":["Wrong scope"]}));
        } else {
            observation = result["record"].clone();
        }
    }
    let complete=f.core("complete",&json!({"id":"experiment","expected_revision":task["revision"],"deliverable":observation["id"],
        "limits":["The experimental command failed; this is evidence only, not success of the idea."]}));
    assert_eq!(complete["record"]["data"]["status"], "completed");
    assert_ne!(complete["record"]["revision"], task["revision"]);
    f.reject("complete",&json!({"id":"experiment","expected_revision":complete["record"]["revision"],"deliverable":observation["id"],"limits":[]}));
}

#[test]
fn negative_review_is_valid_review_completion_and_unbound_delivery_cannot_be_fabricated() {
    let f = Fixture::new("review-purpose");
    f.core("init", &json!({"root":f.root}));
    let verdict = authored(
        &f,
        "negative-review",
        "implementation_review",
        "proposed-feature",
        json!({"verdict":"changes_requested",
        "reviewer":{"kind":"agent","id":"synthetic-reviewer"},"summary":"The proposed implementation misses the source obligation.","resolved_findings":[]}),
    );
    let review = f.core(
        "task",
        &json!({"id":"review-task","purpose":"review","subject":"proposed-feature",
        "requirements":[],"findings":[],"dependencies":[]}),
    )["record"]
        .clone();
    let complete=f.core("complete",&json!({"id":"review-task","expected_revision":review["revision"],"deliverable":verdict["id"],
        "limits":["Review delivered a negative verdict; no implementation acceptance."]}));
    assert_eq!(complete["record"]["data"]["status"], "completed");
    let dependent = f.core(
        "task",
        &json!({"id":"dependent-review","purpose":"review","subject":"proposed-feature",
        "requirements":[],"findings":[],"dependencies":["review-task"]}),
    );
    assert_eq!(dependent["record"]["data"]["status"], "open");
    f.reject("task",&json!({"id":"invented-delivery","purpose":"delivery","subject":"proposed-feature",
        "requirements":[],"findings":[],"dependencies":[],"work_id":"not-an-authoritative-work-definition"}));
    f.reject(
        "record",
        &json!({"id":"invented-adoption","kind":"adoption","subject":"proposed-feature",
        "inputs":[],"evidence":[verdict["id"]],"limits":[],"data":{"adoption":"adopted"}}),
    );
    f.reject(
        "task",
        &json!({"id":"dangling-task","purpose":"review","subject":"proposed-feature",
        "requirements":[],"findings":[],"dependencies":["nonexistent-prerequisite"]}),
    );
    let adoption = f.core(
        "gate",
        &json!({"boundary":"adoption","subject":"proposed-feature"}),
    );
    assert_eq!(adoption["gate"]["outcome"], "blocked");
}

#[test]
fn task_cancellation_is_a_terminal_disposition_and_never_completes_a_dependency() {
    let f = Fixture::new("task-cancellation");
    f.core("init", &json!({"root":f.root}));
    let question = authored(
        &f,
        "known-question",
        "question",
        "planned-work",
        json!({"question":"Retained open issue","blocking":false}),
    );
    let first = f.core(
        "task",
        &json!({"id":"prerequisite","purpose":"elicitation","subject":"planned-work",
        "requirements":[],"findings":[],"dependencies":[]}),
    )["record"]
        .clone();
    assert_eq!(first["data"]["status"], "open");
    let dependent = f.core(
        "task",
        &json!({"id":"dependent","purpose":"elicitation","subject":"planned-work",
        "requirements":[],"findings":[],"dependencies":["prerequisite"]}),
    )["record"]
        .clone();
    let fulfilled = f.core(
        "task",
        &json!({"id":"fulfilled-prerequisite","purpose":"elicitation","subject":"planned-work",
        "requirements":[],"findings":[],"dependencies":[]}),
    )["record"]
        .clone();
    let fulfilled = f.core("complete", &json!({"id":"fulfilled-prerequisite","expected_revision":fulfilled["revision"],
        "deliverable":question["id"],"limits":["The prerequisite has a purpose-matching deliverable."]}));
    assert_eq!(fulfilled["record"]["data"]["status"], "completed");
    let valid_dependent = f.core(
        "task",
        &json!({"id":"valid-dependent","purpose":"elicitation","subject":"planned-work",
        "requirements":[],"findings":[],"dependencies":["fulfilled-prerequisite"]}),
    )["record"]
        .clone();
    let valid_completion = f.core("complete", &json!({"id":"valid-dependent","expected_revision":valid_dependent["revision"],
        "deliverable":question["id"],"limits":["Completed dependencies permit a matching deliverable."]}));
    assert_eq!(valid_completion["record"]["data"]["status"], "completed");
    f.reject(
        "task-cancel",
        &json!({"id":"prerequisite","expected_revision":first["revision"],"reason":""}),
    );
    let cancelled=f.core("task-cancel",&json!({"id":"prerequisite","expected_revision":first["revision"],"reason":"Explicit fixture cancellation"}))["record"].clone();
    assert_eq!(cancelled["data"]["status"], "cancelled");
    assert_eq!(cancelled["predecessor"], first["revision"]);
    assert!(
        cancelled["data"]["completion"].is_null(),
        "Cancellation is not a purpose-matching deliverable"
    );
    f.reject("complete",&json!({"id":"dependent","expected_revision":dependent["revision"],"deliverable":question["id"],"limits":["Cancelled prerequisite remains unfulfilled"]}));
    f.reject("complete",&json!({"id":"prerequisite","expected_revision":cancelled["revision"],"deliverable":question["id"],"limits":[]}));
    f.reject("task-cancel",&json!({"id":"prerequisite","expected_revision":cancelled["revision"],"reason":"Terminal cancellation cannot repeat"}));
    f.reject("task",&json!({"id":"prerequisite","purpose":"elicitation","subject":"planned-work","requirements":[],"findings":[],"dependencies":[]}));
}
