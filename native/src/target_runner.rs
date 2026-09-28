//! Normalize actual native cases before mapping them to reviewed Allium obligations.
use crate::{
    core::{self, Adapter, Cessation, RunOutcome},
    util::*,
    Result,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) struct Execution {
    pub observation: Value,
    pub result: Result<Value>,
    pub exit_code: i32,
}
fn body(bytes: &[u8]) -> Value {
    json!({"sha256":sha256(bytes),"byte_length":bytes.len(),"encoding":"base64","data":STANDARD.encode(bytes)})
}
/// Legacy protocol mappings use their id; explicit mappings name native cases.
pub(crate) fn case_ids(mapping: &Value) -> Vec<&str> {
    if mapping.get("cases").is_some() {
        a(&mapping["cases"]).iter().map(s).collect()
    } else {
        vec![s(&mapping["id"])]
    }
}

fn protocol_request(target: &Value, request: &Value) -> Value {
    if !a(&target["checks"])
        .iter()
        .any(|m| m.get("cases").is_some())
    {
        return request.clone();
    }
    let mut cases: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for mapping in a(&target["checks"]) {
        for id in case_ids(mapping) {
            cases.entry(id).or_default().push(mapping);
        }
    }
    let mut wire = request.clone();
    wire["checks"] = json!(cases
        .into_iter()
        .map(|(id, mappings)| json!({"id":id,"mappings":mappings}))
        .collect::<Vec<_>>());
    wire
}

pub(crate) fn execute(target: &Value, request: &Value) -> Result<Execution> {
    let adapter: Adapter = serde_json::from_value(target["runner"]["adapter"].clone())?;
    let argv: Vec<_> = a(&target["command"])
        .iter()
        .map(|v| s(v).to_owned())
        .collect();
    let wire = if adapter == Adapter::IntentJson {
        protocol_request(target, request)
    } else {
        request.clone()
    };
    let input = canonical(&wire);
    let capture = core::capture_command(
        &argv,
        Path::new(s(&target["cwd"])),
        target["runner"]["timeout_ms"].as_u64().unwrap(),
        (adapter == Adapter::IntentJson).then_some(input.as_bytes()),
    )?;
    let classified = core::classify(&adapter, &capture);
    let observation = json!({"argv":argv,"cwd":target["cwd"],"runner":target["runner"],
        "started_at":capture.started_at,"ended_at":capture.ended_at,"exit_code":capture.exit_code,
        "timed_out":capture.timed_out,"spawn_error":capture.spawn_error,"cessation":capture.cessation,
        "tests":classified.tests,"cases":classified.cases,"outcome":classified.outcome,
        "stdout":body(&capture.stdout),"stderr":body(&capture.stderr),"process":body(&capture.process_observation),
        "method":crate::verification::native_verifier_hash()?,
        "limits":["Native case observations are distinct from independently reviewed obligation coverage."]});
    let result = (|| {
        require(
            capture.spawn_error.is_none()
                && !capture.timed_out
                && !capture.cancelled
                && capture.cessation == Cessation::Proven,
            "Runner did not complete with proven cessation",
            "invalid_verification",
        )?;
        if adapter == Adapter::IntentJson {
            let response = parse_json(
                std::str::from_utf8(&capture.stdout)
                    .map_err(|e| IntentError::new("invalid_verification", e.to_string()))?,
            )?;
            require(
                exact_keys(&response, &["schema", "request_id", "results"])
                    && response["schema"] == "intent-test-results/1"
                    && response["request_id"] == wire["request_id"]
                    && response["results"].is_array(),
                "Runner response does not match the current request",
                "invalid_verification",
            )?;
            let mut observed = BTreeMap::new();
            for result in a(&response["results"]) {
                require(
                    exact_keys(result, &["check_id", "outcome", "details"])
                        && text(&result["check_id"])
                        && result["details"].is_string()
                        && ["passed", "failed", "skipped"].contains(&s(&result["outcome"]))
                        && observed.insert(s(&result["check_id"]), result).is_none(),
                    "Duplicate or invalid runner result",
                    "invalid_verification",
                )?;
            }
            let expected: BTreeSet<_> = a(&wire["checks"]).iter().map(|c| s(&c["id"])).collect();
            require(
                observed.keys().copied().collect::<BTreeSet<_>>() == expected,
                "Runner omitted or added declared tests",
                "invalid_verification",
            )?;
            let results: Vec<_> = a(&target["checks"]).iter().map(|m| {
                let cases = case_ids(m);
                let outcome = if cases.iter().any(|id|observed[id]["outcome"]=="failed") { "failed" }
                    else if cases.iter().any(|id|observed[id]["outcome"]=="skipped") { "skipped" } else { "passed" };
                json!({"check_id":m["id"],"outcome":outcome,
                    "details":cases.iter().map(|id|format!("{id}: {}",s(&observed[id]["details"]))).collect::<Vec<_>>().join("; ")})
            }).collect();
            return Ok(
                json!({"schema":"intent-test-results/1","request_id":request["request_id"],"results":results}),
            );
        }
        require(
            matches!(
                classified.outcome,
                RunOutcome::Succeeded | RunOutcome::Failed
            ),
            "Native test summary is absent, malformed, zero, or inconsistent with its exit",
            "invalid_verification",
        )?;
        let counts = classified
            .tests
            .as_ref()
            .ok_or_else(|| IntentError::new("invalid_verification", "Native counts unavailable"))?;
        let mut observed = BTreeMap::new();
        for case in &classified.cases {
            require(
                observed
                    .insert(case.id.as_str(), case.outcome.as_str())
                    .is_none(),
                "Duplicate native case identity",
                "invalid_verification",
            )?;
        }
        require(
            counts.total > 0
                && observed.len() as u64 == counts.total
                && observed.values().filter(|v| **v == "passed").count() as u64 == counts.passed
                && observed.values().filter(|v| **v == "failed").count() as u64 == counts.failed
                && observed.values().filter(|v| **v == "skipped").count() as u64 == counts.skipped,
            "Native case identities do not reconcile with actual counts",
            "invalid_verification",
        )?;
        let mut results = Vec::new();
        for mapping in a(&target["checks"]) {
            let required: BTreeSet<_> = a(&mapping["cases"]).iter().map(s).collect();
            require(
                required.iter().all(|id| observed.contains_key(id)),
                "A required native case did not execute",
                "invalid_verification",
            )?;
            let outcome = if required.iter().any(|id| observed[id] == "failed") {
                "failed"
            } else if required.iter().any(|id| observed[id] != "passed") {
                "skipped"
            } else {
                "passed"
            };
            results.push(json!({"check_id":mapping["id"],"outcome":outcome,
                "details":format!("Observed {} distinct native cases for this reviewed mapping",required.len())}));
        }
        Ok(
            json!({"schema":"intent-test-results/1","request_id":request["request_id"],"results":results}),
        )
    })();
    Ok(Execution {
        observation,
        result,
        exit_code: capture.exit_code.unwrap_or(-1),
    })
}
