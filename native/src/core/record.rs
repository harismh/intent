use super::{
    authority, inputs,
    store::{self, Store, RECORD_SCHEMA},
    types::*,
};
use crate::Result;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    kind: String,
    subject: String,
    target: Option<String>,
    #[serde(default)]
    inputs: Vec<InputSelection>,
    #[serde(default)]
    evidence: Vec<RecordSelection>,
    #[serde(default)]
    limits: Vec<String>,
    data: Value,
    expected_revision: Option<String>,
    expected_store_revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequirementInput {
    summary: String,
    references: Vec<RecordSelection>,
    #[serde(default)]
    relationships: Vec<IntentRelationship>,
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::nonempty(&request.id, "Record id")?;
    crate::review::native_id_available(store, &request.id, &request.kind)?;
    store::nonempty(&request.subject, "Subject")?;
    let payload = match request.kind.as_str() {
        "requirement" => {
            let data: RequirementInput = serde_json::from_value(request.data)?;
            RecordData::Requirement(RequirementData {
                summary: data.summary,
                references: store.evidence(&data.references)?,
                relationships: data.relationships,
            })
        }
        "question" => RecordData::Question(serde_json::from_value(request.data)?),
        "decision" => RecordData::Decision(serde_json::from_value(request.data)?),
        "test_review" => RecordData::TestReview(serde_json::from_value(request.data)?),
        "implementation_review" => {
            RecordData::ImplementationReview(serde_json::from_value(request.data)?)
        }
        _ => return Err(store::invalid(
            "This kind is not an authored or decided record; observed facts require their producer",
        )),
    };
    let previous = store.head_record(&request.id)?;
    let predecessor = match (&previous, request.expected_revision.as_deref()) {
        (None, None) => None,
        (Some(old), Some(expected)) if old.revision == expected => {
            store::require(
                std::mem::discriminant(&old.content.payload) == std::mem::discriminant(&payload),
                "A successor cannot change record kind",
            )?;
            store::require(
                old.content.subject == request.subject && old.content.target == request.target,
                "A successor cannot change record scope",
            )?;
            Some(old.revision.clone())
        }
        _ => {
            return Err(store::conflict(
                "A successor requires the exact current record revision",
            ))
        }
    };
    let evidence = store.evidence(&request.evidence)?;
    let mut captured = inputs::capture(store, &request.inputs)?;
    let mut limits = request.limits;
    match &payload {
        RecordData::Requirement(data) => {
            store::nonempty(&data.summary, "Requirement summary")?;
            for relation in &data.relationships {
                for subject in std::iter::once(&relation.behavior)
                    .chain(std::iter::once(&relation.outcome))
                    .chain(relation.assumptions.iter())
                {
                    captured.push(authority::capture_canonical(
                        &store.context()?,
                        &InputKind::Definition,
                        subject.as_str(),
                    )?);
                }
            }
            for reference in &data.references {
                store.record(reference)?;
            }
        }
        RecordData::Question(data) => store::nonempty(&data.question, "Question")?,
        RecordData::Decision(data) => {
            store::nonempty(&data.question, "Decision question")?;
            store::nonempty(&data.rationale, "Decision rationale")?;
            store::nonempty(&data.supplier.id, "Decision supplier")?;
            let inherited = previous.as_ref().is_some_and(
                |r| matches!(&r.content.payload,RecordData::Decision(d) if d.human_required),
            );
            if data.status == DecisionStatus::Resolved {
                store::nonempty(
                    data.choice.as_deref().unwrap_or(""),
                    "Resolved decision choice",
                )?;
                store::require(
                    !(data.human_required || inherited)
                        || data.supplier.kind == ContributorKind::Human,
                    "This decision requires an explicit human supplier",
                )?;
            }
            store::require(
                !inherited || data.human_required,
                "A successor cannot remove the human decision requirement",
            )?;
        }
        RecordData::TestReview(data) => {
            store::nonempty(&data.author.id, "Test author")?;
            store::nonempty(&data.reviewer.id, "Test reviewer")?;
            store::nonempty(&data.summary, "Review summary")?;
            store::require(
                data.author.id != data.reviewer.id,
                "Test review requires independent asserted identities",
            )?;
            let expected = std::collections::BTreeSet::from([
                "expectations",
                "coverage",
                "observation",
                "judgment",
            ]);
            let actual: std::collections::BTreeSet<_> =
                data.criteria.iter().map(|c| c.name.as_str()).collect();
            store::require(
                actual == expected && data.criteria.len() == 4,
                "Test review requires exactly four named criteria",
            )?;
            for criterion in &data.criteria {
                store::nonempty(&criterion.evidence, "Criterion evidence")?;
                store::require(
                    ["pass", "fail"].contains(&criterion.result.as_str()),
                    "Unknown criterion result",
                )?;
            }
            if data.verdict == Verdict::Approved {
                store::require(
                    data.criteria.iter().all(|c| c.result == "pass"),
                    "Approval requires all review criteria to pass",
                )?;
            }
            let baseline = data.baseline.as_str();
            store::nonempty(baseline, "Canonical test baseline id")?;
            let context = store.context()?;
            match authority::review_inputs(&context,baseline) {
                Ok(inputs)=>{
                    crate::review::validate_native_author(&context.root, baseline, &data.author)?;
                    captured.extend(inputs);
                },
                Err(_)=>limits.push("Ad hoc review: no complete current canonical test baseline; this judgment cannot satisfy project governance".into()),
            }
        }
        RecordData::ImplementationReview(data) => {
            store::nonempty(&data.reviewer.id, "Implementation reviewer")?;
            store::nonempty(&data.summary, "Review summary")?;
            for finding in &data.resolved_findings {
                let found = store
                    .head_record(finding)?
                    .ok_or_else(|| store::invalid("Resolution review names an unknown finding"))?;
                store::require(
                    matches!(found.content.payload, RecordData::Finding(_)),
                    "Resolution review references a non-finding",
                )?;
                store::require(
                    found.content.subject == request.subject
                        && found.content.target == request.target,
                    "Resolution review must cover the exact finding scope",
                )?;
            }
        }
        _ => unreachable!(),
    }
    captured.extend(authority::mandatory_inputs(
        &store.context()?,
        &request.subject,
        request.target.as_deref(),
        &request.kind,
    )?);
    let content = RecordContent {
        schema: RECORD_SCHEMA.into(),
        id: request.id,
        predecessor,
        category: payload.category(),
        subject: request.subject,
        target: request.target,
        inputs: inputs::normalize(captured)?,
        evidence,
        limits,
        payload,
    };
    store.response(store.publish(content)?)
}
