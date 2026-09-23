//! Source: SharedDependenciesAndGates.MethodOwnsMandatoryInputs,
//! ThreeFreshnessBoundaries and SpecificClaimPolicies.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::{json, Value};
use std::process::Command;

const REVIEW_SETUP: &str = r#"import json,os,pathlib,sys
root,home,binary=map(pathlib.Path,sys.argv[1:4])
focus,targets,label=json.loads(sys.argv[4]),json.loads(sys.argv[5]),sys.argv[6]
sys.path.insert(0,str(home/'tests'))
from test_review_governance import ReviewGovernance,HELPER,RECONCILIATION
c=ReviewGovernance();c.repo=root;c.path=root/'.fixture-control';c.path.mkdir(exist_ok=True)
c.binary=binary;c.env=dict(os.environ,INTENT_HOME=str(home),PYTHONDONTWRITEBYTECODE='1');c.commands=[];c.counter=0
(root/HELPER).write_text('# Stable declared synthetic helper.\n')
(root/RECONCILIATION).write_text('{"scope":"source-to-existing-assertion fixture mapping; synthetic review metadata"}\n')
if not c.store_path.exists():
 c.cli('review-init','--root',root)
baseline,review=c.approve(focus=tuple(focus),targets=tuple(targets),identity=label)
print(json.dumps({'baseline':baseline,'review':review}))
"#;
fn fixture(label: &str) -> Fixture {
    let f = Fixture::new(label);
    f.copy_billing();
    f.init_git();
    f.commit("Original source and assertions");
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    f
}
fn review(f: &Fixture, id: &str, subjects: &[&str], targets: &[&str]) -> Value {
    let script = f.write(".fixture-control/review_setup.py", REVIEW_SETUP);
    let output = Command::new("python3")
        .args(["-I", "-B"])
        .arg(script)
        .arg(&f.root)
        .arg(Fixture::home())
        .arg(env!("CARGO_BIN_EXE_intent"))
        .arg(serde_json::to_string(subjects).unwrap())
        .arg(serde_json::to_string(targets).unwrap())
        .arg(id)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Canonical review fixture: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let legacy: Value = serde_json::from_slice(&output.stdout).unwrap();
    // Optional declared dependencies are empty: the method must still capture its complete canonical basis.
    f.core("record",&json!({"id":id,"kind":"test_review","subject":subjects[0],"target":targets[0],"inputs":[],"evidence":[],
        "limits":["Synthetic local review identity validates gates, not reviewer authentication"],
        "data":{"verdict":"approved","author":legacy["baseline"]["inputs"]["test_author"],"reviewer":legacy["review"]["reviewer"],
        "criteria":legacy["review"]["checks"],"baseline":legacy["baseline"]["id"],"summary":"Exact existing canonical review baseline"}}))["record"].clone()
}
fn gate(f: &Fixture, subject: &str, target: &str) -> Value {
    f.core(
        "gate",
        &json!({"boundary":"implementation","subject":subject,"target":target}),
    )["gate"]
        .clone()
}
fn append(f: &Fixture, path: &str, text: &str) {
    let old = std::fs::read_to_string(f.root.join(path)).unwrap();
    f.write(path, &format!("{old}\n{text}\n"));
}

