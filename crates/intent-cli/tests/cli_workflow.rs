use intent_jcs::Digest;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

fn intent_bin() -> &'static str {
    env!("CARGO_BIN_EXE_intent")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn run_intent(root: &Path, args: &[&str]) -> Output {
    Command::new(intent_bin())
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .expect("spawn intent binary")
}

fn run_intent_json(root: &Path, args: &[&str]) -> (i32, Value, String) {
    let out = Command::new(intent_bin())
        .arg("--root")
        .arg(root)
        .arg("--json")
        .args(args)
        .output()
        .expect("spawn intent binary");
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let val = if !stdout.trim().is_empty() {
        serde_json::from_str(&stdout).unwrap_or_else(|e| {
            panic!("invalid stdout JSON ({e}): {stdout}\nstderr: {stderr}");
        })
    } else {
        Value::Null
    };
    (code, val, stderr)
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_git_workspace() -> TempDir {
    let dir = TempDir::new().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.name", "Test User"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    dir
}

fn write_sample_python_project(root: &Path) {
    fs::create_dir_all(root.join("specs")).unwrap();
    fs::write(
        root.join("specs/main.allium"),
        r#"-- allium: 3

entity Counter {
    value: Integer
}

rule IncrementCounter {
    when: IncrementCounter(amount)
    requires: amount > 0
    ensures: Counter.created(value: amount)
}
"#,
    )
    .unwrap();

    fs::write(
        root.join("app.py"),
        "def increment(amount):\n    if amount <= 0:\n        raise ValueError('must be positive')\n    return {'value': amount}\n",
    )
    .unwrap();

    fs::write(
        root.join("tests.py"),
        r#"import json, sys, app

req = json.load(sys.stdin)
results = []
for check in req['checks']:
    cid = check['id']
    try:
        assert app.increment(3) == {'value': 3}
        try:
            app.increment(0)
            raise AssertionError('expected rejection')
        except ValueError:
            pass
        results.append({'check_id': cid, 'outcome': 'passed', 'details': 'ok'})
    except Exception as exc:
        results.append({'check_id': cid, 'outcome': 'failed', 'details': str(exc)})

print(json.dumps({
    'schema': 'intent-test-results/1',
    'request_id': req['request_id'],
    'results': results,
}))
sys.exit(0 if all(r['outcome'] == 'passed' for r in results) else 1)
"#,
    )
    .unwrap();
}

#[test]
fn cli_full_happy_path_self_review_block_and_non_mutating_git_accept() {
    let dir = init_git_workspace();
    let root = dir.path();
    write_sample_python_project(root);

    // 1. Pre-init status shows friendly onboarding and exit 0.
    let (code, onboard, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(onboard["initialized"], false);
    assert_eq!(
        onboard["discovered_specs"],
        serde_json::json!(["specs/main.allium"])
    );

    // 2. Init workspace + target.
    let (code, init_val, err) = run_intent_json(
        root,
        &[
            "init",
            "--namespace",
            "acme",
            "--target",
            "python",
            "--command",
            "python3",
            "--arg",
            "tests.py",
            "--adapter",
            "intent_json",
            "--artifact",
            "app.py",
            "--artifact",
            "tests.py",
        ],
    );
    assert_eq!(code, 0, "init stderr: {err}");
    assert_eq!(init_val["namespace"], "acme");
    assert!(init_val["targets"]["python"].is_object());

    // 3. Status before selection -> blocked on NoBehaviorSelected.
    let (code, st0, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(st0["adoption_ready"], false);

    // 4. Select using locator (`specs/main.allium#Rule:IncrementCounter`).
    let (code, sel_out, err) = run_intent_json(
        root,
        &[
            "select",
            "--subject",
            "specs/main.allium#Rule:IncrementCounter",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Select counter rule",
        ],
    );
    assert_eq!(code, 0, "select stderr: {err}");
    let subject = sel_out["data"]["selected"].as_str().unwrap().to_string();
    assert_eq!(subject, "acme:specs/main.allium#Rule:IncrementCounter");

    // Read obligations from status rows so we map all planned obligations.
    let (code, st1, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    let rows = st1["rows"].as_array().unwrap();
    assert!(!rows.is_empty());
    let mut covers_args: Vec<String> = Vec::new();
    for r in rows {
        let ob = r["obligation"].as_str().unwrap();
        covers_args.push(format!("{ob}=counter.increment"));
    }

    // 5. Register test baseline.
    let mut tests_cmd: Vec<&str> = vec![
        "tests",
        "--subject",
        &subject,
        "--target",
        "python",
        "--test",
        "tests.py",
        "--case",
        "counter.increment",
        "--by",
        "coder",
        "--kind",
        "agent",
        "--reason",
        "Map increment counter obligations",
    ];
    for c in &covers_args {
        tests_cmd.push("--covers");
        tests_cmd.push(c);
    }
    let (code, _, err) = run_intent_json(root, &tests_cmd);
    assert_eq!(code, 0, "tests stderr: {err}");

    // 6. Inspect review displays authored Allium lines, test lines, and mappings.
    let inspect_out = run_intent(
        root,
        &[
            "review",
            "--subject",
            &subject,
            "--target",
            "python",
            "--inspect",
        ],
    );
    assert_eq!(inspect_out.status.code(), Some(0));
    let inspect_stdout = String::from_utf8_lossy(&inspect_out.stdout);
    assert!(inspect_stdout.contains("rule IncrementCounter"));
    assert!(inspect_stdout.contains("assert app.increment(3) == {'value': 3}"));
    assert!(inspect_stdout.contains("counter.increment"));

    // 7. Self-review by baseline author ("coder") MUST block with exit 1.
    let (code, _, err) = run_intent_json(
        root,
        &[
            "review",
            "--subject",
            &subject,
            "--target",
            "python",
            "--verdict",
            "approved",
            "--by",
            "coder",
            "--kind",
            "agent",
            "--summary",
            "Self approval attempt",
        ],
    );
    assert_eq!(code, 1, "expected self-review block, stderr: {err}");
    assert!(err.contains("blocked"));

    // 8. Independent review by "bob" succeeds.
    let (code, _, err) = run_intent_json(
        root,
        &[
            "review",
            "--subject",
            &subject,
            "--target",
            "python",
            "--verdict",
            "approved",
            "--by",
            "bob",
            "--kind",
            "human",
            "--summary",
            "Reviewed assertions and preconditions",
        ],
    );
    assert_eq!(code, 0, "review stderr: {err}");

    // 9. Run tests -> passing observation.
    let (code, run_val, err) = run_intent_json(
        root,
        &["run", "--target", "python", "--by", "bob", "--kind", "human"],
    );
    assert_eq!(code, 0, "run stderr: {err}");
    assert_eq!(run_val["all_succeeded"], true);

    // 10. Status shows adoption_ready == true.
    let (code, st2, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(st2["implementation_ready"], true);
    assert_eq!(st2["adoption_ready"], true);

    // 11. Accept before committing fails (materialized tree lacks intent.toml / store).
    git(root, &["add", "specs/main.allium", "app.py", "tests.py"]);
    git(root, &["commit", "-q", "-m", "code only without store"]);
    let (code, _, _) = run_intent_json(
        root,
        &[
            "accept",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Should block without committed store",
        ],
    );
    assert_eq!(code, 1);

    // 12. Commit full workspace + store, then accept!
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "verified candidate"]);
    let head_before = git(root, &["rev-parse", "HEAD"]);

    // Add an untracked dirty file in working tree to verify working tree & HEAD stay untouched.
    fs::write(root.join("scratch.txt"), "uncommitted note\n").unwrap();

    let (code, acc_val, err) = run_intent_json(
        root,
        &[
            "accept",
            "--commit",
            "HEAD",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Adopt verified counter behavior",
        ],
    );
    assert_eq!(code, 0, "accept stderr: {err}");
    assert_eq!(acc_val["kind"], "policy");
    assert_eq!(acc_val["basis"]["source_commit"], head_before);
    assert_eq!(acc_val["basis"]["revision"], 1);

    // Verify HEAD and working tree were NOT mutated.
    assert_eq!(git(root, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(
        fs::read_to_string(root.join("scratch.txt")).unwrap(),
        "uncommitted note\n"
    );
    assert!(!root.join("intent-accepted.json").exists());

    // 13. Status --history shows accepted basis and operations log.
    let (code, hist_val, err) = run_intent_json(root, &["status", "--history"]);
    assert_eq!(code, 0, "status --history stderr: {err}");
    assert_eq!(hist_val["accepted"]["source_commit"], head_before);
    assert_eq!(hist_val["accepted"]["revision"], 1);
    assert!(hist_val["operations"].as_array().unwrap().len() >= 4);
}

#[test]
fn cli_witness_stales_after_test_edit_review_and_passing_rerun() {
    let dir = init_git_workspace();
    let root = dir.path();
    write_sample_python_project(root);
    let intent = |args: &[&str]| {
        let (code, output, err) = run_intent_json(root, args);
        assert_eq!(code, 0, "{args:?}: {err}");
        output
    };
    intent(&[
        "init", "--namespace", "acme", "--target", "python", "--command", "python3", "--arg",
        "tests.py", "--adapter", "intent_json", "--artifact", "app.py",
    ]);
    let mut config = intent_store::config::load_config(root).unwrap();
    config.policy.require_review = true;
    config.policy.require_witness = true;
    intent_store::config::save_config(root, &config).unwrap();

    let subject = "specs/main.allium#Rule:IncrementCounter";
    intent(&[
        "select", "--subject", subject, "--by", "owner", "--kind", "human", "--reason",
        "Verify the counter rule",
    ]);
    let status = intent(&["status"]);
    let covers: Vec<String> = status["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| format!("{}=counter.increment", row["obligation"].as_str().unwrap()))
        .collect();
    let verify = || {
        let mut args = vec![
            "tests", "--subject", subject, "--target", "python", "--test", "tests.py", "--case",
            "counter.increment", "--by", "coder", "--kind", "agent", "--reason", "Map assertions",
        ];
        for mapping in &covers {
            args.extend(["--covers", mapping]);
        }
        intent(&args);
        intent(&[
            "review", "--subject", subject, "--target", "python", "--verdict", "approved", "--by",
            "reviewer", "--kind", "human", "--summary", "Checked the assertions",
        ]);
        let run = intent(&["run", "--target", "python"]);
        assert_eq!(run["all_succeeded"], true);
        run["runs"][0]["observation"]["revision"].as_str().unwrap().to_owned()
    };
    let loop_dir = root.join(".allium-loop");
    fs::create_dir(&loop_dir).unwrap();
    let ingest = |ground_truth: &str| {
        let test_hash = Digest::from_bytes(&fs::read(root.join("tests.py")).unwrap());
        let ledger = serde_json::json!({
            "goal": "Verify counter", "mode": "spec-first", "tick": 1,
            "generated_test_hashes": {"tests.py": test_hash}
        });
        let checks: Vec<_> = [
            ("tests-pass", ground_truth),
            ("no-test-weakened", "Generated test hash matches"),
            ("coverage", "All obligations mapped"),
            ("weed-verdict", "Clean"),
            ("open-questions", "None"),
            ("convergence", "Conditions hold"),
        ]
        .into_iter()
        .map(|(name, ground_truth)| {
            serde_json::json!({"name": name, "result": "pass", "ground_truth": ground_truth})
        })
        .collect();
        let witness = serde_json::json!({
            "verdict": "PASS", "checks": checks, "violations": [],
            "record_path": ".allium-loop/counter.witness.json", "summary": "Checks passed"
        });
        for (file, value) in [("counter.json", ledger), ("counter.witness.json", witness)] {
            fs::write(loop_dir.join(file), serde_json::to_vec(&value).unwrap()).unwrap();
        }
        let receipt = intent(&[
            "ingest", "--slug", "counter", "--harness-root", repo_root().to_str().unwrap(), "--by",
            "witness", "--kind", "agent",
        ]);
        assert_eq!(receipt["data"]["verdict"], "witness_pass");
    };
    let assert_stale_witness = || {
        let status = intent(&["status"]);
        assert_eq!(status["implementation_ready"], true);
        assert_eq!(status["adoption_ready"], false);
        let blockers = status["blockers"].as_array().unwrap();
        assert_eq!(blockers.len(), 1, "{blockers:?}");
        assert_eq!(blockers[0]["code"], "stale_witness");
    };

    let first = verify();
    ingest("Suite passed without recorded observation references");
    assert_stale_witness();
    let first_ground_truth = format!("Suite passed\nintent-observation: {first}");
    ingest(&first_ground_truth);
    assert_eq!(intent(&["status"])["adoption_ready"], true);

    let test_path = root.join("tests.py");
    let test = fs::read_to_string(&test_path).unwrap();
    fs::write(&test_path, test.replace("app.increment(0)", "app.increment(-1)")).unwrap();
    let second = verify();
    assert_ne!(first, second);
    assert_stale_witness();
    git(root, &["add", "intent.toml", "intent-records", "specs", "app.py", "tests.py"]);
    git(root, &["commit", "-qm", "Candidate with stale witness"]);
    let (code, _, err) = run_intent_json(
        root,
        &["accept", "--by", "owner", "--kind", "human", "--reason", "Adopt counter"],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("StaleWitness"), "{err}");

    // Ingesting the same witness against a fresh ledger cannot relabel the old observation.
    ingest(&first_ground_truth);
    assert_stale_witness();
    ingest(&format!("Suite passed\nintent-observation: {second}"));
    assert_eq!(intent(&["status"])["adoption_ready"], true);
}

#[test]
fn cli_alternatives_and_choice_switching() {
    let dir = init_git_workspace();
    let root = dir.path();
    fs::create_dir_all(root.join("specs")).unwrap();
    fs::write(
        root.join("specs/choices.allium"),
        r#"-- allium: 3

entity Item {
    price: Integer
}

rule OptionA {
    when: OptionA(p)
    ensures: Item.created(price: p)
}

rule OptionB {
    when: OptionB(p)
    ensures: Item.created(price: p)
}
"#,
    )
    .unwrap();

    let (code, _, _) = run_intent_json(root, &["init", "--namespace", "choices"]);
    assert_eq!(code, 0);

    // Register 2 competing candidates without choosing yet.
    let (code, sel_val, err) = run_intent_json(
        root,
        &[
            "select",
            "--subject",
            "pricing.strategy",
            "--candidate",
            "specs/choices.allium#Rule:OptionA",
            "--candidate",
            "specs/choices.allium#Rule:OptionB",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Evaluate pricing alternatives",
        ],
    );
    assert_eq!(code, 0, "select candidates stderr: {err}");
    assert_eq!(sel_val["data"]["candidates"].as_array().unwrap().len(), 2);
    assert!(sel_val["data"]["selected"].is_null());

    // Status should report UnselectedChoice blocker.
    let (code, st0, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert!(
        st0["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["code"] == "unselected_choice")
    );

    // Choose OptionB.
    let (code, sel_b, err) = run_intent_json(
        root,
        &[
            "select",
            "--subject",
            "pricing.strategy",
            "--choose",
            "specs/choices.allium#Rule:OptionB",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Pick OptionB",
        ],
    );
    assert_eq!(code, 0, "choose B stderr: {err}");
    assert_eq!(
        sel_b["data"]["selected"],
        "choices:specs/choices.allium#Rule:OptionB"
    );
    assert_eq!(sel_b["data"]["candidates"].as_array().unwrap().len(), 2);

    // Switch choice to OptionA, preserving both candidates.
    let (code, sel_a, err) = run_intent_json(
        root,
        &[
            "select",
            "--subject",
            "pricing.strategy",
            "--choose",
            "specs/choices.allium#Rule:OptionA",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Switch to OptionA",
        ],
    );
    assert_eq!(code, 0, "choose A stderr: {err}");
    assert_eq!(
        sel_a["data"]["selected"],
        "choices:specs/choices.allium#Rule:OptionA"
    );
    assert_eq!(sel_a["data"]["candidates"].as_array().unwrap().len(), 2);
}

#[test]
fn cli_finding_blocks_adoption_until_resolved_with_passing_observation() {
    let dir = init_git_workspace();
    let root = dir.path();
    write_sample_python_project(root);

    assert_eq!(
        run_intent_json(
            root,
            &[
                "init",
                "--namespace",
                "acme",
                "--target",
                "python",
                "--command",
                "python3",
                "--arg",
                "tests.py",
                "--adapter",
                "intent_json",
                "--artifact",
                "app.py",
                "--artifact",
                "tests.py",
            ],
        )
        .0,
        0
    );
    let subject = "acme:specs/main.allium#Rule:IncrementCounter";
    assert_eq!(
        run_intent_json(
            root,
            &[
                "select",
                "--subject",
                subject,
                "--by",
                "alice",
                "--reason",
                "scope",
            ],
        )
        .0,
        0
    );
    let (_, st0, _) = run_intent_json(root, &["status"]);
    let mut tests_cmd: Vec<String> = vec![
        "tests".into(),
        "--subject".into(),
        subject.into(),
        "--target".into(),
        "python".into(),
        "--test".into(),
        "tests.py".into(),
        "--case".into(),
        "counter.increment".into(),
        "--by".into(),
        "coder".into(),
        "--kind".into(),
        "agent".into(),
        "--reason".into(),
        "baseline".into(),
    ];
    for r in st0["rows"].as_array().unwrap() {
        tests_cmd.push("--covers".into());
        tests_cmd.push(format!("{}=counter.increment", r["obligation"].as_str().unwrap()));
    }
    let tests_refs: Vec<&str> = tests_cmd.iter().map(String::as_str).collect();
    assert_eq!(run_intent_json(root, &tests_refs).0, 0);
    assert_eq!(
        run_intent_json(
            root,
            &[
                "review",
                "--subject",
                subject,
                "--target",
                "python",
                "--verdict",
                "approved",
                "--by",
                "bob",
                "--summary",
                "approved",
            ],
        )
        .0,
        0
    );
    assert_eq!(
        run_intent_json(root, &["run", "--target", "python", "--by", "bob"]).0,
        0
    );

    // Open a blocking finding -> adoption_ready becomes false despite green run.
    let (code, _, err) = run_intent_json(
        root,
        &[
            "finding",
            "open",
            "--id",
            "find-1",
            "--subject",
            subject,
            "--target",
            "python",
            "--counterexample",
            "increment(True) accepted as 1",
            "--by",
            "bob",
            "--reason",
            "bool is int subclass in Python",
        ],
    );
    assert_eq!(code, 0, "finding open stderr: {err}");

    let (code, st_blocked, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(st_blocked["adoption_ready"], false);
    assert_eq!(st_blocked["open_findings"].as_array().unwrap().len(), 1);

    // Edit app.py to fix bug, verify resolving BEFORE re-running `intent run` blocks!
    fs::write(
        root.join("app.py"),
        "def increment(amount):\n    if isinstance(amount, bool) or amount <= 0:\n        raise ValueError('must be positive int')\n    return {'value': amount}\n",
    )
    .unwrap();
    let (code, _, _) = run_intent_json(
        root,
        &[
            "finding",
            "resolve",
            "--id",
            "find-1",
            "--subject",
            subject,
            "--target",
            "python",
            "--resolution",
            "implementation_correction",
            "--file",
            "app.py",
            "--by",
            "bob",
            "--reason",
            "Rejected bool",
        ],
    );
    assert_eq!(code, 1, "resolving with stale observation must block");

    // Re-run tests, then resolve finding -> adoption_ready becomes true again!
    assert_eq!(
        run_intent_json(root, &["run", "--target", "python", "--by", "bob"]).0,
        0
    );
    let (code, resolved, err) = run_intent_json(
        root,
        &[
            "finding",
            "resolve",
            "--id",
            "find-1",
            "--subject",
            subject,
            "--target",
            "python",
            "--resolution",
            "implementation_correction",
            "--file",
            "app.py",
            "--by",
            "bob",
            "--reason",
            "Rejected bool and re-verified",
        ],
    );
    assert_eq!(code, 0, "finding resolve stderr: {err}");
    assert_eq!(resolved["data"]["status"], "resolved");
    assert!(!resolved["record"]["content"]["evidence"].as_array().unwrap().is_empty());

    let (code, st_ready, _) = run_intent_json(root, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(st_ready["adoption_ready"], true);
}

#[test]
fn cli_decision_human_required_and_claim_and_ingest() {
    let dir = init_git_workspace();
    let root = dir.path();
    write_sample_python_project(root);
    assert_eq!(
        run_intent_json(
            root,
            &[
                "init",
                "--namespace",
                "acme",
                "--target",
                "python",
                "--command",
                "python3",
                "--arg",
                "tests.py",
                "--adapter",
                "intent_json",
                "--artifact",
                "app.py",
                "--artifact",
                "tests.py",
            ],
        )
        .0,
        0
    );

    let subject = "acme:specs/main.allium#Rule:IncrementCounter";
    assert_eq!(
        run_intent_json(
            root,
            &["select", "--subject", subject, "--by", "alice", "--reason", "scope"],
        )
        .0,
        0
    );

    // Human-required decision cannot be resolved by an agent.
    let (code, _, _) = run_intent_json(
        root,
        &[
            "decision",
            "--id",
            "dec-overflow",
            "--subject",
            subject,
            "--question",
            "Allow arbitrary precision?",
            "--option",
            "yes",
            "--option",
            "no",
            "--status",
            "resolved",
            "--choice",
            "yes",
            "--human-required",
            "--by",
            "bot",
            "--kind",
            "agent",
            "--reason",
            "agent guess",
        ],
    );
    assert_eq!(code, 1);

    // Human resolution succeeds.
    let (code, dec_val, err) = run_intent_json(
        root,
        &[
            "decision",
            "--id",
            "dec-overflow",
            "--subject",
            subject,
            "--question",
            "Allow arbitrary precision?",
            "--option",
            "yes",
            "--option",
            "no",
            "--status",
            "resolved",
            "--choice",
            "yes",
            "--human-required",
            "--by",
            "alice",
            "--kind",
            "human",
            "--reason",
            "Explicit human judgment",
        ],
    );
    assert_eq!(code, 0, "decision stderr: {err}");
    assert_eq!(dec_val["data"]["status"], "resolved");

    // External verification claim (`intent claim`).
    fs::write(
        root.join("checker.py"),
        r#"import json
print(json.dumps({
    "schema": "intent-claim-result/1",
    "claim_symbol": "inc_positive",
    "outcome": "accepted",
    "assumptions": ["arbitrary-precision-int"],
    "diagnostics": []
}))
"#,
    )
    .unwrap();
    let (code, claim_val, err) = run_intent_json(
        root,
        &[
            "claim",
            "--id",
            "claim-1",
            "--subject",
            subject,
            "--method",
            "toy-prover",
            "--version",
            "1.0.0",
            "--symbol",
            "inc_positive",
            "--file",
            "app.py",
            "--command",
            "python3",
            "--arg",
            "checker.py",
            "--by",
            "verifier",
            "--kind",
            "agent",
        ],
    );
    assert_eq!(code, 0, "claim stderr: {err}");
    assert_eq!(claim_val["data"]["outcome"], "accepted");

    // Loop witness ingestion (`intent ingest`) with repo_root() as --harness-root.
    let loop_dir = root.join(".allium-loop");
    fs::create_dir_all(&loop_dir).unwrap();
    let test_hash = Digest::from_bytes(&fs::read(root.join("tests.py")).unwrap());
    fs::write(
        loop_dir.join("counter-slice.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "goal": "Verify counter",
            "mode": "spec-first",
            "tick": 1,
            "open_questions": [],
            "generated_test_hashes": {
                "tests.py": format!("sha256:{}", test_hash)
            },
            "reconciliation": "1 obligations, 1 covered, 0 uncovered",
            "last_results": {
                "weed": {"phase": "weed", "verdict": "clean", "divergences": []},
                "propagate": {"phase": "propagate", "obligations": {"total": 1, "covered": 1, "uncovered": 0}, "uncovered_obligations": []}
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        loop_dir.join("counter-slice.witness.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "phase": "witness",
            "verdict": "PASS",
            "checks": [
                {"name": "tests-pass", "result": "pass", "ground_truth": "exit 0"},
                {"name": "no-test-weakened", "result": "pass", "ground_truth": "hashes match"},
                {"name": "coverage", "result": "pass", "ground_truth": "1/1"},
                {"name": "weed-verdict", "result": "pass", "ground_truth": "clean"},
                {"name": "open-questions", "result": "pass", "ground_truth": "0"},
                {"name": "convergence", "result": "pass", "ground_truth": "converged"}
            ],
            "violations": [],
            "record_path": ".allium-loop/counter-slice.witness.json",
            "summary": "All checks passed"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        loop_dir.join("counter-slice.trace.jsonl"),
        serde_json::to_string(&serde_json::json!({
            "tick": 1,
            "phases": [{"name": "weed"}],
            "tests": {"passed": 1, "failed": 0},
            "weed": "clean",
            "uncovered_obligations": 0,
            "open_questions": {"blocking": 0, "parked": 0}
        }))
        .unwrap(),
    )
    .unwrap();

    let harness = repo_root();
    let (code, ingest_val, err) = run_intent_json(
        root,
        &[
            "ingest",
            "--slug",
            "counter-slice",
            "--subject",
            subject,
            "--target",
            "python",
            "--harness-root",
            harness.to_str().unwrap(),
            "--by",
            "allium-loop",
            "--kind",
            "agent",
        ],
    );
    assert_eq!(code, 0, "ingest stderr: {err}");
    assert_eq!(ingest_val["data"]["verdict"], "witness_pass");
}

#[test]
fn build_explorer_model_on_examples_billing_matches_contract() {
    let billing_root = repo_root().join("examples/billing");
    let (model, allowlist) = intent_cli::explorer::build_explorer_model(&billing_root)
        .expect("build_explorer_model on examples/billing");

    assert_eq!(model["schema"], "intent-explorer/1");
    assert_eq!(model["project"], "example");
    assert!(!model["fingerprint"].as_str().unwrap().is_empty());

    let specs = model["specs"].as_array().unwrap();
    let ids: Vec<&str> = specs.iter().map(|s| s["id"].as_str().unwrap()).collect();
    for expected in [
        "billing.issue",
        "billing.create",
        "billing.invoice",
        "billing.surface",
        "money.value",
        "arithmetic.sum",
        "arithmetic.total",
        "arithmetic.surface",
        "telemetry.record",
        "telemetry.metric",
        "telemetry.surface",
    ] {
        assert!(
            ids.contains(&expected),
            "missing expected spec '{expected}' in {ids:?}"
        );
    }

    let relations = model["relations"].as_array().unwrap();
    assert!(!relations.is_empty(), "expected semantic edges in billing");

    let targets = model["targets"].as_array().unwrap();
    let target_ids: Vec<&str> = targets.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert!(target_ids.contains(&"python"));
    assert!(target_ids.contains(&"javascript"));

    assert!(allowlist.contains("specs/billing/invoices.allium"));
    assert!(allowlist.contains("specs/shared/money.allium"));
    assert!(allowlist.contains("implementations/python/python_app.py"));
    assert!(allowlist.contains("implementations/javascript/javascript_app.mjs"));
}
