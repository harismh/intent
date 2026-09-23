//! Bounded, lossless delivery of graph data. Labels do not interpret behavior.
use crate::{context_graph as cg, query, util::*};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const DEFAULT_BYTES: usize = 16384;
pub const SCHEMA: &str = "intent-agent-context/3";
fn check(condition: bool, message: &str) -> Result<()> {
    require(condition, message, "invalid_retrieval")
}
fn without(value: &Value, key: &str) -> Value {
    let mut result = value.clone();
    if let Some(map) = result.as_object_mut() {
        map.remove(key);
    }
    result
}
fn sealed(mut value: Value) -> Value {
    value["id"] = json!(digest(&value));
    value
}
pub fn wire_size(value: &Value) -> usize {
    pretty(value).len()
}
pub fn budget(value: &Value) -> Result<usize> {
    let bytes = value.as_u64();
    check(
        integer(value) && bytes.is_some_and(|bytes| (2048..=1048576).contains(&bytes)),
        "Byte budget must be an integer from 2048 through 1048576",
    )?;
    Ok(bytes.unwrap() as usize)
}
fn basis(graph: &Value) -> Value {
    a(&graph["nodes"])
        .iter()
        .find(|node| node["id"] == graph["roots"]["accepted_head"])
        .map(|node| node["data"]["basis_id"].clone())
        .unwrap_or(Value::Null)
}
fn query_fields(graph: &Value, focus: &Value, purpose: &Value, max_definitions: &Value) -> Value {
    let mut focus = a(focus).to_vec();
    focus.sort_by(|a, b| s(a).cmp(s(b)));
    json!({"graph_fingerprint":graph["fingerprint"],"basis_id":basis(graph),"purpose":purpose,"focus":focus,"max_definitions":max_definitions})
}
pub fn descriptor(node: &Value) -> Value {
    let data = &node["data"];
    let mut label = [
        &data["intent_id"],
        &data["goal_id"],
        &data["target_id"],
        &data["path"],
        &data["record"]["subject_id"],
        &node["kind"],
    ]
    .into_iter()
    .find_map(|value| value.as_str().filter(|value| !value.is_empty()))
    .unwrap_or("")
    .to_owned();
    if node["kind"] == "definition" {
        label = format!("{} {label}", s(&data["body"]["kind"]));
    }
    json!({"ref":node["id"],"kind":node["kind"],"provenance":node["provenance"],"label":label.chars().take(160).collect::<String>(),"label_truncated":label.chars().count()>160,"bytes":literal_json(node).len()})
}
pub fn index_for(sliced: &Value) -> Value {
    let focus: BTreeSet<_> = a(&sliced["focus"]).iter().map(s).collect();
    let mut nodes: Vec<_> = a(&sliced["nodes"]).iter().collect();
    nodes.sort_by_key(|node| {
        (
            if node["kind"] == "definition" && focus.contains(s(&node["data"]["intent_id"])) {
                0
            } else if node["kind"] == "definition" {
                1
            } else {
                2
            },
            s(&node["kind"]),
            s(&node["id"]),
        )
    });
    json!(nodes.into_iter().map(descriptor).collect::<Vec<_>>())
}
fn cursor_for(query_id: &Value, resource: &str, offset: usize) -> String {
    STANDARD
        .encode(
            literal_json(&sealed(
                json!({"query_id":query_id,"resource":resource,"offset":offset}),
            ))
            .as_bytes(),
        )
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}
fn position(cursor: Option<&str>, query_id: &Value, resource: &str, total: usize) -> Result<usize> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    check(
        !cursor.is_empty() && cursor.len() <= 16384,
        "Invalid retrieval cursor",
    )?;
    let mut encoded = cursor.replace('-', "+").replace('_', "/");
    while encoded.len() % 4 != 0 {
        encoded.push('=');
    }
    let value = STANDARD
        .decode(encoded)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| parse_json(&text).ok())
        .ok_or_else(|| {
            IntentError::new("invalid_retrieval", "Invalid retrieval cursor encoding")
        })?;
    check(
        exact_keys(&value, &["query_id", "resource", "offset", "id"]),
        "Invalid retrieval cursor fields",
    )?;
    check(
        value["id"] == digest(&without(&value, "id")),
        "Altered retrieval cursor",
    )?;
    check(
        value["query_id"] == *query_id && value["resource"] == resource,
        "Cursor belongs to a different graph query or resource",
    )?;
    let offset = value["offset"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok());
    check(
        integer(&value["offset"]) && offset.is_some_and(|n| n < total),
        "Invalid retrieval cursor offset",
    )?;
    Ok(offset.unwrap())
}
fn fit(
    make: impl Fn(usize) -> Value,
    start: usize,
    total: usize,
    max_bytes: usize,
) -> Result<Value> {
    let final_value = make(total);
    if wire_size(&final_value) <= max_bytes {
        return Ok(final_value);
    }
    let mut low = start.saturating_add(1);
    let mut high = total.saturating_sub(1);
    let mut best = None;
    while low <= high && total > 0 {
        let middle = low + (high - low) / 2;
        let value = make(middle);
        if wire_size(&value) <= max_bytes {
            best = Some(value);
            low = middle + 1;
        } else {
            if middle == 0 {
                break;
            }
            high = middle - 1;
        }
    }
    best.ok_or_else(||IntentError::new("invalid_retrieval","Byte budget cannot fit the envelope and next entry; increase the budget or narrow the query"))
}
pub fn compact_view(graph: &Value, sliced: &Value, max_bytes: usize) -> Result<Value> {
    let fields = query_fields(
        graph,
        &sliced["focus"],
        &sliced["purpose"],
        &sliced["max_definitions"],
    );
    let query_id = json!(digest(&fields));
    let index = index_for(sliced);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for frontier in a(&sliced["frontier"]) {
        *counts.entry(s(&frontier["reason"]).into()).or_default() += 1;
    }
    let mut header = fields;
    for (key,value) in json!({"schema":SCHEMA,"max_bytes":max_bytes,"query_id":query_id,
        "closure":{"complete":sliced["complete"],"scope_count":a(&sliced["scope"]).len(),"node_count":a(&sliced["nodes"]).len(),"edge_count":a(&sliced["edges"]).len(),"frontier_count":a(&sliced["frontier"]).len(),"frontier_reasons":counts},
        "authority":query::authority()}).as_object().unwrap(){header[key]=value.clone();}
    fit(
        |end| {
            let mut packet = header.clone();
            packet["index"] = json!({"items":&a(&index)[..end],"offset":0,"total":a(&index).len(),"next_cursor":if end<a(&index).len(){json!(cursor_for(&query_id,"index",end))}else{Value::Null}});
            sealed(packet)
        },
        0,
        a(&index).len(),
        max_bytes,
    )
}
pub fn compact(
    graph: &Value,
    focus: &Value,
    purpose: &str,
    max_definitions: Option<usize>,
    max_bytes: usize,
) -> Result<Value> {
    budget(&json!(max_bytes))?;
    compact_view(
        graph,
        &query::select(graph, focus, purpose, max_definitions)?,
        max_bytes,
    )
}
pub fn validate_packet(packet: &Value) -> Result<()> {
    check(
        exact_keys(
            packet,
            &[
                "schema",
                "graph_fingerprint",
                "basis_id",
                "purpose",
                "focus",
                "max_definitions",
                "max_bytes",
                "query_id",
                "closure",
                "authority",
                "index",
                "id",
            ],
        ) && packet["schema"] == SCHEMA,
        "Expected a compact intent-agent-context/3 packet",
    )?;
    check(
        packet["id"] == digest(&without(packet, "id")) && packet["authority"] == query::authority(),
        "Packet integrity/authority mismatch",
    )?;
    let max_bytes = budget(&packet["max_bytes"])?;
    let mut sorted = a(&packet["focus"]).to_vec();
    sorted.sort_by(|a, b| s(a).cmp(s(b)));
    check(
        query::PURPOSES.contains(&s(&packet["purpose"]))
            && strings(&packet["focus"], true)
            && packet["focus"] == json!(sorted),
        "Invalid compact focus or purpose",
    )?;
    check(
        packet["max_definitions"].is_null() || positive_integer(&packet["max_definitions"]),
        "Invalid compact definition budget",
    )?;
    check(
        hash_string(&packet["graph_fingerprint"])
            && (packet["basis_id"].is_null() || cg::basis_reference(&packet["basis_id"])),
        "Invalid compact graph/basis pins",
    )?;
    let fields: Map<String, Value> = [
        "graph_fingerprint",
        "basis_id",
        "purpose",
        "focus",
        "max_definitions",
    ]
    .into_iter()
    .map(|key| (key.into(), packet[key].clone()))
    .collect();
    check(
        packet["query_id"] == digest(&Value::Object(fields)),
        "Compact query identity mismatch",
    )?;
    let closure = &packet["closure"];
    check(
        exact_keys(
            closure,
            &[
                "complete",
                "scope_count",
                "node_count",
                "edge_count",
                "frontier_count",
                "frontier_reasons",
            ],
        ),
        "Invalid compact closure metadata",
    )?;
    check(
        ["scope_count", "node_count", "edge_count", "frontier_count"]
            .iter()
            .all(|key| integer(&closure[*key]) && closure[*key].as_u64().is_some())
            && closure["complete"].is_boolean()
            && closure["complete"] == (closure["frontier_count"] == 0),
        "Compact completeness/count mismatch",
    )?;
    let reasons = &closure["frontier_reasons"];
    let sum = reasons.as_object().and_then(|map| {
        map.iter().try_fold(0u64, |sum, (key, value)| {
            if key.trim().is_empty() || !positive_integer(value) {
                return None;
            }
            sum.checked_add(value.as_u64()?)
        })
    });
    check(
        sum.is_some() && sum == closure["frontier_count"].as_u64(),
        "Invalid compact frontier counts",
    )?;
    let index = &packet["index"];
    check(
        exact_keys(index, &["items", "offset", "total", "next_cursor"])
            && index["items"].is_array()
            && integer(&index["offset"])
            && index["offset"] == 0
            && integer(&index["total"])
            && index["total"] == closure["node_count"]
            && (index["next_cursor"].is_null() || text(&index["next_cursor"])),
        "Invalid compact index page",
    )?;
    check(
        wire_size(packet) <= max_bytes,
        "Compact packet exceeds its byte budget",
    )
}
pub fn check_context(packet: &Value, current: &Value) -> Result<Value> {
    cg::validate(current)?;
    validate_packet(packet)?;
    let mut reasons = Vec::new();
    if packet["basis_id"] != basis(current) {
        reasons.push("accepted_basis_changed");
    }
    if packet["graph_fingerprint"] != current["fingerprint"] {
        reasons.push("graph_changed");
    }
    if reasons.is_empty() {
        check(
            *packet
                == compact(
                    current,
                    &packet["focus"],
                    s(&packet["purpose"]),
                    optional_usize(&packet["max_definitions"], "invalid_retrieval")?,
                    budget(&packet["max_bytes"])?,
                )?,
            "Compact packet differs from its pinned graph query",
        )?;
    }
    if packet["closure"]["complete"] != true {
        reasons.push("incomplete_context");
    }
    Ok(
        json!({"schema":"intent-context-check/1","packet_id":packet["id"],"status":if reasons.is_empty(){"current"}else{"stale"},"reasons":reasons,"authority":"read-only-preflight; adoption must recheck the live registry"}),
    )
}
pub fn read(
    graph: &Value,
    packet: &Value,
    resource: &str,
    cursor: Option<&str>,
    max_bytes: usize,
) -> Result<Value> {
    budget(&json!(max_bytes))?;
    cg::validate(graph)?;
    validate_packet(packet)?;
    check(
        packet["graph_fingerprint"] == graph["fingerprint"] && packet["basis_id"] == basis(graph),
        "Stale compact context: graph/basis changed; prepare a fresh packet",
    )?;
    let sliced = query::select(
        graph,
        &packet["focus"],
        s(&packet["purpose"]),
        optional_usize(&packet["max_definitions"], "invalid_retrieval")?,
    )?;
    check(
        *packet == compact_view(graph, &sliced, budget(&packet["max_bytes"])?)?,
        "Compact packet differs from its pinned graph query",
    )?;
    check(!resource.trim().is_empty(), "Expected a retrieval resource")?;
    let data = match resource {
        "index" => index_for(&sliced),
        "scope" | "edges" | "frontier" => sliced[resource].clone(),
        _ => {
            check(resource.starts_with("node:"), "Unknown retrieval resource")?;
            let node = a(&sliced["nodes"])
                .iter()
                .find(|node| node["id"] == resource[5..])
                .ok_or_else(|| {
                    IntentError::new("invalid_retrieval", "Node is outside the selected context")
                })?;
            node.clone()
        }
    };
    read_data(
        packet,
        resource,
        cursor,
        max_bytes,
        &data,
        resource.starts_with("node:"),
    )
}

