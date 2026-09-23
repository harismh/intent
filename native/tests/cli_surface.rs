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
    let bare = invoke(&fixture, &[]);
    assert_eq!(bare.status.code(), Some(0));
    assert!(bare.stderr.is_empty());

    let top = invoke(&fixture, &["--help"]);
    assert!(top.status.success());
    assert!(top.stderr.is_empty());
    let top = String::from_utf8(top.stdout).unwrap();
    assert_eq!(String::from_utf8(bare.stdout).unwrap(), top);
    assert_eq!(
        top,
        String::from_utf8(invoke(&fixture, &["-h"]).stdout).unwrap()
    );
    assert!(top.contains("Usage:\n  intent author ACTION"));
    assert!(top.contains("intent author prepare --root DIR --goal"));
    assert!(top.contains("intent advanced COMMAND"));
    assert!(top.contains("compatibility aliases"));
    assert!(!top.contains("Advanced commands:"));

    let author = invoke(&fixture, &["author", "--help"]);
    assert!(author.status.success());
    let author = String::from_utf8(author.stdout).unwrap();
    assert_eq!(
        author,
        String::from_utf8(invoke(&fixture, &["author", "-h"]).stdout).unwrap()
    );
    assert!(author.contains("Usage: intent author ACTION [options]"));
    for action in [
        "setup",
        "alternatives",
        "choose",
        "tests",
        "review",
        "prepare",
        "run",
        "status",
        "accept",
    ] {
        assert!(
            author
                .lines()
                .any(|line| line.trim_start().starts_with(&format!("{action} "))),
            "missing {action}"
        );
    }
    assert!(author.contains("--root DIR"));
    assert!(author.contains("--json"));
    assert!(author.contains("--output FILE"));

    let advanced = invoke(&fixture, &["advanced", "--help"]);
    assert!(advanced.status.success());
    let advanced = String::from_utf8(advanced.stdout).unwrap();
    assert_eq!(
        advanced,
        String::from_utf8(invoke(&fixture, &["advanced", "-h"]).stdout).unwrap()
    );
    assert!(advanced.contains("Usage: intent advanced COMMAND [options]"));
    assert!(advanced.contains("Workspace and discovery:"));
    assert!(advanced.contains("Evidence and governance:"));
    assert!(advanced.contains("Allium and context:"));
    assert!(advanced.contains("Agent loop:"));
    assert!(advanced.contains("Git adoption:"));
    assert!(advanced.contains("Local work:"));
    assert!(advanced.contains("loop-prepare"));
    assert!(advanced.contains("git-adopt"));
    for view in [&top, &author, &advanced] {
        assert!(view.lines().all(|line| line.chars().count() <= 88));
    }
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
