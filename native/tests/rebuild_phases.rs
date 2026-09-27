//! Source: DeterministicRecording.ValidatedAlliumPhaseRecords.
//! A submitted phase result is observable metadata, not authenticated agent execution.
mod rebuild_support;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rebuild_support::Fixture;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn exact_body(f: &Fixture, reference: &Value) -> Vec<u8> {
    let value = f.core("body", &json!({"digest":reference["digest"]}));
    assert_eq!(value["encoding"], "base64");
    STANDARD.decode(value["data"].as_str().unwrap()).unwrap()
}
fn fixture() -> (Fixture, Value) {
    let f = Fixture::new("phase");
    f.core("init", &json!({"root":f.root}));
    let source="import unittest\nclass Case(unittest.TestCase):\n    def test_control(self): self.assertEqual(2+3,5)\n    def test_distinct_observation(self): self.assertEqual('retained'.upper(),'RETAINED')\nif __name__ == '__main__': unittest.main(verbosity=2)\n";
    f.write("generated_test.py", source);
    let hash = Sha256::digest(source.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    f.json("propagate.json",&json!({"phase":"propagate","obligations":{"total":1,"covered":1,"uncovered":0},"uncovered_obligations":[],
        "generated_tests":[{"path":"generated_test.py","hash":format!("sha256:{hash}")}],"test_paths":["generated_test.py"],"open_questions":[],
        "summary":"1 obligations, 1 covered, 0 uncovered"}));
    let request = json!({"id":"propagate-1","run_id":"recorded-run","goal":"Verify submitted result projection","mode":"spec-first","tick":1,
        "phase":"propagate","reason":"Tests need a reviewed baseline","subject":"example","target":"python","result_path":"propagate.json","evidence":[]});
    (f, request)
}

#[test]
fn phase_admission_validates_schema_paths_and_run_identity_without_claiming_agent_execution() {
    let (f, request) = fixture();
    let original: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("propagate.json")).unwrap()).unwrap();
    let mut forged_hash = original.clone();
    forged_hash["generated_tests"][0]["hash"] = json!(format!("sha256:{}", "0".repeat(64)));
    f.json("forged-hash.json", &forged_hash);
    let mut forged_request = request.clone();
    forged_request["id"] = json!("forged-generated-hash");
    forged_request["result_path"] = json!("forged-hash.json");
    f.reject("phase", &forged_request);
    let mut malformed = original.clone();
    malformed["obligations"]["total"] = json!("one");
    f.json("malformed-propagate.json", &malformed);
    let mut malformed_request = request.clone();
    malformed_request["id"] = json!("invalid-same-phase-schema");
    malformed_request["result_path"] = json!("malformed-propagate.json");
    f.reject("phase", &malformed_request);
    let observed = f.core("phase", &request);
    assert_eq!(observed["record"]["kind"], "phase_result");
    assert_eq!(observed["record"]["category"], "observed");
    assert_eq!(observed["record"]["data"]["provenance"], "submitted_result");
    assert_eq!(
        exact_body(&f, &observed["record"]["data"]["result"]),
        std::fs::read(f.root.join("propagate.json")).unwrap()
    );
    let partial = f.core("projection", &json!({"run_id":"recorded-run"}));
    assert_eq!(
        partial["complete"], false,
        "No actual test/weed evidence has been recorded"
    );
    assert!(!partial["diagnostics"].as_array().unwrap().is_empty());
    let ledger: Value = serde_json::from_slice(&exact_body(&f, &partial["ledger"])).unwrap();
    assert_eq!(ledger["goal"], request["goal"]);
    assert_eq!(ledger["mode"], "spec-first");
    let mut invalid = request.clone();
    invalid["id"] = json!("wrong-phase");
    invalid["phase"] = json!("weed");
    f.reject("phase", &invalid);
    let mut changed = request.clone();
    changed["id"] = json!("changed-goal");
    changed["goal"] = json!("Different goal without a new run");
    f.reject("phase", &changed);
    changed["goal"] = request["goal"].clone();
    changed["mode"] = json!("code-first");
    f.reject("phase", &changed);
    f.json("claimed-witness.json",&json!({"phase":"witness","verdict":"PASS","checks":[{"name":"tests-pass","result":"pass","ground_truth":"Submitted claim only"}],
        "violations":[],"record_path":"claimed-witness.json","summary":"Caller-submitted result, no actual invocation evidence"}));
    let mut witness = request.clone();
    witness["id"] = json!("submitted-witness");
    witness["phase"] = json!("witness");
    witness["result_path"] = json!("claimed-witness.json");
    let retained = f.core("phase", &witness);
    assert_eq!(retained["record"]["data"]["provenance"], "submitted_result");
    let gate = f.core(
        "gate",
        &json!({"boundary":"adoption","subject":"example","target":"python"}),
    );
    assert_eq!(
        gate["gate"]["outcome"], "blocked",
        "Submitted PASS is not an accepted decision or independently observed execution"
    );
    std::fs::remove_file(f.root.join("generated_test.py")).unwrap();
    let mut missing = request;
    missing["id"] = json!("missing-artifact");
    f.reject("phase", &missing);
}

