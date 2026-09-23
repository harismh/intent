//! Independent adversarial boundaries from unchanged EverydayAuthoring/COMMANDS.
//! Supporting JSON is authored or corrupted only by the explicit test controller.
//! These are boundary fixtures, not manual-bookkeeping steps in the ordinary trial.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json, Value};
use std::fs;

const TEST: &str = "implementations/test_round_each.py";
const HELPER: &str = "implementations/assertion_support.py";
const CASES: [&str; 5] = [
    "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
    "test_round_each.RoundEachLineTests.test_below_half_cents_round_individually",
    "test_round_each.RoundEachLineTests.test_every_line_and_input_order",
    "test_round_each.RoundEachLineTests.test_empty_lines",
    "test_round_each.RoundEachLineTests.test_largest_fixture_precision",
];
fn setup(f: &Fixture, extra: &[&str]) -> Value {
    let mut arguments = vec![
        "--namespace",
        "boundary-invoices",
        "--target",
        "python",
        "--command",
        "python3",
        "--arg=-B",
        "--arg=-m",
        "--arg",
        "unittest",
        "--arg",
        "discover",
        "--arg=-s",
        "--arg",
        "implementations",
        "--arg=-p",
        "--arg",
        "test_*.py",
        "--arg=-v",
        "--artifact",
        "implementations/invoice.py",
        "--artifact",
        TEST,
        "--artifact",
        "implementations/test_after_sum.py",
        "--artifact",
        HELPER,
        "--adapter",
        "unittest",
        "--timeout-ms",
        "10000",
    ];
    arguments.extend_from_slice(extra);
    f.success("setup", &arguments)
}
fn relationship_and_choice(f: &Fixture) {
    f.success("alternatives", &["--intent", "InvoiceTotals", "--candidate", "RoundEachLine",
        "--candidate", "RoundAfterSum", "--by", "boundary-policy-author", "--kind", "agent",
        "--reason", "Both explicit source contracts are competing interpretations of the billable-lines intent."]);
    f.success(
        "choose",
        &[
            "--intent",
            "InvoiceTotals",
            "--candidate",
            "RoundEachLine",
            "--by",
            "boundary-policy-reviewer",
            "--kind",
            "agent",
            "--reason",
            "Select the per-line interpretation for this finite adversarial control.",
        ],
    );
}
fn prepare(f: &Fixture, prefix: &str) -> Value {
    let test = format!("{prefix}{TEST}");
    let helper = format!("{prefix}{HELPER}");
    let mut arguments = vec![
        "--candidate",
        "RoundEachLine",
        "--target",
        "python",
        "--test",
        &test,
        "--helper",
        &helper,
        "--by",
        "boundary-test-author",
        "--kind",
        "agent",
        "--reason",
        "Fixed expected decimal amounts and exact scale cover the authored finite per-line policy.",
    ];
    for case in CASES {
        arguments.extend(["--case", case]);
    }
    f.success("tests", &arguments)
}
fn inspect(f: &Fixture) -> std::process::Output {
    f.author(
        "review",
        &[
            "--candidate",
            "RoundEachLine",
            "--target",
            "python",
            "--by",
            "boundary-reviewer",
            "--kind",
            "agent",
        ],
        true,
    )
}
fn verdict() -> Vec<&'static str> {
    vec!["--candidate", "RoundEachLine", "--target", "python", "--by", "boundary-reviewer",
        "--kind", "agent", "--verdict", "approved", "--summary",
        "Synthetic boundary reviewer approves only exact canonical assertions actually inspected.",
        "--expectations", "Fixed amounts and scale follow the source's half-up per-line rule.",
        "--coverage", "Five native cases cover finite examples, repeated lines, empty input and the inclusive maximum; no universal proof is claimed.",
        "--observation", "Actual target functions and declared helper are inspected; expected results are independent constants.",
        "--judgment", "Policy selection is separate from assertion adequacy; synthetic identity does not authenticate a human."]
}
fn exact_file(entries: &Value, path: &str, contents: &str) {
    let entry = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == path)
        .unwrap_or_else(|| panic!("canonical inspected file {path} is missing: {entries}"));
    assert_eq!(
        entry["content"], contents,
        "inspection must present exact canonical file bytes"
    );
}
fn controller_json(f: &Fixture, path: &str, value: &Value) {
    let full = f.root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

#[test]
fn corrupt_support_plan_cannot_approve_canonical_assertions_that_were_never_presented() {
    let f = Fixture::new("boundary-inspection-plan");
    setup(&f, &[]);
    relationship_and_choice(&f);
    prepare(&f, "");
    let original_test = f.read(TEST);
    let original_helper = f.read(HELPER);
    f.write(
        "implementations/benign_review.py",
        "# Unrelated decoy; not the canonical test baseline.\nassert True\n",
    );
    let support = f.root.join(".intent/authoring/support.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&support).unwrap()).unwrap();
    let plans = state["plans"]
        .as_object_mut()
        .expect("generated support has plans");
    assert_eq!(plans.len(), 1, "one candidate/target plan in this fixture");
    let plan = plans.values_mut().next().unwrap();
    // Adversarial controller changes disposable navigation only. The canonical
    // baseline, source, tests, helper, candidate and author remain unchanged.
    plan["tests"] = json!(["implementations/benign_review.py"]);
    fs::write(&support, serde_json::to_vec_pretty(&state).unwrap()).unwrap();
    let first = inspect(&f);
    if !first.status.success() {
        let blocked = f.author("review", &verdict(), true);
        assert!(
            !blocked.status.success(),
            "rejected inspection cannot authorize a verdict"
        );
        // Rebuilding an ordinary test proposal is the supported recovery; the
        // engineer does not edit the corrupted support record back by hand.
        prepare(&f, "");
    } else {
        let observed: Value = serde_json::from_slice(&first.stdout).unwrap();
        exact_file(&observed["details"]["tests"], TEST, &original_test);
        assert!(
            !observed["details"]["tests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["path"] == "implementations/benign_review.py"),
            "support navigation cannot substitute unrelated assertions for the canonical baseline"
        );
    }
    let actual = inspect(&f);
    assert!(
        actual.status.success(),
        "ordinary recovery must permit exact inspection: {}{}",
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&actual.stderr)
    );
    let observed: Value = serde_json::from_slice(&actual.stdout).unwrap();
    exact_file(&observed["details"]["tests"], TEST, &original_test);
    exact_file(&observed["details"]["helpers"], HELPER, &original_helper);
    assert_eq!(observed["details"]["cases"], json!(CASES));
    assert_eq!(
        f.success("review", &verdict())["details"]["review_state"],
        "approved"
    );
}

#[test]
fn existing_nested_project_and_manifest_keep_their_own_parent_relative_meaning() {
    let f = Fixture::new("boundary-nested-existing");
    fs::create_dir(f.root.join("app")).unwrap();
    fs::rename(f.root.join("specs"), f.root.join("app/specs")).unwrap();
    fs::rename(
        f.root.join("implementations"),
        f.root.join("app/implementations"),
    )
    .unwrap();
    let intended = f.read("app/specs/round_each.allium");
    // Root duplicates are deliberately different. Correct discovery/inspection
    // must retain the explicitly selected existing configuration's own base.
    for name in ["invoice", "round_each", "round_after"] {
        let text = f.read(&format!("app/specs/{name}.allium"));
        f.write(
            &format!("specs/{name}.allium"),
            &text.replace("have total 0.02", "have total 0.99"),
        );
    }
    f.write(
        "implementations/invoice.py",
        "raise RuntimeError('Wrong workspace-root implementation selected')\n",
    );
    for name in [
        "test_round_each.py",
        "test_after_sum.py",
        "assertion_support.py",
    ] {
        f.write(
            &format!("implementations/{name}"),
            &f.read(&format!("app/implementations/{name}")),
        );
    }
    let project = json!({"schema":"intent-allium-project/1", "namespace":"nested-invoices",
        "files":["specs/invoice.allium","specs/round_each.allium","specs/round_after.allium"],
        "identities":{"specs/invoice.allium#Contract:InvoiceTotals":"nested.intent",
            "specs/round_each.allium#Contract:RoundEachLine":"nested.each",
            "specs/round_after.allium#Contract:RoundAfterSum":"nested.after"}, "catalogs":[]});
    let target = json!({"id":"python", "command":["python3","-B","-m","unittest","discover","-s","implementations","-p","test_*.py","-v"],
        "artifacts":["implementations/invoice.py",TEST,"implementations/test_after_sum.py",HELPER],
        "bindings":{},"checks":[],"runner":{"adapter":"unittest","timeout_ms":10000}});
    controller_json(&f, "app/project.json", &project);
    controller_json(
        &f,
        "app/targets.json",
        &json!({"schema":"intent-targets/3","targets":[target]}),
    );
    let configured = f.success(
        "setup",
        &[
            "--project",
            "app/project.json",
            "--manifest",
            "app/targets.json",
        ],
    );
    assert_eq!(configured["details"]["project"], "app/project.json");
    assert_eq!(configured["details"]["manifest"], "app/targets.json");
    assert_eq!(configured["details"]["executed_commands"], 0);
    assert!(
        !f.root.join("project.json").exists(),
        "native project remains at its selected location"
    );
    let retained: Value =
        serde_json::from_slice(&fs::read(f.root.join("app/project.json")).unwrap()).unwrap();
    assert_eq!(retained["files"], project["files"]);
    for (locator, identity) in project["identities"].as_object().unwrap() {
        assert_eq!(&retained["identities"][locator], identity);
    }
    relationship_and_choice(&f);
    prepare(&f, "app/");
    let output = inspect(&f);
    assert!(
        output.status.success(),
        "nested review: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let observed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        observed["details"]["candidate"]["path"],
        "app/specs/round_each.allium"
    );
    let declaration = intended[intended.find("contract RoundEachLine").unwrap()..].trim_end();
    assert_eq!(
        observed["details"]["candidate"]["text"]
            .as_str()
            .unwrap()
            .trim_end(),
        declaration
    );
    exact_file(
        &observed["details"]["tests"],
        "app/implementations/test_round_each.py",
        &f.read("app/implementations/test_round_each.py"),
    );
    let cwd = std::path::Path::new(observed["details"]["runner"]["cwd"].as_str().unwrap());
    assert!(cwd.is_absolute());
    assert_eq!(
        fs::canonicalize(cwd).unwrap(),
        fs::canonicalize(f.root.join("app")).unwrap()
    );
    f.success("review", &verdict());
    let run = f.success(
        "run",
        &["--candidate", "RoundEachLine", "--target", "python"],
    );
    assert_eq!(run["details"]["observation"]["outcome"], "passed");
    assert!(
        run["details"]["observation"]["tests"]["passed"]
            .as_u64()
            .unwrap()
            >= 5
    );
}

#[test]
fn newly_generated_nested_manifest_is_rejected_before_configuration_publication() {
    let f = Fixture::new("boundary-new-nested");
    f.write(
        "config/README.md",
        "This directory exists; the invalid new manifest parent is the issue.\n",
    );
    let arguments = [
        "--manifest",
        "config/targets.json",
        "--target",
        "python",
        "--command",
        "python3",
        "--arg=-B",
        "--arg=-m",
        "--arg",
        "unittest",
        "--arg",
        "discover",
        "--arg=-s",
        "--arg",
        "implementations",
        "--arg=-v",
        "--artifact",
        "implementations/invoice.py",
        "--artifact",
        TEST,
        "--artifact",
        "implementations/test_after_sum.py",
        "--artifact",
        HELPER,
        "--adapter",
        "unittest",
    ];
    let output = f.author("setup", &arguments, true);
    assert_eq!(
        output.status.code(),
        Some(2),
        "new nested manifest is unsupported setup: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    for path in [
        "project.json",
        "targets.json",
        "config/targets.json",
        "allium-workspace.json",
    ] {
        assert!(
            !f.root.join(path).exists(),
            "invalid setup must not publish {path}"
        );
    }
    assert!(
        !f.root.join("intent-records").exists(),
        "invalid configuration must not initialize authority"
    );
}

#[test]
fn explicitly_selected_source_under_ignored_directory_is_protected_before_choice_effects() {
    let f = Fixture::new("boundary-explicit-source-output");
    fs::create_dir(f.root.join("reports")).unwrap();
    fs::rename(f.root.join("specs"), f.root.join("reports/specs")).unwrap();
    f.success(
        "setup",
        &[
            "--spec",
            "reports/specs/invoice.allium",
            "--spec",
            "reports/specs/round_each.allium",
            "--spec",
            "reports/specs/round_after.allium",
        ],
    );
    relationship_and_choice(&f);
    let before = f.success("status", &["--history"]);
    let source_path = "reports/specs/round_after.allium";
    let source = f.read(source_path);
    let output = f.author(
        "choose",
        &[
            "--intent",
            "InvoiceTotals",
            "--candidate",
            "RoundAfterSum",
            "--by",
            "boundary-policy-reviewer",
            "--kind",
            "agent",
            "--reason",
            "Protected output must reject before this changed choice.",
            "--output",
            source_path,
        ],
        true,
    );
    assert!(
        !output.status.success(),
        "explicitly selected source is protected even under a normally ignored directory: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        f.read(source_path),
        source,
        "source bytes must remain exact"
    );
    let after = f.success("status", &["--history"]);
    for field in ["choices", "history", "reviews", "observations", "accepted"] {
        assert_eq!(
            after["details"][field], before["details"][field],
            "protected-output rejection changed {field}"
        );
    }
}

fn canonical_store_bytes(f: &Fixture) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn collect(
        base: &std::path::Path,
        directory: &std::path::Path,
        result: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                collect(base, &entry.path(), result);
            } else {
                result.insert(
                    entry
                        .path()
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let root = f.root.join("intent-records");
    let mut result = std::collections::BTreeMap::new();
    collect(&root, &root, &mut result);
    result
}

#[test]
fn source_relocation_cannot_replace_an_admitted_non_identity_record_at_its_operation_id() {
    let f = Fixture::new("boundary-identity-kind");
    setup(&f, &[]);
    let before_project = fs::read(f.root.join("project.json")).unwrap();
    let project: Value = serde_json::from_slice(&before_project).unwrap();
    let stable_id = project["identities"]["specs/round_each.allium#Contract:RoundEachLine"]
        .as_str()
        .unwrap();
    let record_id = format!("identity:{stable_id}");
    let request = json!({"id":record_id,"kind":"requirement","subject":stable_id,
        "target":null,"inputs":[],"evidence":[],"limits":["Synthetic collision boundary; admitted through public record protocol."],
        "data":{"summary":"This authored requirement must never be overwritten by source relocation.","references":[]}});
    controller_json(&f, ".boundary-core-request.json", &request);
    let binary = std::env::var_os("INTENT_AUTHORING_TEST_BINARY")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_BIN_EXE_intent")));
    let record = std::process::Command::new(binary)
        .args(["core", "record", "--store"])
        .arg(f.root.join("intent-records"))
        .arg("--input")
        .arg(f.root.join(".boundary-core-request.json"))
        .current_dir(&f.root)
        .env("INTENT_HOME", Fixture::home())
        .output()
        .unwrap();
    assert!(
        record.status.success(),
        "fixture must use a publicly admitted authored record, never fabricated store bytes: {}{}",
        String::from_utf8_lossy(&record.stdout),
        String::from_utf8_lossy(&record.stderr)
    );
    let authored: Value = serde_json::from_slice(&record.stdout).unwrap();
    assert_eq!(authored["record"]["kind"], "requirement");
    assert_eq!(authored["record"]["id"], record_id);
    assert_eq!(authored["record"]["data"], request["data"]);
    let before_store = canonical_store_bytes(&f);
    fs::rename(
        f.root.join("specs/round_each.allium"),
        f.root.join("specs/per_line.allium"),
    )
    .unwrap();
    let output = f.author(
        "setup",
        &[
            "--spec",
            "specs/invoice.allium",
            "--spec",
            "specs/per_line.allium",
            "--spec",
            "specs/round_after.allium",
        ],
        true,
    );
    assert!(
        !output.status.success(),
        "identity update must reject an existing different-kind canonical record: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(f.root.join("project.json")).unwrap(),
        before_project,
        "collision rejects before changing project navigation"
    );
    assert_eq!(
        canonical_store_bytes(&f),
        before_store,
        "the admitted requirement head, payload and complete canonical history remain unchanged"
    );
    assert!(
        f.root.join("specs/per_line.allium").exists(),
        "the caller's source move remains caller-owned"
    );
}
