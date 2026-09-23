//! Source: SharedDependenciesAndGates; DurableFindingsAndCompletion;
//! NativeWorkflowAndRetainedBoundaries.PreserveExactGitAdoption.
//! The setup reuses existing public-process governance fixtures unchanged.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::{json, Value};
use std::process::Command;

const PREPARE_REVIEW: &str = r#"import json, os, pathlib, sys
root, home, binary = map(pathlib.Path, sys.argv[1:])
sys.path.insert(0, str(home / 'tests'))
from test_review_governance import ReviewGovernance, BILLING, ARITHMETIC, HELPER, RECONCILIATION
c = ReviewGovernance()
c.repo = root
c.path = root / '.test-control'
c.path.mkdir(exist_ok=True)
c.binary = binary
c.env = dict(os.environ, INTENT_HOME=str(home), PYTHONDONTWRITEBYTECODE='1')
c.commands = []
c.counter = 0
(root / HELPER).write_text('# Existing public review helper, synthetic fixture.\n')
(root / RECONCILIATION).write_text(json.dumps({'source':'Canonical billing source','scope':[BILLING,ARITHMETIC], 'limit':'Synthetic local governance fixture; no authenticated reviewer'}))
baseline, review = c.approve(focus=(BILLING, ARITHMETIC), targets=('python','javascript'), identity='rebuild')
print(json.dumps({'baseline':baseline,'review':review}))
"#;

