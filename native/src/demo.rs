//! Executed Allium, target tests, evidence, and Git adoption demonstration.
use crate::{
    allium, context_graph, frontend, git_registry, registry, service,
    util::{self, a, read_json, resolve, s, write_json, TempDir},
    verification, IntentError, Result,
};
use serde_json::{json, Map, Value};
use std::{fs, path::Path};

fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_name() == "__pycache__" {
            continue;
        }
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn bundle(project: &Path) -> Result<(Value, Value, Value)> {
    let module = allium::lower(&project.join("project.json"), None)?;
    let graph = frontend::to_linked(&module)?;
    let targets = verification::load_manifest(&project.join("targets.json"), &graph)?;
    Ok((module, graph, targets))
}

fn checkout_state(project: &Path) -> Result<[String; 3]> {
    Ok([
        git_registry::command_text(project, &["status", "--porcelain"])?,
        git_registry::command_text(project, &["diff", "--cached"])?,
        git_registry::command_text(project, &["rev-parse", "HEAD"])?,
    ])
}

pub fn run(destination: &Path) -> Result<Value> {
    let output = resolve(destination)?;
    if output.exists() {
        return Err(IntentError::new(
            "invalid_input",
            "Choose a new report directory; existing reports are preserved",
        ));
    }
    fs::create_dir_all(&output)?;
    let root = util::root_path()?;
    let (_, producer) = allium::tool(None)?;
    let mut checks = Map::new();
    let selections = json!({"billing.goal.issue": "billing.refinement.issue", "arithmetic.goal.exact": "arithmetic.refinement.sum"});
    let directory = TempDir::new("allium-only-demo-")?;
    let project = directory.path().join("project");
    copy_tree(&root.join("examples/billing"), &project)?;
    let (module, _, _) = bundle(&project)?;
    write_json(&output.join("01-module.json"), &module)?;

    let manifest_path = project.join("targets.json");
    let mut manifest = read_json(&manifest_path)?;
    manifest["targets"][1]["command"]
        .as_array_mut()
        .unwrap()
        .push(json!("--fault-empty"));
    write_json(&manifest_path, &manifest)?;
    let (_, faulty, fault_targets) = bundle(&project)?;
    let bad = verification::verify(&faulty, &fault_targets)?;
    write_json(&output.join("02-defect-evidence.json"), &bad)?;
    checks.insert(
        "javascript_defect_detected".into(),
        json!(
            bad["summary"]["failing"] == 3
                && a(&bad["records"])
                    .iter()
                    .filter(|row| row["outcome"] == "failing")
                    .all(|row| row["target_id"] == "javascript")
        ),
    );
    manifest["targets"][1]["command"]
        .as_array_mut()
        .unwrap()
        .retain(|value| value != "--fault-empty");
    write_json(&manifest_path, &manifest)?;
    let (_, linked, targets) = bundle(&project)?;
    let evidence = verification::verify(&linked, &targets)?;
    write_json(&output.join("03-passing-evidence.json"), &evidence)?;
    checks.insert(
        "two_targets_pass_allium_tests".into(),
        json!(evidence["summary"] == json!({"passing-tests":22,"failing":0,"blocked":0})),
    );
    let report = service::analyze(&linked, &targets, Some(&evidence), None)?;
    write_json(&output.join("04-status.json"), &report)?;
    checks.insert(
        "all_required_coverage_observed".into(),
        json!(a(&report["rows"])
            .iter()
            .all(|row| row["evidence"] == "passing-tests" && a(&row["uncovered"]).is_empty())),
    );
    let graph = context_graph::build(&linked, &targets, Some(&evidence))?;
    let packet = context_graph::context(&graph, &json!(["billing.issue"]), "implementation", None)?;
    write_json(&output.join("05-graph.json"), &graph)?;
    write_json(&output.join("06-implementation-context.json"), &packet)?;
    write_json(
        &output.join("07-trace.json"),
        &context_graph::trace(&graph, "billing.issue")?,
    )?;
    let scope = a(&packet["scope"]);
    checks.insert(
        "scoped_context_excludes_independent_modules".into(),
        json!(
            scope.contains(&json!("money.value"))
                && !scope.contains(&json!("arithmetic.sum"))
                && !scope.contains(&json!("telemetry.record"))
        ),
    );
    checks.insert(
        "passing_tests_do_not_select_policy".into(),
        json!(a(&report["choices"])
            .iter()
            .all(|choice| choice["adoption"] == "unselected")),
    );

    let invoice_path = project.join("specs/billing/invoices.allium");
    let original = fs::read_to_string(&invoice_path)?;
    fs::write(
        &invoice_path,
        original.replace("invoice.amount.amount >= 0", "invoice.amount.amount > 0"),
    )?;
    let (_, changed, changed_targets) = bundle(&project)?;
    let changed_evidence = verification::verify(&changed, &changed_targets)?;
    write_json(
        &output.join("08-changed-spec-blocked-tests.json"),
        &changed_evidence,
    )?;
    checks.insert(
        "old_tests_cannot_certify_changed_spec".into(),
        json!(
            changed_evidence["summary"]["passing-tests"] == 0
                && a(&changed_evidence["records"])
                    .iter()
                    .any(|row| s(&row["details"]).contains("reviewed against a different"))
        ),
    );
    let stale = context_graph::check_context(
        &packet,
        &context_graph::build(&changed, &changed_targets, Some(&evidence))?,
    )?;
    write_json(&output.join("09-stale-context.json"), &stale)?;
    checks.insert(
        "changed_spec_stales_context".into(),
        json!(stale["status"] == "stale"),
    );
    fs::write(&invoice_path, original)?;

    for args in [
        vec!["init", "-q"],
        vec!["config", "user.name", "Fictional Allium reviewer"],
        vec!["config", "user.email", "fictional@example.invalid"],
        vec!["add", "."],
        vec!["commit", "-qm", "Allium behavior and reviewed target tests"],
    ] {
        git_registry::command(&project, &args)?;
    }
    let initial = git_registry::initialize(
        &project,
        "HEAD",
        "project.json",
        "targets.json",
        "billing",
        &json!(["billing.goal.issue", "arithmetic.goal.exact"]),
        &json!(["python", "javascript"]),
        "refs/heads/intent-accepted",
        false,
    )?;
    write_json(&output.join("10-git-initialized.json"), &initial)?;
    let attempt = git_registry::prepare(&project, "HEAD", &selections, "policy")?;
    let git_evidence = git_registry::verify_candidate(&project, "HEAD")?;
    write_json(&output.join("11-attempt.json"), &attempt)?;
    write_json(&output.join("12-committed-evidence.json"), &git_evidence)?;
    let review = git_registry::review(&project, &attempt, Some(&git_evidence), None)?;
    write_json(&output.join("13-review.json"), &review)?;
    checks.insert(
        "review_does_not_advance_accepted_ref".into(),
        json!(
            review["adoption"] == "ready-for-decision"
                && git_registry::load(&project)?["basis_id"] == initial["basis_id"]
        ),
    );
    fs::write(
        project.join("operator-note.txt"),
        "Keep staged work intact.",
    )?;
    git_registry::command(&project, &["add", "operator-note.txt"])?;
    let before = checkout_state(&project)?;
    let adopted = git_registry::adopt(
        &project,
        &attempt,
        Some(&git_evidence),
        "Accept fictional Allium billing policy",
        None,
    )?;
    write_json(&output.join("14-adoption.json"), &adopted)?;
    checks.insert(
        "allium_policy_adopted".into(),
        json!(adopted["adoption"] == "adopted"),
    );
    checks.insert(
        "checkout_and_index_preserved".into(),
        json!(before == checkout_state(&project)?),
    );
    let replay = git_registry::review(&project, &attempt, Some(&git_evidence), None)?;
    write_json(&output.join("15-replayed-attempt.json"), &replay)?;
    checks.insert(
        "replayed_attempt_blocked".into(),
        json!(replay["adoption"] == "blocked"),
    );
    let accepted_graph = git_registry::graph(&project, "HEAD", Some(&git_evidence), &json!([]))?;
    write_json(&output.join("16-accepted-graph.json"), &accepted_graph)?;
    checks.insert(
        "accepted_graph_retains_test_evidence".into(),
        json!(
            a(&accepted_graph["nodes"])
                .iter()
                .any(|node| node["kind"] == "adoption_decision")
                && a(&accepted_graph["nodes"])
                    .iter()
                    .any(|node| node["kind"] == "observation")
        ),
    );

    // Reviewing the new mapping is an explicit demonstration step, never verifier behavior.
    let catalog_path = project.join("catalog.json");
    let mut catalog = read_json(&catalog_path)?;
    catalog["goals"][0]["meaning"] = json!(format!(
        "{} Support audited dispute review.",
        s(&catalog["goals"][0]["meaning"])
    ));
    write_json(&catalog_path, &catalog)?;
    let (_, policy, _) = bundle(&project)?;
    let nodes: std::collections::BTreeMap<_, _> = a(&policy["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let mut manifest = read_json(&manifest_path)?;
    for target in manifest["targets"].as_array_mut().unwrap() {
        for check in target["checks"].as_array_mut().unwrap() {
            check["against"] = nodes[s(&check["intent_id"])]["closure_hash"].clone();
        }
    }
    write_json(&manifest_path, &manifest)?;
    git_registry::command(&project, &["add", "."])?;
    git_registry::command(
        &project,
        &[
            "commit",
            "-qm",
            "Review new organizational policy and its test bindings",
        ],
    )?;
    let implementation_attempt =
        git_registry::prepare(&project, "HEAD", &selections, "implementation")?;
    let new_evidence = git_registry::verify_candidate(&project, "HEAD")?;
    let blocked =
        git_registry::review(&project, &implementation_attempt, Some(&new_evidence), None)?;
    write_json(&output.join("17-policy-change-blocked.json"), &blocked)?;
    checks.insert(
        "green_policy_change_needs_policy_decision".into(),
        json!(
            new_evidence["summary"]["passing-tests"] == 22
                && a(&blocked["blockers"])
                    .iter()
                    .any(|blocker| blocker["code"] == "policy_change_required")
        ),
    );
    let approved = git_registry::adopt(
        &project,
        &git_registry::prepare(&project, "HEAD", &selections, "policy")?,
        Some(&new_evidence),
        "Accept reviewed fictional policy revision",
        None,
    )?;
    write_json(&output.join("18-new-policy-adoption.json"), &approved)?;
    checks.insert(
        "explicit_policy_revision_adopted".into(),
        json!(approved["adoption"] == "adopted"),
    );
    let final_graph = git_registry::graph(&project, "HEAD", Some(&new_evidence), &json!([]))?;
    write_json(
        &output.join("19-history-context.json"),
        &context_graph::context(&final_graph, &json!(["billing.issue"]), "history", None)?,
    )?;
    write_json(&output.join("20-history.json"), &registry::show(&project)?)?;
    git_registry::command(
        &project,
        &[
            "bundle",
            "create",
            &output.join("fixture.bundle").to_string_lossy(),
            "--all",
        ],
    )?;
    fs::write(
        output.join("git-log.txt"),
        format!(
            "{}\n",
            git_registry::command_text(&project, &["log", "--all", "--graph", "--oneline"])?
                .trim_end()
        ),
    )?;
    write_json(
        &output.join("fixture-registry-config.json"),
        &git_registry::configuration(&project)?,
    )?;
    drop(directory);

    checks.insert(
        "no_active_custom_behavioral_language".into(),
        json!(
            !util::files(&root.join("examples"))?.iter().any(|path| path
                .extension()
                .is_some_and(|extension| extension == "intent"))
                && !root.join("intent/syntax.py").exists()
                && !root.join("intent/runtime.py").exists()
        ),
    );
    let graph_nodes = a(&graph["nodes"]).len();
    let context_nodes = a(&packet["graph"]["nodes"]).len();
    let summary = json!({"schema":"intent-allium-workflow-demo/1", "fictional":true, "success":checks.values().all(|value| value == true), "checks":checks, "tool":producer, "passing_target_checks":22, "graph_nodes":graph_nodes, "implementation_context_nodes":context_nodes});
    write_json(&output.join("summary.json"), &summary)?;
    let rows = checks
        .iter()
        .map(|(name, okay)| {
            format!(
                "| {} | {} |",
                name.replace('_', " "),
                if *okay == true { "PASS" } else { "FAIL" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        output.join("REPORT.md"),
        format!(
            r#"# Executed Allium-only workflow

All behavioral inputs are `.allium` documents. The pinned official Allium parser crate
supplies the AST in process; the official Allium Tools CLI supplies diagnostics and test
obligations. The Rust harness connects them to reviewed target tests and Git decisions.
Python and JavaScript implement the same obligations and supply test observations.

| Check | Result |
| --- | --- |
{rows}

The controlled JavaScript empty-total defect causes three failures. After removing the
fault flag, **22 mapped target checks pass**, including exact decimal totals beyond
JavaScript's safe-integer range and invoice lifecycle rules. The {graph_nodes}-node graph
produces a {context_nodes}-node invoice context containing imported Money semantics and
excluding independent totals and telemetry modules.

Changing an Allium precondition blocks tests pinned to its old meaning. Updating a goal
and explicitly reviewing test mappings still requires a policy proposal. Verification
never refreshes those mappings or adopts a decision implicitly.

Inspect [passing evidence](03-passing-evidence.json), [coverage/status](04-status.json),
[the graph](05-graph.json), [agent context](06-implementation-context.json),
[changed-spec blockers](08-changed-spec-blocked-tests.json), [Git review](13-review.json),
[adoption](14-adoption.json), [policy-change blockers](17-policy-change-blocked.json),
and [accepted history](20-history.json).

The [Git bundle](fixture.bundle) preserves the fictional source and implementation commits
and accepted revisions. The [registry configuration](fixture-registry-config.json) is
exported separately. These decisions belong to a temporary fixture. Local repository
access is the authority boundary. Evidence is unsigned output from trusted local test
processes; declared coverage is not proof of exhaustive conformance.

```sh
intent demo --output reports/new-demo
```
"#
        ),
    )?;
    Ok(summary)
}
