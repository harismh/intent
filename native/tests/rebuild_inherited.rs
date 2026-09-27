//! Source: CurrentHeadsAndPolicyFloor, ExistingWorkflowUsesTheSameCore, PreserveExactGitAdoption.
//! An accepted baseline retains its hold after the candidate omits local records.
mod rebuild_support;
#[path = "support/review_fixture.rs"]
mod review_fixture;
#[path = "support/work_fixture.rs"]
mod work_fixture;
use rebuild_support::strings;
use serde_json::{json, Value};
use std::fs;
use work_fixture::WorkFixture;

fn blocked(work: &WorkFixture, args: &[String]) -> Value {
    let result = work.repo.raw(args);
    assert!(
        matches!(result.status.code(), Some(1 | 2)),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked at"));
    let body = if result.stderr.is_empty() {
        &result.stdout
    } else {
        &result.stderr
    };
    let value: Value = serde_json::from_slice(body).unwrap();
    assert!(
        value["error"].is_object()
            || value["diagnostics"].is_array()
            || value["adoption"].is_string()
    );
    assert!(
        value.to_string().contains("inherited-currency-hold"),
        "{value}"
    );
    value
}

#[test]
fn omitted_local_records_cannot_erase_an_inherited_finding_or_deliver_a_host_goal() {
    let mut work = WorkFixture::new("inherited-hold");
    work.repo.core(
        "init",
        &json!({"root":work.repo.root,"project":"project.json"}),
    );
    let model = work.repo.root.join("implementations/python/python_app.py");
    let mut source = fs::read_to_string(&model).unwrap();
    source.push_str("\n_original_money_for_fixture = money\ndef money(amount, currency='USD'):\n    if currency == '': raise ValueError('Injected inherited fixture discrepancy')\n    return _original_money_for_fixture(amount, currency)\n");
    fs::write(&model, source).unwrap();
    let probe = work.repo.write("currency_probe.py", &format!(
        "import sys,unittest\nsys.path.insert(0,{:?})\nfrom python_app import money\nclass Case(unittest.TestCase):\n    def test_control(self): self.assertEqual(money(1,'USD')['currency'],'USD')\n    def test_empty(self): self.assertEqual(money(1,'')['currency'],'')\nif __name__=='__main__': unittest.main(verbosity=2)\n",
        model.parent().unwrap().to_str().unwrap()));
    let run = work.repo.core(
        "run",
        &json!({"id":"observed-currency-gap","subject":"money.value",
        "target":"python","argv":["python3","-B",probe],"cwd":work.repo.root,"timeout_ms":5000,
        "adapter":"unittest","inputs":[{"kind":"test","key":"currency-probe","path":probe},
            {"kind":"implementation","key":"money-code","path":model}]}),
    )["record"]
        .clone();
    assert_eq!(
        run["data"]["tests"],
        json!({"passed":1,"failed":1,"skipped":0,"total":2})
    );
    let pins = review_fixture::pins(&work.repo, &["money.value"]);
    let finding = work.repo.core("finding", &json!({"action":"open","id":"inherited-currency-hold",
        "subject":"money.value","target":"python","observed_revision":pins["money.value"],
        "evidence":[run["id"]],"counterexample":"Unrestricted String currency permits empty text but the implementation rejects it.",
        "blocking":true}))["record"].clone();
    assert_eq!(finding["data"]["status"], "open");
    work.prepare_repository();
    let accepted = work.accepted_basis();
    fs::remove_dir_all(&work.repo.store).unwrap();
    work.base = work
        .repo
        .commit("Candidate deliberately omits retained finding records");
    assert!(!work.repo.store.exists());
    work.create("omitted-record-work");
    let refs = work.git(&work.repo.root, &["show-ref"]);
    let repo = work.repo.root.to_str().unwrap();
    let (_attempt, attempt_path) = work.output(&strings(&[
        "git-propose",
        "--repository",
        repo,
        "--candidate",
        &work.base,
        "--kind",
        "policy",
        "--select",
        "billing.goal.issue=billing.refinement.issue",
        "--select",
        "arithmetic.goal.exact=arithmetic.refinement.sum",
    ]));
    let (evidence, evidence_path) = work.output(&strings(&[
        "git-verify",
        "--repository",
        repo,
        "--candidate",
        &work.base,
    ]));
    assert_eq!(evidence["summary"]["blocked"], 0);
    assert_eq!(evidence["summary"]["failing"], 0);
    assert_eq!(evidence["summary"]["passing-tests"], 22);
    blocked(
        &work,
        &strings(&[
            "git-review",
            "--repository",
            repo,
            "--attempt",
            attempt_path.to_str().unwrap(),
            "--evidence",
            evidence_path.to_str().unwrap(),
        ]),
    );
    blocked(
        &work,
        &strings(&[
            "git-adopt",
            "--repository",
            repo,
            "--attempt",
            attempt_path.to_str().unwrap(),
            "--evidence",
            evidence_path.to_str().unwrap(),
            "--reason",
            "Negative inherited-hold control must not publish",
        ]),
    );
    assert_eq!(work.accepted_basis(), accepted);
    assert_eq!(work.git(&work.repo.root, &["show-ref"]), refs);
    work.configure_host("forbidden-launch");
    let rejection = work.reject(&work.launch_args("omitted-record-work", "first", None));
    assert!(rejection.to_string().contains("inherited-currency-hold"));
    assert!(!work.captured_path("forbidden-launch").exists());
    assert!(!work.version_path("forbidden-launch").exists());
    assert!(work.show("omitted-record-work")["current_attempt"].is_null());
    assert_eq!(work.accepted_basis(), accepted);
    assert_eq!(work.git(&work.repo.root, &["show-ref"]), refs);
    assert_eq!(finding["id"], "inherited-currency-hold");
}
