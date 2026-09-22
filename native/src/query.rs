//! Purpose-specific graph closure with explicit semantic frontiers.
use crate::{context_graph as cg, util::*};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const PURPOSES: &[&str] = &["design", "implementation", "policy", "impact", "history"];
pub fn authority() -> Value {
    json!({"adopt":false,"merge":false,"deploy":false,"external_actions":false})
}
fn check(condition: bool, message: &str) -> Result<()> {
    require(condition, message, "invalid_context_graph")
}
fn without(value: &Value, key: &str) -> Value {
    let mut result = value.clone();
    if let Some(map) = result.as_object_mut() {
        map.remove(key);
    }
    result
}
type Edge = (String, String, String, String);
fn edge_key(value: &Value) -> Edge {
    (
        s(&value["from"]).into(),
        s(&value["to"]).into(),
        s(&value["relation"]).into(),
        s(&value["context"]).into(),
    )
}
fn add(edge: &Value, included: &mut BTreeSet<String>, selected: &mut BTreeSet<Edge>) {
    selected.insert(edge_key(edge));
    for key in ["from", "to", "context"] {
        included.insert(s(&edge[key]).into());
    }
}
fn edge_values(edges: BTreeSet<Edge>) -> Value {
    json!(edges.into_iter().map(|(from,to,relation,context)|json!({"from":from,"to":to,"relation":relation,"context":context})).collect::<Vec<_>>())
}

