//! Append-only, producer-owned process quiescence checks. These never turn an
//! unsuccessful observation into passing test evidence.
use super::{
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{util, Result};
use serde::Deserialize;
use serde_json::Value;

pub(crate) fn unresolved(store: &Store) -> Result<Vec<RecordReference>> {
    let records = store.records()?;
    Ok(records
        .iter()
        .filter_map(|record| {
            let RecordData::TestObservation(data) = &record.content.payload else {
                return None;
            };
            let reference = record.reference();
            (data.cessation == Cessation::Unknown
                && !records.iter().any(|r| {
                    matches!(&r.content.payload, RecordData::ProcessRecovery(d)
                if d.quiescent && d.observation == reference)
                }))
            .then_some(reference)
        })
        .collect())
}

pub(crate) fn require_unfenced(store: &Store) -> Result<()> {
    store::require(unresolved(store)?.is_empty(),
        "A command has uncertain cessation. Preserve its evidence and use advanced core recover with the exact observation reference; incomplete identity inventories cannot be automatically recovered")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    observation: RecordReference,
    contributor: Contributor,
    reason: String,
    expected_store_revision: Option<String>,
    restart_attestation: Option<RestartAttestation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestartAttestation {
    same_host: bool,
    full_os_restart: bool,
}

fn accumulated_process(
    store: &Store,
    reference: &RecordReference,
    original: &BodyReference,
) -> Result<(Value, Vec<RecordReference>)> {
    let mut saved: Value = serde_json::from_slice(&store.body(original)?)?;
    let tree = &mut saved["process"]["descendants"];
    if !tree.is_object() || !tree["identities"].is_array() || !tree["issues"].is_array() {
        let previous = tree.clone();
        *tree = serde_json::json!({"schema":"intent-observed-descendants/1", "observed":false,"incomplete":true,
            "issues":["missing_or_legacy_descendant_inventory"],"identities":[],"evidence":[],"samples":0});
        if previous["identities"].is_array() {
            tree["identities"] = previous["identities"].clone();
        }
        if previous["issues"].is_array() {
            tree["issues"]
                .as_array_mut()
                .unwrap()
                .extend(crate::util::a(&previous["issues"]).iter().cloned());
        }
    }
    let mut prior_checks = Vec::new();
    // Every check is a uniquely retained record. Keep facts and uncertainty
    // discovered after the original sample, including escaped descendants.
    for record in store.records()? {
        let RecordData::ProcessRecovery(check) = &record.content.payload else {
            continue;
        };
        if check.observation != *reference {
            continue;
        }
        prior_checks.push(record.reference());
        let checked: Value = serde_json::from_slice(&store.body(&check.process)?)?;
        let previous = &checked["process"]["descendants"];
        if previous.is_null() {
            continue;
        }
        let tree = &mut saved["process"]["descendants"];
        store::require(
            tree.is_object() && previous.is_object(),
            "Invalid retained descendant inventory",
        )?;
        let identities = tree["identities"]
            .as_array_mut()
            .ok_or_else(|| store::invalid("Missing original descendant identities"))?;
        for entry in crate::util::a(&previous["identities"]) {
            if !identities
                .iter()
                .any(|v| v["pid"] == entry["pid"] && v["birth"] == entry["birth"])
            {
                identities.push(entry.clone());
            }
        }
        if previous["incomplete"] != false
            || previous["observed"] != true
            || crate::util::a(&tree["identities"]).len() > 512
        {
            tree["incomplete"] = Value::Bool(true);
        }
        let issues = tree["issues"]
            .as_array_mut()
            .ok_or_else(|| store::invalid("Missing original inventory issues"))?;
        for issue in crate::util::a(&previous["issues"]) {
            if !issues.contains(issue) {
                issues.push(issue.clone());
            }
        }
    }
    Ok((saved, prior_checks))
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::nonempty(&request.contributor.id, "Contributor")?;
    store::nonempty(&request.reason, "Recovery reason")?;
    let original = store.record(&request.observation)?;
    let RecordData::TestObservation(data) = &original.content.payload else {
        return Err(store::invalid(
            "Recovery requires an exact test observation",
        ));
    };
    store::require(
        data.cessation == Cessation::Unknown,
        "Observation already has proven cessation",
    )?;
    let process = data.process.as_ref().ok_or_else(|| {
        store::invalid("Observation has no retained process inventory; cannot recover")
    })?;
    let (saved, prior_checks) = accumulated_process(store, &request.observation, process)?;
    let mut checked = if let Some(attestation) = request.restart_attestation {
        store::require(
            request.contributor.kind == ContributorKind::Human,
            "Host restart recovery requires an explicit human attestation",
        )?;
        store::require(
            attestation.same_host && attestation.full_os_restart,
            "Attest that this is the original host and a full OS restart occurred",
        )?;
        crate::codex_host::recover_after_host_restart(&saved, &data.ended_at)?
    } else {
        crate::codex_host::recover_command_process(&saved)?
    };
    checked["prior_checks"] = serde_json::to_value(&prior_checks)?;
    let evidence = std::iter::once(request.observation.clone())
        .chain(prior_checks)
        .collect();
    let quiescent = checked["quiescent"] == true;
    let body = store.put_body(&store::canonical(&checked)?, "application/json")?;
    let record = store.publish(RecordContent {
        schema: RECORD_SCHEMA.into(), id: format!("process.recovery:{}", util::unique_id()),
        predecessor: None, category: Category::Observed,
        subject: original.content.subject.clone(), target: original.content.target.clone(),
        inputs: vec![], evidence,
        limits: vec![if checked["method"] == "host_restart" {
            "Observed OS boot boundary with supplied human same-host/full-restart attestation. Assumes truthful local timestamps and attestation; contributor is not authenticated. Original test evidence and missing inventory remain unchanged.".into()
        } else {
            "Read-only process check; original test result and cessation remain unchanged. Missing or incomplete identities stay fenced.".into()
        }],
        payload: RecordData::ProcessRecovery(ProcessRecoveryData {
            observation: request.observation, checked_at: util::timestamp(),
            contributor: request.contributor, reason: request.reason, quiescent, process: body,
        }),
    })?;
    let mut result = store.response(record)?;
    result["recovered"] = Value::Bool(quiescent);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn append_only_recovery_discharge_is_exact_and_not_authored() {
        let root = std::env::temp_dir().join(format!("intent-recovery-{}", util::unique_id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("records");
        let store = Store::initialize(&path, &root, None).unwrap();
        let (mut child, mut controller, saved) = crate::codex_host::recovery_test_fixture();
        let body = store
            .put_body(&store::canonical(&saved).unwrap(), "application/json")
            .unwrap();
        let empty = store.put_body(b"", "application/octet-stream").unwrap();
        let original = store
            .publish(RecordContent {
                schema: RECORD_SCHEMA.into(),
                id: "uncertain".into(),
                predecessor: None,
                category: Category::Observed,
                subject: "example".into(),
                target: None,
                inputs: vec![],
                evidence: vec![],
                limits: vec![],
                payload: RecordData::TestObservation(ObservationData {
                    argv: vec!["/bin/sleep".into()],
                    cwd: root.display().to_string(),
                    timeout_ms: 100,
                    adapter: Adapter::ExitStatus,
                    started_at: util::timestamp(),
                    ended_at: util::timestamp(),
                    outcome: RunOutcome::Failed,
                    exit_code: Some(1),
                    tests: None,
                    stdout: empty.clone(),
                    stderr: empty,
                    cessation: Cessation::Unknown,
                    cases: vec![],
                    process: Some(body),
                }),
            })
            .unwrap();
        let store = Store::load(&path).unwrap();
        assert!(require_unfenced(&store).is_err());
        let request = json!({"observation":original.reference(),"contributor":{"id":"reviewer","kind":"agent"},"reason":"independent process check"});
        let mut wrong = request.clone();
        wrong["observation"]["revision"] = json!("0".repeat(64));
        assert!(execute(&store, &wrong).is_err());
        let mut attested = request.clone();
        attested["restart_attestation"] = json!({"same_host":true,"full_os_restart":true});
        assert!(
            execute(&store, &attested).is_err(),
            "Agent cannot supply a human restart attestation"
        );
        attested["contributor"]["kind"] = json!("human");
        attested["restart_attestation"]["same_host"] = json!(false);
        assert!(
            execute(&store, &attested).is_err(),
            "Unconfirmed host must stay fenced"
        );
        attested["restart_attestation"]["same_host"] = json!(true);
        assert_eq!(
            execute(&store, &attested).unwrap()["recovered"],
            false,
            "The current boot preceded this actual observation"
        );
        let store = Store::load(&path).unwrap();
        assert!(super::super::record::execute(
            &store,
            &json!({"id":"forged","kind":"process_recovery","subject":"example","data":{}})
        )
        .is_err());
        // Simulate an earlier producer check discovering a descendant after
        // the original sample. The independently owned real process is outside
        // the original command group, so only the retained identity fences it.
        let (mut escaped, mut extra_controller, escaped_sample) =
            crate::codex_host::recovery_test_fixture();
        let mut discovered = saved.clone();
        discovered["process"]["descendants"]["identities"]
            .as_array_mut()
            .unwrap()
            .push(json!({"pid":escaped.id(),"birth":escaped_sample["process"]["birth"]}));
        let checked = crate::codex_host::recover_command_process(&discovered).unwrap();
        assert_eq!(checked["quiescent"], false);
        let process = store
            .put_body(&store::canonical(&checked).unwrap(), "application/json")
            .unwrap();
        store
            .publish(RecordContent {
                schema: RECORD_SCHEMA.into(),
                id: "synthetic-prior-process-check".into(),
                predecessor: None,
                category: Category::Observed,
                subject: original.content.subject.clone(),
                target: None,
                inputs: vec![],
                evidence: vec![original.reference()],
                limits: vec!["Synthetic discovery fixture with real OS identity".into()],
                payload: RecordData::ProcessRecovery(ProcessRecoveryData {
                    observation: original.reference(),
                    checked_at: util::timestamp(),
                    contributor: Contributor {
                        id: "fixture-producer".into(),
                        kind: ContributorKind::Agent,
                    },
                    reason: "Synthetic late-descendant retention".into(),
                    quiescent: false,
                    process,
                }),
            })
            .unwrap();
        let store = Store::load(&path).unwrap();
        assert_eq!(execute(&store, &request).unwrap()["recovered"], false);
        let store = Store::load(&path).unwrap();
        assert!(require_unfenced(&store).is_err());
        child.kill().unwrap();
        child.wait().unwrap();
        controller.kill().unwrap();
        controller.wait().unwrap();
        assert_eq!(
            execute(&store, &request).unwrap()["recovered"],
            false,
            "Previously retained escaped descendant stays live after original group stops"
        );
        escaped.kill().unwrap();
        escaped.wait().unwrap();
        extra_controller.kill().unwrap();
        extra_controller.wait().unwrap();
        let store = Store::load(&path).unwrap();
        let result = execute(&store, &request).unwrap();
        assert_eq!(result["recovered"], true);
        let store = Store::load(&path).unwrap();
        assert!(require_unfenced(&store).is_ok());
        let retained = store.record(&original.reference()).unwrap();
        assert_eq!(
            serde_json::to_value(&retained).unwrap(),
            serde_json::to_value(&original).unwrap()
        );
        let mut other = original.content.clone();
        other.id = "second-uncertain".into();
        store.publish(other).unwrap();
        assert_eq!(unresolved(&Store::load(&path).unwrap()).unwrap().len(), 1);
        // Synthetic legacy evidence has no process births; only an explicitly
        // attested later OS boot can discharge its own fence.
        let store = Store::load(&path).unwrap();
        let mut legacy = original.content.clone();
        legacy.id = "legacy-synthetic".into();
        let mut missing = saved.clone();
        missing["process"]["birth"] = Value::Null;
        missing["process"]["supervisor_birth"] = Value::Null;
        missing["process"]["descendants"] = Value::Null;
        if let RecordData::TestObservation(data) = &mut legacy.payload {
            data.ended_at = "2000-01-01T00:00:00.000000+00:00".into();
            data.process = Some(
                store
                    .put_body(&store::canonical(&missing).unwrap(), "application/json")
                    .unwrap(),
            );
        }
        let legacy = store.publish(legacy).unwrap();
        let store = Store::load(&path).unwrap();
        let ordinary = json!({"observation":legacy.reference(),"contributor":{"id":"fixture-observer","kind":"agent"},"reason":"Check legacy missing inventory before any attestation"});
        assert_eq!(execute(&store, &ordinary).unwrap()["recovered"], false);
        let store = Store::load(&path).unwrap();
        let request = json!({"observation":legacy.reference(),"contributor":{"id":"synthetic-operator","kind":"human"},"reason":"Synthetic legacy record predating real current boot","restart_attestation":{"same_host":true,"full_os_restart":true}});
        assert_eq!(execute(&store, &request).unwrap()["recovered"], true);
        let store = Store::load(&path).unwrap();
        assert_eq!(
            unresolved(&store).unwrap().len(),
            1,
            "Restart recovery cannot discharge another fence"
        );
        assert_eq!(
            serde_json::to_value(store.record(&legacy.reference()).unwrap()).unwrap(),
            serde_json::to_value(legacy).unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
