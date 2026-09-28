//! The top-level routine surface and grouped lower-level boundary.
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
    assert!(top.contains("Usage:\n  intent ACTION"));
    assert!(top.contains("intent prepare --goal GOAL"));
    assert!(top.contains("intent advanced COMMAND"));
    assert!(top.contains("intent explore\n"));
    assert!(!top.contains("compatibility alias"));
    assert!(!top.contains("Advanced commands:"));

    let routine = invoke(&fixture, &["setup", "--help"]);
    assert!(routine.status.success());
    let routine = String::from_utf8(routine.stdout).unwrap();
    assert!(routine.contains("Usage: intent setup [options]"));
    assert!(routine.contains("--adapter VALUE"));
    assert!(!routine.contains("--verdict"));
    let review = invoke(&fixture, &["help", "review"]);
    assert!(String::from_utf8_lossy(&review.stdout).contains("--verdict VALUE"));
    assert!(routine.contains("--root DIR"));
    assert!(routine.contains("nearest configured ancestor"));
    assert!(!routine
        .lines()
        .any(|line| line.trim_start().starts_with("link ")));
    assert!(routine.contains("--json"));
    assert!(routine.contains("--output FILE"));

    let explore = invoke(&fixture, &["explore", "--help"]);
    assert!(explore.status.success());
    assert!(String::from_utf8_lossy(&explore.stdout).contains("Usage: intent explore"));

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
    assert!(advanced.contains("  link, context, context-read, context-check"));
    assert!(advanced.contains("Agent loop:"));
    assert!(advanced.contains("Git adoption:"));
    assert!(advanced.contains("Local work:"));
    assert!(advanced.contains("loop-prepare"));
    assert!(advanced.contains("git-adopt"));
    assert!(!advanced.contains("demo"));
    let docs = include_str!("../../docs/README.md");
    let guide = include_str!("../../docs/CLI_REFERENCE.md");
    for group in [
        "Workspace and discovery",
        "Evidence and governance",
        "Allium and context",
        "Agent loop",
        "Git adoption",
        "Local work",
    ] {
        assert!(docs.contains(group), "documentation map is missing {group}");
        let row = guide
            .lines()
            .find(|line| line.starts_with(&format!("| {group} |")))
            .unwrap_or_else(|| panic!("user guide is missing {group}"));
        let commands = advanced.split(&format!("{group}:\n")).nth(1).unwrap();
        for command in commands
            .lines()
            .take_while(|line| line.starts_with("  "))
            .flat_map(|line| line.trim().split(", "))
        {
            assert!(
                row.contains(&format!("`{command}`")),
                "user guide is missing {command} in {group}"
            );
        }
    }
    for view in [&top, &routine, &advanced] {
        assert!(view.lines().all(|line| line.chars().count() <= 88));
    }
}

#[test]
fn retired_demo_is_not_a_command() {
    let fixture = Fixture::new("cli-no-demo");
    for args in [&["advanced", "demo"][..], &["demo"][..]] {
        let result = invoke(&fixture, args);
        assert_eq!(result.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&result.stderr).contains("Unknown command"));
    }
}

#[test]
fn advanced_namespace_owns_lower_level_commands() {
    let fixture = Fixture::new("cli-boundary");
    let root = fixture.root.to_str().unwrap();
    let advanced = invoke(&fixture, &["advanced", "discover", "--root", root]);
    assert!(
        advanced.status.success(),
        "{}",
        String::from_utf8_lossy(&advanced.stderr)
    );
    let direct = invoke(&fixture, &["discover", "--root", root]);
    assert_eq!(direct.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&direct.stderr).contains("Unknown command: discover"));
    let direct_link = invoke(&fixture, &["link", "--root", root]);
    assert_eq!(direct_link.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&direct_link.stderr).contains("Unknown command: link"));
    let advanced_error = invoke(
        &fixture,
        &["advanced", "discover", "--root", root, "--unknown", "x"],
    );
    assert_eq!(advanced_error.status.code(), Some(2));
    for args in [
        &["author", "status", "--root", root][..],
        &["author", "--help"][..],
        &["advanced", "author", "--help"][..],
        &["advanced", "author", "status", "--root", root][..],
    ] {
        let rejected = invoke(&fixture, args);
        assert_eq!(rejected.status.code(), Some(2));
    }
}

#[test]
fn errors_are_human_by_default_and_structured_on_request() {
    let f = Fixture::new("cli-errors");
    let human = invoke(&f, &["stauts"]);
    assert_eq!(human.status.code(), Some(2));
    assert!(human.stdout.is_empty());
    let text = String::from_utf8_lossy(&human.stderr);
    assert!(text.starts_with("Error:"));
    assert!(text.contains("Did you mean status?"));
    assert!(text.contains("Help: intent --help"));
    let machine = invoke(&f, &["status", "--bogus", "--json"]);
    assert_eq!(machine.status.code(), Some(2));
    assert!(machine.stdout.is_empty());
    let v: serde_json::Value = serde_json::from_slice(&machine.stderr).unwrap();
    assert_eq!(v["error"]["code"], "invalid_input");
    let help = invoke(&f, &["advanced", "discover", "--help"]);
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("Usage: intent advanced discover"));
    assert!(text.contains("--root"));
    assert!(!text.contains("Local work:"));
}

#[test]
fn generated_options_match_public_help() {
    let f = Fixture::new("generated-help");
    let docs = include_str!("../../docs/CLI_OPTIONS.md");
    for action in [
        "setup",
        "select",
        "alternatives",
        "choose",
        "tests",
        "review",
        "prepare",
        "run",
        "status",
        "accept",
    ] {
        let help = invoke(&f, &[action, "--help"]);
        assert!(help.status.success());
        let text = String::from_utf8(help.stdout).unwrap();
        assert!(docs.contains(&text), "generated docs drifted for {action}");
    }
    let explore = invoke(&f, &["help", "explore"]);
    assert!(explore.status.success());
    assert!(String::from_utf8_lossy(&explore.stdout).contains("Usage: intent explore"));
}
