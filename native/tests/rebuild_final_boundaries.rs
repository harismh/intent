//! Source: ProtectedInputs and ExistingWorkflowUsesSameCore.
//! Narrow regressions for independently observed alternate-store output and
//! native-governance Git routing defects. Existing reviewed test bodies stay intact.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Command;

fn structured_rejection(f: &Fixture, args: &[String]) -> Value {
    let output = f.raw(args);
    assert!(!output.status.success(), "Protected boundary was bypassed");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked at"));
    let value: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(!value["error"]["code"].as_str().unwrap_or("").is_empty());
    assert!(!value["error"]["message"].as_str().unwrap_or("").is_empty());
    value
}

#[test]
fn alternate_store_output_protects_its_configured_authority_and_selected_executor_before_effects() {
    let project = Fixture::new("external-store-authority");
    project.copy_billing();
    let external = Fixture::new("external-store-data");
    external.core(
        "init",
        &json!({"root":project.root,"project":"project.json"}),
    );
    let input = external.json(
        "status-request.json",
        &json!({"boundary":"discovery","subject":"money.value","target":"python"}),
    );
    let outside = Fixture::new("external-output-control");
    let output = outside.root.join("status.json");
    let args = |output: &std::path::Path| {
        strings(&[
            "core",
            "status",
            "--store",
            external.store.to_str().unwrap(),
            "--input",
            input.to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
        ])
    };
    external.cli(&args(&output), 0);
    let status: Value = serde_json::from_slice(&std::fs::read(&output).unwrap()).unwrap();
    assert_eq!(status["schema"], "intent-core-result/1");
    assert_eq!(
        status["gate"]["outcome"], "permitted",
        "An external output must remain usable"
    );
    for path in [
        "project.json",
        "targets.json",
        "specs/shared/money.allium",
        "implementations/python/python_tests.py",
        "implementations/python/python_app.py",
    ] {
        let protected = project.root.join(path);
        let bytes = std::fs::read(&protected).unwrap();
        structured_rejection(&external, &args(&protected));
        assert_eq!(std::fs::read(&protected).unwrap(),bytes,
            "The configured authority input {path} is protected even when its store lives elsewhere");
    }
    structured_rejection(&external, &args(&project.root));
    assert!(project.root.is_dir());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let marker = outside.root.join("actually-launched");
        let executable = outside.write(
            "selected-executor",
            &format!(
                "#!/bin/sh\nprintf invoked > '{}'\nprintf 'executor-control\\n'\n",
                marker.display()
            ),
        );
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        let exact = std::fs::read(&executable).unwrap();
        let input = external.json("run-request.json", &json!({"id":"selected-executor-run","subject":"money.value","target":"python",
            "argv":[executable],"cwd":project.root,"timeout_ms":5000,"adapter":"exit_status","inputs":[]}));
        let run = |output: &std::path::Path| {
            strings(&[
                "core",
                "run",
                "--store",
                external.store.to_str().unwrap(),
                "--input",
                input.to_str().unwrap(),
                "--output",
                output.to_str().unwrap(),
            ])
        };
        structured_rejection(&external, &run(&executable));
        assert_eq!(std::fs::read(&executable).unwrap(), exact);
        assert!(
            !marker.exists(),
            "Output protection must precede launching the selected executor"
        );
        let alias = outside.root.join("executor-output-alias");
        std::os::unix::fs::symlink(&executable, &alias).unwrap();
        structured_rejection(&external, &run(&alias));
        assert_eq!(std::fs::read(&executable).unwrap(), exact);
        assert!(!marker.exists());
        let output = outside.root.join("actual-run.json");
        external.cli(&run(&output), 0);
        let observed: Value = serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
        assert_eq!(observed["record"]["data"]["outcome"], "succeeded");
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "invoked");
        assert_eq!(std::fs::read(&executable).unwrap(), exact);

        // Child cwd owns relative PATH entries. A same-name nonexecutable file
        // before the actual executable must neither run nor become its tool pin.
        let decoy = project.write(
            "decoy/path-selected",
            "#!/bin/sh\nprintf 'decoy-selected\\n'\n",
        );
        std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o644)).unwrap();
        let actual = project.write(
            "actual/path-selected",
            "#!/bin/sh\nprintf 'actual-selected\\n'\n",
        );
        std::fs::set_permissions(&actual, std::fs::Permissions::from_mode(0o755)).unwrap();
        let actual_bytes = std::fs::read(&actual).unwrap();
        let expected_digest = Sha256::digest(&actual_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let path = format!("decoy:actual:{}", std::env::var("PATH").unwrap());
        let invoke = |operation: &str, request: &Value, destination: Option<&std::path::Path>| {
            let input = external.json(&format!("relative-path-{operation}.json"), request);
            let mut command = Command::new(env!("CARGO_BIN_EXE_intent"));
            command
                .args(["advanced", "core", operation, "--store"])
                .arg(&external.store)
                .arg("--input")
                .arg(input)
                .current_dir(&external.root)
                .env("INTENT_HOME", Fixture::home())
                .env("PATH", &path);
            if let Some(destination) = destination {
                command.arg("--output").arg(destination);
            }
            command.output().unwrap()
        };
        let request = json!({"id":"relative-path-run","subject":"money.value","target":"python",
            "argv":["path-selected"],"cwd":project.root,"timeout_ms":5000,"adapter":"exit_status","inputs":[]});
        let rejected = invoke("run", &request, Some(&actual));
        assert!(!rejected.status.success());
        let error: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
        assert!(!error["error"]["message"].as_str().unwrap_or("").is_empty());
        assert_eq!(std::fs::read(&actual).unwrap(), actual_bytes);
        let public = |operation: &str, request: &Value| {
            let output = invoke(operation, request, None);
            assert!(
                output.status.success(),
                "{operation}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        };
        let observed = public("run", &request)["record"].clone();
        assert_eq!(observed["data"]["outcome"], "succeeded");
        let body = public(
            "body",
            &json!({"digest":observed["data"]["stdout"]["digest"]}),
        );
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        assert_eq!(
            STANDARD.decode(body["data"].as_str().unwrap()).unwrap(),
            b"actual-selected\n"
        );
        assert!(observed["inputs"].as_array().unwrap().iter().any(|input|input["kind"]=="tool" && input["resolver"]=="workspace" && input["path"]=="actual/path-selected" && input["digest"]==expected_digest),
            "The recorded tool path and bytes must identify the executable actually selected from the child cwd");
        let current = |snapshot: &Value| {
            let evidence = public(
                "query",
                &json!({"snapshot":snapshot["snapshot"]["id"],"kind":"evidence","subject":"money.value","target":"python","max_bytes":65536}),
            );
            evidence["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["record"]["id"] == observed["id"])
                .unwrap()
                .clone()
        };
        assert_eq!(current(&public("snapshot", &json!({})))["current"], true);
        std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            std::fs::read(&actual).unwrap(),
            actual_bytes,
            "The former executable bytes are unchanged"
        );
        let stale = current(&public("snapshot", &json!({})));
        assert_eq!(stale["current"],false,"A new earlier executable selection must stale prior provenance even while old pinned bytes remain");
        assert!(!stale["diagnostics"].as_array().unwrap().is_empty());
    }
}

fn candidate(f: &Fixture, outputs: &Fixture, name: &str) -> (PathBuf, PathBuf, Value) {
    let attempt = outputs.root.join(format!("{name}-attempt.json"));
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
    let evidence = outputs.root.join(format!("{name}-evidence.json"));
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
    let observed = serde_json::from_slice(&std::fs::read(&evidence).unwrap()).unwrap();
    (attempt, evidence, observed)
}
fn has_code(value: &Value, code: &str) -> bool {
    match value {
        Value::Object(object) => {
            object.get("code").is_some_and(|value| value == code)
                || object.values().any(|value| has_code(value, code))
        }
        Value::Array(items) => items.iter().any(|value| has_code(value, code)),
        _ => false,
    }
}

#[test]
fn native_governance_without_a_legacy_file_still_requires_design_review_at_git_boundaries() {
    let f = Fixture::new("native-only-git-governance");
    let outputs = Fixture::new("native-only-git-observations");
    f.copy_billing();
    f.init_git();
    f.commit("Unmodified billing application before review opt-in");
    assert!(!f.root.join("review-governance.json").exists());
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
        ]),
        0,
    );
    let (attempt, evidence, observed) = candidate(&f, &outputs, "legacy-control");
    assert_eq!(
        observed["summary"],
        json!({"passing-tests":22,"failing":0,"blocked":0})
    );
    let arguments = |operation: &str, attempt: &std::path::Path, evidence: &std::path::Path| {
        let mut args = strings(&[
            operation,
            "--repository",
            f.root.to_str().unwrap(),
            "--attempt",
            attempt.to_str().unwrap(),
            "--evidence",
            evidence.to_str().unwrap(),
        ]);
        if operation == "git-adopt" {
            args.extend(strings(&[
                "--reason",
                "A missing review must remain blocked",
            ]));
        }
        args
    };
    assert_eq!(
        f.cli(&arguments("git-review", &attempt, &evidence), 0)["adoption"],
        "ready-for-decision"
    );

    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    for subject in ["billing.refinement.issue", "arithmetic.refinement.sum"] {
        f.core("record",&json!({"id":format!("native-need-{subject}"),"kind":"requirement","subject":subject,
            "inputs":[],"evidence":[],"limits":["Synthetic source-linked requirement; no test approval has been authored."],
            "data":{"summary":"Preserve the existing canonical behavior.","references":[]}}));
    }
    assert!(
        !f.root.join("review-governance.json").exists(),
        "Only canonical native judgments have been authored"
    );
    f.commit("Opt into canonical native governance without a legacy projection");
    let (attempt, evidence, observed) = candidate(&f, &outputs, "native-no-review");
    assert_eq!(
        observed["summary"],
        json!({"passing-tests":22,"failing":0,"blocked":0}),
        "Actual passing target observations cannot supply the missing design judgment"
    );
    let refs = f.git(&["for-each-ref", "--format=%(objectname) %(refname)"]);
    for operation in ["git-review", "git-adopt"] {
        let blocked = f.cli(&arguments(operation, &attempt, &evidence), 1);
        assert_eq!(blocked["adoption"], "blocked");
        assert!(
            has_code(&blocked, "review_required"),
            "The canonical evaluator must explain the actual missing design review: {blocked}"
        );
        assert_eq!(
            f.git(&["for-each-ref", "--format=%(objectname) %(refname)"]),
            refs
        );
        assert!(
            !f.root.join("review-governance.json").exists(),
            "Read/adoption rejection cannot invent a compatibility file"
        );
    }
}
