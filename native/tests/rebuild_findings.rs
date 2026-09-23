//! Source: DurableFindingsAndCompletion plus SharedDependenciesAndGates.
//! Synthetic fixture reviews test local validation, not independent review authenticity.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::{json, Value};

const BAD: &str = "def money(amount, currency):\n    if not currency: raise ValueError('empty currency rejected')\n    return {'amount': amount, 'currency': currency}\n";
const GOOD: &str =
    "def money(amount, currency):\n    return {'amount': amount, 'currency': currency}\n";
const TESTS: &str = "import unittest\nfrom money import money\nclass CurrencyCase(unittest.TestCase):\n    def test_usd_control(self): self.assertEqual(money(1, 'USD')['currency'], 'USD')\n    def test_empty_currency(self): self.assertEqual(money(1, '')['currency'], '')\nif __name__ == '__main__': unittest.main(verbosity=2)\n";

fn fixture(label: &str) -> Fixture {
    let f = Fixture::new(label);
    f.write("app/money.py", BAD);
    f.write("app/test_money.py", TESTS);
    f.write(
        "money.allium",
        "-- allium: 3\nvalue Money {\n    amount: Decimal\n    currency: String\n}\n",
    );
    f.init_git();
    f.commit("Synthetic Money source and ordinary native tests");
    f.core("init", &json!({"root":f.root}));
    f
}
fn run(f: &Fixture, id: &str) -> Value {
    f.core(
        "run",
        &json!({"id":id,"subject":"Money","target":"python",
        "argv":["python3","-m","unittest","discover","-s","app","-v"],
        "cwd":f.root,"adapter":"unittest","timeout_ms":5000,
        "inputs":[{"kind":"source","key":"money-source","path":"money.allium"},
                  {"kind":"test","key":"currency-cases","path":"app/test_money.py"},
                  {"kind":"implementation","key":"money-code","path":"app/money.py"}]}),
    )["record"]
        .clone()
}
fn open(f: &Fixture, observation: &Value, id: &str) -> Value {
    let source_revision = observation["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|input| input["key"] == "money-source")
        .unwrap()["digest"]
        .clone();
    f.core("finding", &json!({"action":"open","id":id,"subject":"Money","target":"python",
        "observed_revision":source_revision,"evidence":[observation["id"]],
        "counterexample":"Currency is String with no nonempty constraint; empty string must remain permitted.","blocking":true}))["record"].clone()
}
fn findings(f: &Fixture) -> Value {
    let snapshot = f.core("snapshot", &json!({}));
    f.core(
        "query",
        &json!({"snapshot":snapshot["snapshot"]["id"],"kind":"findings",
        "subject":"Money","target":"python","max_bytes":65536}),
    )
}
fn current_finding(f: &Fixture, id: &str) -> Value {
    findings(f)["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["id"] == id)
        .expect("persisted current finding")
        .clone()
}
fn resolution_review(f: &Fixture, id: &str, observation: &Value, finding_id: &str) -> Value {
    f.core("record", &json!({"id":id,"kind":"implementation_review","subject":"Money","target":"python",
        "inputs":[{"kind":"source","key":"money-source","path":"money.allium"},
                  {"kind":"test","key":"currency-cases","path":"app/test_money.py"},
                  {"kind":"implementation","key":"money-code","path":"app/money.py"}],
        "evidence":[observation["id"]],"limits":["Synthetic fixture judgment; not an authenticated reviewer"],
        "data":{"verdict":"approved","reviewer":{"kind":"agent","id":"fixture-independent-reviewer"},
                "summary":"The unchanged empty-currency assertion and USD control now pass after the correction.",
                "resolved_findings":[finding_id]}}))["record"].clone()
}

#[test]
fn findings_survive_restart_green_runs_and_explicit_blocking_deferral() {
    let f = fixture("durable-finding");
    let red = run(&f, "empty-currency-before");
    assert_eq!(red["data"]["outcome"], "failed");
    assert_eq!(
        red["data"]["tests"]["passed"], 1,
        "USD positive control actually ran"
    );
    assert_eq!(red["data"]["tests"]["failed"], 1);
    let finding = open(&f, &red, "empty-currency");
    assert_eq!(finding["data"]["status"], "open");
    assert_eq!(current_finding(&f, "empty-currency"), finding);
    f.write("app/money.py", GOOD);
    f.commit("Correct the implementation to permit the existing String domain");
    let green = run(&f, "empty-currency-after");
    assert_eq!(green["data"]["outcome"], "succeeded");
    assert_eq!(green["data"]["tests"]["total"], 2);
    assert_eq!(
        current_finding(&f, "empty-currency"),
        finding,
        "A green run must not mutate a finding"
    );
    f.reject(
        "finding",
        &json!({"action":"defer","id":"empty-currency","expected_revision":finding["revision"],
        "reason":"Self-declare harmless while the transition is otherwise valid","blocking":false}),
    );
    assert_eq!(current_finding(&f, "empty-currency"), finding);
    let deferred = f.core("finding", &json!({"action":"defer","id":"empty-currency",
        "expected_revision":finding["revision"],"reason":"Explicitly keep the hold while review is pending."}))["record"].clone();
    assert_eq!(deferred["data"]["status"], "deferred");
    assert_eq!(deferred["data"]["blocking"], true);
    assert_eq!(current_finding(&f, "empty-currency"), deferred);
    f.reject(
        "finding",
        &json!({"action":"defer","id":"empty-currency","expected_revision":deferred["revision"],
        "reason":"Self-declare harmless","blocking":false}),
    );
    assert_eq!(current_finding(&f, "empty-currency"), deferred);
}

#[test]
fn resolving_requires_the_correction_and_current_counterexample_review_then_reopening_requires_new_evidence(
) {
    let f = fixture("resolve-reopen");
    let red = run(&f, "original-failure");
    let finding = open(&f, &red, "currency");
    f.write("app/money.py", GOOD);
    let correction = f.commit("Correct original counterexample without weakening tests");
    let green = run(&f, "corrected-run");
    let unsupported = json!({"action":"resolve","resolution_kind":"implementation_correction","id":"currency","expected_revision":finding["revision"],
        "reason":"A generic green run alone is insufficient","correcting_change":correction,"evidence":[green["id"]]});
    f.reject("finding", &unsupported);
    assert_eq!(current_finding(&f, "currency"), finding);
    let review = resolution_review(&f, "currency-review", &green, "currency");
    let mut missing_change = unsupported.clone();
    missing_change
        .as_object_mut()
        .unwrap()
        .remove("correcting_change");
    missing_change["evidence"] = json!([green["id"], review["id"]]);
    f.reject("finding", &missing_change);
    let resolved = f.core("finding", &json!({"action":"resolve","resolution_kind":"implementation_correction","id":"currency",
        "expected_revision":finding["revision"],"reason":"Actual correction and a scoped review address the original assertion.",
        "correcting_change":correction,"evidence":[green["id"],review["id"]]}))["record"].clone();
    assert_eq!(resolved["data"]["status"], "resolved");
    assert_eq!(current_finding(&f, "currency"), resolved);
    f.reject("finding", &json!({"action":"reopen","id":"currency","expected_revision":resolved["revision"],
        "reason":"No new evidence","evidence":[red["id"]],"counterexample":"Reusing the old failure is not a new observation."}));
    f.write("app/money.py", BAD);
    f.commit("Deliberately regress the fixture implementation");
    f.reject("finding", &json!({"action":"reopen","id":"currency","expected_revision":resolved["revision"],
        "reason":"Old observed bytes are current again, but the evidence is still historical",
        "evidence":[red["id"]],"counterexample":"Reusing the initial failure is not new evidence."}));
    assert_eq!(current_finding(&f, "currency"), resolved);
    let regression = run(&f, "fresh-regression");
    assert_eq!(regression["data"]["outcome"], "failed");
    let reopened = f.core(
        "finding",
        &json!({"action":"reopen","id":"currency","expected_revision":resolved["revision"],
        "reason":"New run observes the regression","evidence":[regression["id"]],
        "counterexample":"Empty currency is rejected again by the new implementation revision."}),
    )["record"]
        .clone();
    assert_eq!(reopened["data"]["status"], "open");
    assert_eq!(reopened["data"]["blocking"], true);
    assert_ne!(reopened["revision"], finding["revision"]);
    f.reject(
        "finding",
        &json!({"action":"defer","id":"currency","expected_revision":finding["revision"],
        "reason":"Stale writer must not replace the reopening"}),
    );
    assert_eq!(current_finding(&f, "currency"), reopened);
}
