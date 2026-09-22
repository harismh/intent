//! Language-independent identities and conservative dependency closures.
use crate::{util::digest, IntentError, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub type Nodes = BTreeMap<String, Value>;

pub fn semantic_hash(body: &Value, profile: &str) -> String {
    digest(&json!({"profile": profile, "body": body}))
}

pub fn is_obligation(node: &Value) -> bool {
    node["obligation"].as_bool().unwrap_or(false)
}

pub fn authored_body(node: &Value) -> Result<Value> {
    if let Some(body) = node.get("semantic_body") {
        return Ok(body.clone());
    }
    if !matches!(node["kind"].as_str(), Some("goal" | "refinement")) {
        return Err(IntentError::new(
            "invalid_graph",
            "Behavior must come from the Allium frontend",
        ));
    }
    let mut body = json!({"id": node["id"], "kind": node["kind"], "revision": node["revision"],
        "meaning": node["meaning_text"], "questions": node["questions"]});
    if node["kind"] == "refinement" {
        let mut obligations = node["obligations"].as_array().cloned().unwrap_or_default();
        obligations.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        body["goal"] = node["goal"].clone();
        body["obligations"] = json!(obligations);
    }
    Ok(body)
}

pub fn rank(state: &str) -> u8 {
    match state {
        "conflicting" => 2,
        "unresolved" => 1,
        _ => 0,
    }
}

/// Propagate diagnostic states and compute closures without interpreting payloads.
pub(crate) fn refresh(nodes: &mut Nodes) -> Result<()> {
    loop {
        let mut updates = Vec::new();
        for (id, node) in nodes.iter() {
            let state = node["meaning"].as_str().unwrap_or("resolved");
            let mut next = state;
            for dependency in node["dependencies"].as_array().into_iter().flatten() {
                let other = nodes
                    .get(dependency.as_str().unwrap_or_default())
                    .ok_or_else(|| {
                        IntentError::new("invalid_graph", "Dependency points outside linked graph")
                    })?;
                let candidate = other["meaning"].as_str().unwrap_or("resolved");
                if rank(candidate) > rank(next) {
                    next = candidate;
                }
            }
            if next != state {
                updates.push((id.clone(), next.to_string()));
            }
        }
        if updates.is_empty() {
            break;
        }
        for (id, state) in updates {
            nodes.get_mut(&id).unwrap()["meaning"] = json!(state);
        }
    }
    let ids: Vec<_> = nodes.keys().cloned().collect();
    for id in ids {
        let mut visited = BTreeSet::new();
        let mut pending = vec![id.clone()];
        while let Some(next) = pending.pop() {
            if !visited.insert(next.clone()) {
                continue;
            }
            let node = nodes
                .get(&next)
                .ok_or_else(|| IntentError::new("invalid_graph", "Missing linked dependency"))?;
            pending.extend(
                node["dependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_string),
            );
        }
        let hashes: Map<String, Value> = visited
            .iter()
            .map(|key| (key.clone(), nodes[key]["own_hash"].clone()))
            .collect();
        let node = nodes.get_mut(&id).unwrap();
        let dependencies: BTreeSet<String> = node["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        node["dependencies"] = json!(dependencies);
        node["closure"] = json!(visited);
        node["closure_hash"] = json!(digest(&Value::Object(hashes)));
    }
    Ok(())
}

pub(crate) fn fingerprint(nodes: &Nodes) -> String {
    digest(&Value::Object(
        nodes
            .iter()
            .map(|(id, node)| (id.clone(), node["own_hash"].clone()))
            .collect(),
    ))
}

pub(crate) fn sort_edges(edges: &mut [Value]) {
    edges.sort_by(|a, b| {
        (a["from"].as_str(), a["relation"].as_str(), a["to"].as_str()).cmp(&(
            b["from"].as_str(),
            b["relation"].as_str(),
            b["to"].as_str(),
        ))
    });
}

pub fn impact(before: &Value, after: &Value) -> Result<Value> {
    for graph in [before, after] {
        if graph["schema"] != "intent-graph/1" || !graph["nodes"].is_array() {
            return Err(IntentError::new(
                "invalid_graph",
                "Expected an intent-graph/1 snapshot",
            ));
        }
        if !graph["nodes"].as_array().unwrap().iter().all(|node| {
            node.is_object()
                && ["id", "own_hash", "closure_hash"]
                    .iter()
                    .all(|key| node[*key].is_string())
        }) {
            return Err(IntentError::new(
                "invalid_graph",
                "Snapshot contains malformed nodes",
            ));
        }
    }
    let index = |graph: &Value| -> BTreeMap<String, Value> {
        graph["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| (n["id"].as_str().unwrap().to_string(), n.clone()))
            .collect()
    };
    let old = index(before);
    let new = index(after);
    let old_ids: BTreeSet<_> = old.keys().cloned().collect();
    let new_ids: BTreeSet<_> = new.keys().cloned().collect();
    let common: BTreeSet<_> = old_ids.intersection(&new_ids).cloned().collect();
    let changed: Vec<_> = common
        .iter()
        .filter(|id| old[*id]["own_hash"] != new[*id]["own_hash"])
        .cloned()
        .collect();
    let affected: BTreeSet<_> = common
        .iter()
        .filter(|id| old[*id]["closure_hash"] != new[*id]["closure_hash"])
        .cloned()
        .collect();
    Ok(
        json!({"added": new_ids.difference(&old_ids).collect::<Vec<_>>(),
        "removed": old_ids.difference(&new_ids).collect::<Vec<_>>(), "changed": changed,
        "affected": affected, "unchanged": common.difference(&affected).collect::<Vec<_>>()}),
    )
}
