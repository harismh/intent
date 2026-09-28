mod authoring_support;
use authoring_support::Fixture;
use serde_json::{json,Value};
use std::{fs,process::Command};
#[test]
fn runtime_rejects_a_cli_receipt_with_different_patch_provenance() {
    let f=Fixture::new("patch-provenance");
    f.success("setup",&[]);
    let home=Fixture::home();
    let dir=f.root.join("tool/bin");fs::create_dir_all(&dir).unwrap();
    let binary=dir.join("allium");fs::copy(home.join(".tools/allium/bin/allium"),&binary).unwrap();
    let receipt_path=f.root.join("tool/installation.json");
    let original=fs::read(home.join(".tools/allium/installation.json")).unwrap();
    fs::write(&receipt_path,&original).unwrap();
    let run=||Command::new(env!("CARGO_BIN_EXE_intent")).args(["status","--root",f.root.to_str().unwrap(),"--json"])
        .env("INTENT_HOME",&home).env("INTENT_ALLIUM",&binary).output().unwrap();
    assert!(run().status.success());
    for field in ["patches","source_receipt_sha256"] {
        let mut receipt:Value=serde_json::from_slice(&original).unwrap();
        receipt[field]=if field=="patches" {json!([])} else {json!("different-source")};
        fs::write(&receipt_path,receipt.to_string()).unwrap();
        let output=run();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("compiled parser patch series"));
    }
}
