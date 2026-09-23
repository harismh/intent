//! Public authoring preparation handoff contract.
mod authoring_support;
use authoring_support::Fixture;
use serde_json::Value;

fn prepare(f: &Fixture, args: &[&str]) -> Value {
    f.success("prepare", args)
}

#[test]
fn unconfigured_workspace_gets_pinned_targetless_elicit_handoff() {
    let f = Fixture::new("prepare-elicit");
    let value = prepare(&f, &["--goal", "Specify billing", "--slug", "billing"]);
    assert_eq!(value["state"], "ready");
    assert_eq!(value["details"]["phase"], "elicit");
    assert_eq!(value["details"]["focus"], serde_json::json!([]));
    assert_eq!(value["details"]["targets"], serde_json::json!([]));
    assert!(value["details"]["workflow"]["revision"].is_string());
    assert!(value["details"]["handoff"]["entrypoint"]
        .as_str()
        .unwrap()
        .ends_with("skills/allium/SKILL.md"));
    assert!(value["details"]["request"].is_null());
}

#[test]
fn explicit_implementation_without_scope_is_blocked() {
    let f = Fixture::new("prepare-phase-blocked");
    let output = f.author(
        "prepare",
        &[
            "--goal",
            "Specify billing",
            "--slug",
            "billing",
            "--phase",
            "implementation",
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["schema"], "intent-authoring-result/1");
    assert_eq!(value["state"], "blocked");
    assert!(value["details"]["diagnostic"].is_string());
}

#[test]
fn stale_focus_is_reported_as_blocked_scope() {
    let f = Fixture::new("prepare-stale");
    let setup = f.author(
        "setup",
        &[
            "--namespace",
            "invoice-trial",
            "--spec",
            "specs/invoice.allium",
            "--spec",
            "specs/round_each.allium",
            "--spec",
            "specs/round_after.allium",
        ],
        true,
    );
    assert!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let output = f.author(
        "prepare",
        &[
            "--goal",
            "Implement billing",
            "--slug",
            "billing",
            "--focus",
            "specs/invoice.allium#Contract:InvoiceTotals",
            "--target",
            "target:missing",
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["state"], "blocked");
    assert!(value["details"]["diagnostic"]["message"].is_string());
    assert_eq!(
        value["details"]["focus"][0],
        "invoice-trial:specs/invoice.allium#Contract:InvoiceTotals"
    );
}

#[test]
fn selected_scope_returns_pinned_propagation_request() {
    let f = Fixture::new("prepare-selected");
    let output_path = f.root.join("propagation-handoff.json");
    let setup = f.author(
        "setup",
        &[
            "--namespace",
            "invoice-trial",
            "--spec",
            "specs/invoice.allium",
            "--spec",
            "specs/round_each.allium",
            "--spec",
            "specs/round_after.allium",
        ],
        true,
    );
    assert!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let value = prepare(
        &f,
        &[
            "--goal",
            "Propagate rounding behavior",
            "--slug",
            "rounding-propagation",
            "--phase",
            "propagate",
            "--focus",
            "specs/round_each.allium#Contract:RoundEachLine",
            "--output",
            output_path.to_str().unwrap(),
        ],
    );
    assert_eq!(value["state"], "ready", "{value}");
    assert_eq!(
        value["details"]["request"]["schema"],
        "intent-loop-request/1"
    );
    assert_eq!(
        value["details"]["focus"][0],
        "invoice-trial:specs/round_each.allium#Contract:RoundEachLine"
    );
    assert_eq!(value["details"]["targets"], serde_json::json!([]));
    assert!(value["details"]["entrypoint"]
        .as_str()
        .unwrap()
        .ends_with("skills/allium/SKILL.md"));
    assert_eq!(value["details"]["handoff"]["request_file"], output_path.to_str().unwrap());
    assert!(value["details"]["handoff"]["host_action"].as_str().unwrap()
        .contains(output_path.to_str().unwrap()));
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(output_path).unwrap()).unwrap(), value);
}
