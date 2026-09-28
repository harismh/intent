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
pub(crate) fn execute(target: &Value, request: &Value) -> Result<Execution> {
    let adapter: Adapter = serde_json::from_value(target["runner"]["adapter"].clone())?;
    let argv: Vec<_> = a(&target["command"])
        .iter()
        .map(|v| s(v).to_owned())
        .collect();
    let input = canonical(request);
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
            let stdout = std::str::from_utf8(&capture.stdout)
                .map_err(|e| IntentError::new("invalid_verification", e.to_string()))?;
            std::str::from_utf8(&capture.stderr)
                .map_err(|e| IntentError::new("invalid_verification", e.to_string()))?;
            return parse_json(stdout);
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
