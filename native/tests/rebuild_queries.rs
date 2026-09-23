//! Source: ImmutableQuestionFocusedQueries and ThreeFreshnessBoundaries.
//! Old snapshots answer relative to their captured inputs; live edits require a new snapshot.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn init() -> Fixture {
    let f = Fixture::new("query");
    f.core("init", &json!({"root":f.root}));
    f
}
fn snapshot(f: &Fixture) -> Value {
    f.core("snapshot", &json!({}))["snapshot"].clone()
}
fn page(f: &Fixture, input: &Value) -> (Value, Vec<u8>) {
    let out = f.core_raw("query", input);
    assert!(
        out.status.success(),
        "query: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.len() <= input["max_bytes"].as_u64().unwrap() as usize,
        "Whole response must fit the declared byte bound"
    );
    (serde_json::from_slice(&out.stdout).unwrap(), out.stdout)
}

#[test]
fn evidence_currentness_is_scoped_and_historical_snapshot_queries_repeat_after_live_edits() {
    let f = init();
    f.write("model.py", "VALUE = 1\n");
    f.write("tests/test_model.py","import unittest,model\nclass ModelCase(unittest.TestCase):\n    def test_value(self): self.assertEqual(model.VALUE,1)\n");
    let observed=f.core("run",&json!({"id":"observed","subject":"model.value","target":"python",
        "argv":["python3","-B","-m","unittest","discover","-s","tests","-v"],"cwd":f.root,"timeout_ms":5000,"adapter":"unittest",
        "inputs":[{"kind":"test","key":"assertion","path":"tests/test_model.py"},{"kind":"implementation","key":"model","path":"model.py"}]}));
    assert_eq!(observed["record"]["data"]["outcome"], "succeeded");
    let original = snapshot(&f);
    assert_eq!(
        snapshot(&f)["id"],
        original["id"],
        "Identical inputs reuse immutable snapshot identity"
    );
    let query = json!({"snapshot":original["id"],"kind":"evidence","subject":"model.value","target":"python","max_bytes":65536});
    let (before, wire) = page(&f, &query);
    let item = before["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["record"]["id"] == "observed")
        .unwrap();
    assert_eq!(item["current"], true);
    f.write(
        "unrelated-guide.md",
        "An unrelated guide edit must not stale this observed behavior.\n",
    );
    let guide_snapshot = snapshot(&f);
    let mut guide_query = query.clone();
    guide_query["snapshot"] = guide_snapshot["id"].clone();
    let (after_guide, _) = page(&f, &guide_query);
    assert_eq!(
        after_guide["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["record"]["id"] == "observed")
            .unwrap()["current"],
        true
    );
    f.write("model.py", "VALUE = 2\n");
    let changed = snapshot(&f);
    assert_ne!(changed["id"], original["id"]);
    assert_eq!(
        page(&f, &query).1,
        wire,
        "Historical query bytes do not mutate with current workspace state"
    );
    let mut current = query.clone();
    current["snapshot"] = changed["id"].clone();
    let (now, _) = page(&f, &current);
    let stale = now["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["record"]["id"] == "observed")
        .unwrap();
    assert_eq!(
        stale["record"], observed["record"],
        "Staleness is not a rewrite of the original observation"
    );
    assert_eq!(stale["current"], false);
    let reason = stale["diagnostics"].to_string();
    assert!(
        reason.contains("stale") && reason.contains("model"),
        "Explain the actual changed support: {reason}"
    );
    f.write("model.py", "VALUE = 1\n");
    f.write("tests/test_model.py","import unittest,model\nclass ModelCase(unittest.TestCase):\n    def test_value(self): self.assertEqual(model.VALUE,2)\n");
    current["snapshot"] = snapshot(&f)["id"].clone();
    let (changed_test, _) = page(&f, &current);
    assert_eq!(
        changed_test["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["record"]["id"] == "observed")
            .unwrap()["current"],
        false,
        "A changed assertion is a required dependency, even when implementation bytes are restored"
    );
}

#[test]
fn finding_queries_preserve_exact_scope_bounded_progress_and_cursor_identity() {
    let f = init();
    let request=f.command_request("observed-failure","import unittest\nclass Case(unittest.TestCase):\n    def test_case(self): self.assertEqual(2+3,6)\nif __name__ == '__main__': unittest.main(verbosity=2)\n");
    let observed = f.core("run", &request)["record"].clone();
    let revision = observed["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "test")
        .unwrap()["digest"]
        .clone();
    let mut expected = BTreeSet::new();
    let mut expected_records = BTreeMap::new();
    for index in 0..12 {
        let id = format!("finding-{index:02}");
        expected.insert(id.clone());
        let opened=f.core("finding",&json!({"action":"open","id":id,"subject":"billing.issue","target":"python","observed_revision":revision,
            "evidence":["observed-failure"],"counterexample":format!("Synthetic pagination finding {index}: {}","retained counterexample evidence ".repeat(8)),"blocking":true}));
        expected_records.insert(id, opened["record"].clone());
    }
    let first_snapshot = snapshot(&f);
    let input = json!({"snapshot":first_snapshot["id"],"kind":"findings","subject":"billing.issue","target":"python","max_bytes":4096});
    let (first, first_wire) = page(&f, &input);
    let cursor = first["next_cursor"]
        .as_str()
        .expect("This fixture must require multiple bounded pages")
        .to_owned();
    assert_eq!(page(&f, &input).1, first_wire);
    let mut received = BTreeSet::new();
    let mut request = input.clone();
    let mut terminal = false;
    for _ in 0..100 {
        let (p, _) = page(&f, &request);
        let items = p["items"].as_array().unwrap();
        for record in items {
            assert_eq!(record["subject"], "billing.issue");
            assert_eq!(record["target"], "python");
            assert_eq!(
                record,
                &expected_records[record["id"].as_str().unwrap()],
                "Query retains the complete exact current finding record"
            );
            assert!(
                received.insert(record["id"].as_str().unwrap().to_owned()),
                "No duplicated delivery"
            );
        }
        assert_eq!(
            p["remaining_items"].as_u64().unwrap() as usize,
            expected.len() - received.len()
        );
        match p["next_cursor"].as_str() {
            Some(next) => {
                assert!(!items.is_empty());
                assert_ne!(request.get("cursor").and_then(Value::as_str), Some(next));
                assert_eq!(p["complete"], false);
                request["cursor"] = json!(next);
            }
            None => {
                assert_eq!(p["complete"], true);
                terminal = true;
                break;
            }
        }
    }
    assert!(terminal);
    assert_eq!(received, expected);
    let mut foreign = input.clone();
    foreign["subject"] = json!("telemetry.record");
    assert!(
        page(&f, &foreign).0["items"].as_array().unwrap().is_empty(),
        "Out-of-scope findings must not leak into query selection"
    );
    foreign["cursor"] = json!(cursor);
    f.reject("query", &foreign);
    let mut malformed = input.clone();
    malformed["cursor"] = json!("not-an-issued-cursor");
    f.reject("query", &malformed);
    let mut too_small = input.clone();
    too_small["max_bytes"] = json!(1);
    f.reject("query", &too_small);
    let newly_authored=f.core("record",&json!({"id":"new-context","kind":"requirement","subject":"billing.issue","target":"python","inputs":[],"evidence":[],"limits":[],
        "data":{"summary":"New explicitly authored context","references":[]}}));
    let newer = snapshot(&f);
    assert_ne!(newer["id"], first_snapshot["id"]);
    let mut wrong_snapshot = input;
    wrong_snapshot["snapshot"] = newer["id"].clone();
    wrong_snapshot["cursor"] = json!(cursor);
    f.reject("query", &wrong_snapshot);
    let changes=f.core("query",&json!({"snapshot":newer["id"],"compare_snapshot":first_snapshot["id"],"kind":"changes","subject":"billing.issue","target":"python","max_bytes":65536}));
    assert!(
        changes["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["record_id"] == "new-context"
                && i["before_revision"].is_null()
                && i["after_revision"] == newly_authored["record"]["revision"]),
        "Changed-record query must report new authored support"
    );
}

#[test]
fn blockers_query_and_live_gate_share_scoped_question_decision_and_review_holds_without_rewriting_snapshots(
) {
    let f = Fixture::new("shared-hold-query");
    f.core("init", &json!({"root":f.root}));
    let retain = |id: &str, kind: &str, subject: &str, data: Value, expected: Option<Value>| {
        let mut request = json!({"id":id,"kind":kind,"subject":subject,"target":"python","inputs":[],"evidence":[],
            "limits":["Synthetic scoped authored context or judgment"],"data":data});
        if let Some(revision) = expected {
            request["expected_revision"] = revision;
        }
        f.core("record", &request)["record"].clone()
    };
    let qdata =
        json!({"question":"Which currency representations should be permitted?","blocking":true});
    let question = retain(
        "blocking-currency-question",
        "question",
        "Money",
        qdata.clone(),
        None,
    );
    let ddata = json!({"status":"open","question":"Should the current String domain be retained?","rationale":"An explicit choice is pending.",
        "supplier":{"id":"fixture-decision-contributor","kind":"agent"}});
    let decision = retain(
        "open-currency-decision",
        "decision",
        "Money",
        ddata.clone(),
        None,
    );
    let rdata = json!({"verdict":"changes_requested","reviewer":{"id":"fixture-reviewer","kind":"agent"},
        "summary":"A current scoped review still requests correction.","resolved_findings":[]});
    let review = retain(
        "negative-currency-review",
        "implementation_review",
        "Money",
        rdata.clone(),
        None,
    );
    retain(
        "other-scope-question",
        "question",
        "OtherSubject",
        qdata.clone(),
        None,
    );
    retain(
        "nonblocking-note",
        "question",
        "Money",
        json!({"question":"A nonblocking documentation note.","blocking":false}),
        None,
    );
    let old = snapshot(&f);
    let request = json!({"snapshot":old["id"],"kind":"blockers","subject":"Money","target":"python","max_bytes":65536});
    let old_page = page(&f, &request);
    let gate = f.core(
        "gate",
        &json!({"boundary":"adoption","subject":"Money","target":"python"}),
    );
    for id in [
        "blocking-currency-question",
        "open-currency-decision",
        "negative-currency-review",
    ] {
        for diagnostics in [&old_page.0["items"], &gate["gate"]["diagnostics"]] {
            let diagnostic = diagnostics
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["record"].to_string().contains(id))
                .unwrap_or_else(|| panic!("Missing scoped hold {id}: {diagnostics}"));
            assert!(!diagnostic["code"].as_str().unwrap_or("").is_empty());
            assert!(!diagnostic["explanation"].as_str().unwrap_or("").is_empty());
            assert!(!diagnostic["next_action"].as_str().unwrap_or("").is_empty());
        }
    }
    assert!(!old_page.0["items"]
        .to_string()
        .contains("other-scope-question"));
    assert!(!old_page.0["items"].to_string().contains("nonblocking-note"));
    let mut answered = qdata;
    answered["blocking"] = json!(false);
    retain(
        "blocking-currency-question",
        "question",
        "Money",
        answered,
        Some(question["revision"].clone()),
    );
    let mut resolved = ddata;
    resolved["status"] = json!("resolved");
    resolved["choice"] = json!("Keep the canonical String domain.");
    retain(
        "open-currency-decision",
        "decision",
        "Money",
        resolved,
        Some(decision["revision"].clone()),
    );
    let mut approved = rdata;
    approved["verdict"] = json!("approved");
    retain(
        "negative-currency-review",
        "implementation_review",
        "Money",
        approved,
        Some(review["revision"].clone()),
    );
    let fresh = snapshot(&f);
    let fresh_page = page(
        &f,
        &json!({"snapshot":fresh["id"],"kind":"blockers","subject":"Money","target":"python","max_bytes":65536}),
    );
    let live = f.core(
        "gate",
        &json!({"boundary":"adoption","subject":"Money","target":"python"}),
    );
    for id in [
        "blocking-currency-question",
        "open-currency-decision",
        "negative-currency-review",
    ] {
        assert!(
            !fresh_page.0["items"].to_string().contains(id),
            "A resolved/nonblocking/approved current head is no longer that hold"
        );
        assert!(!live["gate"]["diagnostics"].to_string().contains(id));
    }
    assert_eq!(
        page(&f, &request),
        old_page,
        "Old snapshot bytes retain the previously observed holds"
    );
}
