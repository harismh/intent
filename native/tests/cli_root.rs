//! Omitted --root follows the nearest configured Intent workspace.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn invoke(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(args)
        .arg("--json")
        .current_dir(cwd)
        .env("INTENT_HOME", Fixture::home())
        .output()
        .unwrap()
}

fn success(cwd: &Path, args: &[&str]) -> Value {
    let output = invoke(cwd, args);
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn omitted_root_uses_cwd_for_setup_and_nearest_configured_ancestor_afterward() {
    let f = Fixture::new("default-root");
    success(
        &f.root,
        &[
            "setup",
            "--spec",
            "specs/round_each.allium",
            "--namespace",
            "outer",
        ],
    );
    assert!(f.root.join("project.json").is_file());
    let nested = f.root.join("implementations/nested");
    fs::create_dir_all(&nested).unwrap();
    assert_eq!(success(&nested, &["status"]), f.success("status", &[]));
    let prepared = success(
        &nested,
        &["prepare", "--goal", "Review rounding", "--phase", "elicit"],
    );
    assert_eq!(prepared["action"], "prepare");
    assert_ne!(prepared["state"], "needs-setup");
    assert!(!nested.join("project.json").exists());
    fs::remove_file(f.root.join("allium-workspace.json")).unwrap();
    assert_eq!(success(&nested, &["status"]), f.success("status", &[]));

    let child = f.root.join("child");
    f.write(
        "child/specs/round_each.allium",
        &f.read("specs/round_each.allium"),
    );
    let child_path = child.to_str().unwrap();
    success(
        &f.root,
        &[
            "setup",
            "--root",
            child_path,
            "--spec",
            "specs/round_each.allium",
            "--namespace",
            "child",
        ],
    );
    success(
        &child,
        &[
            "select",
            "--source",
            "RoundEachLine",
            "--by",
            "policy-author",
            "--kind",
            "human",
            "--reason",
            "Select behavior in the nested workspace.",
        ],
    );
    let child_nested = child.join("specs");
    let child_status = success(&child_nested, &["status"]);
    assert_eq!(
        child_status,
        success(&f.root, &["status", "--root", child_path])
    );
    assert_ne!(child_status, f.success("status", &[]));
    assert_eq!(
        success(&nested, &["status", "--root", child_path]),
        child_status
    );
}
