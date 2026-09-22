//! Organizational goals and refinements; behavioral payloads belong to Allium.
use crate::{
    linked::{self, Nodes},
    util::{exact_keys, positive_integer, read_json, resolve, strings, text},
    IntentError, Result,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::PathBuf};

fn check(condition: bool, message: impl Into<String>, source: &Value) -> Result<()> {
    if condition {
        return Ok(());
    }
    let mut error = IntentError::new("invalid_catalog", message);
    error.detail["source"] = source.clone();
    Err(error)
}

fn add_edge(
    nodes: &mut Nodes,
    edges: &mut Vec<Value>,
    from: &str,
    to: &str,
    relation: &str,
    dependency: bool,
) {
    let edge = json!({"from": from, "to": to, "relation": relation});
    if !edges.contains(&edge) {
        edges.push(edge);
    }
    if dependency {
        let dependencies = nodes.get_mut(from).unwrap()["dependencies"]
            .as_array_mut()
            .unwrap();
        if !dependencies.contains(&json!(to)) {
            dependencies.push(json!(to));
        }
    }
}

fn issue(nodes: &mut Nodes, diagnostics: &mut Vec<Value>, id: &str, code: &str, message: &str) {
    let node = nodes.get_mut(id).unwrap();
    let diagnostic = json!({"code": code, "message": message, "source": node["source"], "intent_id": id, "severity": "unresolved"});
    node["diagnostics"]
        .as_array_mut()
        .unwrap()
        .push(diagnostic.clone());
    diagnostics.push(diagnostic);
    node["meaning"] = json!("unresolved");
}

pub fn attach(graph: &mut Value, paths: &[PathBuf]) -> Result<()> {
    let mut nodes: Nodes = graph["nodes"]
        .as_array()
        .ok_or_else(|| IntentError::new("invalid_graph", "Linked graph nodes required"))?
        .iter()
        .map(|node| {
            (
                node["id"].as_str().unwrap_or_default().to_string(),
                node.clone(),
            )
        })
        .collect();
    let mut additions = Vec::new();
    let mut documents = graph["documents"].as_array().cloned().unwrap_or_default();
    let mut edges = graph["edges"].as_array().cloned().unwrap_or_default();
    let mut diagnostics = graph["diagnostics"].as_array().cloned().unwrap_or_default();
    let paths: BTreeSet<_> = paths.iter().map(|p| resolve(p)).collect::<Result<_>>()?;
    for path in paths {
        let data = read_json(&path)?;
        let source = json!({"file": path.to_string_lossy(), "line": 1, "column": 1});
        check(
            exact_keys(&data, &["schema", "goals", "refinements"])
                && data["schema"] == "intent-catalog/1",
            "Expected intent-catalog/1 with goals and refinements",
            &source,
        )?;
        for (group, kind) in [("goals", "goal"), ("refinements", "refinement")] {
            check(
                data[group].is_array(),
                format!("{group} must be an array"),
                &source,
            )?;
            for (index, value) in data[group].as_array().unwrap().iter().enumerate() {
                let mut location = source.clone();
                location["pointer"] = json!(format!("/{group}/{index}"));
                let mut required = BTreeSet::from(["id", "revision", "meaning"]);
                if kind == "refinement" {
                    required.extend(["goal", "obligations"]);
                }
                let mut allowed = required.clone();
                allowed.extend(["name", "questions"]);
                let keys: BTreeSet<_> = value
                    .as_object()
                    .into_iter()
                    .flat_map(|map| map.keys().map(String::as_str))
                    .collect();
                check(
                    value.is_object() && required.is_subset(&keys) && keys.is_subset(&allowed),
                    format!("Invalid {kind} fields"),
                    &location,
                )?;
                check(
                    text(&value["id"])
                        && text(&value["meaning"])
                        && positive_integer(&value["revision"]),
                    "Nonempty ID/meaning and positive integer revision required",
                    &location,
                )?;
                let name = value.get("name").unwrap_or(&value["id"]);
                let questions = value.get("questions").cloned().unwrap_or_else(|| json!([]));
                check(
                    text(name) && strings(&questions, false),
                    "Invalid name/questions",
                    &location,
                )?;
                let id = value["id"].as_str().unwrap();
                check(
                    !nodes.contains_key(id),
                    format!("Duplicate graph ID: {id}"),
                    &location,
                )?;
                if kind == "refinement" {
                    check(
                        text(&value["goal"]) && strings(&value["obligations"], true),
                        "Refinement requires one goal and unique obligation IDs",
                        &location,
                    )?;
                }
                let mut node = value.clone();
                let extras = json!({"kind": kind, "name": name, "meaning_text": value["meaning"], "questions": questions,
                    "source": location, "document": path.to_string_lossy(), "dependencies": [], "diagnostics": [], "meaning": "resolved"});
                node.as_object_mut()
                    .unwrap()
                    .extend(extras.as_object().unwrap().clone());
                node["own_hash"] = json!(linked::semantic_hash(
                    &linked::authored_body(&node)?,
                    "intent-catalog/1"
                ));
                nodes.insert(id.to_string(), node);
                additions.push(id.to_string());
            }
        }
        documents.push(json!(path.to_string_lossy()));
    }
    for id in additions {
        let node = nodes[&id].clone();
        for question in node["questions"].as_array().unwrap() {
            issue(
                &mut nodes,
                &mut diagnostics,
                &id,
                "open_question",
                question.as_str().unwrap(),
            );
        }
        if node["kind"] != "refinement" {
            continue;
        }
        let goal_id = node["goal"].as_str().unwrap();
        let valid_goal = nodes
            .get(goal_id)
            .is_some_and(|goal| goal["kind"] == "goal");
        if !valid_goal {
            issue(
                &mut nodes,
                &mut diagnostics,
                &id,
                "unknown_goal",
                &format!("Unknown goal {goal_id}"),
            );
        } else {
            add_edge(&mut nodes, &mut edges, &id, goal_id, "refines", true);
            add_edge(&mut nodes, &mut edges, goal_id, &id, "alternative", false);
        }
        for obligation_id in node["obligations"].as_array().unwrap() {
            let obligation_id = obligation_id.as_str().unwrap();
            if !nodes.get(obligation_id).is_some_and(linked::is_obligation) {
                let kind = nodes
                    .get(obligation_id)
                    .and_then(|n| n["kind"].as_str())
                    .unwrap_or("unknown ID");
                let guidance = if kind == "actor" {
                    " Review actor predicates through governing rules/surfaces and retain the actor in context."
                } else {
                    ""
                };
                let message = format!("Expected behavioral obligation {obligation_id} ({kind}); inspect intent requirements subject eligibility.{guidance}");
                issue(
                    &mut nodes,
                    &mut diagnostics,
                    &id,
                    "unknown_obligation",
                    &message,
                );
                continue;
            }
            add_edge(
                &mut nodes,
                &mut edges,
                &id,
                obligation_id,
                "specifies",
                true,
            );
            if valid_goal {
                add_edge(
                    &mut nodes,
                    &mut edges,
                    obligation_id,
                    goal_id,
                    "motivated-by",
                    true,
                );
            }
        }
    }
    linked::refresh(&mut nodes)?;
    linked::sort_edges(&mut edges);
    let documents: BTreeSet<_> = documents.iter().filter_map(Value::as_str).collect();
    graph["nodes"] = json!(nodes.values().collect::<Vec<_>>());
    graph["documents"] = json!(documents);
    graph["edges"] = json!(edges);
    graph["diagnostics"] = json!(diagnostics);
    graph["fingerprint"] = json!(linked::fingerprint(&nodes));
    Ok(())
}