/// Page one exact selected resource after its producing authority validated it.
pub(crate) fn read_data(
    packet: &Value,
    resource: &str,
    cursor: Option<&str>,
    max_bytes: usize,
    data: &Value,
    is_node: bool,
) -> Result<Value> {
    budget(&json!(max_bytes))?;
    validate_packet(packet)?;
    let characters = is_node.then(|| literal_json(data).chars().collect::<Vec<_>>());
    let total = characters.as_ref().map_or_else(|| a(data).len(), Vec::len);
    let start = position(cursor, &packet["query_id"], resource, total)?;
    fit(
        |end| {
            let mut page = json!({"schema":"intent-context-page/1","packet_id":packet["id"],"query_id":packet["query_id"],"graph_fingerprint":packet["graph_fingerprint"],"resource":resource,"max_bytes":max_bytes,
            "encoding":if characters.is_some(){"json-text"}else{"json-items"},"offset":start,"total":total,"next_cursor":if end<total{json!(cursor_for(&packet["query_id"],resource,end))}else{Value::Null}});
            if let Some(chars) = &characters {
                page["text"] = json!(chars[start..end].iter().collect::<String>());
            } else {
                page["items"] = json!(&a(&data)[start..end]);
            }
            sealed(page)
        },
        start,
        total,
        max_bytes,
    )
}
pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    match function {
        "compact" => compact(
            &get(0, "graph", Value::Null),
            &get(1, "focus", Value::Null),
            s(&get(2, "purpose", json!("design"))),
            optional_usize(
                &get(3, "max_definitions", Value::Null),
                "invalid_context_graph",
            )?,
            budget(&get(4, "max_bytes", json!(DEFAULT_BYTES)))?,
        ),
        "read" => {
            let resource = get(2, "resource", Value::Null);
            let cursor = get(3, "cursor", Value::Null);
            check(
                resource.is_string() && (cursor.is_null() || cursor.is_string()),
                "Invalid retrieval resource or cursor",
            )?;
            read(
                &get(0, "graph", Value::Null),
                &get(1, "packet", Value::Null),
                s(&resource),
                cursor.as_str(),
                budget(&get(4, "max_bytes", json!(DEFAULT_BYTES)))?,
            )
        }
        _ => Err(IntentError::new(
            "not_implemented",
            format!("retrieval.{function} is not implemented"),
        )),
    }
}