pub fn select(
    graph: &Value,
    focus: &Value,
    purpose: &str,
    max_definitions: Option<usize>,
) -> Result<Value> {
    cg::validate(graph)?;
    check(PURPOSES.contains(&purpose), "Unknown traversal purpose")?;
    check(strings(focus, true), "Focus requires unique intent IDs")?;
    check(
        max_definitions.is_none_or(|n| n > 0),
        "Definition budget must be positive",
    )?;
    let focused: BTreeSet<_> = a(focus).iter().map(|v| s(v).to_owned()).collect();
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|n| (s(&n["id"]).to_owned(), n))
        .collect();
    let edges = a(&graph["edges"]);
    let roots = &graph["roots"];
    let mut contexts = BTreeSet::from([s(&roots["candidate"]).to_owned()]);
    if let Some(head) = roots["accepted_head"].as_str() {
        contexts.insert(head.into());
    }
    if purpose == "history" {
        contexts.extend(
            nodes
                .iter()
                .filter(|(_, n)| n["kind"] == "accepted_basis")
                .map(|(id, _)| id.clone()),
        );
    }
    let definitions: BTreeSet<_> = edges
        .iter()
        .filter(|e| {
            e["relation"] == "contains"
                && contexts.contains(s(&e["from"]))
                && nodes[s(&e["to"])]["kind"] == "definition"
        })
        .map(|e| (s(&e["context"]).to_owned(), s(&e["to"]).to_owned()))
        .collect();
    let seeds: Vec<_> = definitions
        .iter()
        .filter(|(_, id)| focused.contains(s(&nodes[id]["data"]["intent_id"])))
        .cloned()
        .collect();
    let represented: BTreeSet<_> = seeds
        .iter()
        .map(|(_, id)| s(&nodes[id]["data"]["intent_id"]).to_owned())
        .collect();
    check(
        focused.is_subset(&represented),
        "Focus has no definition in the selected contexts",
    )?;
    let mut outgoing: BTreeMap<(String, String), Vec<&Value>> = BTreeMap::new();
    let mut incoming: BTreeMap<(String, String), Vec<&Value>> = BTreeMap::new();
    for e in edges {
        outgoing
            .entry((s(&e["context"]).into(), s(&e["from"]).into()))
            .or_default()
            .push(e);
        incoming
            .entry((s(&e["context"]).into(), s(&e["to"]).into()))
            .or_default()
            .push(e);
    }
    let choices: BTreeMap<_, _> = nodes
        .values()
        .filter(|n| n["kind"] == "choice")
        .map(|n| (s(&n["data"]["goal_id"]), &n["data"]))
        .collect();
    let mut pending: VecDeque<_> = seeds.into();
    let mut visited = BTreeSet::new();
    let mut frontier = Vec::new();
    while let Some(pair) = pending.pop_front() {
        if visited.contains(&pair) {
            continue;
        }
        let (ctx, id) = &pair;
        if max_definitions.is_some_and(|max| visited.len() >= max) {
            frontier.push(json!({"context":ctx,"node":id,"intent_id":nodes[id]["data"]["intent_id"],"reason":"definition-budget"}));
            continue;
        }
        visited.insert(pair.clone());
        for e in outgoing.get(&pair).into_iter().flatten() {
            let rel = s(&e["relation"]);
            let mut follow = cg::semantic(rel) && rel != "alternative";
            if rel == "alternative" {
                let logical = s(&nodes[id]["data"]["intent_id"]);
                let selected = choices.get(logical).map(|choice| &choice["selected"]);
                follow = matches!(purpose, "design" | "policy")
                    || (matches!(purpose, "implementation" | "impact")
                        && selected == Some(&nodes[s(&e["to"])]["data"]["intent_id"]));
            }
            if rel == "selects" {
                follow = true;
            }
            let next = (ctx.clone(), s(&e["to"]).to_owned());
            if follow && definitions.contains(&next) {
                pending.push_back(next);
            }
            if rel == "unresolved-reference" {
                frontier.push(json!({"context":ctx,"node":e["to"],"intent_id":nodes[s(&e["to"])]["data"]["intent_id"],"reason":"unresolved-reference"}));
            }
        }
        for e in incoming.get(&pair).into_iter().flatten() {
            let rel = s(&e["relation"]);
            let previous = (ctx.clone(), s(&e["from"]).to_owned());
            if (rel == "exercises"
                || (purpose == "impact" && cg::semantic(rel) && rel != "alternative"))
                && definitions.contains(&previous)
            {
                pending.push_back(previous);
            }
        }
    }
    let logical: BTreeSet<_> = visited
        .iter()
        .map(|(_, id)| s(&nodes[id]["data"]["intent_id"]).to_owned())
        .collect();
    let mut included: BTreeSet<_> = visited.iter().map(|(_, id)| id.clone()).collect();
    included.insert(s(&roots["candidate"]).into());
    if let Some(head) = roots["accepted_head"].as_str() {
        included.insert(head.into());
    }
    included.extend(visited.iter().map(|(ctx, _)| ctx.clone()));
    let mut selected_edges = BTreeSet::new();
    for e in edges {
        let ctx = s(&e["context"]);
        let from = s(&e["from"]);
        let to = s(&e["to"]);
        let rel = s(&e["relation"]);
        if !contexts.contains(ctx) {
            continue;
        }
        let left = visited.contains(&(ctx.to_owned(), from.to_owned()));
        let right = visited.contains(&(ctx.to_owned(), to.to_owned()));
        if ((cg::semantic(rel) || rel == "selects") && left && right)
            || (matches!(
                rel,
                "contains"
                    | "of-definition"
                    | "implements"
                    | "assesses"
                    | "documents"
                    | "explains"
                    | "observes-definition"
            ) && right)
            || (matches!(rel, "version-of" | "authored-at" | "unresolved-reference") && left)
        {
            add(e, &mut included, &mut selected_edges);
        }
    }
    let resolutions: BTreeSet<_> = included
        .iter()
        .filter(|id| nodes[*id]["kind"] == "resolution")
        .cloned()
        .collect();
    let subjects: BTreeSet<_> = logical.union(&focused).cloned().collect();
    let concepts: BTreeSet<_> = nodes
        .iter()
        .filter(|(_, n)| n["kind"] == "concept" && subjects.contains(s(&n["data"]["intent_id"])))
        .map(|(id, _)| id.clone())
        .collect();
    for e in edges {
        let ctx = s(&e["context"]);
        let from = s(&e["from"]);
        let to = s(&e["to"]);
        let rel = s(&e["relation"]);
        if !contexts.contains(ctx) {
            continue;
        }
        if (rel == "resolves" && resolutions.contains(to))
            || (rel == "closure-member"
                && resolutions.contains(from)
                && visited.contains(&(ctx.to_owned(), to.to_owned())))
            || (rel == "matches-resolution" && resolutions.contains(to))
            || (matches!(rel, "about-intent" | "for-intent") && concepts.contains(to))
        {
            add(e, &mut included, &mut selected_edges);
        }
    }
    for id in &resolutions {
        if nodes[id]["data"]["meaning"] != "resolved" {
            frontier.push(json!({"node":id,"intent_id":nodes[id]["data"]["intent_id"],"reason":"unresolved-meaning"}));
        }
    }
    let mut relevant_attempts = BTreeSet::new();
    for id in a(&roots["attempts"]).iter().map(s) {
        let selections = &nodes[id]["data"]["selections"];
        if selections.as_object().is_some_and(|m| {
            m.iter()
                .any(|(key, value)| subjects.contains(key) || subjects.contains(s(value)))
        }) {
            included.insert(id.into());
            relevant_attempts.insert(id.to_owned());
        }
    }
    for e in edges {
        if e["relation"] == "authorized-by" && included.contains(s(&e["from"])) {
            add(e, &mut included, &mut selected_edges);
        }
    }
    loop {
        let before = included.len();
        for e in edges {
            let rel = s(&e["relation"]);
            if (included.contains(s(&e["from"]))
                && matches!(rel, "on-target" | "based-on" | "proposes"))
                || (included.contains(s(&e["to"]))
                    && matches!(
                        rel,
                        "has-observation"
                            | "reviews"
                            | "has-work"
                            | "has-choice"
                            | "contains-file"
                            | "has-workspace"
                            | "has-loop"
                    ))
            {
                add(e, &mut included, &mut selected_edges);
            }
        }
        if before == included.len() {
            break;
        }
    }
    for id in included.clone() {
        if nodes[&id]["kind"] == "observation" {
            included.insert(s(&nodes[&id]["data"]["run"]).into());
        }
    }
    for e in edges {
        let ctx = s(&e["context"]);
        let from = s(&e["from"]);
        let to = s(&e["to"]);
        let rel = s(&e["relation"]);
        if included.contains(from)
            && included.contains(to)
            && included.contains(ctx)
            && (!(cg::semantic(rel) || rel == "selects")
                || (visited.contains(&(ctx.to_owned(), from.to_owned()))
                    && visited.contains(&(ctx.to_owned(), to.to_owned()))))
        {
            add(e, &mut included, &mut selected_edges);
        }
    }
    let frontier: BTreeMap<_, _> = frontier.into_iter().map(|f| (digest(&f), f)).collect();
    let mut payload = json!({"schema":"intent-context-slice/1","source_fingerprint":graph["fingerprint"],"purpose":purpose,
        "focus":focused,"scope":logical,"max_definitions":max_definitions,
        "roots":{"candidate":roots["candidate"],"accepted_head":roots["accepted_head"],"attempts":relevant_attempts},
        "nodes":included.iter().map(|id|nodes[id]).collect::<Vec<_>>(),"edges":edge_values(selected_edges),
        "complete":frontier.is_empty(),"frontier":frontier.into_values().collect::<Vec<_>>(),
        "coverage":"purpose-specific semantic closure plus evidence and decision provenance"});
    payload["fingerprint"] = json!(digest(&payload));
    validate_slice(&payload)?;
    Ok(payload)
}

