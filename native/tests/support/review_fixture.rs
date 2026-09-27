//! Public CLI setup for synthetic review evidence used by integration tests.
//! These records test enforcement; they do not claim an actual independent review.
#![allow(dead_code)]
use crate::rebuild_support::{strings, Fixture};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub const BILLING: &str = "billing.refinement.issue";
pub const ARITHMETIC: &str = "arithmetic.refinement.sum";
pub const PYTHON_TEST: &str = "implementations/python/python_tests.py";
pub const JAVASCRIPT_TEST: &str = "implementations/javascript/javascript_tests.mjs";
pub const HELPER: &str = "implementations/python/review_fixture_helper.py";
pub const RECONCILIATION: &str = "review-fixture-reconciliation.json";

fn signed(mut value: Value) -> Value {
    value.as_object_mut().unwrap().remove("fingerprint");
    value["fingerprint"] = json!(fingerprint(&value));
    value
}

/// Independent fixture signature for the ASCII-only synthetic records.
pub fn fingerprint(value: &Value) -> String {
    Sha256::digest(serde_json::to_vec(value).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn store(f: &Fixture) -> Value {
    serde_json::from_slice(&fs::read(f.root.join("review-governance.json")).unwrap()).unwrap()
}

pub fn record(f: &Fixture, value: Value) -> Value {
    let name = format!(
        ".fixture-control/review-record-{}.json",
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let path = f.json(&name, &value);
    let expected = store(f)["fingerprint"].as_str().unwrap().to_owned();
    f.cli(
        &strings(&[
            "review-record",
            "--root",
            f.root.to_str().unwrap(),
            "--record",
            path.to_str().unwrap(),
            "--expected",
            &expected,
        ]),
        0,
    );
    let retained = signed(value);
    assert!(store(f)["records"].as_array().unwrap().contains(&retained));
    retained
}

pub fn pins(f: &Fixture, focus: &[&str]) -> Value {
    let graph = f.cli(
        &strings(&[
            "graph",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
        ]),
        0,
    );
    let mut wanted = BTreeSet::new();
    for node in graph["nodes"].as_array().unwrap() {
        if node["kind"] == "resolution"
            && focus.contains(&node["data"]["intent_id"].as_str().unwrap_or(""))
        {
            for id in node["data"]["closure"].as_array().unwrap() {
                wanted.insert(id.as_str().unwrap().to_owned());
            }
        }
    }
    assert!(!wanted.is_empty(), "selected focus has no semantic closure");
    let mut hashes = Map::new();
    for node in graph["nodes"].as_array().unwrap() {
        if node["kind"] == "definition"
            && wanted.contains(node["data"]["intent_id"].as_str().unwrap_or(""))
        {
            hashes.insert(
                node["data"]["intent_id"].as_str().unwrap().to_owned(),
                node["data"]["own_hash"].clone(),
            );
        }
    }
    Value::Object(hashes)
}

pub struct Approval {
    pub requirement: Value,
    pub baseline: Value,
    pub review: Value,
}

pub fn approve(
    f: &Fixture,
    focus: &[&str],
    targets: &[&str],
    identity: &str,
    helper: Option<&str>,
    reconciliation: &str,
) -> Approval {
    prepare(f, focus, targets, identity, helper, reconciliation, true)
}

pub fn baseline_only(
    f: &Fixture,
    focus: &[&str],
    targets: &[&str],
    identity: &str,
    helper: Option<&str>,
    reconciliation: &str,
) -> Approval {
    prepare(f, focus, targets, identity, helper, reconciliation, false)
}

fn prepare(
    f: &Fixture,
    focus: &[&str],
    targets: &[&str],
    identity: &str,
    helper: Option<&str>,
    reconciliation: &str,
    publish_review: bool,
) -> Approval {
    if !f.root.join("review-governance.json").exists() {
        f.cli(
            &strings(&["review-init", "--root", f.root.to_str().unwrap()]),
            0,
        );
    }
    let mut scope = focus.to_vec();
    scope.sort_unstable();
    let requirement = record(
        f,
        json!({"schema":"intent-requirement-revision/1", "id":format!("need.{identity}"),
            "revision":1, "previous":null, "scope":scope, "definitions":pins(f, focus),
            "origin":{"kind":"user","reference":"fixture:review",
                "summary":"Synthetic fixture origin, not a product request."},
            "outcome":"Billing and arithmetic satisfy their canonical Allium.",
            "assumptions":["Synthetic metadata exercises enforcement only."],
            "supplied_by":{"kind":"human","id":"synthetic-requester"}}),
    );

    let mut args = strings(&["review-baseline", "--root", f.root.to_str().unwrap()]);
    for item in focus {
        args.extend(["--focus".to_owned(), (*item).to_owned()]);
    }
    for item in targets {
        args.extend(["--target".to_owned(), (*item).to_owned()]);
    }
    for target in targets {
        args.extend([
            "--test".to_owned(),
            if *target == "python" {
                PYTHON_TEST
            } else {
                JAVASCRIPT_TEST
            }
            .to_owned(),
        ]);
    }
    if let Some(helper) = helper {
        args.extend(["--helper".to_owned(), helper.to_owned()]);
    }
    args.extend([
        "--reconciliation".to_owned(),
        reconciliation.to_owned(),
        "--test-author".to_owned(),
        "synthetic-test-author".to_owned(),
        "--test-author-kind".to_owned(),
        "agent".to_owned(),
    ]);
    let baseline = record(f, f.cli(&args, 0));
    let review_value = json!({"schema":"intent-test-design-review/2", "id":format!("review.{identity}"),
            "revision":1, "previous":null, "baseline":baseline["id"],
            "reviewer":{"kind":"agent","id":"synthetic-independent"},
            "verdict":"approved",
            "checks":[{"name":"coverage","result":"pass","evidence":"Synthetic fixture"},
                {"name":"expectations","result":"pass","evidence":"Synthetic fixture"},
                {"name":"judgment","result":"pass","evidence":"Synthetic fixture"},
                {"name":"observation","result":"pass","evidence":"Synthetic fixture"}],
            "findings":[], "human_judgments":[],
            "summary":"Synthetic metadata exercises enforcement only."});
    let review = if publish_review {
        record(f, review_value)
    } else {
        signed(review_value)
    };
    Approval {
        requirement,
        baseline,
        review,
    }
}

pub fn prepare_files(f: &Fixture, helper: bool, reconciliation: &str) {
    if helper {
        f.write(HELPER, "# Stable declared synthetic helper.\n");
    }
    let path = f.root.join(reconciliation);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        "{\"scope\":\"source-to-existing-assertion fixture mapping; synthetic review metadata\"}\n",
    )
    .unwrap();
}
