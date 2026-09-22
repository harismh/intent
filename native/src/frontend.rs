//! Lossless, versioned declarations are the frontend's public boundary.
use crate::{
    linked::{self, Nodes},
    util::{digest, exact_keys, positive_integer, strings, text},
    IntentError, Result,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    path::{Component, Path},
};

pub const SCHEMA: &str = "intent-module/1";
pub const CATALOG: &str = "intent-catalog/1";
const KINDS: &[&str] = &[
    "entity",
    "goal",
    "refinement",
    "rule",
    "invariant",
    "contract",
    "surface",
    "value-type",
    "enum",
    "module",
    "import",
    "config",
    "given",
    "actor",
    "default",
    "variant",
    "deferred",
    "question",
    "declaration",
];
const RELATIONS: &[&str] = &[
    "refines",
    "alternative",
    "specifies",
    "motivated-by",
    "calls",
    "typed-by",
    "property-of",
    "exercises",
    "derived-from",
    "depends-on",
    "constrains",
];

fn check(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(IntentError::new("invalid_frontend", message))
    }
}

pub fn validate(module: &Value) -> Result<()> {
    check(
        exact_keys(
            module,
            &[
                "schema",
                "producer",
                "snapshot",
                "definitions",
                "relationships",
                "diagnostics",
                "references_complete",
            ],
        ) && module["schema"] == SCHEMA,
        "Expected intent-module/1",
    )?;
    let producer = &module["producer"];
    check(
        producer.is_object() && producer["name"] == "intent-allium-adapter",
        "Only the Allium frontend is supported in this service profile",
    )?;
    check(
        exact_keys(producer, &["name", "version"])
            && producer.as_object().unwrap().values().all(text),
        "Frontend name/version required",
    )?;
    let snapshot = &module["snapshot"];
    check(
        exact_keys(snapshot, &["files", "fingerprint"])
            && snapshot["files"].is_array()
            && !snapshot["files"].as_array().unwrap().is_empty(),
        "Source snapshot files required",
    )?;
    let mut files = BTreeSet::new();
    for file in snapshot["files"].as_array().unwrap() {
        check(
            exact_keys(file, &["path", "sha256"]) && text(&file["path"]),
            "Invalid source file",
        )?;
        let name = file["path"].as_str().unwrap();
        let path = Path::new(name);
        check(
            !path.is_absolute()
                && !path.components().any(|p| matches!(p, Component::ParentDir))
                && !files.contains(name),
            "Source paths must be unique and relative",
        )?;
        check(
            file["sha256"].as_str().is_some_and(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            }),
            "Invalid source fingerprint",
        )?;
        files.insert(name.to_string());
    }
    check(
        snapshot["fingerprint"] == digest(&json!({"files": snapshot["files"]})),
        "Source snapshot fingerprint mismatch",
    )?;
    check(
        module["references_complete"].is_boolean(),
        "Reference completeness must be explicit",
    )?;
    check(
        ["definitions", "relationships", "diagnostics"]
            .iter()
            .all(|key| module[*key].is_array()),
        "Frontend output collections must be arrays",
    )?;
    let mut ids = BTreeSet::new();
    for definition in module["definitions"].as_array().unwrap() {
        check(
            exact_keys(
                definition,
                &[
                    "id",
                    "kind",
                    "name",
                    "profile",
                    "body",
                    "source",
                    "obligation",
                ],
            ),
            "Invalid definition fields",
        )?;
        check(
            text(&definition["id"])
                && !ids.contains(definition["id"].as_str().unwrap_or_default())
                && definition["kind"]
                    .as_str()
                    .is_some_and(|s| KINDS.contains(&s))
                && text(&definition["name"])
                && text(&definition["profile"])
                && definition["profile"]
                    .as_str()
                    .unwrap_or_default()
                    .contains('/'),
            "Definition identity, kind and versioned profile required",
        )?;
        let body = &definition["body"];
        let expected = if matches!(definition["kind"].as_str(), Some("goal" | "refinement")) {
            CATALOG
        } else {
            "allium-ast-3.6.1/1"
        };
        check(
            definition["profile"] == expected,
            "Behavior must use the pinned Allium AST profile",
        )?;
        check(
            body.is_object()
                && body["id"] == definition["id"]
                && body["kind"] == definition["kind"]
                && positive_integer(&body["revision"]),
            "Body identity/kind/revision mismatch",
        )?;
        check(
            body["questions"]
                .as_array()
                .is_some_and(|q| q.iter().all(text))
                && (body["meaning"].is_null() || body["meaning"].is_string()),
            "Body meaning/questions required",
        )?;
        let source = &definition["source"];
        check(
            source.is_object()
                && text(&source["file"])
                && files.contains(source["file"].as_str().unwrap_or_default())
                && positive_integer(&source["line"])
                && definition["obligation"].is_boolean(),
            "Invalid source anchor or obligation flag",
        )?;
        if definition["kind"] == "refinement" {
            check(
                text(&body["goal"]) && strings(&body["obligations"], true),
                "Refinement must reference a goal and obligations",
            )?;
        }
        ids.insert(definition["id"].as_str().unwrap().to_string());
    }
    let mut edges = BTreeSet::new();
    for relation in module["relationships"].as_array().unwrap() {
        check(
            exact_keys(relation, &["from", "to", "relation", "dependency"])
                && text(&relation["from"])
                && text(&relation["to"]),
            "Invalid relationship",
        )?;
        check(
            ids.contains(relation["from"].as_str().unwrap())
                && relation["relation"]
                    .as_str()
                    .is_some_and(|s| RELATIONS.contains(&s))
                && relation["dependency"].is_boolean(),
            "Unsupported relationship or unknown source",
        )?;
        check(
            edges.insert((
                relation["from"].as_str().unwrap().to_string(),
                relation["to"].as_str().unwrap().to_string(),
                relation["relation"].as_str().unwrap().to_string(),
            )),
            "Duplicate relationship",
        )?;
    }
    for diagnostic in module["diagnostics"].as_array().unwrap() {
        check(
            diagnostic.is_object()
                && text(&diagnostic["code"])
                && text(&diagnostic["message"])
                && matches!(
                    diagnostic["severity"].as_str(),
                    Some("unresolved" | "conflicting")
                )
                && (diagnostic["intent_id"].is_null()
                    || (text(&diagnostic["intent_id"])
                        && ids.contains(diagnostic["intent_id"].as_str().unwrap()))),
            "Invalid frontend diagnostic",
        )?;
    }
    Ok(())
}

