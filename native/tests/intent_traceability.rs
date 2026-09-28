//! Allium-first support handoff: explicit links, retained plans and portable observations.
mod authoring_support;
use authoring_support::Fixture;
use intent_harness::{core, explorer, traceability, workspace};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, process::Command};

const SOURCE: &str = "specs/portable.allium#Contract:Total";
const SPEC: &str = "-- allium: 3\ncontract Total {\n    @invariant ExactIntegerCents\n        -- Input is a list of at most 100 nonnegative integer cents, each at most\n        -- 1000000. Return the exact sum; empty returns zero. Repeated values\n        -- count separately and input order does not matter. Inputs outside this\n        -- finite domain are unspecified. No rounding or currency conversion.\n}\n";
const JS: &str = r#"import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
function total(xs) { let n=0; for (const x of xs) n+=x; return n; }
const r=JSON.parse(readFileSync(0,'utf8'));
assert.equal(total([]),0);
assert.equal(total([3,3,1]),7);
assert.equal(total([1,3,3]),7);
assert.equal(total(Array(100).fill(1000000)),100000000);
console.log(JSON.stringify({schema:'intent-test-results/1',request_id:r.request_id,
results:[{check_id:'js.boundaries',outcome:'passed',details:'Independent JavaScript assertions'}]}));
"#;
const RUST: &str = r#"use std::io::{self,Read};
fn total(xs:&[u64])->u64 { xs.iter().copied().sum() }
fn main() {
 assert_eq!(total(&[]),0);
 assert_eq!(total(&[7,2,7]),16);
 assert_eq!(total(&[7,7,2]),16);
 assert_eq!(total(&[1000000;100]),100000000);
 let mut input=String::new(); io::stdin().read_to_string(&mut input).unwrap();
 // Transport only: the harness generates a hex request identity.
 let tail=input.split("\"request_id\"").nth(1).unwrap().split_once(':').unwrap().1.trim_start();
 let id=tail.strip_prefix('"').unwrap().split('"').next().unwrap();
 assert!(id.chars().all(|c|c.is_ascii_alphanumeric() || c=='-' || c==':'));
 println!("{{\"schema\":\"intent-test-results/1\",\"request_id\":\"{}\",\"results\":[{{\"check_id\":\"rust.boundaries\",\"outcome\":\"passed\",\"details\":\"Independent Rust assertions\"}}]}}",id);
}
"#;
fn setup(f: &Fixture, target: &str, command: &str, artifact: &str, args: &[&str]) {
    let mut values = vec![
        "--spec",
        "specs/portable.allium",
        "--namespace",
        "portable",
        "--target",
        target,
        "--command",
        command,
        "--artifact",
        artifact,
        "--adapter",
        "intent_json",
    ];
    values.extend_from_slice(args);
    f.success("setup", &values);
}
fn select(f: &Fixture) {
    f.success(
        "select",
        &[
            "--source",
            SOURCE,
            "--by",
            "owner",
            "--kind",
            "human",
            "--reason",
            "Exercise the authored exact cents boundary across targets.",
        ],
    );
}
fn map(f: &Fixture, target: &str, file: &str, case: &str) -> Value {
    f.success(
        "tests",
        &[
            "--candidate",
            SOURCE,
            "--target",
            target,
            "--test",
            file,
            "--case",
            case,
            "--covers",
            &format!("behavior={case}"),
            "--by",
            "test-author",
            "--kind",
            "agent",
            "--reason",
            "The native assertions exercise empty, repeated, permuted and maximum finite input.",
        ],
    )
}
fn approve(f: &Fixture, target: &str) {
    f.success(
        "review",
        &[
            "--candidate",
            SOURCE,
            "--target",
            target,
            "--by",
            "reviewer",
            "--kind",
            "agent",
        ],
    );
    f.success(
        "review",
        &[
            "--candidate",
            SOURCE,
            "--target",
            target,
            "--by",
            "reviewer",
            "--kind",
            "agent",
            "--verdict",
            "approved",
            "--summary",
            "Synthetic independent review of bounded assertions.",
            "--expectations",
            "Literal integer results follow the finite cents contract.",
            "--coverage",
            "Empty, duplicates, order and upper bound are asserted; no universal proof.",
            "--observation",
            "Native assertions call their own target implementation.",
            "--judgment",
            "Finite nonnegative integer inputs only; unspecified inputs remain outside the claim.",
        ],
    );
}
fn rows(v: &Value, target: &str) -> Vec<Value> {
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["target"] == target)
        .cloned()
        .collect()
}
#[test]
fn independent_languages_share_intent_and_keep_target_changes_scoped() {
    let f = Fixture::new("portable-support");
    f.write("specs/portable.allium", SPEC);
    f.write("js.mjs", JS);
    f.write("rust.rs", RUST);
    let build = Command::new("rustc")
        .args(["--edition=2021"])
        .arg(f.root.join("rust.rs"))
        .arg("-o")
        .arg(f.root.join("rust-target"))
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    setup(&f, "javascript", "node", "js.mjs", &["--arg", "js.mjs"]);
    setup(
        &f,
        "rust",
        "./rust-target",
        "rust.rs",
        &["--artifact", "rust-target"],
    );
    select(&f);
    map(&f, "javascript", "js.mjs", "js.boundaries");
    map(&f, "rust", "rust.rs", "rust.boundaries");
    for target in ["javascript", "rust"] {
        approve(&f, target);
        f.success("run", &["--candidate", SOURCE, "--target", target]);
    }
    let status = f.success("status", &[]);
    let assessment = &status["details"]["assessment"];
    assert!(rows(assessment, "javascript")
        .iter()
        .all(|r| r["passing"] == true));
    assert!(rows(assessment, "rust")
        .iter()
        .all(|r| r["passing"] == true));
    assert_eq!(assessment["accepted"]["state"], "none");
    let (view, _) = explorer::snapshot(&f.root).unwrap();
    assert_eq!(
        view["assessment"], *assessment,
        "UI and CLI read the same assessment"
    );
    let (ws, _, linked, targets) = workspace::load(&f.root, None, None, None).unwrap();
    let graph = intent_harness::context_graph::build_with_workspace(
        &linked,
        &targets,
        None,
        Some((&ws, &f.root)),
    )
    .unwrap();
    let trace = intent_harness::context_graph::trace(
        &graph,
        "portable:specs/portable.allium#Contract:Total",
    )
    .unwrap();
    for kind in [
        "obligation",
        "support_mapping",
        "intent_relationship",
        "support_assessment",
    ] {
        assert!(
            trace["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["kind"] == kind),
            "trace must retain {kind}"
        );
    }
    fs::remove_file(f.root.join(".intent/authoring/support.json")).unwrap();
    assert_eq!(
        f.success("status", &[])["details"]["assessment"],
        *assessment,
        "Deleting cache cannot erase retained support"
    );
    fs::write(
        f.root.join(".intent/authoring/support.json"),
        b"invalid disposable cache",
    )
    .unwrap();
    assert_eq!(
        f.success("status", &[])["details"]["assessment"],
        *assessment
    );
    f.append(
        "js.mjs",
        "\n// Changed JavaScript target; Rust evidence must remain current.\n",
    );
    let changed = f.success("status", &[]);
    assert!(rows(&changed["details"]["assessment"], "javascript")
        .iter()
        .all(|r| r["passing"] == false));
    assert!(rows(&changed["details"]["assessment"], "rust")
        .iter()
        .all(|r| r["passing"] == true));
    f.write(
        "specs/portable.allium",
        &SPEC.replace("empty returns zero", "empty returns one"),
    );
    let changed = f.success("status", &[]);
    assert!(changed["details"]["assessment"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["passing"] == false));
}

#[test]
fn reconciliation_rejects_stale_unknown_and_out_of_scope_links_without_mutation() {
    let f = Fixture::new("mapping-validation");
    f.write("specs/portable.allium", SPEC);
    f.write("js.mjs", JS);
    setup(&f, "javascript", "node", "js.mjs", &["--arg", "js.mjs"]);
    select(&f);
    let (_, _, graph, targets) = workspace::load(&f.root, None, None, None).unwrap();
    let refs = traceability::obligations(&graph).unwrap();
    let r = &refs[0];
    let scope = BTreeSet::from([r["subject"].as_str().unwrap()]);
    let value = json!({"schema":"intent-reconciliation/1","target":"javascript","source":"Explicit synthetic propagation mapping","mappings":[{"subject":r["subject"],"against":r["closure"],"obligation":r["obligation"],"case":"js.boundaries"}]});
    let parsed: traceability::Reconciliation = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(
        traceability::mappings(
            &graph,
            &targets[0],
            &scope,
            &["js.boundaries".into()],
            &parsed
        )
        .unwrap()
        .len(),
        1
    );
    for (field, bad) in [
        ("against", json!("0".repeat(64))),
        ("subject", json!("unknown")),
        ("obligation", json!("invented")),
        ("case", json!("unobserved")),
    ] {
        let mut bad_value = value.clone();
        bad_value["mappings"][0][field] = bad;
        let parsed = serde_json::from_value(bad_value).unwrap();
        assert!(
            traceability::mappings(
                &graph,
                &targets[0],
                &scope,
                &["js.boundaries".into()],
                &parsed
            )
            .is_err(),
            "{field}"
        );
    }
    // Generated host sidecar, not user-authored configuration.
    fs::write(
        f.root.join("propagation-links.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    f.success(
        "tests",
        &[
            "--candidate",
            SOURCE,
            "--target",
            "javascript",
            "--test",
            "js.mjs",
            "--case",
            "js.boundaries",
            "--reconciliation",
            "propagation-links.json",
            "--by",
            "author",
            "--kind",
            "agent",
            "--reason",
            "Retain the explicit propagation reconciliation.",
        ],
    );
    assert_eq!(
        f.success(
            "review",
            &[
                "--candidate",
                SOURCE,
                "--target",
                "javascript",
                "--by",
                "reviewer",
                "--kind",
                "agent"
            ]
        )["details"]["mapping"][0]["covers"],
        json!(["behavior"])
    );
    let before = fs::read(f.root.join("targets.json")).unwrap();
    let error = f.rejected(
        "tests",
        &[
            "--candidate",
            SOURCE,
            "--target",
            "javascript",
            "--test",
            "js.mjs",
            "--case",
            "js.boundaries",
            "--covers",
            "invented=js.boundaries",
            "--by",
            "author",
            "--kind",
            "agent",
            "--reason",
            "Invalid synthetic mapping",
        ],
    );
    assert!(error.contains("Unknown Allium obligation"));
    assert_eq!(fs::read(f.root.join("targets.json")).unwrap(), before);
    assert!(!f
        .root
        .join(".intent/authoring/pending-mapping.json")
        .exists());
}

#[test]
fn relationships_reference_allium_many_to_many_and_pin_assumptions() {
    let f = Fixture::new("intent-relationships");
    f.write("specs/portable.allium",&format!("{SPEC}\ncontract Outcome {{\n    @invariant Correct\n        -- Exact financial reporting.\n}}\ncontract Assumption {{\n    @invariant Bounded\n        -- Inputs are bounded.\n}}\n"));
    f.success(
        "setup",
        &["--spec", "specs/portable.allium", "--namespace", "portable"],
    );
    let (_, _, graph, _) = workspace::load(&f.root, None, None, None).unwrap();
    let id = |name: &str| {
        graph["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    let request = json!({"id":"why-total","kind":"requirement","subject":id("Total"),"data":{"summary":"Owner decision: these source meanings contribute to each other under the authored bound.","references":[],"relationships":[{"behavior":id("Total"),"outcome":id("Outcome"),"assumptions":[id("Assumption")]},{"behavior":id("Total"),"outcome":id("Assumption"),"assumptions":[]}]}});
    let result = core::execute(&f.root.join("intent-records"), "record", &request).unwrap();
    assert_eq!(
        result["record"]["data"]["relationships"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for subject in ["Total", "Outcome", "Assumption"] {
        assert!(result["record"]["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["key"] == id(subject)));
    }
    let inputs: Vec<core::RetainedInput> =
        serde_json::from_value(result["record"]["inputs"].clone()).unwrap();
    let prior = f.read("specs/portable.allium");
    f.write(
        "specs/portable.allium",
        &prior.replace("Inputs are bounded.", "Inputs have a changed bound."),
    );
    assert!(
        !core::inputs_current(&f.root, &inputs).unwrap().is_empty(),
        "A changed authored assumption invalidates its relationship basis"
    );
    let mut bad = request.clone();
    bad["id"] = json!("bad-reference");
    bad["data"]["relationships"][0]["outcome"] = json!("does-not-exist");
    assert!(core::execute(&f.root.join("intent-records"), "record", &bad).is_err());
}

#[test]
fn interrupted_mapping_is_fenced_and_same_action_recovers_idempotently() {
    let f = Fixture::new("mapping-recovery");
    f.write("specs/portable.allium", SPEC);
    f.write("js.mjs", JS);
    setup(&f, "javascript", "node", "js.mjs", &["--arg", "js.mjs"]);
    select(&f);
    let key = intent_harness::util::digest(&json!([
        "portable:specs/portable.allium#Contract:Total",
        "javascript"
    ]));
    let obstruction = f
        .root
        .join(format!(".intent/authoring/reconciliation/{key}.md"));
    fs::create_dir_all(&obstruction).unwrap();
    let args = [
        "--candidate",
        SOURCE,
        "--target",
        "javascript",
        "--test",
        "js.mjs",
        "--case",
        "js.boundaries",
        "--covers",
        "behavior=js.boundaries",
        "--by",
        "test-author",
        "--kind",
        "agent",
        "--reason",
        "The native assertions exercise empty, repeated, permuted and maximum finite input.",
    ];
    f.rejected("tests", &args);
    assert!(f
        .root
        .join(".intent/authoring/pending-mapping.json")
        .is_file());
    let status = f.success("status", &[]);
    assert_eq!(status["details"]["assessment"]["publication"], "incomplete");
    assert!(f
        .rejected("setup", &[])
        .contains("interrupted mapping publication"));
    fs::remove_dir(&obstruction).unwrap();
    f.success("tests", &args);
    assert!(!f
        .root
        .join(".intent/authoring/pending-mapping.json")
        .exists());
    let head = fs::read(f.root.join("intent-records/HEAD")).unwrap();
    f.success("tests", &args);
    assert_eq!(
        fs::read(f.root.join("intent-records/HEAD")).unwrap(),
        head,
        "Repeated mapping must not manufacture new history"
    );
}

#[test]
fn proposed_declaration_mapping_does_not_claim_all_machine_or_dependency_obligations() {
    let f = Fixture::new("missing-obligations");
    f.write("specs/portable.allium","-- allium: 3\nentity Entry { status: pending | done }\nrule Complete {\n    when: Complete(entry)\n    requires: entry.status = pending\n    ensures: entry.status = done\n}\n");
    f.write("js.mjs", JS);
    setup(&f, "javascript", "node", "js.mjs", &["--arg", "js.mjs"]);
    let selector = "specs/portable.allium#Rule:Complete";
    f.success(
        "select",
        &[
            "--source",
            selector,
            "--by",
            "owner",
            "--kind",
            "human",
            "--reason",
            "Synthetic mapping admission test only.",
        ],
    );
    let proposed = f.success(
        "tests",
        &[
            "--candidate",
            selector,
            "--target",
            "javascript",
            "--test",
            "js.mjs",
            "--case",
            "js.boundaries",
            "--by",
            "author",
            "--kind",
            "agent",
            "--reason",
            "Deliberately incomplete mapping for boundary test.",
        ],
    );
    assert!(!proposed["details"]["coverage"]["uncovered"]
        .as_array()
        .unwrap()
        .is_empty());
    let view = f.success(
        "review",
        &[
            "--candidate",
            selector,
            "--target",
            "javascript",
            "--by",
            "reviewer",
            "--kind",
            "agent",
        ],
    );
    assert!(!view["details"]["uncovered"].as_array().unwrap().is_empty());
    let error = f.rejected(
        "review",
        &[
            "--candidate",
            selector,
            "--target",
            "javascript",
            "--by",
            "reviewer",
            "--kind",
            "agent",
            "--verdict",
            "approved",
        ],
    );
    assert!(error.contains("explicit obligation mapping"));
    let status = f.success("status", &[]);
    assert!(status["details"]["assessment"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["passing"] == false));
}

#[test]
fn one_native_case_supports_typed_result_and_contract_without_duplicate_execution() {
    let f = Fixture::new("shared-native-case");
    f.write("specs/portable.allium", "-- allium: 3\nvalue SumResult {\n    cents: Integer\n}\ncontract Total {\n    total: (xs: List<SumResult>) -> SumResult\n    @invariant ExactSum\n        -- The returned cents equals the sum of input amounts.\n    @invariant Empty\n        -- Empty input returns zero cents.\n}\n");
    f.write("js.mjs", r#"import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
import {total} from './total.mjs';
const request=JSON.parse(readFileSync(0,'utf8'));
assert.equal(request.checks.length,1);
assert.equal(request.checks[0].id,'shared.result');
assert.equal(request.checks[0].mappings.length,2);
let outcome='passed',details='Two actual object assertions';
try { assert.deepEqual(total([{cents:1},{cents:2}]),{cents:3}); assert.deepEqual(total([]),{cents:0}); }
catch(e) { outcome='failed'; details=e.message; process.exitCode=1; }
writeFileSync('dispatched.json',JSON.stringify(request));
console.log(JSON.stringify({schema:'intent-test-results/1',request_id:request.request_id,results:[{check_id:'shared.result',outcome,details}]}));
"#);
    f.write(
        "total.mjs",
        "export function total(xs) { return {cents:xs.reduce((a,b)=>a+b.cents,0)}; }\n",
    );
    setup(
        &f,
        "javascript",
        "node",
        "total.mjs",
        &["--arg", "js.mjs", "--artifact", "js.mjs"],
    );
    select(&f);
    let (_, _, graph, _) = workspace::load(&f.root, None, None, None).unwrap();
    let refs = traceability::obligations(&graph).unwrap();
    assert!(refs
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["subject"].as_str().unwrap().contains("SumResult")));
    let mappings: Vec<_> = refs.as_array().unwrap().iter().map(|r|json!({"subject":r["subject"],"against":r["closure"],"obligation":r["obligation"],"case":"shared.result"})).collect();
    fs::write(f.root.join("reconciliation.json"), &json!({"schema":"intent-reconciliation/1","source":"Explicit synthetic propagation review","target":"javascript","mappings":mappings}).to_string()).unwrap();
    let proposed = f.success(
        "tests",
        &[
            "--candidate",
            SOURCE,
            "--target",
            "javascript",
            "--test",
            "js.mjs",
            "--case",
            "shared.result",
            "--reconciliation",
            "reconciliation.json",
            "--by",
            "test-author",
            "--kind",
            "agent",
            "--reason",
            "One native case asserts the operation and its typed result.",
        ],
    );
    assert_eq!(
        proposed["details"]["coverage"]["declaration_review"]["total"],
        2
    );
    assert_eq!(
        proposed["details"]["coverage"]["individual_prose_coverage"],
        "not-established"
    );
    assert!(
        proposed["details"]["coverage"]["machine"]["total"]
            .as_u64()
            .unwrap()
            > 0
    );
    approve(&f, "javascript");
    let result = f.success("run", &["--candidate", SOURCE, "--target", "javascript"]);
    assert_eq!(result["details"]["observation"]["tests"]["total"], 1);
    assert_eq!(result["details"]["observation"]["tests"]["passed"], 1);
    let status = f.success("status", &[]);
    assert!(rows(&status["details"]["assessment"], "javascript")
        .iter()
        .all(|r| r["passing"] == true));
    let c = &status["details"]["assessment"]["coverage"];
    assert_eq!(c["declaration_review"]["reviewed"], 2);
    assert_eq!(c["individual_prose_coverage"], "not-established");
    let human = f.author("status", &[], false);
    assert!(String::from_utf8_lossy(&human.stdout)
        .contains("individual invariant coverage is not established"));
    let (view, _) = explorer::snapshot(&f.root).unwrap();
    assert_eq!(view["assessment"]["coverage"], *c);
    // One failed execution must invalidate support for both mapped subjects.
    let original = f.read("total.mjs");
    f.write("total.mjs", &original.replace("a+b.cents", "a"));
    let failed = f.author(
        "run",
        &["--candidate", SOURCE, "--target", "javascript"],
        true,
    );
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(failed["details"]["observation"]["tests"]["total"], 1);
    assert_eq!(failed["details"]["observation"]["tests"]["failed"], 1);
    let status = f.success("status", &[]);
    assert!(rows(&status["details"]["assessment"], "javascript")
        .iter()
        .all(|r| r["passing"] == false));
    f.write("total.mjs", &original);
    let restored = f.success("run", &["--candidate", SOURCE, "--target", "javascript"]);
    assert_eq!(restored["details"]["observation"]["tests"]["passed"], 1);
    // Editing the typed result changes its own links and the dependent contract;
    // the earlier one-case observation cannot establish current support for either.
    f.append("specs/portable.allium", "\n-- revised source basis\n");
    f.write(
        "specs/portable.allium",
        &f.read("specs/portable.allium")
            .replace("cents: Integer", "cents: Decimal"),
    );
    let stale = f.success("status", &[]);
    assert!(rows(&stale["details"]["assessment"], "javascript")
        .iter()
        .all(|r| r["passing"] == false));
}
