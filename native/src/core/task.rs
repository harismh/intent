use super::{
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{work_execution, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    id: String,
    purpose: TaskPurpose,
    subject: String,
    target: Option<String>,
    requirements: Vec<RecordSelection>,
    findings: Vec<RecordSelection>,
    dependencies: Vec<RecordSelection>,
    work_id: Option<String>,
    expected_store_revision: Option<String>,
}

fn task(record: &Record) -> Result<&TaskData> {
    if let RecordData::Task(data) = &record.content.payload {
        Ok(data)
    } else {
        Err(store::invalid("Reference is not a task"))
    }
}

fn no_cycle(
    store: &Store,
    id: &str,
    references: &[RecordReference],
    seen: &mut BTreeSet<String>,
) -> Result<()> {
    for reference in references {
        store::require(reference.id != id, "Task dependency cycle")?;
        if !seen.insert(reference.id.clone()) {
            continue;
        }
        let record = store.record(reference)?;
        no_cycle(store, id, &task(&record)?.dependencies, seen)?;
    }
    Ok(())
}

pub(crate) fn create(store: &Store, value: &Value) -> Result<Value> {
    let request: Create = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::require(
        store.head_record(&request.id)?.is_none(),
        "Task identity already exists",
    )?;
    store::nonempty(&request.subject, "Task subject")?;
    let requirements = store.evidence(&request.requirements)?;
    for reference in &requirements {
        store::require(
            matches!(
                store.record(reference)?.content.payload,
                RecordData::Requirement(_)
            ),
            "Task requirement reference has the wrong kind",
        )?;
    }
    let findings = store.evidence(&request.findings)?;
    for reference in &findings {
        store::require(
            matches!(
                store.record(reference)?.content.payload,
                RecordData::Finding(_)
            ),
            "Task finding reference has the wrong kind",
        )?;
    }
    let dependencies = store.evidence(&request.dependencies)?;
    no_cycle(store, &request.id, &dependencies, &mut BTreeSet::new())?;
    let work_definition = if request.purpose == TaskPurpose::Delivery {
        let id = request.work_id.as_deref().ok_or_else(|| {
            store::invalid("Delivery requires its retained immutable work definition")
        })?;
        let authority = work_execution::Authority::open(&store.context()?.root)?;
        let work = work_execution::Store::load(&authority)?.work(id)?;
        store::require(
            crate::util::a(&work["definition"]["focus"])
                .iter()
                .any(|s| s.as_str() == Some(&request.subject))
                && request.target.as_ref().is_some_and(|target| {
                    crate::util::a(&work["definition"]["targets"])
                        .iter()
                        .any(|s| s.as_str() == Some(target))
                }),
            "Delivery task must name a subject and target in its exact retained work definition",
        )?;
        Some(store.put_body(&store::canonical(&work["definition"])?, "application/json")?)
    } else {
        store::require(
            request.work_id.is_none(),
            "Only delivery tasks bind execution work authority",
        )?;
        None
    };
    let data = TaskData {
        purpose: request.purpose,
        status: TaskStatus::Open,
        requirements,
        findings,
        dependencies,
        work_id: request.work_id,
        work_definition,
        completion: None,
        cancellation_reason: None,
    };
    store.response(store.publish(RecordContent {
        schema: RECORD_SCHEMA.into(),
        id: request.id,
        predecessor: None,
        category: Category::Authored,
        subject: request.subject,
        target: request.target,
        inputs: vec![],
        evidence: vec![],
        limits: vec![],
        payload: RecordData::Task(data),
    })?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Complete {
    id: String,
    expected_revision: String,
    deliverable: RecordSelection,
    limits: Vec<String>,
    expected_store_revision: Option<String>,
}

pub(crate) fn complete(store: &Store, value: &Value) -> Result<Value> {
    let request: Complete = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    let record = store
        .head_record(&request.id)?
        .ok_or_else(|| store::invalid("Unknown task"))?;
    store::require(
        record.revision == request.expected_revision,
        "Task completion requires its exact current revision",
    )?;
    let mut data = task(&record)?.clone();
    store::require(
        data.status == TaskStatus::Open,
        "Only an open task can complete",
    )?;
    for dependency in &data.dependencies {
        let current = store
            .head_record(&dependency.id)?
            .ok_or_else(|| store::invalid("Task dependency is missing"))?;
        store::require(
            task(&current)?.status == TaskStatus::Completed,
            "Task dependency remains incomplete",
        )?;
    }
    if data.purpose == TaskPurpose::Delivery {
        let work_id = data
            .work_id
            .as_deref()
            .ok_or_else(|| store::invalid("Delivery has no work authority"))?;
        let authority = work_execution::Authority::open(&store.context()?.root)?;
        let work = work_execution::Store::load(&authority)?.work(work_id)?;
        let expected = data
            .work_definition
            .as_ref()
            .ok_or_else(|| store::invalid("Delivery has no retained definition"))?;
        store::require(
            store.body(expected)? == store::canonical(&work["definition"])?,
            "Delivery work definition differs from its retained immutable authority",
        )?;
        let selected = match &request.deliverable {
            RecordSelection::Id(id) => id,
            RecordSelection::Exact(reference) => &reference.id,
        };
        let basis = selected.strip_prefix("accepted:").ok_or_else(|| {
            store::invalid("Delivery requires an exact accepted:<basis-id> reference")
        })?;
        let accepted = work_execution::completion(&authority, &work, basis)?;
        let authority = store.put_body(&store::canonical(&accepted)?, "application/json")?;
        if let RecordSelection::Exact(reference) = &request.deliverable {
            store::require(
                reference.revision == authority.digest,
                "Accepted delivery reference digest differs from independent authority",
            )?;
        }
        data.status = TaskStatus::Completed;
        data.completion = Some(TaskCompletion {
            kind: CompletionKind::Adoption,
            deliverable: RecordReference {
                id: selected.clone(),
                revision: authority.digest.clone(),
            },
            limits: request.limits.clone(),
            authority: Some(authority),
        });
        return store.response(store.publish(RecordContent {
            predecessor: Some(record.revision.clone()),
            limits: request.limits,
            payload: RecordData::Task(data),
            ..record.content
        })?);
    }
    let deliverable = store.resolve(&request.deliverable)?;
    store::require(
        deliverable.pair() == record.pair(),
        "Deliverable does not match the task's exact scope",
    )?;
    let kind = match (&data.purpose, &deliverable.content.payload) {
        (TaskPurpose::Review, RecordData::TestReview(_) | RecordData::ImplementationReview(_)) => {
            CompletionKind::ReviewVerdict
        }
        (TaskPurpose::Elicitation, RecordData::Decision(_)) => CompletionKind::Decision,
        (TaskPurpose::Elicitation, RecordData::Question(_)) => CompletionKind::Question,
        (TaskPurpose::Experiment, RecordData::TestObservation(_)) => {
            store::require(
                !request.limits.is_empty(),
                "An experiment completion retains explicit limits",
            )?;
            CompletionKind::Observation
        }
        _ => {
            return Err(store::invalid(
                "Deliverable kind does not complete this task purpose",
            ))
        }
    };
    let reference = deliverable.reference();
    data.status = TaskStatus::Completed;
    data.completion = Some(TaskCompletion {
        kind,
        deliverable: reference.clone(),
        limits: request.limits.clone(),
        authority: None,
    });
    let mut evidence = record.content.evidence.clone();
    evidence.push(reference);
    store.response(store.publish(RecordContent {
        predecessor: Some(record.revision.clone()),
        evidence,
        limits: request.limits,
        payload: RecordData::Task(data),
        ..record.content
    })?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cancel {
    id: String,
    expected_revision: String,
    reason: String,
    expected_store_revision: Option<String>,
}

pub(crate) fn cancel(store: &Store, value: &Value) -> Result<Value> {
    let request: Cancel = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::nonempty(&request.reason, "Cancellation reason")?;
    let record = store
        .head_record(&request.id)?
        .ok_or_else(|| store::invalid("Unknown task"))?;
    store::require(
        record.revision == request.expected_revision,
        "Task cancellation requires its exact current revision",
    )?;
    let mut data = task(&record)?.clone();
    store::require(
        data.status == TaskStatus::Open,
        "Only an open task can be cancelled",
    )?;
    data.status = TaskStatus::Cancelled;
    data.cancellation_reason = Some(request.reason);
    store.response(store.publish(RecordContent {
        predecessor: Some(record.revision.clone()),
        payload: RecordData::Task(data),
        ..record.content
    })?)
}