#[test]
fn canonical_review_captures_mandatory_dependencies_and_ignores_unrelated_guide_and_implementation_edits(
) {
    let f = fixture("shared-review-inputs");
    let claim = review(
        &f,
        "core-review",
        &["billing.refinement.issue"],
        &["python"],
    );
    for kind in ["definition", "test", "runner"] {
        assert!(
            claim["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|input| input["kind"] == kind),
            "Method must own required {kind} input, even with caller inputs:[]"
        );
    }
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    f.write(
        "unrelated-guide.md",
        "An editorial guide outside the selected behavioral review.\n",
    );
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    append(
        &f,
        "implementations/python/python_app.py",
        "# Implementation changes require new final evidence, not new test design.",
    );
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    append(
        &f,
        "implementations/python/python_tests.py",
        "assert False, 'Deliberately changed reviewed assertion in this isolated fixture'",
    );
    let stale = gate(&f, "billing.refinement.issue", "python");
    assert_eq!(stale["outcome"], "blocked");
    assert!(stale["diagnostics"].to_string().contains("stale"));
    assert!(
        stale["diagnostics"].to_string().contains("python_tests.py"),
        "Explain the actual assertion dependency"
    );
}

#[test]
fn stale_broad_review_cannot_supply_narrow_coverage_but_independent_current_narrow_review_can() {
    let f = fixture("broad-common-review");
    review(
        &f,
        "broad-review",
        &["billing.refinement.issue"],
        &["python", "javascript"],
    );
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    append(
        &f,
        "implementations/javascript/javascript_tests.mjs",
        "// Reviewed JavaScript assertion artifact changed.",
    );
    let stale = gate(&f, "billing.refinement.issue", "python");
    assert_eq!(
        stale["outcome"], "blocked",
        "Broad support must be wholly current before any pair is reused"
    );
    assert!(stale["diagnostics"]
        .to_string()
        .contains("javascript_tests.mjs"));
    review(
        &f,
        "narrow-review",
        &["billing.refinement.issue"],
        &["python"],
    );
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted",
        "Fresh independently scoped review can supply the requested pair"
    );
}

