//! Immutable read projections. Pages never resolve live workspace dependencies.
use super::{
    authority, finding, gate, inputs,
    store::{self, Store, RESULT_SCHEMA},
    types::*,
};
use crate::{util, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum QueryKind {
    Changes,
    Blockers,
    Evidence,
    Findings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotRequest {
    project: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema: String,
    store_revision: String,
    records: Vec<SnapshotRecord>,
    inputs: Vec<RetainedInput>,
    precision: DependencyPrecision,
    frontier: Vec<String>,
    graph: Option<BodyReference>,
    #[serde(default)]
    identity_bases: BTreeMap<String, IdentityBasis>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SnapshotRecord {
    record: Record,
    current: bool,
    diagnostics: Vec<Diagnostic>,
    #[serde(default, alias = "finding_blocks")]
    blockers: Vec<Diagnostic>,
}

fn retain_file(
    store: &Store,
    context: &AuthorityContext,
    kind: InputKind,
    key: String,
    path: &Path,
) -> Result<RetainedInput> {
    let input = inputs::file_input(context, kind, key, path)?;
    let path = input
        .path
        .as_ref()
        .ok_or_else(|| store::invalid("Captured file has no location"))?;
    let bytes = fs::read(if input.resolver == "workspace" {
        context.root.join(path)
    } else {
        path.into()
    })?;
    let body = store.put_body(&bytes, "application/octet-stream")?;
    store::require(
        body.digest == input.digest,
        "Snapshot file changed while being retained",
    )?;
    Ok(input)
}

pub(crate) fn snapshot(store: &Store, value: &Value) -> Result<Value> {
    let request: SnapshotRequest = serde_json::from_value(value.clone())?;
    let context = store.context()?;
    let project = authority::project(&context)?;
    if let Some(requested) = request.project {
        store::require(
            project.as_deref() == Some(&requested),
            "Snapshot cannot change the initialized project authority",
        )?;
    }
    let selected = store.records()?;
    let currentness = inputs::Currentness::new(store, &selected)?;
    let mut records = Vec::new();
    let mut captured = Vec::new();
    for record in selected {
        let diagnostics = currentness.diagnostics(&record)?;
        captured.extend(record.content.inputs.clone());
        let mut blockers: Vec<_> = finding::supported_blocks(store, &record, &currentness)?
            .into_iter()
            .map(|b| b.diagnostic)
            .collect();
        if let Some(hold) = gate::record_hold_diagnostic(&record, diagnostics.is_empty()) {
            blockers.push(hold);
        }
        records.push(SnapshotRecord {
            record,
            current: diagnostics.is_empty(),
            diagnostics,
            blockers,
        });
    }
    let mut precision = DependencyPrecision::Unresolved;
    let mut frontier =
        vec!["Standalone retained records do not establish a complete semantic graph".into()];
    let mut graph_body = None;
    let mut identity_bases = BTreeMap::new();
    if let Some(project) = project {
        let path = context.root.join(&project);
        let before = fs::read(&path)?;
        let (graph, pins) = authority::snapshot_inputs(&context)?;
        store::require(
            before == fs::read(&path)?,
            "Project configuration changed while capturing the graph",
        )?;
        let config: Value = serde_json::from_slice(&before)?;
        let prefix = Path::new(&project)
            .parent()
            .unwrap_or_else(|| Path::new(""));
        for file in util::a(&graph["frontend"]["snapshot"]["files"]) {
            let relative = prefix.join(util::s(&file["path"]));
            let input = retain_file(
                store,
                &context,
                InputKind::Source,
                relative.to_string_lossy().into_owned(),
                &relative,
            )?;
            store::require(
                file["sha256"].as_str() == Some(&input.digest),
                "Source changed after official graph validation",
            )?;
            captured.push(input);
        }
        captured.push(retain_file(
            store,
            &context,
            InputKind::Navigation,
            "project".into(),
            &path,
        )?);
        let tool = crate::allium::tool(None)?.0;
        captured.push(retain_file(
            store,
            &context,
            InputKind::Tool,
            "official-allium".into(),
            &tool,
        )?);
        captured.push(retain_file(
            store,
            &context,
            InputKind::Tool,
            "native-harness".into(),
            &std::env::current_exe()?,
        )?);
        if let Some(mappings) = config["identities"].as_object() {
            for (locator, id) in mappings {
                if let Some(id) = id.as_str() {
                    if let Some(input) = pins
                        .iter()
                        .find(|i| i.kind == InputKind::Definition && i.key == format!("own:{id}"))
                    {
                        store::require(
                            !identity_bases.contains_key(id),
                            "Snapshot identity mapping is ambiguous",
                        )?;
                        identity_bases.insert(
                            id.into(),
                            IdentityBasis {
                                locator: locator.clone(),
                                definition: input.digest.clone(),
                            },
                        );
                    }
                }
            }
        }
        frontier = util::a(&graph["diagnostics"])
            .iter()
            .map(|d| {
                format!(
                    "{}: {}: {}",
                    util::s(&d["intent_id"]),
                    util::s(&d["code"]),
                    util::s(&d["message"])
                )
            })
            .collect();
        precision = if util::a(&graph["diagnostics"]).iter().any(|d| {
            matches!(
                util::s(&d["code"]),
                "incomplete_frontend" | "unknown_reference"
            )
        }) {
            DependencyPrecision::Unresolved
        } else {
            DependencyPrecision::Conservative
        };
        graph_body = Some(store.put_body(&store::canonical(&graph)?, "application/json")?);
        captured.extend(pins);
    }
    captured.sort();
    captured.dedup();
    frontier.sort();
    frontier.dedup();
    let snapshot = Snapshot {
        schema: "intent-core-snapshot/1".into(),
        store_revision: store.revision.clone(),
        records,
        inputs: captured.clone(),
        precision,
        frontier,
        graph: graph_body,
        identity_bases,
    };
    let bytes = store::canonical(&snapshot)?;
    let id = util::sha256(&bytes);
    store.put_snapshot(&id, &bytes)?;
    let graph = if let Some(graph) = &snapshot.graph {
        graph.clone()
    } else {
        store.put_body(&bytes, "application/json")?
    };
    Ok(
        json!({"schema":RESULT_SCHEMA,"store_revision":store.revision,"snapshot":{"id":id,"inputs":captured,"graph":graph,"precision":snapshot.precision,"frontier":snapshot.frontier}}),
    )
}

/// A navigation move may reuse a producer-owned definition observed before the
/// caller relocated its source. The exact immutable snapshot remains its basis.
pub(crate) fn retained_identity_basis(
    store: &Store,
    id: &str,
    locator: &str,
    definition: &str,
) -> Result<Option<BodyReference>> {
    let mut entries =
        fs::read_dir(store.path.join("snapshots"))?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let Some(snapshot_id) = name.to_str().and_then(|s| s.strip_suffix(".json")) else {
            continue;
        };
        let bytes = store.snapshot_bytes(snapshot_id)?;
        let snapshot: Snapshot = serde_json::from_slice(&bytes)?;
        store::require(
            snapshot.schema == "intent-core-snapshot/1",
            "Unsupported snapshot schema",
        )?;
        if snapshot
            .identity_bases
            .get(id)
            .is_some_and(|basis| basis.locator == locator && basis.definition == definition)
            && snapshot.inputs.iter().any(|i| {
                i.kind == InputKind::Definition
                    && i.key == format!("own:{id}")
                    && i.digest == definition
                    && i.resolver == "canonical:workspace"
            })
        {
            if let Some(graph) = &snapshot.graph {
                store.body(graph)?;
            }
            return Ok(Some(store.put_body(&bytes, "application/json")?));
        }
    }
    Ok(None)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryRequest {
    snapshot: String,
    kind: QueryKind,
    subject: Option<String>,
    target: Option<String>,
    compare_snapshot: Option<String>,
    cursor: Option<String>,
    max_bytes: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    snapshot: String,
    query_identity: String,
    position: usize,
}

pub(crate) fn query(store: &Store, value: &Value) -> Result<Value> {
    let request: QueryRequest = serde_json::from_value(value.clone())?;
    store::require(request.max_bytes > 0, "Query max_bytes must be positive")?;
    store::require(
        (request.kind == QueryKind::Changes) == request.compare_snapshot.is_some(),
        "Changes queries require a comparison snapshot; other kinds do not accept one",
    )?;
    let snapshot: Snapshot = serde_json::from_slice(&store.snapshot_bytes(&request.snapshot)?)?;
    store::require(
        snapshot.schema == "intent-core-snapshot/1",
        "Unsupported snapshot schema",
    )?;
    let identity = store::hash(
        &json!({"snapshot":request.snapshot,"kind":request.kind,"subject":request.subject,"target":request.target,"compare_snapshot":request.compare_snapshot}),
    )?;
    let scoped = |entry: &&SnapshotRecord| {
        request
            .subject
            .as_ref()
            .is_none_or(|subject| subject == &entry.record.content.subject)
            && request
                .target
                .as_ref()
                .is_none_or(|target| Some(target) == entry.record.content.target.as_ref())
    };
    let selected: Vec<_> = snapshot.records.iter().filter(scoped).collect();
    let items: Vec<Value> = match request.kind {
        QueryKind::Findings => selected
            .iter()
            .filter(|entry| matches!(entry.record.content.payload, RecordData::Finding(_)))
            .map(|entry| serde_json::to_value(&entry.record))
            .collect::<std::result::Result<Vec<_>, _>>()?,
        QueryKind::Evidence => selected
            .iter()
            .map(|entry|json!({"record":entry.record,"current":entry.current,"diagnostics":entry.diagnostics}))
            .collect(),
        QueryKind::Blockers => {
            let mut diagnostics = Vec::new();
            for entry in selected {
                diagnostics.extend(entry.diagnostics.clone());
                diagnostics.extend(entry.blockers.clone());
            }
            diagnostics
                .iter()
                .map(serde_json::to_value)
                .collect::<std::result::Result<Vec<_>, _>>()?
        }
        QueryKind::Changes => {
            let previous: Snapshot = serde_json::from_slice(
                &store.snapshot_bytes(request.compare_snapshot.as_deref().unwrap())?,
            )?;
            store::require(
                previous.schema == "intent-core-snapshot/1",
                "Unsupported comparison snapshot schema",
            )?;
            let before: BTreeMap<_, _> = previous
                .records
                .iter()
                .filter(scoped)
                .map(|entry| {
                    (
                        entry.record.content.id.clone(),
                        entry.record.revision.clone(),
                    )
                })
                .collect();
            let after: BTreeMap<_, _> = selected
                .iter()
                .map(|entry| {
                    (
                        entry.record.content.id.clone(),
                        entry.record.revision.clone(),
                    )
                })
                .collect();
            let ids: BTreeSet<_> = before.keys().chain(after.keys()).cloned().collect();
            ids.into_iter().filter(|id|before.get(id)!=after.get(id)).map(|id|json!({"record_id":id,"before_revision":before.get(&id),"after_revision":after.get(&id)})).collect()
        }
    };
    let position = if let Some(cursor) = &request.cursor {
        let bytes = URL_SAFE_NO_PAD
            .decode(cursor)
            .map_err(|e| store::invalid(format!("Malformed cursor: {e}")))?;
        let cursor: Cursor = serde_json::from_slice(&bytes)?;
        store::require(
            cursor.snapshot == request.snapshot && cursor.query_identity == identity,
            "Cursor belongs to a different snapshot or query",
        )?;
        cursor.position
    } else {
        0
    };
    store::require(
        position <= items.len(),
        "Cursor position is beyond this query",
    )?;
    let page = |end: usize| -> Result<Value> {
        let cursor = if end < items.len() {
            Some(URL_SAFE_NO_PAD.encode(store::canonical(&Cursor {
                snapshot: request.snapshot.clone(),
                query_identity: identity.clone(),
                position: end,
            })?))
        } else {
            None
        };
        Ok(
            json!({"schema":"intent-core-query/1","snapshot":request.snapshot,"query_identity":identity,"items":&items[position..end],"next_cursor":cursor,"remaining_items":items.len()-end,"complete":end==items.len(),"dependency_precision":snapshot.precision,"frontier":snapshot.frontier}),
        )
    };
    let mut end = position;
    let mut result = page(end)?;
    store::require(
        util::pretty(&result).as_bytes().len() <= request.max_bytes,
        "Query byte limit is too small for its response envelope",
    )?;
    while end < items.len() {
        let candidate = page(end + 1)?;
        if util::pretty(&candidate).as_bytes().len() > request.max_bytes {
            break;
        }
        result = candidate;
        end += 1;
    }
    store::require(
        end > position || position == items.len(),
        "Query byte limit is too small for its next complete item and envelope",
    )?;
    Ok(result)
}