pub fn validate_slice(value: &Value) -> Result<()> {
    check(
        exact_keys(
            value,
            &[
                "schema",
                "source_fingerprint",
                "purpose",
                "focus",
                "scope",
                "max_definitions",
                "roots",
                "nodes",
                "edges",
                "complete",
                "frontier",
                "coverage",
                "fingerprint",
            ],
        ) && value["schema"] == "intent-context-slice/1",
        "Expected intent-context-slice/1",
    )?;
    check(
        value["fingerprint"] == digest(&without(value, "fingerprint")),
        "Slice fingerprint mismatch",
    )?;
    check(
        value["nodes"].is_array() && value["edges"].is_array() && value["frontier"].is_array(),
        "Invalid slice collections",
    )?;
    let mut nodes = BTreeMap::new();
    for n in a(&value["nodes"]) {
        let kind = s(&n["kind"]);
        check(
            exact_keys(n, &["id", "kind", "provenance", "data"])
                && n["kind"].is_string()
                && cg::provenance(kind).is_some()
                && n["data"].is_object(),
            "Malformed slice node",
        )?;
        check(
            n["id"] == cg::node_id(kind, &n["data"])
                && n["provenance"] == cg::provenance(kind).unwrap()
                && !nodes.contains_key(s(&n["id"])),
            "Invalid slice node identity/provenance",
        )?;
        cg::validate_data(kind, &n["data"])?;
        nodes.insert(s(&n["id"]).to_owned(), n);
    }
    let mut seen = BTreeSet::new();
    for e in a(&value["edges"]) {
        check(
            exact_keys(e, &["from", "to", "relation", "context"])
                && e.as_object().unwrap().values().all(Value::is_string),
            "Malformed slice edge",
        )?;
        check(
            ["from", "to", "context"]
                .iter()
                .all(|key| nodes.contains_key(s(&e[*key])))
                && cg::relation_endpoints(s(&e["relation"])).is_some(),
            "Dangling slice edge",
        )?;
        check(seen.insert(edge_key(e)), "Duplicate slice edge")?;
    }
    check(
        value["complete"].is_boolean() && value["complete"] == a(&value["frontier"]).is_empty(),
        "Incomplete traversal must expose its frontier",
    )?;
    Ok(())
}