pub fn to_linked(module: &Value) -> Result<Value> {
    validate(module)?;
    let mut nodes = Nodes::new();
    let mut diagnostics = module["diagnostics"].as_array().unwrap().clone();
    let mut edges = Vec::new();
    let order: Vec<_> = module["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|definition| definition["id"].as_str().unwrap().to_string())
        .collect();
    for definition in module["definitions"].as_array().unwrap() {
        let mut body = definition["body"].clone();
        check(
            body.get("$relationships").is_none() && body.get("$obligation").is_none(),
            "Reserved frontend metadata field",
        )?;
        body["$obligation"] = definition["obligation"].clone();
        let mut relationships: Vec<_> = module["relationships"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["from"] == definition["id"])
            .cloned()
            .collect();
        relationships.sort_by(|a, b| {
            (a["relation"].as_str(), a["to"].as_str())
                .cmp(&(b["relation"].as_str(), b["to"].as_str()))
        });
        body["$relationships"] = json!(relationships);
        let mut node = json!({"id": definition["id"], "kind": definition["kind"], "name": definition["name"],
            "revision": body["revision"], "source": definition["source"], "document": definition["source"]["file"],
            "meaning_text": body["meaning"], "questions": body["questions"], "dependencies": [], "diagnostics": [],
            "meaning": "resolved", "semantic_profile": definition["profile"], "semantic_body": body,
            "obligation": definition["obligation"], "own_hash": linked::semantic_hash(&body, definition["profile"].as_str().unwrap())});
        for key in ["goal", "obligations", "subject"] {
            if let Some(value) = body.get(key) {
                node[key] = value.clone();
            }
        }
        nodes.insert(definition["id"].as_str().unwrap().to_string(), node);
    }
    let issue = |diagnostics: &mut Vec<Value>,
                 id: &str,
                 code: &str,
                 message: &str,
                 source: &Value| {
        diagnostics.push(json!({"intent_id": id, "code": code, "message": message, "severity": "unresolved", "source": source}));
    };
    for id in &order {
        let node = &nodes[id];
        for question in node["questions"].as_array().unwrap() {
            issue(
                &mut diagnostics,
                id,
                "open_question",
                question.as_str().unwrap(),
                &node["source"],
            );
        }
        if module["references_complete"] == false {
            issue(
                &mut diagnostics,
                id,
                "incomplete_frontend",
                "Frontend did not resolve the complete dependency relation",
                &node["source"],
            );
        }
    }
    for relation in module["relationships"].as_array().unwrap() {
        let from = relation["from"].as_str().unwrap();
        let to = relation["to"].as_str().unwrap();
        if !nodes.contains_key(to) {
            issue(
                &mut diagnostics,
                from,
                "unknown_reference",
                &format!("Missing intent {to}"),
                &nodes[from]["source"],
            );
            let node = nodes.get_mut(from).unwrap();
            node.as_object_mut()
                .unwrap()
                .entry("unresolved_references")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .unwrap()
                .push(json!(to));
        } else {
            edges.push(json!({"from": from, "to": to, "relation": relation["relation"]}));
            if relation["dependency"] == true {
                nodes.get_mut(from).unwrap()["dependencies"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(to));
            }
        }
    }
    for diagnostic in &diagnostics {
        let recipients: Vec<String> = if let Some(id) = diagnostic["intent_id"].as_str() {
            vec![id.to_string()]
        } else {
            order.clone()
        };
        for id in recipients {
            let node = nodes.get_mut(&id).unwrap();
            node["diagnostics"]
                .as_array_mut()
                .unwrap()
                .push(diagnostic.clone());
            if linked::rank(diagnostic["severity"].as_str().unwrap())
                > linked::rank(node["meaning"].as_str().unwrap())
            {
                node["meaning"] = diagnostic["severity"].clone();
            }
        }
    }
    linked::refresh(&mut nodes)?;
    linked::sort_edges(&mut edges);
    Ok(
        json!({"schema": "intent-graph/1", "nodes": nodes.values().collect::<Vec<_>>(), "edges": edges,
        "diagnostics": diagnostics, "documents": module["snapshot"]["files"].as_array().unwrap().iter().map(|f| f["path"].clone()).collect::<Vec<_>>(),
        "occurrences": [], "fingerprint": linked::fingerprint(&nodes),
        "frontend": {"producer": module["producer"], "snapshot": module["snapshot"], "execution": "external-target-tests"}}),
    )
}
