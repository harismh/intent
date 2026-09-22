use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt::{self, Write as FmtWrite};
use std::io::{self, BufRead, Write as IoWrite};

const SAFE_INTEGER: i64 = 9_007_199_254_740_991;
const MAX_DEPTH: usize = 64;
const LABEL_LIMIT: usize = 160;
const QUERY_FIELDS: [&str; 5] = [
    "graph_fingerprint",
    "basis_id",
    "purpose",
    "focus",
    "max_definitions",
];

#[derive(Debug)]
struct Failure {
    code: &'static str,
    message: String,
}

type Result<T> = std::result::Result<T, Failure>;

fn failure(code: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

// Check lexical properties before serde discards number spellings. In particular,
// serde_json normally represents the integer token -0 as a floating-point value.
// String contents are left untouched; serde performs their full JSON validation.
fn integer_json(raw: &[u8]) -> std::result::Result<Vec<u8>, String> {
    std::str::from_utf8(raw).map_err(|_| "Input must be UTF-8".to_owned())?;
    let mut output = Vec::with_capacity(raw.len());
    let mut index = 0;
    let mut depth = 0usize;
    while index < raw.len() {
        match raw[index] {
            b'"' => {
                output.push(raw[index]);
                index += 1;
                while index < raw.len() {
                    let byte = raw[index];
                    output.push(byte);
                    index += 1;
                    if byte == b'"' {
                        break;
                    }
                    if byte == b'\\' && index < raw.len() {
                        output.push(raw[index]);
                        index += 1;
                    }
                }
            }
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err("Container nesting exceeds 64".into());
                }
                output.push(raw[index]);
                index += 1;
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1).ok_or("Unmatched closing container")?;
                output.push(raw[index]);
                index += 1;
            }
            b'-' | b'0'..=b'9' => {
                let start = index;
                index += 1;
                while index < raw.len()
                    && matches!(raw[index], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    index += 1;
                }
                let token = &raw[start..index];
                let digits = if token[0] == b'-' { &token[1..] } else { token };
                if digits.is_empty()
                    || !digits.iter().all(u8::is_ascii_digit)
                    || (digits.len() > 1 && digits[0] == b'0')
                {
                    return Err("Only integer number tokens are permitted".into());
                }
                let number = std::str::from_utf8(token)
                    .unwrap()
                    .parse::<i64>()
                    .map_err(|_| "Integer exceeds the safe range".to_owned())?;
                if !(-SAFE_INTEGER..=SAFE_INTEGER).contains(&number) {
                    return Err("Integer exceeds the safe range".into());
                }
                if token == b"-0" {
                    output.push(b'0');
                } else {
                    output.extend_from_slice(token);
                }
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    Ok(output)
}

// Maps are checked before insertion so even escaped aliases of a key are
// rejected. Recursing through this wrapper preserves that check at every depth.
struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct StrictVisitor;
        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictValue;
            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("JSON with unique object keys and safe integer numbers")
            }
            fn visit_unit<E: de::Error>(self) -> std::result::Result<StrictValue, E> {
                Ok(StrictValue(Value::Null))
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<StrictValue, E> {
                Ok(StrictValue(Value::Bool(value)))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<StrictValue, E> {
                if !(-SAFE_INTEGER..=SAFE_INTEGER).contains(&value) {
                    return Err(E::custom("Integer exceeds the safe range"));
                }
                Ok(StrictValue(value.into()))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<StrictValue, E> {
                if value > SAFE_INTEGER as u64 {
                    return Err(E::custom("Integer exceeds the safe range"));
                }
                self.visit_i64(value as i64)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<StrictValue, E> {
                Err(E::custom("Floating-point numbers are not permitted"))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<StrictValue, E> {
                Ok(StrictValue(Value::String(value.to_owned())))
            }
            fn visit_string<E: de::Error>(
                self,
                value: String,
            ) -> std::result::Result<StrictValue, E> {
                Ok(StrictValue(Value::String(value)))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut sequence: A,
            ) -> std::result::Result<StrictValue, A::Error> {
                let mut values = Vec::new();
                while let Some(StrictValue(value)) = sequence.next_element()? {
                    values.push(value);
                }
                Ok(StrictValue(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut access: A,
            ) -> std::result::Result<StrictValue, A::Error> {
                let mut values = Map::new();
                while let Some(key) = access.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(de::Error::custom("Duplicate object key"));
                    }
                    let StrictValue(value) = access.next_value()?;
                    values.insert(key, value);
                }
                Ok(StrictValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(StrictVisitor)
    }
}

fn parse_json(raw: &[u8]) -> std::result::Result<Value, String> {
    let normalized = integer_json(raw)?;
    serde_json::from_slice::<StrictValue>(&normalized)
        .map(|value| value.0)
        .map_err(|error| error.to_string())
}

fn quoted(text: &str, ascii: bool, output: &mut String) {
    output.push('"');
    for scalar in text.chars() {
        match scalar {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            scalar if scalar < '\u{20}' => {
                write!(output, "\\u{:04x}", scalar as u32).unwrap();
            }
            scalar if ascii && scalar >= '\u{7f}' => {
                for unit in scalar.encode_utf16(&mut [0; 2]) {
                    write!(output, "\\u{unit:04x}").unwrap();
                }
            }
            scalar => output.push(scalar),
        }
    }
    output.push('"');
}

fn encode_value(value: &Value, ascii: bool, pretty: bool, depth: usize, output: &mut String) {
    let indent = |output: &mut String, depth: usize| {
        output.push('\n');
        for _ in 0..depth * 2 {
            output.push(' ');
        }
    };
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(true) => output.push_str("true"),
        Value::Bool(false) => output.push_str("false"),
        Value::Number(number) => output.push_str(&number.to_string()),
        Value::String(text) => quoted(text, ascii, output),
        Value::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                if pretty {
                    indent(output, depth + 1);
                }
                encode_value(value, ascii, pretty, depth + 1, output);
            }
            if pretty && !values.is_empty() {
                indent(output, depth);
            }
            output.push(']');
        }
        Value::Object(values) => {
            output.push('{');
            // With the frozen serde_json features, Map is a BTreeMap. UTF-8
            // string order is Unicode scalar order for valid Unicode strings.
            for (index, (key, value)) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                if pretty {
                    indent(output, depth + 1);
                }
                quoted(key, ascii, output);
                output.push(':');
                if pretty {
                    output.push(' ');
                }
                encode_value(value, ascii, pretty, depth + 1, output);
            }
            if pretty && !values.is_empty() {
                indent(output, depth);
            }
            output.push('}');
        }
    }
}

fn canonical(value: &Value, ascii: bool) -> String {
    let mut output = String::new();
    encode_value(value, ascii, false, 0, &mut output);
    output
}

fn wire_size(value: &Value) -> usize {
    let mut output = String::new();
    encode_value(value, true, true, 0, &mut output);
    output.len() + 1
}

fn digest(value: &Value) -> String {
    Sha256::digest(canonical(value, true).as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn seal(mut value: Value) -> Value {
    value.as_object_mut().unwrap().remove("id");
    let id = digest(&value);
    value["id"] = id.into();
    value
}

fn exact_fields(value: &Value, fields: &[&str]) -> bool {
    value.as_object().is_some_and(|map| {
        map.len() == fields.len() && fields.iter().all(|key| map.contains_key(*key))
    })
}

fn nonempty(value: &Value) -> bool {
    value.as_str().is_some_and(|text| !text.is_empty())
}
fn nonnegative(value: &Value) -> bool {
    value.as_i64().is_some_and(|number| number >= 0)
}
fn positive(value: &Value) -> bool {
    value.as_i64().is_some_and(|number| number > 0)
}
fn hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_seal(value: &Value) -> bool {
    value.is_object()
        && value["id"]
            .as_str()
            .is_some_and(|id| hex(id, 64) && seal(value.clone())["id"] == value["id"])
}

fn ordered_strings(value: &Value, require_nonempty: bool) -> bool {
    let Some(values) = value.as_array() else {
        return false;
    };
    if require_nonempty && values.is_empty() {
        return false;
    }
    values.iter().all(|value| {
        value
            .as_str()
            .is_some_and(|text| !require_nonempty || !text.is_empty())
    }) && values
        .windows(2)
        .all(|pair| pair[0].as_str() < pair[1].as_str())
}

fn valid_query(value: &Value) -> bool {
    value["graph_fingerprint"]
        .as_str()
        .is_some_and(|text| hex(text, 64))
        && (value["basis_id"].is_null()
            || value["basis_id"]
                .as_str()
                .is_some_and(|text| hex(text, 40) || hex(text, 64)))
        && matches!(
            value["purpose"].as_str(),
            Some("design" | "implementation" | "policy" | "impact" | "history")
        )
        && ordered_strings(&value["focus"], true)
        && (value["max_definitions"].is_null() || positive(&value["max_definitions"]))
}

fn query(value: &Value) -> Value {
    Value::Object(
        QUERY_FIELDS
            .iter()
            .map(|key| ((*key).to_owned(), value[*key].clone()))
            .collect(),
    )
}

fn authority() -> Value {
    json!({"adopt": false, "merge": false, "deploy": false, "external_actions": false})
}

fn validate_selection(selection: &Value) -> Result<()> {
    let valid = || {
        if !exact_fields(
            selection,
            &[
                "schema",
                "graph_fingerprint",
                "basis_id",
                "purpose",
                "focus",
                "max_definitions",
                "scope",
                "nodes",
                "edges",
                "complete",
                "frontier",
                "id",
            ],
        ) || selection["schema"] != "intent-selected-context/1"
            || !valid_query(selection)
            || !ordered_strings(&selection["scope"], false)
        {
            return false;
        }
        let (Some(nodes), Some(edges), Some(frontier), Some(complete)) = (
            selection["nodes"].as_array(),
            selection["edges"].as_array(),
            selection["frontier"].as_array(),
            selection["complete"].as_bool(),
        ) else {
            return false;
        };
        if complete != frontier.is_empty()
            || !edges.iter().all(Value::is_object)
            || !frontier
                .iter()
                .all(|entry| entry.is_object() && nonempty(&entry["reason"]))
        {
            return false;
        }
        let mut ids = BTreeSet::new();
        for node in nodes {
            if !exact_fields(node, &["id", "kind", "provenance", "data"])
                || !nonempty(&node["kind"])
                || !nonempty(&node["provenance"])
                || !node["data"].is_object()
            {
                return false;
            }
            let Some(id) = node["id"].as_str() else {
                return false;
            };
            if !(1..=128).contains(&id.chars().count()) || !ids.insert(id) {
                return false;
            }
            if node["kind"] == "definition"
                && (!nonempty(&node["data"]["intent_id"])
                    || !nonempty(&node["data"]["body"]["kind"]))
            {
                return false;
            }
        }
        valid_seal(selection)
    };
    if valid() {
        Ok(())
    } else {
        Err(failure(
            "invalid_selection",
            "Selection shape, identity or seal is invalid",
        ))
    }
}

fn budget(value: Option<&Value>, code: &'static str) -> Result<usize> {
    let number = match value {
        Some(value) => value.as_i64(),
        None => Some(16384),
    };
    match number {
        Some(number @ 2048..=1048576) => Ok(number as usize),
        _ => Err(failure(
            code,
            "max_bytes must be an integer between 2048 and 1048576",
        )),
    }
}

fn descriptors(selection: &Value) -> Vec<Value> {
    let mut nodes: Vec<&Value> = selection["nodes"].as_array().unwrap().iter().collect();
    let focus = selection["focus"].as_array().unwrap();
    let priority = |node: &Value| {
        if node["kind"] != "definition" {
            2
        } else if focus.contains(&node["data"]["intent_id"]) {
            0
        } else {
            1
        }
    };
    nodes.sort_by(|left, right| {
        (priority(left), left["kind"].as_str(), left["id"].as_str()).cmp(&(
            priority(right),
            right["kind"].as_str(),
            right["id"].as_str(),
        ))
    });
    nodes.into_iter().map(|node| {
        let data = &node["data"];
        let fallback = [&data["intent_id"], &data["goal_id"], &data["target_id"], &data["path"], &data["record"]["subject_id"], &node["kind"]]
            .into_iter().find_map(|value| value.as_str().filter(|text| !text.is_empty())).unwrap();
        let label = if node["kind"] == "definition" { format!("{} {fallback}", data["body"]["kind"].as_str().unwrap()) }
            else { fallback.to_owned() };
        json!({"ref": node["id"], "kind": node["kind"], "provenance": node["provenance"],
            "label": label.chars().take(LABEL_LIMIT).collect::<String>(),
            "label_truncated": label.chars().count() > LABEL_LIMIT, "bytes": canonical(node, false).len()})
    }).collect()
}

fn closure(selection: &Value) -> Value {
    let mut reasons = Map::new();
    for entry in selection["frontier"].as_array().unwrap() {
        let reason = entry["reason"].as_str().unwrap();
        let count = reasons.get(reason).and_then(Value::as_u64).unwrap_or(0) + 1;
        reasons.insert(reason.to_owned(), count.into());
    }
    json!({"complete": selection["complete"], "scope_count": selection["scope"].as_array().unwrap().len(),
        "node_count": selection["nodes"].as_array().unwrap().len(), "edge_count": selection["edges"].as_array().unwrap().len(),
        "frontier_count": selection["frontier"].as_array().unwrap().len(), "frontier_reasons": reasons})
}

fn make_cursor(query_id: &str, resource: &str, offset: usize) -> Value {
    let document = seal(json!({"query_id": query_id, "resource": resource, "offset": offset}));
    URL_SAFE_NO_PAD
        .encode(canonical(&document, false).as_bytes())
        .into()
}

fn cursor_offset(value: &Value, query_id: &str, resource: &str, total: usize) -> Result<usize> {
    if value.is_null() {
        return Ok(0);
    }
    let invalid = || {
        failure(
            "invalid_cursor",
            "Cursor spelling, seal, query, resource or offset is invalid",
        )
    };
    let text = value.as_str().ok_or_else(invalid)?;
    if text.is_empty()
        || text.len() > 16384
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(invalid());
    }
    let raw = URL_SAFE_NO_PAD.decode(text).map_err(|_| invalid())?;
    if URL_SAFE_NO_PAD.encode(&raw) != text {
        return Err(invalid());
    }
    let document = parse_json(&raw).map_err(|_| invalid())?;
    if !exact_fields(&document, &["query_id", "resource", "offset", "id"])
        || !valid_seal(&document)
        || document["query_id"] != query_id
        || document["resource"] != resource
        || canonical(&document, false).as_bytes() != raw
    {
        return Err(invalid());
    }
    let offset = document["offset"]
        .as_u64()
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(invalid)?;
    if offset >= total {
        return Err(invalid());
    }
    Ok(offset)
}

// Among nonterminal prefixes, wire size is monotone: content only grows and the
// decimal cursor offset never shrinks. The terminal page must be tried first;
// replacing its cursor with null can make it smaller than a shorter prefix.
fn longest_prefix(
    total: usize,
    max_bytes: usize,
    mut build: impl FnMut(usize) -> Value,
) -> Result<Value> {
    let terminal = build(total);
    if wire_size(&terminal) <= max_bytes {
        return Ok(terminal);
    }
    let mut low = 1;
    let mut high = total.saturating_sub(1);
    let mut best = None;
    while low <= high {
        let middle = low + (high - low) / 2;
        let page = build(middle);
        if wire_size(&page) <= max_bytes {
            best = Some(page);
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }
    best.ok_or_else(|| {
        failure(
            "budget_too_small",
            "No progressing prefix or empty envelope fits the budget",
        )
    })
}

fn prepare(selection: &Value, max_bytes: usize) -> Result<Value> {
    let items = descriptors(selection);
    let total = items.len();
    let mut base = query(selection);
    base["schema"] = "intent-agent-context/3".into();
    base["max_bytes"] = max_bytes.into();
    let query_id = digest(&query(selection));
    base["query_id"] = query_id.clone().into();
    base["closure"] = closure(selection);
    base["authority"] = authority();
    longest_prefix(total, max_bytes, |count| {
        let mut packet = base.clone();
        packet["index"] = json!({"items": items[..count], "offset": 0, "total": total,
            "next_cursor": if count < total { make_cursor(&query_id, "index", count) } else { Value::Null }});
        seal(packet)
    })
}

fn valid_descriptor(value: &Value) -> bool {
    exact_fields(
        value,
        &[
            "ref",
            "kind",
            "provenance",
            "label",
            "label_truncated",
            "bytes",
        ],
    ) && value["ref"]
        .as_str()
        .is_some_and(|text| (1..=128).contains(&text.chars().count()))
        && nonempty(&value["kind"])
        && nonempty(&value["provenance"])
        && value["label"]
            .as_str()
            .is_some_and(|text| (1..=LABEL_LIMIT).contains(&text.chars().count()))
        && value["label_truncated"].is_boolean()
        && positive(&value["bytes"])
}

// A stale packet still needs an independently well-formed envelope. Its original
// node bodies are unavailable, so content equality is checked only for live pins.
fn validate_packet(packet: &Value) -> Result<usize> {
    let invalid = || {
        failure(
            "invalid_packet",
            "Packet shape, identity, budget or seal is invalid",
        )
    };
    if !exact_fields(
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
    ) || packet["schema"] != "intent-agent-context/3"
        || !valid_query(packet)
        || packet["query_id"] != digest(&query(packet))
        || packet["authority"] != authority()
        || !valid_seal(packet)
    {
        return Err(invalid());
    }
    let max_bytes = budget(Some(&packet["max_bytes"]), "invalid_packet")?;
    let closure = &packet["closure"];
    if !exact_fields(
        closure,
        &[
            "complete",
            "scope_count",
            "node_count",
            "edge_count",
            "frontier_count",
            "frontier_reasons",
        ],
    ) || !["scope_count", "node_count", "edge_count", "frontier_count"]
        .iter()
        .all(|key| nonnegative(&closure[*key]))
        || closure["complete"].as_bool() != Some(closure["frontier_count"] == 0)
    {
        return Err(invalid());
    }
    let reasons = closure["frontier_reasons"]
        .as_object()
        .ok_or_else(invalid)?;
    let mut reason_count = 0u64;
    for (reason, count) in reasons {
        if reason.is_empty() || !positive(count) {
            return Err(invalid());
        }
        reason_count = reason_count
            .checked_add(count.as_u64().unwrap())
            .ok_or_else(invalid)?;
    }
    if Some(reason_count) != closure["frontier_count"].as_u64() {
        return Err(invalid());
    }
    let index = &packet["index"];
    if !exact_fields(index, &["offset", "total", "items", "next_cursor"])
        || index["offset"].as_i64() != Some(0)
        || !nonnegative(&index["total"])
        || index["total"] != closure["node_count"]
    {
        return Err(invalid());
    }
    let items = index["items"].as_array().ok_or_else(invalid)?;
    let total = usize::try_from(index["total"].as_u64().unwrap()).map_err(|_| invalid())?;
    let mut ids = BTreeSet::new();
    if items.len() > total
        || !items
            .iter()
            .all(|item| valid_descriptor(item) && ids.insert(item["ref"].as_str().unwrap()))
    {
        return Err(invalid());
    }
    if items.len() == total {
        if !index["next_cursor"].is_null() {
            return Err(invalid());
        }
    } else if items.is_empty()
        || index["next_cursor"].is_null()
        || cursor_offset(
            &index["next_cursor"],
            packet["query_id"].as_str().unwrap(),
            "index",
            total,
        )
        .map_err(|_| invalid())?
            != items.len()
    {
        return Err(invalid());
    }
    if wire_size(packet) > max_bytes {
        return Err(invalid());
    }
    Ok(max_bytes)
}

fn same_pins(selection: &Value, packet: &Value) -> bool {
    selection["graph_fingerprint"] == packet["graph_fingerprint"]
        && selection["basis_id"] == packet["basis_id"]
}

fn validate_current(selection: &Value, packet: &Value, packet_budget: usize) -> Result<()> {
    let invalid = || {
        failure(
            "invalid_packet",
            "Packet differs from the initial packet for the current selection",
        )
    };
    if prepare(selection, packet_budget).map_err(|_| invalid())? != *packet {
        return Err(invalid());
    }
    Ok(())
}

enum Resource {
    Items(Vec<Value>),
    Text(Vec<char>),
}

fn read(
    selection: &Value,
    packet: &Value,
    resource: &str,
    cursor: &Value,
    max_bytes: usize,
) -> Result<Value> {
    let packet_budget = validate_packet(packet)?;
    if !same_pins(selection, packet) {
        return Err(failure(
            "stale_context",
            "Packet graph or accepted basis has changed",
        ));
    }
    validate_current(selection, packet, packet_budget)?;
    let content = match resource {
        "index" => Resource::Items(descriptors(selection)),
        "scope" | "edges" | "frontier" => {
            Resource::Items(selection[resource].as_array().unwrap().clone())
        }
        _ => {
            let node = resource
                .strip_prefix("node:")
                .and_then(|id| {
                    selection["nodes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|node| node["id"] == id)
                })
                .ok_or_else(|| {
                    failure(
                        "unknown_resource",
                        "Resource is outside the selected closure",
                    )
                })?;
            Resource::Text(canonical(node, false).chars().collect())
        }
    };
    let total = match &content {
        Resource::Items(items) => items.len(),
        Resource::Text(text) => text.len(),
    };
    let query_id = packet["query_id"].as_str().unwrap();
    let offset = cursor_offset(cursor, query_id, resource, total)?;
    longest_prefix(total - offset, max_bytes, |count| {
        let end = offset + count;
        let mut page = json!({"schema": "intent-context-page/1", "packet_id": packet["id"], "query_id": query_id,
            "graph_fingerprint": selection["graph_fingerprint"], "resource": resource, "max_bytes": max_bytes,
            "offset": offset, "total": total, "next_cursor": if end < total { make_cursor(query_id, resource, end) } else { Value::Null }});
        match &content {
            Resource::Items(items) => {
                page["encoding"] = "json-items".into();
                page["items"] = json!(items[offset..end]);
            }
            Resource::Text(text) => {
                page["encoding"] = "json-text".into();
                page["text"] = text[offset..end].iter().collect::<String>().into();
            }
        }
        seal(page)
    })
}

fn check(selection: &Value, packet: &Value) -> Result<Value> {
    let packet_budget = validate_packet(packet)?;
    if same_pins(selection, packet) {
        validate_current(selection, packet, packet_budget)?;
    }
    let mut reasons = Vec::new();
    if selection["basis_id"] != packet["basis_id"] {
        reasons.push("accepted_basis_changed");
    }
    if selection["graph_fingerprint"] != packet["graph_fingerprint"] {
        reasons.push("graph_changed");
    }
    if packet["closure"]["complete"] == false {
        reasons.push("incomplete_context");
    }
    Ok(
        json!({"schema": "intent-context-check/1", "packet_id": packet["id"],
        "status": if reasons.is_empty() { "current" } else { "stale" }, "reasons": reasons,
        "authority": "read-only-preflight; adoption must recheck the live registry"}),
    )
}

fn dispatch(request: &Value) -> Result<Value> {
    let invalid = || failure("invalid_input", "Request operation or fields are invalid");
    let object = request.as_object().ok_or_else(invalid)?;
    let operation = request["op"].as_str().ok_or_else(invalid)?;
    let (required, allowed): (&[&str], &[&str]) = match operation {
        "prepare" => (&["op", "selection"], &["op", "selection", "max_bytes"]),
        "read" => (
            &["op", "selection", "packet", "resource"],
            &[
                "op",
                "selection",
                "packet",
                "resource",
                "cursor",
                "max_bytes",
            ],
        ),
        "check" => (
            &["op", "selection", "packet"],
            &["op", "selection", "packet"],
        ),
        _ => return Err(invalid()),
    };
    if !required.iter().all(|key| object.contains_key(*key))
        || !object.keys().all(|key| allowed.contains(&key.as_str()))
    {
        return Err(invalid());
    }
    let max_bytes = if operation == "check" {
        16384
    } else {
        budget(object.get("max_bytes"), "invalid_input")?
    };
    if operation == "read" && !request["resource"].is_string() {
        return Err(invalid());
    }
    validate_selection(&request["selection"])?;
    match operation {
        "prepare" => prepare(&request["selection"], max_bytes),
        "read" => read(
            &request["selection"],
            &request["packet"],
            request["resource"].as_str().unwrap(),
            &request["cursor"],
            max_bytes,
        ),
        "check" => check(&request["selection"], &request["packet"]),
        _ => unreachable!(),
    }
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = io::BufWriter::new(stdout.lock());
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let response = parse_json(&line)
            .map_err(|error| failure("invalid_input", error))
            .and_then(|request| dispatch(&request))
            .unwrap_or_else(
                |error| json!({"error": {"code": error.code, "message": error.message}}),
            );
        if writeln!(output, "{}", canonical(&response, true)).is_err() || output.flush().is_err() {
            break;
        }
    }
}
