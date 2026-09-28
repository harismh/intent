//! Exact graph navigation is recorded through the advanced CLI, not JSON editing.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json, Value};
use std::{
    fs,
    process::{Command, Output},
};

const SOURCE: &str = "specs/round_each.allium#Contract:RoundEachLine";
const SPEC: &str = "specs/round_each.allium";
const CODE: &str = "implementations/invoice.py";
const TEST: &str = "implementations/test_round_each.py";

fn manifest(f: &Fixture) -> Value {
    serde_json::from_slice(&fs::read(f.root.join("targets.json")).unwrap()).unwrap()
}

fn target<'a>(manifest: &'a Value, id: &str) -> &'a Value {
    manifest["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()
}

fn link_output(f: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(["advanced", "link", "--root"])
        .arg(&f.root)
        .args(args)
        .arg("--json")
        .current_dir(&f.root)
        .env("INTENT_HOME", Fixture::home())
        .output()
        .unwrap()
}

fn link(f: &Fixture, args: &[&str]) -> Value {
    let output = link_output(f, args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["action"], "link");
    value
}

fn rejected_link(f: &Fixture, args: &[&str]) -> String {
    let output = link_output(f, args);
    assert!(!output.status.success());
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn map_tests(f: &Fixture, target: &str, test: &str, case: &str) {
    f.success(
        "tests",
        &[
            "--candidate",
            SOURCE,
            "--target",
            target,
            "--test",
            test,
            "--case",
            case,
            "--by",
            "test-author",
            "--kind",
            "agent",
            "--reason",
            "This named native assertion distinguishes per-line rounding.",
        ],
    );
}

#[test]
fn links_are_cli_generated_checked_and_reviewed_across_independent_targets() {
    let f = Fixture::new("links-generated");
    f.write(
        "implementations/invoice.js",
        "export function roundEachLine(lines) { return lines.reduce((sum, x) => sum + x, 0); }\n",
    );
    f.write(
        "implementations/test_round_each.js",
        "import { roundEachLine } from './invoice.js';\nconsole.log(roundEachLine([0.005, 0.005]));\n",
    );
    f.success(
        "setup",
        &[
            "--spec",
            SPEC,
            "--namespace",
            "invoice-links",
            "--target",
            "python",
            "--command",
            "python3",
            "--arg=-B",
            "--arg=-m",
            "--arg=unittest",
            "--arg=discover",
            "--arg=-s",
            "--arg=implementations",
            "--artifact",
            CODE,
            "--artifact",
            TEST,
            "--adapter",
            "unittest",
        ],
    );
    f.success(
        "setup",
        &[
            "--target",
            "javascript",
            "--command",
            "node",
            "--arg=implementations/test_round_each.js",
            "--artifact",
            "implementations/invoice.js",
            "--artifact",
            "implementations/test_round_each.js",
            "--adapter",
            "intent_json",
        ],
    );
    f.success(
        "select",
        &[
            "--source",
            SOURCE,
            "--by",
            "policy-author",
            "--kind",
            "human",
            "--reason",
            "Review this authored behavior across two implementations.",
        ],
    );
    map_tests(
        &f,
        "python",
        TEST,
        "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
    );
    map_tests(
        &f,
        "javascript",
        "implementations/test_round_each.js",
        "round_each.two_half_cents",
    );

    let before = fs::read(f.root.join("targets.json")).unwrap();
    assert_eq!(manifest(&f)["schema"], "intent-targets/4");
    let project: Value =
        serde_json::from_slice(&fs::read(f.root.join("project.json")).unwrap()).unwrap();
    let intent_id = project["identities"][SOURCE].as_str().unwrap().to_owned();
    let python_check = target(&manifest(&f), "python")["checks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let add_code = [
        "--target",
        "python",
        "--intent",
        &intent_id,
        "--role",
        "implementation",
        "--path",
        CODE,
        "--line",
        "1",
    ];
    let add_test = [
        "--target",
        "python",
        "--intent",
        &intent_id,
        "--role",
        "test",
        "--check",
        &python_check,
        "--path",
        TEST,
        "--line",
        "7",
    ];
    let invalid = rejected_link(
        &f,
        &[
            "--target", "python", "--intent", &intent_id, "--role", "test", "--check", "unmapped",
            "--path", TEST, "--line", "7",
        ],
    );
    assert!(invalid.contains("mapped test"), "{invalid}");
    let invalid = rejected_link(
        &f,
        &[
            "--target",
            "python",
            "--intent",
            &intent_id,
            "--role",
            "implementation",
            "--path",
            TEST,
            "--line",
            "9999",
        ],
    );
    assert!(invalid.contains("line exceeds"), "{invalid}");
    let invalid = rejected_link(
        &f,
        &[
            "--target",
            "python",
            "--intent",
            &intent_id,
            "--role",
            "implementation",
            "--path",
            "implementations/assertion_support.py",
            "--line",
            "1",
        ],
    );
    assert!(invalid.contains("declared target artifact"), "{invalid}");
    assert_eq!(fs::read(f.root.join("targets.json")).unwrap(), before);

    let direct = f.rejected("link", &add_code);
    assert!(direct.contains("Unknown command: link"), "{direct}");
    assert_eq!(link(&f, &add_code)["state"], "updated");
    assert_eq!(link(&f, &add_test)["state"], "updated");
    let javascript_check = target(&manifest(&f), "javascript")["checks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let javascript_test = [
        "--target",
        "javascript",
        "--intent",
        &intent_id,
        "--role",
        "test",
        "--check",
        &javascript_check,
        "--path",
        "implementations/test_round_each.js",
        "--line",
        "2",
    ];
    assert_eq!(link(&f, &javascript_test)["state"], "updated");
    let linked = manifest(&f);
    assert_eq!(linked["schema"], "intent-targets/4");
    assert_eq!(
        target(&linked, "python")["artifact_links"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        target(&linked, "javascript")["artifact_links"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let stable = fs::read(f.root.join("targets.json")).unwrap();
    assert_eq!(link(&f, &add_code)["state"], "unchanged");
    assert_eq!(fs::read(f.root.join("targets.json")).unwrap(), stable);

    let stale = f.author(
        "review",
        &[
            "--candidate",
            SOURCE,
            "--target",
            "python",
            "--by",
            "reviewer",
            "--kind",
            "agent",
        ],
        true,
    );
    assert_eq!(stale.status.code(), Some(1));
    let stale: Value = serde_json::from_slice(&stale.stdout).unwrap();
    assert_eq!(stale["details"]["review_state"], "stale");
    map_tests(
        &f,
        "python",
        TEST,
        "test_round_each.RoundEachLineTests.test_two_half_cents_round_individually",
    );
    let inspection = f.success(
        "review",
        &[
            "--candidate",
            SOURCE,
            "--target",
            "python",
            "--by",
            "reviewer",
            "--kind",
            "agent",
        ],
    );
    assert_eq!(
        inspection["details"]["artifact_links"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let mut remove_code = add_code.to_vec();
    remove_code.push("--remove");
    assert_eq!(link(&f, &remove_code)["state"], "updated");
    let after_removal = manifest(&f);
    assert_eq!(
        target(&after_removal, "python")["artifact_links"],
        json!([
            {"role":"test","intent_id":intent_id,"check_id":python_check,"path":TEST,"line":7}
        ])
    );
    assert_eq!(
        target(&after_removal, "javascript")["artifact_links"],
        target(&linked, "javascript")["artifact_links"]
    );
    f.ordinary_inputs_only();
}
