//! Source: DurableFindingsAndCompletion and the explicit Finding transition graph.
//! Domain counterexamples use a real native runner; decisions remain labeled local judgments.
mod rebuild_support;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rebuild_support::Fixture;
use serde_json::{json, Value};

const BAD: &str = "def money(currency):\n    if currency == '': raise ValueError('empty currency')\n    return currency\n";
const GOOD: &str = "def money(currency):\n    return currency\n";
const CASES: &str = "import unittest\nfrom money import money\nclass Case(unittest.TestCase):\n    def test_control(self): self.assertEqual(money('USD'),'USD')\n    def test_empty(self): self.assertEqual(money(''),'')\nif __name__=='__main__': unittest.main(verbosity=2)\n";

fn fixture(label: &str) -> Fixture {
    let f = Fixture::new(label);
    f.write("app/money.py", BAD);
    f.write("app/cases.py", CASES);
    f.write(
        "money.allium",
        "-- allium: 3\nvalue Money { currency: String }\ngiven { sample: Money }\n",
    );
    f.init_git();
    f.commit("Finding transition fixture with actual counterexample");
    f.core("init", &json!({"root":f.root}));
    f
}
fn inputs() -> Value {
    json!([{"kind":"source","key":"canonical-money","path":"money.allium"},
        {"kind":"test","key":"currency-cases","path":"app/cases.py"},
        {"kind":"implementation","key":"money-code","path":"app/money.py"}])
}
fn run(f: &Fixture, id: &str) -> Value {
    f.core(
        "run",
        &json!({"id":id,"subject":"Money","target":"python","argv":["python3","-B","app/cases.py"],
        "cwd":f.root,"timeout_ms":5000,"adapter":"unittest","inputs":inputs()}),
    )["record"]
        .clone()
}
fn open(f: &Fixture, id: &str, evidence: &Value) -> Value {
    let basis = evidence["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "canonical-money")
        .unwrap()["digest"]
        .clone();
    f.core("finding",&json!({"action":"open","id":id,"subject":"Money","target":"python","observed_revision":basis,
        "evidence":[evidence["id"]],"counterexample":"String currency permits empty text, but this implementation raises.","blocking":true}))["record"].clone()
}
fn policy(f: &Fixture, id: &str, subject: &str) -> Value {
    f.core("record",&json!({"id":id,"kind":"decision","subject":subject,"target":"python",
        "inputs":[{"kind":"source","key":"canonical-money","path":"money.allium"}],"evidence":[],
        "limits":["Synthetic local policy judgment, not authenticated human approval"],
        "data":{"status":"resolved","question":"May this fixture retain a nonblocking limitation?",
            "choice":"Explicitly permit nonblocking deferral of the empty-currency finding in this scope.",
            "rationale":"The local policy explicitly accepts this scoped limitation.","supplier":{"id":"fixture-policy-reviewer","kind":"agent"}}}))["record"].clone()
}
fn resolve(f: &Fixture, finding: &Value) -> Value {
    f.write("app/money.py", GOOD);
    let correction = f.commit("Correct exact counterexample without changing native cases");
    let observation = run(f, "corrected-observation");
    assert_eq!(observation["data"]["tests"]["passed"], 2);
    let review=f.core("record",&json!({"id":"counterexample-review","kind":"implementation_review","subject":"Money","target":"python",
        "inputs":inputs(),"evidence":[observation["id"]],"limits":["Synthetic exact-reference review fixture"],
        "data":{"verdict":"approved","reviewer":{"id":"fixture-reviewer","kind":"agent"},
            "summary":"Unchanged currency assertions now pass after the recorded correction.","resolved_findings":[finding["id"]]}}))["record"].clone();
    f.core("finding",&json!({"action":"resolve","resolution_kind":"implementation_correction","id":finding["id"],
        "expected_revision":finding["revision"],"reason":"Exact correction and scoped counterexample review.",
        "correcting_change":correction,"evidence":[observation["id"],review["id"]]}))["record"].clone()
}

#[test]
fn nonblocking_creation_and_deferral_need_current_applicable_explicit_policy() {
    let f = fixture("nonblocking-policy");
    let red = run(&f, "original-red");
    assert_eq!(
        red["data"]["tests"],
        json!({"passed":1,"failed":1,"skipped":0,"total":2})
    );
    let finding = open(&f, "blocking-finding", &red);
    let foreign = policy(&f, "foreign-policy", "OtherSubject");
    let mut request = json!({"action":"defer","id":finding["id"],"expected_revision":finding["revision"],
        "reason":"Retain an explicit scoped limitation.","blocking":false,"decision":foreign["id"]});
    f.reject("finding", &request);
    let current = policy(&f, "current-policy", "Money");
    let source = std::fs::read_to_string(f.root.join("money.allium")).unwrap();
    f.write(
        "money.allium",
        &format!("{source}\n-- Changed captured source provenance.\n"),
    );
    request["decision"] = current["id"].clone();
    f.reject("finding", &request);
    f.write("money.allium", &source);
    let deferred = f.core("finding", &request)["record"].clone();
    assert_eq!(deferred["data"]["status"], "deferred");
    assert_eq!(deferred["data"]["blocking"], false);
    assert_eq!(deferred["predecessor"], finding["revision"]);
    let basis = red["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "canonical-money")
        .unwrap()["digest"]
        .clone();
    let mut initial = json!({"action":"open","id":"initial-limitation","subject":"Money","target":"python",
        "observed_revision":basis,"evidence":[red["id"]],"counterexample":"Same empty-currency discrepancy retained with a policy limitation.","blocking":false});
    f.reject("finding", &initial);
    initial["decision"] = current["id"].clone();
    let permitted = f.core("finding", &initial)["record"].clone();
    assert_eq!(permitted["data"]["status"], "open");
    assert_eq!(permitted["data"]["blocking"], false);
}

#[test]
fn deferred_findings_can_resolve_with_current_support_or_reopen_with_new_observation() {
    for disposition in ["resolve", "reopen"] {
        let f = fixture(disposition);
        let red = run(&f, "first-red");
        let finding = open(&f, "deferred-counterexample", &red);
        let deferred = f.core(
            "finding",
            &json!({"action":"defer","id":finding["id"],"expected_revision":finding["revision"],
            "reason":"Explicit blocking deferral pending correction."}),
        )["record"]
            .clone();
        assert_eq!(deferred["data"]["blocking"], true);
        if disposition == "resolve" {
            let resolved = resolve(&f, &deferred);
            assert_eq!(resolved["data"]["status"], "resolved");
            assert_eq!(resolved["predecessor"], deferred["revision"]);
        } else {
            let mut request = json!({"action":"reopen","id":deferred["id"],"expected_revision":deferred["revision"],
                "reason":"The discrepancy was observed again.","counterexample":"Empty currency still raises.","evidence":[red["id"]]});
            f.reject("finding", &request);
            let fresh = run(&f, "fresh-red");
            request["evidence"] = json!([fresh["id"]]);
            let reopened = f.core("finding", &request)["record"].clone();
            assert_eq!(reopened["data"]["status"], "open");
            assert_eq!(reopened["data"]["blocking"], true);
            assert_eq!(reopened["predecessor"], deferred["revision"]);
        }
    }
}

#[test]
fn superseding_each_nonterminal_finding_retains_a_real_successor_and_terminal_history() {
    for state in ["open", "deferred", "resolved"] {
        let f = fixture(state);
        let red = run(&f, "red");
        let mut original = open(&f, "original", &red);
        if state == "deferred" {
            original=f.core("finding",&json!({"action":"defer","id":original["id"],"expected_revision":original["revision"],
                "reason":"Await correction while preserving hold."}))["record"].clone();
        } else if state == "resolved" {
            original = resolve(&f, &original);
            f.write("app/money.py", BAD);
            f.commit("New isolated regression will be retained by the successor");
        }
        assert_eq!(original["data"]["status"], state);
        let mut request = json!({"action":"supersede","id":original["id"],"expected_revision":original["revision"],
            "reason":"Consolidate the same affected obligation into a retained successor.","successor":"missing"});
        f.reject("finding", &request);
        request["successor"] = original["id"].clone();
        f.reject("finding", &request);
        let latest = run(&f, "successor-red");
        let successor = open(&f, "successor", &latest);
        request["successor"] = successor["id"].clone();
        let superseded = f.core("finding", &request)["record"].clone();
        assert_eq!(superseded["data"]["status"], "superseded");
        assert_eq!(superseded["predecessor"], original["revision"]);
        let gate = f.core(
            "gate",
            &json!({"boundary":"implementation","subject":"Money","target":"python"}),
        );
        assert_eq!(gate["gate"]["outcome"], "blocked");
        assert!(
            gate["gate"]["diagnostics"]
                .to_string()
                .contains("successor"),
            "The successor's live obligation must remain visible"
        );
        request["expected_revision"] = superseded["revision"].clone();
        f.reject("finding", &request);
        f.reject("finding",&json!({"action":"reopen","id":original["id"],"expected_revision":superseded["revision"],
            "reason":"Terminal history cannot be revived.","counterexample":"Same observation","evidence":[latest["id"]]}));
    }
}

#[test]
fn historical_resolution_stays_recorded_but_stale_or_contradicted_support_blocks_current_use() {
    let f = fixture("resolved-support");
    let red = run(&f, "red");
    let finding = open(&f, "resolution-support-finding", &red);
    let resolved = resolve(&f, &finding);
    let gate = |f: &Fixture| {
        f.core(
            "gate",
            &json!({"boundary":"implementation","subject":"Money","target":"python"}),
        )["gate"]
            .clone()
    };
    assert!(
        !gate(&f)["diagnostics"]
            .to_string()
            .contains("resolution-support-finding"),
        "Current supported resolution is not an active finding blocker"
    );
    let before = f.core("snapshot", &json!({}));
    let query = json!({"snapshot":before["snapshot"]["id"],"kind":"findings","subject":"Money","target":"python","max_bytes":65536});
    let history = f.core("query", &query);
    assert!(history["items"].as_array().unwrap().contains(&resolved));
    f.write(
        "app/money.py",
        &format!("{GOOD}\n# Changed captured implementation bytes after the resolution.\n"),
    );
    let stale = gate(&f);
    assert_eq!(stale["outcome"], "blocked");
    assert!(stale["diagnostics"]
        .to_string()
        .contains("resolution-support-finding"));
    assert!(stale["diagnostics"].to_string().contains("stale"));
    assert_eq!(
        f.core("query", &query),
        history,
        "Current staleness does not rewrite a historical finding snapshot"
    );
    f.write("app/money.py", GOOD);
    assert!(!gate(&f)["diagnostics"]
        .to_string()
        .contains("resolution-support-finding"));
    let snapshot = f.core("snapshot", &json!({}));
    let evidence=f.core("query",&json!({"snapshot":snapshot["snapshot"]["id"],"kind":"evidence","subject":"Money","target":"python","max_bytes":65536}));
    let review = evidence["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["record"]["id"] == "counterexample-review")
        .unwrap()["record"]
        .clone();
    f.core("record",&json!({"id":"counterexample-review","expected_revision":review["revision"],"kind":"implementation_review",
        "subject":"Money","target":"python","inputs":inputs(),"evidence":["corrected-observation"],
        "limits":["Synthetic successor review revokes its prior approval"],
        "data":{"verdict":"changes_requested","reviewer":{"id":"fixture-reviewer","kind":"agent"},
            "summary":"Current judgment no longer supports this resolution.","resolved_findings":[finding["id"]]}}));
    let contradicted = gate(&f);
    assert_eq!(contradicted["outcome"], "blocked");
    assert!(contradicted["diagnostics"]
        .to_string()
        .contains("resolution-support-finding"));
    assert!(contradicted["diagnostics"]
        .to_string()
        .contains("contradicted"));
    assert_eq!(f.core("query", &query), history);
}

#[test]
fn current_adverse_review_can_reopen_from_observed_counterevidence_without_a_failed_native_run() {
    let f = fixture("adverse-review-reopening");
    let red = run(&f, "original-red");
    let original = open(&f, "currency-review-finding", &red);
    let resolved = resolve(&f, &original);
    let review = |id: &str, subject: &str, verdict: &str, evidence: Vec<Value>| {
        f.core("record",&json!({"id":id,"kind":"implementation_review","subject":subject,"target":"python",
            "inputs":inputs(),"evidence":evidence,"limits":["Synthetic explicit scoped review judgment"],
            "data":{"verdict":verdict,"reviewer":{"id":"fixture-counterexample-reviewer","kind":"agent"},
                "summary":"Inspect currency preservation beyond the prior finite examples.","resolved_findings":[]}}))["record"].clone()
    };
    let stale = review("stale-adverse", "Money", "changes_requested", vec![]);
    f.write(
        "app/money.py",
        "def money(currency):\n    return 'WRONG' if currency == '日本円' else currency\n",
    );
    let green = run(&f, "existing-cases-still-green");
    assert_eq!(green["data"]["outcome"], "succeeded");
    assert_eq!(green["data"]["tests"]["passed"], 2);
    let inspection=f.core("run",&json!({"id":"observed-unicode-value","subject":"Money","target":"python",
        "argv":["python3","-B","-c","import sys; sys.path.insert(0,'app'); from money import money; print(money('日本円'))"],
        "cwd":f.root,"timeout_ms":5000,"adapter":"exit_status","inputs":inputs()}))["record"].clone();
    assert_eq!(inspection["data"]["outcome"], "succeeded");
    assert!(inspection["data"]["tests"].is_null());
    let body = f.core(
        "body",
        &json!({"digest":inspection["data"]["stdout"]["digest"]}),
    );
    assert_eq!(
        STANDARD.decode(body["data"].as_str().unwrap()).unwrap(),
        b"WRONG\n"
    );
    let wrong_scope = review(
        "other-scope-adverse",
        "OtherSubject",
        "changes_requested",
        vec![],
    );
    let approved = review(
        "current-approval",
        "Money",
        "approved",
        vec![inspection["id"].clone()],
    );
    let mut request = json!({"action":"reopen","id":resolved["id"],"expected_revision":resolved["revision"],
        "reason":"A current scoped review finds a new currency preservation discrepancy.",
        "counterexample":"Input currency 日本円 produces WRONG, although the canonical field is String and must be preserved.","evidence":[]});
    for nonqualifying in [&stale, &wrong_scope, &approved] {
        request["evidence"] = json!([nonqualifying["id"]]);
        f.reject("finding", &request);
    }
    let adverse = review(
        "current-adverse",
        "Money",
        "changes_requested",
        vec![inspection["id"].clone()],
    );
    request["evidence"] = json!([adverse["id"]]);
    let reopened = f.core("finding", &request)["record"].clone();
    assert_eq!(reopened["data"]["status"], "open");
    assert_eq!(reopened["data"]["blocking"], true);
    assert_eq!(reopened["predecessor"], resolved["revision"]);
}

#[test]
fn intent_change_resolution_requires_a_changed_original_canonical_definition_not_an_unrelated_new_pin(
) {
    let f = Fixture::new("intent-change-definition-basis");
    f.copy_billing();
    f.write("trial/money.py", BAD);
    f.write("trial/cases.py", CASES);
    f.init_git();
    f.commit("Original unrestricted String intent and concrete empty-string counterexample");
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    let selected = json!([{"kind":"source","key":"intent-change-money-source","path":"specs/shared/money.allium"},
        {"kind":"test","key":"intent-change-cases","path":"trial/cases.py"},
        {"kind":"implementation","key":"intent-change-model","path":"trial/money.py"}]);
    let observe = |id: &str| {
        f.core("run",&json!({"id":id,"subject":"money.value","target":"python",
        "argv":["python3","-B","trial/cases.py"],"cwd":f.root,"timeout_ms":5000,"adapter":"unittest","inputs":selected}))["record"].clone()
    };
    let original = observe("original-string-red");
    assert_eq!(
        original["data"]["tests"],
        json!({"passed":1,"failed":1,"skipped":0,"total":2})
    );
    let definition = |record: &Value, key: &str| {
        record["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|input| input["kind"] == "definition" && input["key"] == key)
            .unwrap()
            .clone()
    };
    let old_basis = definition(&original, "own:money.value");
    let finding=f.core("finding",&json!({"action":"open","id":"intent-change-finding","subject":"money.value","target":"python",
        "observed_revision":old_basis["digest"],"evidence":[original["id"]],"counterexample":"Empty String is admitted by canonical Money but rejected by this implementation.","blocking":true}))["record"].clone();
    let historical = f.core("snapshot", &json!({}));

    // A deliberately proposed narrowing of the tests is not yet an intent change.
    // The public boundary must reject a reviewed claim that hides the unchanged source.
    f.write("trial/cases.py","import unittest\nfrom money import money\nclass Case(unittest.TestCase):\n    def test_control(self): self.assertEqual(money('USD'),'USD')\n    def test_empty(self):\n        with self.assertRaises(ValueError): money('')\nif __name__=='__main__': unittest.main(verbosity=2)\n");
    f.write("trial/money.py","def money(currency):\n    if len(currency) == 0: raise ValueError('empty currency')\n    return currency\n");
    f.write(
        "specs/unrelated.allium",
        "-- allium: 3\nvalue Unrelated { note: String }\ngiven { sample: Unrelated }\n",
    );
    let mut project: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("project.json")).unwrap()).unwrap();
    project["files"]
        .as_array_mut()
        .unwrap()
        .push(json!("specs/unrelated.allium"));
    project["identities"]["specs/unrelated.allium#Module"] = json!("unrelated.module");
    project["identities"]["specs/unrelated.allium#Value:Unrelated"] = json!("unrelated.value");
    f.json("project.json", &project);
    let proposed_change =
        f.commit("Proposed narrowed assertions while canonical String remains unchanged");
    let review = |id: &str, observation: &Value| {
        f.core("record",&json!({"id":id,"kind":"implementation_review","subject":"money.value","target":"python",
        "inputs":selected,"evidence":[observation["id"]],"limits":["Synthetic candidate resolution judgment; canonical basis is independently enforced."],
        "data":{"verdict":"approved","reviewer":{"id":"fixture-intent-reviewer","kind":"agent"},
            "summary":"The proposed nonempty currency cases pass.","resolved_findings":[finding["id"]]}}))["record"].clone()
    };
    let decision = |id: &str, extra: Value| {
        f.core("record",&json!({"id":id,"kind":"decision","subject":"money.value","target":"python",
        "inputs":extra,"evidence":[],"limits":["Synthetic explicit intent choice, not authenticated human approval"],
        "data":{"status":"resolved","question":"Should the currency domain become nonempty?","choice":"Adopt a nonempty currency domain through explicit canonical intent change.",
            "rationale":"A deliberate new policy may change the earlier unrestricted String contract.","supplier":{"id":"fixture-intent-owner","kind":"agent"}}}))["record"].clone()
    };
    let proposed = observe("narrowed-test-green");
    assert_eq!(proposed["data"]["tests"]["passed"], 2);
    let proposed_review = review("narrowed-test-review", &proposed);
    let unrelated = decision(
        "unrelated-definition-policy",
        json!([{"kind":"definition","key":"own:unrelated.value"}]),
    );
    assert_eq!(
        definition(&unrelated, "own:money.value"),
        old_basis,
        "The affected canonical definition has not changed"
    );
    assert!(!finding["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|input| input["kind"] == "definition" && input["key"] == "own:unrelated.value"));
    assert_eq!(
        definition(&unrelated, "own:unrelated.value")["resolver"],
        old_basis["resolver"],
        "The added pin is another real canonical definition, not fabricated bytes"
    );
    let mut resolution = json!({"action":"resolve","resolution_kind":"intent_change","id":finding["id"],"expected_revision":finding["revision"],
        "reason":"Proposed intentional narrowing of the currency domain.","correcting_change":proposed_change,
        "evidence":[proposed["id"],proposed_review["id"]],"decision":unrelated["id"]});
    let rejected = f.reject("finding", &resolution);
    assert!(
        rejected["error"]["message"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("canonical"),
        "Reject the missing revised canonical basis, not an unrelated fixture prerequisite"
    );

    let source = std::fs::read_to_string(f.root.join("specs/shared/money.allium")).unwrap();
    assert!(source.contains("currency: String"));
    f.write(
        "specs/shared/money.allium",
        &source.replace(
            "currency: String",
            "currency: String\n    invariant NonemptyCurrency { this.currency != \"\" }",
        ),
    );
    let changed = f.commit("Explicit canonical Money intent now requires nonempty currency");
    let current = observe("revised-intent-green");
    assert_eq!(
        current["data"]["tests"],
        json!({"passed":2,"failed":0,"skipped":0,"total":2})
    );
    let current_review = review("revised-intent-review", &current);
    let current_decision = decision("revised-canonical-policy", json!([]));
    let basis = definition(&current_decision, "own:money.value");
    assert_eq!(basis["key"], old_basis["key"]);
    assert_eq!(basis["resolver"], old_basis["resolver"]);
    assert_ne!(
        basis["digest"], old_basis["digest"],
        "The same original definition now has a changed semantic basis"
    );
    resolution["correcting_change"] = json!(changed);
    resolution["evidence"] = json!([current["id"], current_review["id"]]);
    resolution.as_object_mut().unwrap().remove("decision");
    f.reject("finding", &resolution);
    resolution["decision"] = current_decision["id"].clone();
    let resolved = f.core("finding", &resolution)["record"].clone();
    assert_eq!(resolved["data"]["status"], "resolved");
    assert_eq!(
        resolved["data"]["disposition"]["resolution_kind"],
        "intent_change"
    );
    assert_eq!(resolved["predecessor"], finding["revision"]);
    let past=f.core("query",&json!({"snapshot":historical["snapshot"]["id"],"kind":"findings","subject":"money.value","target":"python","max_bytes":65536}));
    assert_eq!(
        past["items"],
        json!([finding]),
        "Intent change does not rewrite the original counterexample"
    );
}