#[test]
fn common_gate_combines_exact_subject_target_pairs_without_inventing_cross_product_support() {
    let f = fixture("review-pairs");
    review(
        &f,
        "billing-python",
        &["billing.refinement.issue"],
        &["python"],
    );
    review(
        &f,
        "arithmetic-javascript",
        &["arithmetic.refinement.sum"],
        &["javascript"],
    );
    let covered=f.core("gate",&json!({"boundary":"implementation","pairs":[
        {"subject":"billing.refinement.issue","target":"python"},{"subject":"arithmetic.refinement.sum","target":"javascript"}]}));
    assert_eq!(covered["gate"]["outcome"], "permitted");
    let crossed=f.core("gate",&json!({"boundary":"implementation","pairs":[
        {"subject":"billing.refinement.issue","target":"javascript"},{"subject":"arithmetic.refinement.sum","target":"python"}]}));
    assert_eq!(crossed["gate"]["outcome"], "blocked");
    assert!(!crossed["gate"]["diagnostics"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn canonical_baseline_reference_is_a_validated_id_string_and_never_an_ignored_exact_object() {
    let f = fixture("baseline-reference-shape");
    let valid = review(
        &f,
        "valid-baseline-string",
        &["billing.refinement.issue"],
        &["python"],
    );
    assert!(valid["data"]["baseline"].is_string());
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    let mut data = valid["data"].clone();
    data["baseline"] = json!({"id":valid["data"]["baseline"],"revision":"0".repeat(64)});
    f.reject("record",&json!({"id":"unsupported-exact-baseline","kind":"test_review","subject":"billing.refinement.issue","target":"python",
        "inputs":[],"evidence":[],"limits":["Typed request shape negative"],"data":data}));
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted",
        "Rejected malformed baseline must not revoke the legitimate review"
    );
}

#[test]
fn one_canonical_core_test_review_serves_ordinary_gates_without_a_duplicate_legacy_approval() {
    let f = fixture("one-review-authority");
    let needle =
        "baseline,review=c.approve(focus=tuple(focus),targets=tuple(targets),identity=label)";
    assert!(REVIEW_SETUP.contains(needle));
    let script_text=REVIEW_SETUP.replace(needle,
        "c.record(c.requirement(tuple(focus),'need.'+label))\nbaseline=c.record(c.baseline(tuple(focus),targets=tuple(targets)))\nreview=c.review(baseline,'metadata-only-not-a-legacy-approval')");
    let script = f.write(".fixture-control/core_only_baseline.py", &script_text);
    let result = Command::new("python3")
        .args(["-I", "-B"])
        .arg(script)
        .arg(&f.root)
        .arg(Fixture::home())
        .arg(env!("CARGO_BIN_EXE_intent"))
        .arg("[\"billing.refinement.issue\"]")
        .arg("[\"python\"]")
        .arg("core-only")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let baseline: Value = serde_json::from_slice(&result.stdout).unwrap();
    let ordinary = |expected| {
        f.cli(
            &strings(&[
                "review-check",
                "--root",
                f.root.to_str().unwrap(),
                "--phase",
                "implementation",
                "--focus",
                "billing.refinement.issue",
                "--target",
                "python",
            ]),
            expected,
        )
    };
    assert_eq!(ordinary(1)["status"], "blocked");
    let mut data = json!({"verdict":"approved","author":baseline["baseline"]["inputs"]["test_author"],
        "reviewer":baseline["review"]["reviewer"],"criteria":baseline["review"]["checks"],"baseline":baseline["baseline"]["id"],
        "summary":"One canonical typed approval for the exact retained source-derived baseline."});
    let mut request = json!({"id":"sole-core-approval","kind":"test_review","subject":"billing.refinement.issue","target":"python",
        "inputs":[],"evidence":[],"limits":["Synthetic local independent reviewer identity"],"data":data});
    let store: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("review-governance.json")).unwrap())
            .unwrap();
    assert!(
        !store["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| record["schema"] == "intent-test-design-review/2"),
        "The fixture begins without a legacy review approval; the only authored approval action is core record"
    );
    let approved = f.core("record", &request)["record"].clone();
    assert_eq!(
        gate(&f, "billing.refinement.issue", "python")["outcome"],
        "permitted"
    );
    assert_eq!(ordinary(0)["status"], "permitted");
    f.cli(
        &strings(&[
            "loop-prepare",
            "--root",
            f.root.to_str().unwrap(),
            "--goal",
            "Use the one canonical approval",
            "--slug",
            "core-only-review",
            "--focus",
            "billing.refinement.issue",
            "--target",
            "python",
            "--phase",
            "implementation",
        ]),
        0,
    );
    assert_eq!(
        f.cli(
            &strings(&[
                "review-check",
                "--root",
                f.root.to_str().unwrap(),
                "--phase",
                "implementation",
                "--focus",
                "arithmetic.refinement.sum",
                "--target",
                "javascript"
            ]),
            1
        )["status"],
        "blocked"
    );
    data["verdict"] = json!("changes_requested");
    request["data"] = data.clone();
    request["expected_revision"] = approved["revision"].clone();
    let negative = f.core("record", &request)["record"].clone();
    assert_eq!(ordinary(1)["status"], "blocked");
    data["verdict"] = json!("approved");
    request["data"] = data;
    request["expected_revision"] = negative["revision"].clone();
    f.core("record", &request);
    assert_eq!(ordinary(0)["status"], "permitted");
    append(
        &f,
        "implementations/python/python_tests.py",
        "# A changed reviewed artifact must invalidate the same core approval.",
    );
    let stale = ordinary(1);
    assert_eq!(stale["status"], "blocked");
    assert!(stale["diagnostics"].to_string().contains("stale"));
}

#[test]
fn imported_and_native_review_heads_cannot_shadow_each_other_or_repair_a_divergent_mirror() {
    let f = fixture("one-logical-review-head");
    let native = review(
        &f,
        "native-review-owner",
        &["billing.refinement.issue"],
        &["python"],
    );
    let mirror = f.root.join("review-governance.json");
    let before = std::fs::read(&mirror).unwrap();
    let imported: Value = serde_json::from_slice(&before).unwrap();
    let legacy = imported["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["schema"] == "intent-test-design-review/2")
        .unwrap()
        .clone();
    let initial = f.core("init", &json!({"root":f.root,"project":"project.json"}));
    let rejected = f.reject("record", &json!({"id":legacy["id"],"kind":"test_review",
        "subject":"billing.refinement.issue","target":"python","inputs":[],"evidence":[],
        "limits":["A native record may not shadow one imported logical review."],"data":native["data"]}));
    assert!(rejected["error"]["message"]
        .as_str()
        .unwrap()
        .contains("logical"));
    assert_eq!(std::fs::read(&mirror).unwrap(), before);
    assert_eq!(
        f.core("init", &json!({"root":f.root,"project":"project.json"}))["store_revision"],
        initial["store_revision"]
    );

    let structured_rejection = |args: Vec<String>| {
        let output = f.raw(&args);
        assert!(
            !output.status.success(),
            "Conflicting authority was accepted"
        );
        assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked at"));
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
        assert!(!error["error"]["message"].as_str().unwrap_or("").is_empty());
        error
    };
    let mut shadow = legacy.clone();
    shadow.as_object_mut().unwrap().remove("fingerprint");
    shadow["id"] = native["id"].clone();
    let input = f.json(".fixture-control/shadow-native-review.json", &shadow);
    let rejected = structured_rejection(strings(&[
        "review-record",
        "--root",
        f.root.to_str().unwrap(),
        "--record",
        input.to_str().unwrap(),
        "--expected",
        imported["fingerprint"].as_str().unwrap(),
    ]));
    assert!(rejected["error"]["message"]
        .as_str()
        .unwrap()
        .contains("logical"));
    assert_eq!(std::fs::read(&mirror).unwrap(), before);
    assert_eq!(
        f.core("init", &json!({"root":f.root,"project":"project.json"}))["store_revision"],
        initial["store_revision"]
    );

    // An exact successor through the owning public interface remains admissible.
    shadow["id"] = legacy["id"].clone();
    shadow["revision"] = json!(legacy["revision"].as_u64().unwrap() + 1);
    shadow["previous"] = legacy["fingerprint"].clone();
    let input = f.json(".fixture-control/owned-review-successor.json", &shadow);
    f.cli(
        &strings(&[
            "review-record",
            "--root",
            f.root.to_str().unwrap(),
            "--record",
            input.to_str().unwrap(),
            "--expected",
            imported["fingerprint"].as_str().unwrap(),
        ]),
        0,
    );
    let current = f.core("init", &json!({"root":f.root,"project":"project.json"}));
    assert_ne!(current["store_revision"], initial["store_revision"]);
    let ordinary = strings(&[
        "review-check",
        "--root",
        f.root.to_str().unwrap(),
        "--phase",
        "implementation",
        "--focus",
        "billing.refinement.issue",
        "--target",
        "python",
    ]);
    assert_eq!(f.cli(&ordinary, 0)["status"], "permitted");
    let exact = std::fs::read(&mirror).unwrap();
    let mut divergent = exact.clone();
    divergent.extend_from_slice(b" \n");
    // A valid JSON value with different bytes is still a divergent exact mirror.
    assert_eq!(
        serde_json::from_slice::<Value>(&divergent).unwrap(),
        serde_json::from_slice::<Value>(&exact).unwrap()
    );
    std::fs::write(&mirror, &divergent).unwrap();
    let rejected = structured_rejection(ordinary.clone());
    assert!(rejected["error"]["message"]
        .as_str()
        .unwrap()
        .to_lowercase()
        .contains("diverg"));
    assert_eq!(std::fs::read(&mirror).unwrap(), divergent);
    f.reject("init", &json!({"root":f.root,"project":"project.json"}));
    assert_eq!(
        std::fs::read(&mirror).unwrap(),
        divergent,
        "Neither ordinary reads nor repeated initialization may repair a divergent projection"
    );
    std::fs::write(&mirror, &exact).unwrap();
    assert_eq!(
        f.core("init", &json!({"root":f.root,"project":"project.json"}))["store_revision"],
        current["store_revision"],
        "Rejected conflicting publications/read attempts cannot advance authority"
    );
    assert_eq!(f.cli(&ordinary, 0)["status"], "permitted");
}
