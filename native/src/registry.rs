//! Selection and review gates. Git is the accepted-state backend.
use crate::{linked::is_obligation, util::*};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
fn check(condition: bool, message: &str, code: &str) -> Result<()> {
    require(condition, message, code)
}
pub fn basis_reference(value: &Value) -> bool {
    value.as_str().is_some_and(|v| {
        matches!(v.len(), 40 | 64)
            && v.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
pub fn load(path: &Path) -> Result<Value> {
    crate::git_registry::load(path)
}
pub fn revision(path: &Path, identity: &str) -> Result<Value> {
    crate::git_registry::revision(path, identity)
}
pub fn show(path: &Path) -> Result<Value> {
    let state = load(path)?;
    let mut history = Vec::new();
    let mut decisions = Vec::new();
    let mut edges = Vec::new();
    let mut seen = BTreeSet::new();
    let mut identity = state["basis_id"].clone();
    while let Some(id) = identity.as_str() {
        check(
            seen.insert(id.to_owned()),
            "Revision history contains a cycle",
            "invalid_registry",
        )?;
        let body = revision(path, id)?;
        history.push(json!({"id":id,"kind":"accepted_revision","revision":body["revision"],"scope":body["scope"],"selections":body["selections"]}));
        if !body["decision"].is_null() {
            let mut decision = body["decision"].clone();
            let decision_id = digest(&decision);
            decision["id"] = json!(decision_id);
            decisions.push(decision);
            edges.push(json!({"from":id,"to":decision_id,"relation":"authorized-by"}));
        }
        if !body["parent"].is_null() {
            edges.push(json!({"from":id,"to":body["parent"],"relation":"supersedes"}));
        }
        identity = body["parent"].clone();
    }
    history.extend(decisions);
    Ok(
        json!({"schema":"intent-registry-view/1","scope":state["authority"]["scope"],"head":state["basis_id"],"basis":state["basis"],"nodes":history,"edges":edges}),
    )
}
pub fn selection_projection(graph: &Value, selections: &Value) -> Result<Value> {
    check(
        selections
            .as_object()
            .is_some_and(|m| m.iter().all(|(k, v)| !k.trim().is_empty() && text(v))),
        "Selections must map goal IDs to refinement IDs",
        "invalid_attempt",
    )?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    let goals: BTreeSet<_> = nodes
        .values()
        .filter(|n| n["kind"] == "goal")
        .map(|n| s(&n["id"]))
        .collect();
    let chosen: BTreeSet<_> = selections
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    check(
        !goals.is_empty() && chosen == goals,
        "Select exactly one refinement for every catalog goal",
        "invalid_attempt",
    )?;
    let mut selected = BTreeSet::new();
    for (goal, identity) in selections.as_object().unwrap() {
        let node = nodes.get(s(identity));
        check(
            node.is_some_and(|node| node["kind"] == "refinement" && node["goal"] == *goal),
            &format!("Selection does not refine its goal: {}", s(identity)),
            "invalid_attempt",
        )?;
        selected.extend(a(&node.unwrap()["closure"]).iter().map(s));
    }
    let projection: Map<String, Value> = selected
        .into_iter()
        .map(|id| (id.to_owned(), nodes[id]["own_hash"].clone()))
        .collect();
    Ok(Value::Object(projection))
}
pub fn prepare(
    graph: &Value,
    targets: &Value,
    state: &Value,
    selections: &Value,
    kind: &str,
) -> Result<Value> {
    check(
        matches!(kind, "policy" | "implementation"),
        "Attempt kind must be policy or implementation",
        "invalid_attempt",
    )?;
    selection_projection(graph, selections)?;
    let targets: Map<String, Value> = a(targets)
        .iter()
        .map(|t| (s(&t["id"]).into(), t["fingerprint"].clone()))
        .collect();
    let mut payload = json!({"schema":"intent-attempt/3","kind":"attempt","change_kind":kind,"scope":state["authority"]["scope"],"basis_id":state["basis_id"],"graph_fingerprint":graph["fingerprint"],"selections":selections,"targets":targets,"source_commit":graph["source_commit"],"configuration_fingerprint":digest(&state["configuration"])});
    payload["id"] = json!(digest(&payload));
    Ok(payload)
}
pub fn validate_attempt(attempt: &Value) -> Result<()> {
    let code = "invalid_attempt";
    check(
        exact_keys(
            attempt,
            &[
                "schema",
                "kind",
                "change_kind",
                "scope",
                "basis_id",
                "graph_fingerprint",
                "selections",
                "targets",
                "id",
                "source_commit",
                "configuration_fingerprint",
            ],
        ) && attempt["schema"] == "intent-attempt/3"
            && attempt["kind"] == "attempt",
        "Expected Allium intent-attempt/3",
        code,
    )?;
    check(
        matches!(s(&attempt["change_kind"]), "policy" | "implementation")
            && text(&attempt["scope"]),
        "Invalid attempt scope/kind",
        code,
    )?;
    check(
        basis_reference(&attempt["basis_id"]) && basis_reference(&attempt["source_commit"]),
        "Invalid commit pins",
        code,
    )?;
    check(
        ["graph_fingerprint", "configuration_fingerprint", "id"]
            .iter()
            .all(|key| hash_string(&attempt[*key])),
        "Invalid attempt fingerprints",
        code,
    )?;
    check(
        attempt["selections"].as_object().is_some_and(|m| {
            m.iter()
                .all(|(key, value)| !key.trim().is_empty() && text(value))
        }),
        "Invalid selections",
        code,
    )?;
    check(
        attempt["targets"].as_object().is_some_and(|m| {
            !m.is_empty()
                && m.iter()
                    .all(|(key, value)| !key.trim().is_empty() && hash_string(value))
        }),
        "Invalid attempt targets",
        code,
    )?;
    let mut payload = attempt.clone();
    payload.as_object_mut().unwrap().remove("id");
    check(
        attempt["id"] == digest(&payload),
        "Attempt content changed",
        code,
    )
}
pub fn review(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    state: &Value,
    attempt: &Value,
) -> Result<Value> {
    validate_attempt(attempt)?;
    let projection = selection_projection(graph, &attempt["selections"])?;
    let basis = &state["basis"];
    let authority = &state["authority"];
    let mut blockers = Vec::new();
    let mut block = |condition, code, message| {
        if condition {
            blockers.push(json!({"code":code,"message":message}));
        }
    };
    block(
        attempt["basis_id"] != state["basis_id"],
        "stale_basis",
        "Accepted basis advanced; prepare and review a new attempt",
    );
    block(
        attempt["scope"] != authority["scope"],
        "scope_mismatch",
        "Attempt scope differs from registry scope",
    );
    block(
        attempt["graph_fingerprint"] != graph["fingerprint"],
        "changed_attempt",
        "Graph changed after preparation",
    );
    let target_hashes: Map<String, Value> = a(targets)
        .iter()
        .map(|t| (s(&t["id"]).into(), t["fingerprint"].clone()))
        .collect();
    block(
        attempt["targets"] != Value::Object(target_hashes.clone()),
        "changed_attempt",
        "Targets changed after preparation",
    );
    block(
        !a(&authority["required_goals"])
            .iter()
            .all(|goal| attempt["selections"].get(s(goal)).is_some()),
        "missing_required_goal",
        "A governing goal was omitted",
    );
    block(
        !a(&authority["required_targets"])
            .iter()
            .all(|target| target_hashes.contains_key(s(target))),
        "missing_required_target",
        "A required implementation target was omitted",
    );
    let policy_changed =
        basis["projection"] != projection || basis["selections"] != attempt["selections"];
    block(
        policy_changed && attempt["change_kind"] != "policy",
        "policy_change_required",
        "Changing selected intent requires a policy proposal",
    );
    let selected: Vec<_> = a(&graph["nodes"])
        .iter()
        .filter(|n| projection.get(s(&n["id"])).is_some())
        .collect();
    block(
        selected.iter().any(|n| n["meaning"] != "resolved"),
        "unresolved_selection",
        "Selected goal/refinement or behavior has unresolved meaning",
    );
    let report = crate::service::analyze(graph, targets, evidence, Some(basis))?;
    let obligations: BTreeSet<_> = selected
        .into_iter()
        .filter(|node| is_obligation(node))
        .map(|node| s(&node["id"]))
        .collect();
    let rows: Vec<_> = a(&report["rows"])
        .iter()
        .filter(|row| obligations.contains(s(&row["intent_id"])))
        .cloned()
        .collect();
    block(
        obligations.is_empty(),
        "no_obligations",
        "Selected refinement has no Allium behavioral obligations",
    );
    for row in &rows {
        if row["evidence"] != "passing-tests"
            || row["freshness"] != "current"
            || row["meaning"] != "resolved"
        {
            blockers.push(json!({"code":"insufficient_evidence","message":"Selected obligation needs current passing target tests with full declared coverage","intent_id":row["intent_id"],"target_id":row["target_id"],"evidence":row["evidence"],"freshness":row["freshness"]}));
        }
    }
    let current: BTreeSet<_> = projection.as_object().unwrap().keys().cloned().collect();
    let prior: BTreeSet<_> = basis["projection"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    Ok(
        json!({"schema":"intent-review/1","attempt_id":attempt["id"],"basis_id":state["basis_id"],"scope":authority["scope"],"adoption":if blockers.is_empty(){"ready-for-decision"}else{"blocked"},"authorized":false,"required_permission":attempt["change_kind"],"policy_changed":policy_changed,"blockers":blockers,"selections":attempt["selections"],"projection":projection,"rows":rows,
        "changes":{"added":current.difference(&prior).collect::<Vec<_>>(),"removed":prior.difference(&current).collect::<Vec<_>>(),"changed":current.intersection(&prior).filter(|key|projection[*key]!=basis["projection"][*key]).collect::<Vec<_>>()}}),
    )
}
pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let path = path_arg(&argument(args, kwargs, 0, "path", Value::Null))?;
    match function {
        "load" => load(&path),
        "show" => show(&path),
        _ => Err(IntentError::new(
            "not_implemented",
            format!("registry.{function} is not implemented"),
        )),
    }
}
