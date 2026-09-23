//! The everyday authoring surface and lower-level compatibility boundary.
mod authoring_support;

use authoring_support::Fixture;
use std::process::{Command, Output};

fn invoke(fixture: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_intent"))
        .args(args)
        .current_dir(&fixture.root)
        .env("INTENT_HOME", Fixture::home())
        .output()
        .expect("invoke Intent CLI")
}

#[test]
fn help_points_to_one_everyday_surface_and_a_grouped_advanced_interface() {
    let fixture = Fixture::new("cli-help");
    let top = invoke(&fixture, &["--help"]);
    assert!(top.status.success());
    let top = String::from_utf8(top.stdout).unwrap();
    assert!(top.contains("intent author"));
    assert!(top.contains("intent advanced COMMAND"));
    assert!(top.contains("compatibility aliases"));

    let advanced = invoke(&fixture, &["advanced", "--help"]);
    assert!(advanced.status.success());
    let advanced = String::from_utf8(advanced.stdout).unwrap();
    assert!(advanced.contains("loop-prepare"));
    assert!(advanced.contains("git-adopt"));
}

#[test]
fn advanced_namespace_and_direct_compatibility_alias_share_the_same_result() {
    let fixture = Fixture::new("cli-compat");
    let root = fixture.root.to_str().unwrap();
    let direct = invoke(&fixture, &["discover", "--root", root]);
    let advanced = invoke(&fixture, &["advanced", "discover", "--root", root]);
    assert!(
        direct.status.success(),
        "{}",
        String::from_utf8_lossy(&direct.stderr)
    );
    assert_eq!(direct.status.code(), advanced.status.code());
    assert_eq!(direct.stdout, advanced.stdout);
    assert_eq!(direct.stderr, advanced.stderr);

    let direct_error = invoke(&fixture, &["discover", "--root", root, "--unknown", "x"]);
    let advanced_error = invoke(
        &fixture,
        &["advanced", "discover", "--root", root, "--unknown", "x"],
    );
    assert_eq!(direct_error.status.code(), Some(2));
    assert_eq!(direct_error.status.code(), advanced_error.status.code());
    assert_eq!(direct_error.stdout, advanced_error.stdout);
    assert_eq!(direct_error.stderr, advanced_error.stderr);

    let author = invoke(&fixture, &["advanced", "author", "status", "--root", root]);
    assert_eq!(author.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&author.stderr).contains("intent author"));
}
