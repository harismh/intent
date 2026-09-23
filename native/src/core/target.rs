//! Producer-owned retention of the existing target verifier's actual execution.
use super::{
    authority, inputs,
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{util::*, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::path::Path;

pub(crate) fn execute(
    root: &Path,
    graph: &Value,
    target: &Value,
    subject: &str,
    decision: &str,
) -> Result<(Record, Value)> {
    let store = Store::load(&root.join("intent-records"))?;
    store::require(!store.records()?.iter().any(|r|matches!(&r.content.payload,RecordData::TestObservation(d) if d.cessation==Cessation::Unknown)),"A previous command has uncertain cessation. Preserve its retained process evidence; this release has no command-observation recovery operation, so this authority remains fenced.")?;
    let id = format!("author.observation:{}", unique_id());
    let _invocation = store::lock(
        &store.path.join("invocations").join(sha256(id.as_bytes())),
        false,
    )?;
    let context = store.context()?;
    let mut captured =
        authority::mandatory_inputs(&context, subject, Some(s(&target["id"])), "run")?;
    captured.extend(inputs::capture(
        &store,
        &[InputSelection {
            kind: InputKind::Decision,
            key: decision.into(),
            path: None,
        }],
    )?);
    let invocation = json!({"method":"native-target-verifier/1","argv":target["command"],"cwd":Path::new(s(&target["cwd"])).strip_prefix(root).unwrap_or(Path::new(s(&target["cwd"]))),"timeout_ms":target["runner"]["timeout_ms"],"adapter":target["runner"]["adapter"],"execution_context":target["execution_context"]});
    let method = store.put_body(&store::canonical(&invocation)?, "application/json")?;
    captured.push(RetainedInput {
        kind: InputKind::Runner,
        key: format!("invocation:{id}"),
        path: None,
        digest: method.digest,
        resolver: "invocation:workspace".into(),
    });
    let captured = inputs::normalize(captured)?;
    let evidence = crate::verification::verify(graph, &json!([target]))?;
    let observed = &evidence["targets"][s(&target["id"])]["execution"];
    store::require(
        observed.is_object(),
        "Target did not execute; inspect missing inputs and configured native adapter",
    )?;
    let retain = |name: &str| -> Result<BodyReference> {
        let bytes = STANDARD
            .decode(s(&observed[name]["data"]))
            .map_err(|e| store::invalid(e.to_string()))?;
        store::require(
            sha256(&bytes) == observed[name]["sha256"]
                && bytes.len() as u64 == observed[name]["byte_length"].as_u64().unwrap_or(u64::MAX),
            "Verifier execution body integrity changed",
        )?;
        store.put_body(&bytes, "application/octet-stream")
    };
    let mut outcome: RunOutcome = serde_json::from_value(observed["outcome"].clone())?;
    if evidence["summary"]["blocked"].as_u64().unwrap_or(0) > 0 && outcome == RunOutcome::Succeeded
    {
        outcome = RunOutcome::Malformed;
    }
    let mut limits=vec!["Retained actual native target execution; mapped coverage remains bounded by independent source-to-test review.".into()];
    let after = inputs::recapture_all(&context, Some(&store), &captured);
    for changed in inputs::compare_dependencies(&captured, &after) {
        limits.push(format!(
            "Input changed during execution: {:?}:{}",
            changed.kind, changed.key
        ));
    }
    let payload = RecordData::TestObservation(ObservationData {
        argv: serde_json::from_value(observed["argv"].clone())?,
        cwd: s(&observed["cwd"]).into(),
        timeout_ms: observed["runner"]["timeout_ms"].as_u64().unwrap_or(0),
        adapter: serde_json::from_value(observed["runner"]["adapter"].clone())?,
        started_at: s(&observed["started_at"]).into(),
        ended_at: s(&observed["ended_at"]).into(),
        outcome,
        exit_code: serde_json::from_value(observed["exit_code"].clone())?,
        tests: serde_json::from_value(observed["tests"].clone())?,
        stdout: retain("stdout")?,
        stderr: retain("stderr")?,
        cessation: serde_json::from_value(observed["cessation"].clone())?,
        cases: serde_json::from_value(observed["cases"].clone())?,
        process: Some(retain("process")?),
    });
    let record = store.publish(RecordContent {
        schema: RECORD_SCHEMA.into(),
        id,
        predecessor: None,
        category: Category::Observed,
        subject: subject.into(),
        target: Some(s(&target["id"]).into()),
        inputs: captured,
        evidence: vec![],
        limits,
        payload,
    })?;
    Ok((record, evidence))
}