fn basis(graph: &Value) -> Value {
    a(&graph["nodes"])
        .iter()
        .find(|n| n["id"] == graph["roots"]["accepted_head"])
        .map(|n| n["data"]["basis_id"].clone())
        .unwrap_or(Value::Null)
}
pub fn context(
    graph: &Value,
    focus: &Value,
    purpose: &str,
    max_definitions: Option<usize>,
) -> Result<Value> {
    let sliced = select(graph, focus, purpose, max_definitions)?;
    let mut value = json!({"schema":"intent-agent-context/2","purpose":purpose,"focus":sliced["focus"],"scope":sliced["scope"],
        "graph_fingerprint":graph["fingerprint"],"basis_id":basis(graph),"max_definitions":max_definitions,
        "work":a(&sliced["nodes"]).iter().filter(|n|n["kind"]=="work").map(|n|n["data"].clone()).collect::<Vec<_>>(),
        "authority":authority(),"coverage":sliced["coverage"],"graph":sliced});
    value["id"] = json!(digest(&value));
    Ok(value)
}
pub fn check_context(packet: &Value, current: &Value) -> Result<Value> {
    if packet["schema"] == "intent-agent-context/3" {
        return crate::retrieval::check_context(packet, current);
    }
    cg::validate(current)?;
    check(
        exact_keys(
            packet,
            &[
                "schema",
                "purpose",
                "focus",
                "scope",
                "graph_fingerprint",
                "basis_id",
                "max_definitions",
                "work",
                "authority",
                "coverage",
                "graph",
                "id",
            ],
        ) && packet["schema"] == "intent-agent-context/2",
        "Malformed context packet",
    )?;
    check(
        packet["id"] == digest(&without(packet, "id")) && packet["authority"] == authority(),
        "Packet integrity/authority mismatch",
    )?;
    validate_slice(&packet["graph"])?;
    check(
        packet["graph_fingerprint"] == packet["graph"]["source_fingerprint"]
            && ["scope", "focus", "purpose"]
                .iter()
                .all(|key| packet[*key] == packet["graph"][*key]),
        "Packet and slice disagree",
    )?;
    let mut reasons = Vec::new();
    if packet["basis_id"] != basis(current) {
        reasons.push("accepted_basis_changed");
    }
    if packet["graph_fingerprint"] != current["fingerprint"] {
        reasons.push("graph_changed");
    } else {
        check(
            *packet
                == context(
                    current,
                    &packet["focus"],
                    s(&packet["purpose"]),
                    optional_usize(&packet["max_definitions"], "invalid_context_graph")?,
                )?,
            "Packet differs from its pinned graph query",
        )?;
    }
    if packet["graph"]["complete"] != true {
        reasons.push("incomplete_context");
    }
    Ok(
        json!({"schema":"intent-context-check/1","packet_id":packet["id"],"status":if reasons.is_empty(){"current"}else{"stale"},"reasons":reasons,
        "authority":"read-only-preflight; adoption must recheck the live registry"}),
    )
}
