//! Read-only assessments keep specified, observed and adopted claims separate.
use crate::util::{a, argument, path_arg, require, s, write_json, IntentError, Result};
use crate::verification::{fresh, requirements, validate_evidence};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub fn analyze(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    basis: Option<&Value>,
) -> Result<Value> {
    if let Some(evidence) = evidence {
        validate_evidence(evidence)?;
    }
    let empty = Value::Null;
    let basis = basis.unwrap_or(&empty);
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let required = requirements(graph)?;
    let records: BTreeMap<_, _> = evidence
        .map(|evidence| {
            a(&evidence["records"])
                .iter()
                .map(|record| ((s(&record["target_id"]), s(&record["check_id"])), record))
                .collect()
        })
        .unwrap_or_default();
    let mut rows = Vec::new();
    for target in a(targets) {
        for (identity, needed) in required.as_object().unwrap() {
            let node = nodes[identity.as_str()];
            let cases: Vec<_> = a(&target["checks"])
                .iter()
                .filter(|case| case["intent_id"] == identity.as_str())
                .collect();
            let mut states = Vec::new();
            let mut stale = Vec::new();
            let mut missing = Vec::new();
            let mut covered = BTreeSet::new();
            for case in &cases {
                let record = records.get(&(s(&target["id"]), s(&case["id"])));
                if let Some(record) = record {
                    if fresh(record, case, node, target, evidence.unwrap(), needed, graph)? {
                        states.push(s(&record["outcome"]));
                        if record["outcome"] == "passing-tests" {
                            covered.extend(a(&case["covers"]).iter().map(s));
                        }
                    } else {
                        stale.push(case["id"].clone());
                    }
                } else {
                    missing.push(case["id"].clone());
                }
            }
            let uncovered: BTreeSet<_> = a(needed)
                .iter()
                .map(|item| s(&item["id"]))
                .filter(|identity| !covered.contains(identity))
                .collect();
            let binding = if target["bindings"].get(identity).is_some() {
                "bound"
            } else {
                "unbound"
            };
            let passing = !cases.is_empty()
                && states.len() == cases.len()
                && states.iter().all(|state| *state == "passing-tests")
                && uncovered.is_empty()
                && binding == "bound"
                && a(&target["missing_artifacts"]).is_empty();
            let status = if states.contains(&"failing") {
                "failing"
            } else if states.contains(&"blocked") {
                "blocked"
            } else if passing {
                "passing-tests"
            } else {
                "none"
            };
            let freshness = if !stale.is_empty() {
                "stale"
            } else if !states.is_empty() {
                "current"
            } else {
                "not-applicable"
            };
            let reasons: Vec<_> = a(&node["closure"])
                .iter()
                .filter_map(|identity| nodes.get(s(identity)))
                .flat_map(|node| a(&node["diagnostics"]).iter().cloned())
                .collect();
            rows.push(json!({"intent_id":identity,"name":node["name"],"kind":node["kind"],"target_id":target["id"],
                "source":node["source"],"meaning":node["meaning"],"specified":node["meaning"],"binding":binding,"evidence":status,"freshness":freshness,"fingerprint":node["closure_hash"],
                "check_ids":cases.iter().map(|case|case["id"].clone()).collect::<Vec<_>>(),"required_coverage":a(needed).iter().map(|item|item["id"].clone()).collect::<Vec<_>>(),
                "uncovered":uncovered,"stale_checks":stale,"missing_evidence":missing,"missing_artifacts":target["missing_artifacts"],"reasons":reasons,
                "implementation":{"status":binding,"claim":"declared binding; not proof of conformance"},
                "verification":{"status":status,"method":"target-tests","freshness":freshness,"scope":"declared tests and coverage against this Allium revision; not a proof of completeness"}}));
        }
    }
    let accepted_nodes: BTreeMap<_, _> = a(&basis["graph"]["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let mut selected_closure = BTreeSet::new();
    let mut proposed_closure = BTreeSet::new();
    let mut candidate_closure = BTreeSet::new();
    let mut choices = Vec::new();
    for goal in a(&graph["nodes"])
        .iter()
        .filter(|node| node["kind"] == "goal")
    {
        let candidates: Vec<_> = a(&graph["nodes"])
            .iter()
            .filter(|node| node["kind"] == "refinement" && node["goal"] == goal["id"])
            .collect();
        for candidate in &candidates {
            candidate_closure.extend(a(&candidate["closure"]).iter().map(s));
        }
        let selected = &basis["selections"][s(&goal["id"])];
        let current = nodes.get(s(selected));
        let accepted = accepted_nodes.get(s(selected));
        let same = match (current, accepted) {
            (Some(current), Some(accepted)) => {
                current["closure"] == accepted["closure"]
                    && a(&current["closure"]).iter().all(|identity| {
                        nodes.get(s(identity)).is_some_and(|node| {
                            basis["projection"][s(identity)] == node["own_hash"]
                        })
                    })
            }
            _ => false,
        };
        if let Some(current) = current {
            if same {
                selected_closure.extend(a(&current["closure"]).iter().map(s));
            } else {
                proposed_closure.extend(a(&current["closure"]).iter().map(s));
            }
        }
        choices.push(json!({"goal_id":goal["id"],"source":goal["source"],"meaning":goal["meaning"],"selected":selected,"alternatives":candidates.iter().map(|node|node["id"].clone()).collect::<Vec<_>>(),"adoption":if same {"accepted"} else if !selected.is_null() {"changed"} else {"unselected"}}));
    }
    let present: BTreeSet<_> = choices
        .iter()
        .map(|choice| s(&choice["goal_id"]).to_owned())
        .collect();
    if let Some(selections) = basis["selections"].as_object() {
        for (goal, selected) in selections {
            if !present.contains(goal) {
                choices.push(json!({"goal_id":goal,"source":accepted_nodes.get(goal.as_str()).map(|node|&node["source"]),"meaning":"unresolved","selected":selected,"alternatives":[],"adoption":"changed","reason":"Accepted goal missing from candidate"}));
            }
        }
    }
    for row in &mut rows {
        let identity = s(&row["intent_id"]);
        if candidate_closure.contains(identity) {
            row["purpose"] = json!(if proposed_closure.contains(identity) {
                "proposed-behavior"
            } else if selected_closure.contains(identity) {
                "accepted-behavior"
            } else {
                "exploration"
            });
        }
    }
    Ok(
        json!({"schema":"intent-status/2","graph_fingerprint":graph["fingerprint"],"rows":rows,"diagnostics":graph["diagnostics"],"choices":choices}),
    )
}

pub fn plan(report: &Value) -> Result<Value> {
    require(
        report["rows"].is_array() && report["choices"].is_array(),
        "Expected intent status rows and choices",
        "invalid_input",
    )?;
    let mut tasks = Vec::new();
    for row in a(&report["rows"]) {
        let (kind, acceptance) = if row["meaning"] != "resolved" {
            (
                "clarify",
                "Resolve the Allium diagnostics and open questions.",
            )
        } else if row["binding"] == "unbound" {
            (
                "bind",
                "Implement this Allium declaration and declare its target binding.",
            )
        } else if row["evidence"] == "failing" {
            (
                "repair",
                "Fix the target and rerun its tests against this Allium revision.",
            )
        } else if a(&row["check_ids"]).is_empty() || !a(&row["uncovered"]).is_empty() {
            (
                "cover-obligations",
                "Add or run reviewed target tests for the uncovered Allium obligations.",
            )
        } else if row["evidence"] != "passing-tests" || row["freshness"] != "current" {
            (
                "verify",
                "Run every mapped target test with the current sources and artifacts.",
            )
        } else {
            continue;
        };
        tasks.push(json!({"id":format!("{kind}:{}:{}",s(&row["target_id"]),s(&row["intent_id"])),"kind":kind,"intent_id":row["intent_id"],"target_id":row["target_id"],
            "purpose":row.get("purpose").cloned().unwrap_or(json!("implementation")),"acceptance":acceptance,"source":row["source"],"fingerprint":row["fingerprint"],"check_ids":row["check_ids"],"uncovered":row["uncovered"],"blockers":row["reasons"]}));
    }
    for choice in a(&report["choices"]) {
        if choice["adoption"] == "accepted" {
            continue;
        }
        let kind = if choice["adoption"] == "unselected" {
            "choose-refinement"
        } else {
            "review-policy"
        };
        tasks.push(json!({"id":format!("{kind}:{}",s(&choice["goal_id"])),"kind":kind,"intent_id":choice["goal_id"],"purpose":"decision","source":choice["source"],"alternatives":choice["alternatives"],"selected":choice["selected"],"acceptance":"Review organizational intent and explicitly adopt a policy; tests do not select alternatives."}));
    }
    Ok(
        json!({"schema":"intent-work/2","graph_fingerprint":report["graph_fingerprint"],"tasks":tasks}),
    )
}

pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    match function {
        "analyze" => {
            let evidence = get(2, "evidence", Value::Null);
            let basis = get(3, "basis", Value::Null);
            analyze(
                &get(0, "graph", Value::Null),
                &get(1, "targets", json!([])),
                (!evidence.is_null()).then_some(&evidence),
                (!basis.is_null()).then_some(&basis),
            )
        }
        "plan" => plan(&get(0, "report", Value::Null)),
        "write_json" => {
            write_json(
                &path_arg(&get(0, "path", Value::Null))?,
                &get(1, "value", Value::Null),
            )?;
            Ok(Value::Null)
        }
        _ => Err(IntentError::new(
            "not_implemented",
            format!("service.{function} is not implemented"),
        )),
    }
}
