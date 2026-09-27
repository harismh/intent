//! Source: CompletionMatchesPurpose, ExistingWorkflowUsesTheSameCore, PreserveExactGitAdoption.
mod rebuild_support;
#[path = "support/review_fixture.rs"]
mod review_fixture;
#[path = "support/work_fixture.rs"]
mod work_fixture;
use rebuild_support::strings;
use serde_json::{json, Value};
use std::{fs, path::Path};
use work_fixture::WorkFixture;

fn rejected_core(work: &WorkFixture, operation: &str, request: &Value) -> Value {
    let output = work.repo.core_raw(operation, request);
    assert!(
        !output.status.success(),
        "{operation} unexpectedly succeeded"
    );
    let body = if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    };
    let value: Value = serde_json::from_slice(body).unwrap();
    assert!(value["error"]["code"].is_string(), "{value}");
    assert!(value["error"]["message"].is_string(), "{value}");
    value
}

#[test]
fn delivery_task_requires_the_actual_matching_git_acceptance_for_its_bound_work() {
    let mut work = WorkFixture::new("delivery");
    work.repo.core(
        "init",
        &json!({"root":work.repo.root,"project":"project.json"}),
    );
    work.prepare_repository();
    let earlier = work.adopt(&work.base);
    work.repo.write(
        "planned-revision.txt",
        "A distinct candidate with the same required behavior.\n",
    );
    work.base = work
        .repo
        .commit("Exact later candidate for the delivery task");
    work.create("work");
    let task = work.repo.core(
        "task",
        &json!({"id":"deliver-change","purpose":"delivery",
        "subject":"billing.refinement.issue","target":"python","requirements":[],
        "findings":[],"dependencies":[],"work_id":"work"}),
    )["record"]
        .clone();
    work.launch("work", "first", None);
    work.handoff("work");
    let accepted = work.adopt(&work.base);
    let completed_work = work.complete("work", &accepted);
    assert_eq!(completed_work["status"], "completed");
    assert_eq!(completed_work["completion"]["source_commit"], work.base);
    assert_eq!(completed_work["completion"]["accepted_basis"], accepted);
    assert_ne!(accepted, earlier);
    let mut request = json!({"id":"deliver-change","expected_revision":task["revision"],
        "deliverable":format!("accepted:{earlier}"),"limits":[]});
    rejected_core(&work, "complete", &request);
    request["deliverable"] = json!(format!("accepted:{accepted}"));
    let complete = work.repo.core("complete", &request)["record"].clone();
    assert_eq!(complete["data"]["status"], "completed");
    assert_eq!(complete["predecessor"], task["revision"]);
    assert_eq!(work.accepted_basis(), accepted);
    request["expected_revision"] = complete["revision"].clone();
    rejected_core(&work, "complete", &request);
}

#[test]
fn existing_work_continuation_rechecks_durable_authority_findings_before_host_delivery() {
    let mut work = WorkFixture::new("continuation");
    work.repo.core(
        "init",
        &json!({"root":work.repo.root,"project":"project.json"}),
    );
    work.prepare_repository();
    work.create("work");
    work.launch("work", "first", None);
    work.configure_host("second");
    work.launch("work", "second", Some("first"));
    let first = work.captured("first");
    let second = work.captured("second");
    assert!(!first["stdin"].as_str().unwrap().trim().is_empty());
    assert!(!second["stdin"].as_str().unwrap().trim().is_empty());
    assert!(second["argv"].to_string().contains("resume"));
    assert!(second["argv"].to_string().contains("fixture-session-0001"));
    let before = work.show("work");
    let current = work.current(&before);
    assert_eq!(current["observation"]["outcome"], "succeeded");
    let workspace = Path::new(current["workspace"].as_str().unwrap());
    let before_head = work.git(workspace, &["rev-parse", "HEAD"]);
    let model = work.repo.root.join("implementations/python/python_app.py");
    let mut source = fs::read_to_string(&model).unwrap();
    source.push_str("\n_original_money_for_fixture = money\ndef money(amount, currency='USD'):\n    if currency == '': raise ValueError('Injected isolated fixture discrepancy')\n    return _original_money_for_fixture(amount, currency)\n");
    fs::write(&model, source).unwrap();
    let probe = work.repo.write(".fixture-tests/empty_currency.py", &format!(
        "import sys,unittest\nsys.path.insert(0,{:?})\nfrom python_app import money\nclass CurrencyCase(unittest.TestCase):\n    def test_positive_control(self): self.assertEqual(money(1,'USD')['currency'],'USD')\n    def test_empty_currency(self): self.assertEqual(money(1,'')['currency'],'')\nif __name__=='__main__': unittest.main(verbosity=2)\n",
        model.parent().unwrap().to_str().unwrap()));
    let run = work.repo.core(
        "run",
        &json!({"id":"currency-counterexample","subject":"money.value",
        "target":"python","argv":["python3","-B",probe],"cwd":work.repo.root,"timeout_ms":5000,
        "adapter":"unittest","inputs":[{"kind":"test","key":"currency-probe","path":probe},
            {"kind":"implementation","key":"python-money","path":model}]}),
    )["record"]
        .clone();
    assert_eq!(run["data"]["outcome"], "failed");
    assert_eq!(run["data"]["tests"]["passed"], 1);
    assert_eq!(run["data"]["tests"]["failed"], 1);
    let pins = review_fixture::pins(&work.repo, &["money.value"]);
    let finding = work.repo.core("finding", &json!({"action":"open","id":"authority-currency-finding",
        "subject":"money.value","target":"python","observed_revision":pins["money.value"],
        "evidence":[run["id"]],"counterexample":"Money currency is String without a nonempty constraint, but empty currency raises.","blocking":true}))["record"].clone();
    assert_eq!(finding["data"]["status"], "open");
    let (evidence, _) = work.output(&strings(&[
        "verify",
        "--project",
        work.repo.root.join("project.json").to_str().unwrap(),
        "--manifest",
        work.repo.root.join("targets.json").to_str().unwrap(),
    ]));
    assert_eq!(evidence["summary"]["blocked"], 0);
    assert_eq!(evidence["summary"]["failing"], 0);
    work.configure_host("blocked-third");
    let rejection = work.reject(&work.launch_args("work", "third", Some("second")));
    assert!(rejection.to_string().contains("authority-currency-finding"));
    assert_eq!(work.git(workspace, &["rev-parse", "HEAD"]), before_head);
    assert_eq!(work.show("work")["current_attempt"], "second");
    assert!(!work.captured_path("blocked-third").exists());
}