fn setup_review(f: &Fixture) -> Value {
    let script = f.write(".test-control/review_setup.py", PREPARE_REVIEW);
    let output = Command::new("python3")
        .arg("-I")
        .arg("-B")
        .arg(script)
        .arg(&f.root)
        .arg(Fixture::home())
        .arg(env!("CARGO_BIN_EXE_intent"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Public review fixture setup: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn ordinary_verify(f: &Fixture) -> Value {
    let output = f.root.join(".test-control/ordinary-evidence.json");
    f.cli(
        &strings(&[
            "verify",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
            "--manifest",
            f.root.join("targets.json").to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
        ]),
        0,
    );
    serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap()
}
fn candidate(f: &Fixture, name: &str) -> (std::path::PathBuf, std::path::PathBuf, Value) {
    let attempt = f.root.join(format!(".test-control/{name}-attempt.json"));
    f.cli(
        &strings(&[
            "git-propose",
            "--repository",
            f.root.to_str().unwrap(),
            "--kind",
            "policy",
            "--select",
            "billing.goal.issue=billing.refinement.issue",
            "--select",
            "arithmetic.goal.exact=arithmetic.refinement.sum",
            "--output",
            attempt.to_str().unwrap(),
        ]),
        0,
    );
    let evidence = f.root.join(format!(".test-control/{name}-evidence.json"));
    f.cli(
        &strings(&[
            "git-verify",
            "--repository",
            f.root.to_str().unwrap(),
            "--output",
            evidence.to_str().unwrap(),
        ]),
        0,
    );
    let recorded = serde_json::from_slice(&std::fs::read(&evidence).unwrap()).unwrap();
    (attempt, evidence, recorded)
}

fn prepare(f: &Fixture) -> std::process::Output {
    f.raw(&strings(&[
        "loop-prepare",
        "--root",
        f.root.to_str().unwrap(),
        "--goal",
        "Exercise a durable currency finding",
        "--slug",
        "rebuild-currency",
        "--focus",
        "billing.refinement.issue",
        "--target",
        "python",
        "--phase",
        "implementation",
    ]))
}
fn require_blocker(output: std::process::Output, finding: &str) {
    assert!(
        !output.status.success(),
        "Public boundary ignored relevant finding: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let bytes = if output.stdout.is_empty() {
        &output.stderr
    } else {
        &output.stdout
    };
    let value: Value = serde_json::from_slice(bytes).expect("structured ordinary boundary blocker");
    assert!(value.is_object());
    assert!(
        value.to_string().contains(finding),
        "Blocker must explain the actual finding: {value}"
    );
}
fn billing_fixture(label: &str) -> Fixture {
    let f = Fixture::new(label);
    // The known defect is an authentic immutable application snapshot, not a requirement
    // that the maintained working copy retain the bug after its eventual correction.
    let baseline = "ec6625e0894fa68d95a28b0a792014023d5b5922";
    let listing = Command::new("git")
        .args(["ls-tree", "-r", "--name-only", baseline, "examples/billing"])
        .current_dir(Fixture::home())
        .output()
        .unwrap();
    assert!(listing.status.success());
    for path in String::from_utf8(listing.stdout).unwrap().lines() {
        let blob = Command::new("git")
            .args(["show", &format!("{baseline}:{path}")])
            .current_dir(Fixture::home())
            .output()
            .unwrap();
        assert!(blob.status.success());
        let relative = path.strip_prefix("examples/billing/").unwrap();
        let target = f.root.join(relative);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, blob.stdout).unwrap();
    }
    f.init_git();
    f.commit("Copied unchanged maintained billing application");
    f
}

#[test]
fn green_target_tests_do_not_supply_missing_design_review_at_normal_implementation_entry() {
    let f = billing_fixture("green-missing-review");
    f.cli(
        &strings(&["review-init", "--root", f.root.to_str().unwrap()]),
        0,
    );
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    let green = ordinary_verify(&f);
    assert_eq!(green["summary"]["passing-tests"], 22);
    assert_eq!(green["summary"]["failing"], 0);
    let blocked = prepare(&f);
    assert!(
        !blocked.status.success(),
        "Green observations must not fabricate design approval"
    );
    let detail = String::from_utf8_lossy(&blocked.stdout).to_string()
        + &String::from_utf8_lossy(&blocked.stderr);
    assert!(
        detail.contains("review"),
        "Missing support needs an actionable review explanation: {detail}"
    );
    let discovery = f.core(
        "gate",
        &json!({"boundary":"discovery","subject":"billing.refinement.issue"}),
    );
    assert_eq!(
        discovery["gate"]["outcome"], "permitted",
        "Preparation remains available while implementation is blocked"
    );
}

#[test]
fn historical_maintained_currency_finding_survives_green_verify_and_blocks_real_loop_and_git_boundaries(
) {
    let f = billing_fixture("normal-finding-gates");
    setup_review(&f);
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    f.commit("Reviewed implementation scope with canonical core authority");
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
            "billing",
            "--required-goal",
            "billing.goal.issue",
            "--required-goal",
            "arithmetic.goal.exact",
            "--required-target",
            "python",
            "--require-review",
        ]),
        0,
    );
    let (control_attempt, control_evidence, control_run) = candidate(&f, "positive-control");
    assert_eq!(control_run["summary"]["passing-tests"], 22);
    let ready = f.cli(
        &strings(&[
            "git-review",
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            control_attempt.to_str().unwrap(),
            "--evidence",
            control_evidence.to_str().unwrap(),
        ]),
        0,
    );
    assert_eq!(ready["adoption"], "ready-for-decision");
    let accepted = f.cli(
        &strings(&[
            "git-adopt",
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            control_attempt.to_str().unwrap(),
            "--evidence",
            control_evidence.to_str().unwrap(),
            "--reason",
            "Positive control: reviewed candidate with no open findings",
        ]),
        0,
    );
    assert_eq!(
        accepted["adoption"], "adopted",
        "Core initialization must not make all adoptions fail"
    );
    let before = prepare(&f);
    assert!(
        before.status.success(),
        "Positive control must enter implementation before finding: {}{}",
        String::from_utf8_lossy(&before.stdout),
        String::from_utf8_lossy(&before.stderr)
    );
    let graph = f.cli(
        &strings(&[
            "graph",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
        ]),
        0,
    );
    let money = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "definition" && n["data"]["intent_id"] == "money.value")
        .unwrap();
    let probe=f.write("currency_counterexample.py", "import pathlib,sys,unittest\nsys.path.insert(0,str(pathlib.Path(__file__).parent/'implementations/python'))\nfrom python_app import money\nclass CurrencyCase(unittest.TestCase):\n    def test_usd_control(self): self.assertEqual(money('1', 'USD')['currency'], 'USD')\n    def test_empty(self): self.assertEqual(money('1', '')['currency'], '')\nif __name__ == '__main__': unittest.main(verbosity=2)\n");
    let observed=f.core("run",&json!({"id":"maintained-currency-probe","subject":"money.value","target":"python",
        "argv":["python3",probe],"cwd":f.root,"timeout_ms":10000,"adapter":"unittest",
        "inputs":[{"kind":"test","key":"currency-counterexample","path":"currency_counterexample.py"}]}));
    assert_eq!(observed["record"]["data"]["outcome"], "failed");
    assert_eq!(
        observed["record"]["data"]["tests"]["passed"], 1,
        "Actual maintained USD control must run"
    );
    assert_eq!(
        observed["record"]["data"]["tests"]["failed"], 1,
        "Actual maintained empty-currency gap must remain visible"
    );
    let finding=f.core("finding",&json!({"action":"open","id":"maintained-empty-currency","subject":"money.value","target":"python",
        "observed_revision":money["data"]["own_hash"],"evidence":["maintained-currency-probe"],
        "counterexample":"Canonical currency:String permits empty string; maintained implementation rejects it while22 mapped checks pass.","blocking":true}));
    assert_eq!(finding["record"]["data"]["status"], "open");
    let green = ordinary_verify(&f);
    assert_eq!(green["summary"]["passing-tests"], 22);
    assert_eq!(green["summary"]["failing"], 0);
    require_blocker(prepare(&f), "maintained-empty-currency");
    let status=f.core("status",&json!({"boundary":"implementation","subject":"billing.refinement.issue","target":"python"}));
    assert_eq!(status["gate"]["outcome"], "blocked");
    assert!(status["gate"]["diagnostics"]
        .to_string()
        .contains("maintained-empty-currency"));
    f.commit("Retain the real discovered currency finding without adopting a correction");
    let (attempt_path, evidence_path, evidence) = candidate(&f, "blocked-finding");
    assert_eq!(evidence["summary"]["passing-tests"], 22);
    require_blocker(
        f.raw(&strings(&[
            "git-review",
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            attempt_path.to_str().unwrap(),
            "--evidence",
            evidence_path.to_str().unwrap(),
        ])),
        "maintained-empty-currency",
    );
    let accepted = f.git(&["rev-parse", "refs/heads/intent-accepted"]);
    require_blocker(
        f.raw(&strings(&[
            "git-adopt",
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            attempt_path.to_str().unwrap(),
            "--evidence",
            evidence_path.to_str().unwrap(),
            "--reason",
            "Negative control must not adopt",
        ])),
        "maintained-empty-currency",
    );
    assert_eq!(
        f.git(&["rev-parse", "refs/heads/intent-accepted"]),
        accepted,
        "Blocked publication cannot advance accepted authority"
    );
}