#[test]
fn projections_are_deterministic_and_use_actual_test_counts_with_pinned_phase_results() {
    let (f, mut request) = fixture();
    let run=f.core("run",&json!({"id":"actual-native-run","subject":"example","target":"python","argv":["python3","-B","generated_test.py"],
        "cwd":f.root,"timeout_ms":5000,"adapter":"unittest","inputs":[{"kind":"test","key":"generated-test","path":"generated_test.py"}]}));
    assert_eq!(run["record"]["data"]["tests"]["passed"], 2);
    request["evidence"] = json!(["actual-native-run"]);
    f.core("phase", &request);
    f.json("weed.json",&json!({"phase":"weed","mode":"check","verdict":"clean","divergences":[],"open_questions":[],"summary":"Synthetic local alignment judgment"}));
    request["id"] = json!("weed-1");
    request["phase"] = json!("weed");
    request["reason"] = json!("Inspect source and implementation alignment");
    request["result_path"] = json!("weed.json");
    f.core("phase", &request);
    let first = f.core("projection", &json!({"run_id":"recorded-run"}));
    assert_eq!(first["complete"], true);
    assert_eq!(first["diagnostics"], json!([]));
    let second = f.core("projection", &json!({"run_id":"recorded-run"}));
    for name in ["ledger", "trace", "report"] {
        assert_eq!(
            first[name], second[name],
            "Projection {name} is determined by the same recorded facts"
        );
    }
    let ledger: Value = serde_json::from_slice(&exact_body(&f, &first["ledger"])).unwrap();
    assert_eq!(
        ledger["reconciliation"],
        "1 obligations, 1 covered, 0 uncovered"
    );
    let authored: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("propagate.json")).unwrap()).unwrap();
    assert_eq!(
        ledger["generated_test_hashes"]["generated_test.py"],
        authored["generated_tests"][0]["hash"]
    );
    let trace = String::from_utf8(exact_body(&f, &first["trace"])).unwrap();
    let entries: Vec<Value> = trace
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["tick"], 1);
    assert_eq!(entries[0]["tests"], json!({"passed":2,"failed":0}));
    assert_eq!(entries[0]["weed"], "clean");
    assert_eq!(entries[0]["uncovered_obligations"], 0);
    assert_eq!(
        entries[0]["open_questions"],
        json!({"blocking":0,"parked":0})
    );
    assert_eq!(
        entries[0]["phases"],
        json!([
            {"name":"propagate","reason":"Tests need a reviewed baseline"},
            {"name":"weed","reason":"Inspect source and implementation alignment"}
        ])
    );
}

#[test]
fn phase_question_strings_cannot_silently_become_parked_counts() {
    let (f, request) = fixture();
    let mut result: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("propagate.json")).unwrap()).unwrap();
    result["open_questions"] = json!(["Parked: is this behavior intended?"]);
    f.json("propagate.json", &result);
    f.core("phase", &request);
    let projection = f.core("projection", &json!({"run_id":"recorded-run"}));
    assert_eq!(projection["complete"], false);
    assert!(exact_body(&f, &projection["trace"]).is_empty());
    let missing = projection["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["explanation"].as_str().unwrap().contains("String-only"))
        .unwrap();
    assert!(missing["next_action"]
        .as_str()
        .unwrap()
        .contains("Allium loop guidance"));
    let ledger: Value = serde_json::from_slice(&exact_body(&f, &projection["ledger"])).unwrap();
    assert_eq!(ledger["open_questions"], result["open_questions"]);
}
