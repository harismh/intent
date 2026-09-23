//! Source: ImmutableAtomicHistory and CaptureAtExecutionBoundary.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};

#[test]
fn concurrent_store_successors_have_one_winner_and_no_silently_lost_or_merged_records() {
    let f = Fixture::new("core-cas");
    f.core("init", &json!({"root":f.root}));
    let before = f.core("snapshot", &json!({}));
    let head = f.core("init", &json!({"root":f.root}))["store_revision"].clone();
    let mut children = Vec::new();
    for id in ["left-proposal", "right-proposal"] {
        let input = f.json(
            &format!("{id}.json"),
            &json!({"id":id,"kind":"requirement","subject":"pending-feature",
            "expected_store_revision":head,"inputs":[],"evidence":[],"limits":[],
            "data":{"summary":format!("Independent proposal {id}"),"references":[]}}),
        );
        children.push(
            Command::new(env!("CARGO_BIN_EXE_intent"))
                .args(["advanced", "core", "record", "--store"])
                .arg(&f.store)
                .arg("--input")
                .arg(input)
                .current_dir(&f.root)
                .env("INTENT_HOME", Fixture::home())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    let outputs: Vec<_> = children
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    assert_eq!(
        outputs.iter().filter(|o| o.status.success()).count(),
        1,
        "Two distinct proposals with one expected store revision must have exactly one winner"
    );
    let winning: Value =
        serde_json::from_slice(&outputs.iter().find(|o| o.status.success()).unwrap().stdout)
            .unwrap();
    let rejected = outputs.iter().find(|o| !o.status.success()).unwrap();
    assert!(!String::from_utf8_lossy(&rejected.stderr).contains("panicked at"));
    let error: Value = serde_json::from_slice(&rejected.stderr).unwrap();
    assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
    assert!(!error["error"]["message"].as_str().unwrap_or("").is_empty());
    let after = f.core("snapshot", &json!({}));
    let changes = f.core(
        "query",
        &json!({"snapshot":after["snapshot"]["id"],"compare_snapshot":before["snapshot"]["id"],
        "kind":"changes","max_bytes":65536}),
    );
    assert_eq!(
        changes["items"],
        json!([{"record_id":winning["record"]["id"],"before_revision":null,
        "after_revision":winning["record"]["revision"]}])
    );
    assert_eq!(changes["complete"], true);
    assert_eq!(
        f.core("init", &json!({"root":f.root}))["store_revision"],
        winning["store_revision"],
        "Subsequent processes observe the winning publication without hidden extra heads"
    );
}

#[test]
fn execution_input_changes_are_exposed_and_duplicate_ids_are_rejected_before_spawning() {
    let f = Fixture::new("execution-capture");
    f.core("init", &json!({"root":f.root}));
    f.write("model.txt", "original model input\n");
    let initial = Sha256::digest(b"original model input\n")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut request = json!({"id":"unchanged-control","subject":"experiment","argv":["python3","-c","print('actual command')"],
        "cwd":f.root,"timeout_ms":5000,"adapter":"exit_status",
        "inputs":[{"kind":"implementation","key":"model-input","path":"model.txt"}]});
    let control = f.core("run", &request)["record"].clone();
    assert_eq!(control["data"]["outcome"], "succeeded");
    let snapshot = f.core("snapshot", &json!({}));
    let evidence=f.core("query",&json!({"snapshot":snapshot["snapshot"]["id"],"kind":"evidence","subject":"experiment","max_bytes":65536}));
    assert_eq!(
        evidence["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["record"]["id"] == control["id"])
            .unwrap()["current"],
        true
    );
    request["argv"] = json!([
        "python3",
        "-c",
        "from pathlib import Path; Path('duplicate-launched').write_text('bad')"
    ]);
    f.reject("run", &request);
    assert!(
        !f.root.join("duplicate-launched").exists(),
        "Duplicate record admission must precede command launch"
    );
    request["id"] = json!("mutating-observation");
    request["argv"]=json!(["python3","-c","from pathlib import Path; Path('model.txt').write_text('changed while running\\n'); print('mutation completed')"]);
    let observed = f.core("run", &request)["record"].clone();
    assert_eq!(observed["data"]["exit_code"], 0);
    assert_eq!(
        std::fs::read_to_string(f.root.join("model.txt")).unwrap(),
        "changed while running\n"
    );
    assert_eq!(
        observed["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|input| input["key"] == "model-input")
            .unwrap()["digest"],
        initial,
        "The run pins the input observed before launch, not the command's replacement bytes"
    );
    let snapshot = f.core("snapshot", &json!({}));
    let evidence=f.core("query",&json!({"snapshot":snapshot["snapshot"]["id"],"kind":"evidence","subject":"experiment","max_bytes":65536}));
    let item = evidence["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["record"]["id"] == observed["id"])
        .unwrap();
    assert_eq!(
        item["current"], false,
        "An exit0 command cannot certify its changed initial inputs"
    );
    assert!(item["diagnostics"].to_string().contains("model-input"));
}
