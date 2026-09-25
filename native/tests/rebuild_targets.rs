//! Source: DeterministicRecording.NativeTestBoundary, SharedDependenciesAndGates,
//! and REBUILD.md Ordinary target profile. Real unittest identities, not a bespoke success list.
mod rebuild_support;
use rebuild_support::{copy_tree, strings, Fixture};
use serde_json::{json, Value};

const MODEL:&str="from decimal import Decimal\ndef money(amount, currency):\n    if Decimal(amount) < 0: raise ValueError('negative amount')\n    return {'amount': str(Decimal(amount)), 'currency': currency}\n";
const CASES:&str="import unittest\nfrom model import money\nclass MoneyCase(unittest.TestCase):\n    def test_domain(self):\n        for currency in ['USD', '', '日本円']:\n            self.assertEqual(money('0', currency), {'amount':'0','currency':currency})\n            self.assertEqual(money('1', currency), {'amount':'1','currency':currency})\n    def test_nonnegative(self):\n        with self.assertRaises(ValueError): money('-1', 'USD')\n";
const MAIN: &str = "if __name__ == '__main__': unittest.main(verbosity=2)\n";

fn fixture(label: &str) -> (Fixture, Value) {
    let f = Fixture::new(label);
    f.write("specs/money.allium","-- allium: 3\nvalue Money {\n    amount: Decimal\n    currency: String\n    invariant NonNegative { this.amount >= 0 }\n}\ngiven {\n    sample: Money\n}\n");
    f.json("project.json",&json!({"schema":"intent-allium-project/1","namespace":"native","files":["specs/money.allium"],
        "identities":{"specs/money.allium#Module":"money.module","specs/money.allium#Value:Money":"money.value"},"catalogs":[]}));
    f.write("model.py", MODEL);
    f.write("native_tests.py", &format!("{CASES}{MAIN}"));
    let plan = f.cli(
        &strings(&[
            "requirements",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
        ]),
        0,
    );
    // Planner output supplies current source identities and obligation identifiers only.
    // The source above independently justifies the actual assertions in CASES.
    let mut check = plan["review_template"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["intent_id"] == "money.value")
        .unwrap()
        .clone();
    check["cases"] = json!([
        "__main__.MoneyCase.test_domain",
        "__main__.MoneyCase.test_nonnegative"
    ]);
    let manifest = json!({"schema":"intent-targets/3","targets":[{"id":"native-python",
        "command":["python3","-B","native_tests.py"],"artifacts":["native_tests.py","model.py"],
        "bindings":{"money.value":"model.money"},"checks":[check],"runner":{"adapter":"unittest","timeout_ms":5000}}]});
    f.json("targets.json", &manifest);
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    (f, manifest)
}
fn verify(f: &Fixture, name: &str, code: i32) -> Value {
    let path = f.root.join(format!("observations/{name}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    f.cli(
        &strings(&[
            "verify",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
            "--manifest",
            f.root.join("targets.json").to_str().unwrap(),
            "--output",
            path.to_str().unwrap(),
        ]),
        code,
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn ordinary_target_verification_maps_each_real_native_case_and_retains_source_coverage() {
    let (f, _) = fixture("native-target-positive");
    let result = verify(&f, "positive", 0);
    assert_eq!(
        result["summary"],
        json!({"blocked":0,"failing":0,"passing-tests":1})
    );
    assert_eq!(result["records"][0]["subject_id"], "money.value");
    assert_eq!(result["records"][0]["target_id"], "native-python");
    assert_eq!(result["records"][0]["outcome"], "passing-tests");
}

#[test]
fn linked_target_keeps_native_case_verification_separate_from_navigation() {
    let (f, mut manifest) = fixture("native-target-links");
    manifest["schema"] = json!("intent-targets/4");
    let check_id = manifest["targets"][0]["checks"][0]["id"].clone();
    manifest["targets"][0]["artifact_links"] = json!([
        {"role":"implementation","intent_id":"money.value","path":"model.py","line":2},
        {"role":"test","intent_id":"money.value","check_id":check_id,"path":"native_tests.py","line":4}
    ]);
    f.json("targets.json", &manifest);
    let result = verify(&f, "linked", 0);
    assert_eq!(result["summary"], json!({"blocked":0,"failing":0,"passing-tests":1}));
}

#[test]
fn aggregate_success_missing_duplicate_skipped_malformed_or_failed_native_cases_cannot_fill_mapped_coverage(
) {
    for defect in [
        "missing-id",
        "duplicate",
        "skipped",
        "counts-only",
        "zero",
        "exit-mismatch",
        "failed",
    ] {
        let (f, mut manifest) = fixture(&format!("native-target-{defect}"));
        match defect {
            "missing-id" => {
                manifest["targets"][0]["checks"][0]["cases"][0] =
                    json!("__main__.MoneyCase.test_never_executed")
            }
            "duplicate" => {
                f.write("native_tests.py",&format!("{CASES}\nimport sys\nsuite=unittest.TestSuite([MoneyCase('test_domain'),MoneyCase('test_domain'),MoneyCase('test_nonnegative')])\nresult=unittest.TextTestRunner(verbosity=2).run(suite)\nsys.exit(not result.wasSuccessful())\n"));
            }
            "skipped" => {
                f.write("native_tests.py",&format!("{}{MAIN}",CASES.replace("    def test_domain(self):","    @unittest.skip('required case did not execute')\n    def test_domain(self):")));
            }
            "counts-only" => {
                f.write(
                    "native_tests.py",
                    "import sys\nsys.stderr.write('Ran 2 tests in 0.001s\\n\\nOK\\n')\n",
                );
            }
            "zero" => {
                f.write("native_tests.py", &format!("import unittest\n{MAIN}"));
            }
            "exit-mismatch" => {
                f.write(
                    "native_tests.py",
                    &format!(
                        "{CASES}\nimport sys\nunittest.main(verbosity=2,exit=False)\nsys.exit(7)\n"
                    ),
                );
            }
            "failed" => {
                f.write(
                    "model.py",
                    &MODEL.replace("'currency': currency", "'currency': 'WRONG'"),
                );
            }
            _ => unreachable!(),
        }
        f.json("targets.json", &manifest);
        let result = verify(&f, defect, 1);
        assert_eq!(
            result["summary"]["passing-tests"], 0,
            "{defect} cannot report mapped success"
        );
        assert_eq!(
            result["records"][0]["outcome"],
            if defect == "failed" {
                "failing"
            } else {
                "blocked"
            },
            "{defect}"
        );
    }
}

#[test]
fn target_execution_limits_are_real_inputs_and_noncoverage_adapters_are_rejected() {
    let (f, mut manifest) = fixture("target-timeout");
    let slow = CASES.replace(
        "    def test_domain(self):",
        "    def test_domain(self):\n        import time,pathlib\n        pathlib.Path('entered').write_text('entered')\n        time.sleep(2.0)\n        pathlib.Path('finished').write_text('finished')",
    );
    f.write("native_tests.py", &format!("{slow}{MAIN}"));
    manifest["targets"][0]["runner"]["timeout_ms"] = json!(1000);
    f.json("targets.json", &manifest);
    let limited = verify(&f, "timed-out", 1);
    assert_eq!(limited["records"][0]["outcome"], "blocked");
    assert!(
        f.root.join("entered").is_file(),
        "The short-limit native case actually started"
    );
    // Wait beyond the fixture's original finishing point to expose a leaked process.
    // This observes cancellation effects; it is not a domain deadline oracle.
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(
        !f.root.join("finished").exists(),
        "The timed-out case must not continue to its finishing side effect"
    );
    std::fs::remove_file(f.root.join("entered")).unwrap();
    manifest["targets"][0]["runner"]["timeout_ms"] = json!(5000);
    f.json("targets.json", &manifest);
    let completed = verify(&f, "completed", 0);
    assert_eq!(completed["summary"]["passing-tests"], 1);
    assert!(
        f.root.join("entered").is_file() && f.root.join("finished").is_file(),
        "Larger configured limit permits real completion"
    );
    manifest["targets"][0]["runner"]["timeout_ms"] = json!(6000);
    f.json("targets.json", &manifest);
    let old = f.root.join("observations/completed.json");
    let report = f.cli(
        &strings(&[
            "check",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
            "--manifest",
            f.root.join("targets.json").to_str().unwrap(),
            "--evidence",
            old.to_str().unwrap(),
        ]),
        0,
    );
    assert!(
        report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["intent_id"] == "money.value" && row["freshness"] == "stale"),
        "Changing effective runner configuration must stale previous observations"
    );
    for adapter in ["exit_status", "unknown"] {
        manifest["targets"][0]["runner"]["adapter"] = json!(adapter);
        f.json("targets.json", &manifest);
        let result = f.raw(&strings(&[
            "verify",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
            "--manifest",
            f.root.join("targets.json").to_str().unwrap(),
            "--output",
            f.root
                .join(format!("observations/invalid-{adapter}.json"))
                .to_str()
                .unwrap(),
        ]));
        assert!(
            !result.status.success(),
            "{adapter} cannot certify target coverage"
        );
        assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked at"));
        let error: Value = serde_json::from_slice(&result.stderr)
            .expect("Invalid target adapter has structured rejection");
        assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
        assert!(!error["error"]["message"].as_str().unwrap_or("").is_empty());
    }
}

#[test]
fn native_target_freshness_tracks_cwd_and_executable_bytes_but_preserves_git_authority_context() {
    let (f, mut manifest) = fixture("native-working-context");
    let tools = Fixture::new("external-native-tool");
    let executable = tools.write("python-forwarder", "#!/bin/sh\nexec python3 \"$@\"\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    manifest["targets"][0]["command"][0] = json!(executable);
    f.json("targets.json", &manifest);
    assert_eq!(
        verify(&f, "original-context", 0)["summary"]["passing-tests"],
        1
    );
    let original = f.root.join("observations/original-context.json");
    let freshness = |root: &Fixture, evidence: &std::path::Path| {
        let report = root.cli(
            &strings(&[
                "check",
                "--project",
                root.root.join("project.json").to_str().unwrap(),
                "--manifest",
                root.root.join("targets.json").to_str().unwrap(),
                "--evidence",
                evidence.to_str().unwrap(),
            ]),
            0,
        );
        report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["intent_id"] == "money.value")
            .unwrap()["freshness"]
            .clone()
    };
    assert_eq!(freshness(&f, &original), "current");
    let copied = Fixture::new("same-native-bytes-other-root");
    copy_tree(&f.root, &copied.root);
    assert_eq!(
        std::fs::read(f.root.join("targets.json")).unwrap(),
        std::fs::read(copied.root.join("targets.json")).unwrap()
    );
    assert_eq!(
        freshness(&copied, &original),
        "stale",
        "Identical runner JSON/artifacts in another working root are a different execution context"
    );
    assert_eq!(
        freshness(&f, &original),
        "current",
        "Inspecting another root cannot mutate original evidence"
    );
    tools.write("python-forwarder","#!/bin/sh\n# Same path and behavior, different actually resolved executable bytes.\nexec python3 \"$@\"\n");
    assert_eq!(freshness(&f,&original),"stale","The selected executable is a real evidence input even when outside declared source artifacts");
    assert_eq!(
        verify(&f, "new-executable", 0)["summary"]["passing-tests"],
        1
    );
    assert_eq!(
        freshness(&f, &f.root.join("observations/new-executable.json")),
        "current"
    );

    // A Git verifier's internal temporary snapshot is owned by one authority context.
    // It must not be mistaken for an unrelated caller's copied working directory.
    f.json("catalog.json",&json!({"schema":"intent-catalog/1",
        "goals":[{"id":"money.goal","revision":1,"meaning":"Preserve the declared Money domain."}],
        "refinements":[{"id":"money.refinement","revision":1,"meaning":"Apply the exact Money value constraint.",
            "goal":"money.goal","obligations":["money.value"]}]}));
    let mut project: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("project.json")).unwrap()).unwrap();
    project["catalogs"] = json!(["catalog.json"]);
    f.json("project.json", &project);
    let plan = f.cli(
        &strings(&[
            "requirements",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
        ]),
        0,
    );
    let current = plan["review_template"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["intent_id"] == "money.value")
        .unwrap();
    manifest["targets"][0]["checks"][0]["against"] = current["against"].clone();
    manifest["targets"][0]["checks"][0]["covers"] = current["covers"].clone();
    f.json("targets.json", &manifest);
    f.init_git();
    let candidate = f.commit("Stable native runner and canonical Money acceptance context");
    f.cli(
        &strings(&[
            "git-init",
            "--repository",
            f.root.to_str().unwrap(),
            "--project",
            "project.json",
            "--manifest",
            "targets.json",
            "--scope",
            "money",
            "--required-goal",
            "money.goal",
            "--required-target",
            "native-python",
        ]),
        0,
    );
    let accepted = f.git(&["rev-parse", "refs/heads/intent-accepted"]);
    let attempt = f.root.join("git-attempt.json");
    let evidence = f.root.join("git-evidence.json");
    f.cli(
        &strings(&[
            "git-propose",
            "--repository",
            f.root.to_str().unwrap(),
            "--candidate",
            &candidate,
            "--kind",
            "policy",
            "--select",
            "money.goal=money.refinement",
            "--output",
            attempt.to_str().unwrap(),
        ]),
        0,
    );
    f.cli(
        &strings(&[
            "git-verify",
            "--repository",
            f.root.to_str().unwrap(),
            "--candidate",
            &candidate,
            "--output",
            evidence.to_str().unwrap(),
        ]),
        0,
    );
    let observed: Value = serde_json::from_slice(&std::fs::read(&evidence).unwrap()).unwrap();
    assert_eq!(
        observed["summary"],
        json!({"blocked":0,"failing":0,"passing-tests":1})
    );
    let reviewed = f.cli(
        &strings(&[
            "git-review",
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            attempt.to_str().unwrap(),
            "--evidence",
            evidence.to_str().unwrap(),
        ]),
        0,
    );
    assert_eq!(
        reviewed["adoption"], "ready-for-decision",
        "Current internal Git snapshots retain their authority-relative execution context"
    );
    assert_eq!(
        f.git(&["rev-parse", "refs/heads/intent-accepted"]),
        accepted,
        "Review remains observational"
    );
}
