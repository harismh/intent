//! Read-only workflow projection layered onto the established author status.
//! Choices, reviews, observations and acceptance remain owned by their existing authorities.
use crate::{
    core::{self, store::Store, RecordData},
    Result,
};
use serde_json::{json, Value};
use std::path::Path;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
fn arr(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn push_unique(items: &mut Vec<String>, item: impl Into<String>) {
    let item = item.into();
    if !items.contains(&item) {
        items.push(item);
    }
}

/// Adds a workflow reading to the established author status without changing its fields.
pub(crate) fn augment(
    root: &Path,
    author_status: &mut Value,
    candidate_filter: Option<&str>,
    target_filter: Option<&str>,
) -> Result<()> {
    if !root.join("intent-records/HEAD").is_file() {
        author_status["details"]["workflow"] = json!({
            "activity":"not_configured", "entries":[], "evidence":[], "blockers":["Allium authoring is not configured."],
            "next_action":"Run author setup to discover sources and configure a target when needed."
        });
        return Ok(());
    }

    let details = &author_status["details"];
    let choices = arr(&details["choices"]);
    let reviews = arr(&details["reviews"]);
    let observations = arr(&details["observations"]);
    let accepted = &details["accepted"];
    let (targets, graph) = workspace_context(root)?;
    let authority = Store::load(&root.join("intent-records"))?;
    let records = authority.records()?;
    let mut entries = Vec::new();
    let mut top_evidence = Vec::new();
    let mut top_blockers = Vec::new();

    for choice in choices {
        let candidate_values = arr(&choice["candidates"]);
        for candidate in candidate_values {
            if candidate_filter.is_some_and(|filter| {
                text(&candidate["selector"]) != filter && text(&candidate["name"]) != filter
            }) {
                continue;
            }
            let selected = !choice["selected"].is_null()
                && choice["selected"]["selector"] == candidate["selector"];
            let scoped_targets: Vec<String> = targets
                .iter()
                .filter(|target| target_filter.is_none_or(|filter| filter == target.as_str()))
                .cloned()
                .collect();
            if target_filter.is_some() && scoped_targets.is_empty() {
                continue;
            }
            let mut candidate_targets: Vec<Option<String>> =
                scoped_targets.into_iter().map(Some).collect();
            if candidate_targets.is_empty() {
                candidate_targets.push(None);
            }
            for target in candidate_targets {
                let target_matches = |value: &Value| value["target"].as_str() == target.as_deref();
                let candidate_id = graph["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|node| {
                        format!(
                            "{}#{}",
                            text(&node["source"]["file"]),
                            text(&node["source"]["selector"])
                        ) == text(&candidate["selector"])
                    })
                    .and_then(|node| node["id"].as_str())
                    .unwrap_or("");
                let review = reviews.iter().find(|item| {
                    item["candidate"]["selector"] == candidate["selector"] && target_matches(item)
                });
                let observation = observations.iter().rev().find(|item| {
                    item["candidate"]["selector"] == candidate["selector"] && target_matches(item)
                });
                let mut evidence = Vec::new();
                let mut blockers = Vec::new();
                if !selected {
                    push_unique(
                        &mut blockers,
                        "Candidate is an unselected alternative; no choice is inferred.",
                    );
                }
                if target.is_none() {
                    push_unique(&mut blockers, "No implementation target is configured.");
                }
                let review_state = review.map(|r| text(&r["state"])).unwrap_or("missing");
                if review_state != "approved" {
                    push_unique(
                        &mut blockers,
                        format!("Implementation review is {review_state}."),
                    );
                }
                if let Some(r) = review {
                    let review_record = records.iter().rev().find(|record| {
                        record.content.subject == candidate_id
                            && record.content.target.as_deref() == target.as_deref()
                            && matches!(record.content.payload, RecordData::TestReview(_))
                    });
                    evidence.push(json!({"kind":"review","state":r["state"],
                        "record":review_record.map(|record| record.reference()),
                        "current":r["state"] != "stale"}));
                }
                let observation_state = observation
                    .map(|o| text(&o["outcome"]))
                    .unwrap_or("missing");
                let observation_current =
                    observation.is_some_and(|o| o["currentness"] == "current");
                if !observation_current {
                    push_unique(
                        &mut blockers,
                        if observation.is_some() {
                            "Latest test observation is stale."
                        } else {
                            "No test observation is recorded."
                        },
                    );
                } else if observation_state != "passed" {
                    push_unique(
                        &mut blockers,
                        format!("Current test observation is {observation_state}."),
                    );
                }
                if let Some(o) = observation {
                    evidence.push(json!({"kind":"observation","outcome":o["outcome"],"record":o["record"],"current":observation_current}));
                }

                let phase_record = records
                    .iter()
                    .rev()
                    .find(|record| {
                        record.content.subject == candidate_id
                            && record.content.target.as_deref() == target.as_deref()
                            && matches!(record.content.payload, RecordData::PhaseResult(_))
                    })
                    .or_else(|| {
                        records.iter().rev().find(|record| {
                            record.content.subject == candidate_id
                                && record.content.target.is_none()
                                && matches!(record.content.payload, RecordData::PhaseResult(_))
                        })
                    });
                let phase = if let Some(record) = phase_record {
                    let RecordData::PhaseResult(data) = &record.content.payload else {
                        unreachable!()
                    };
                    let current = core::inputs_current(root, &record.content.inputs)?.is_empty();
                    evidence.push(json!({"kind":"phase","phase":data.phase.name(),"record":record.reference(),"current":current}));
                    if !current {
                        push_unique(
                            &mut blockers,
                            format!("{} phase evidence is stale.", data.phase.name()),
                        );
                    }
                    json!({"name":data.phase.name(),"mode":data.mode,"run_id":data.run_id,"current":current,"tick":data.tick})
                } else {
                    json!({"name":null,"mode":null,"run_id":null,"current":null,"tick":null})
                };
                let accepted_candidate = accepted["state"] == "accepted"
                    && arr(&accepted["selections"])
                        .iter()
                        .any(|s| s["candidate"]["selector"] == candidate["selector"]);
                let phase_current = phase["current"].as_bool().unwrap_or(true);
                let implementation_ready =
                    selected && target.is_some() && review_state == "approved" && phase_current;
                let adoption_ready =
                    implementation_ready && observation_current && observation_state == "passed";
                let implementation_gate = if implementation_ready {
                    "permitted"
                } else {
                    "blocked"
                };
                let adoption_gate = if accepted_candidate {
                    "accepted"
                } else {
                    "not_accepted"
                };
                let next_action = if !selected {
                    "Choose this candidate only if it reflects the intended interpretation."
                } else if target.is_none() {
                    "Configure an implementation target with author setup."
                } else if review_state != "approved" {
                    "Prepare or independently review current tests for this candidate and target."
                } else if !observation_current || observation_state != "passed" {
                    "Run the current reviewed tests and inspect their retained observation."
                } else if !accepted_candidate {
                    "Review the current evidence, commit the candidate, then explicitly accept it if ready."
                } else {
                    "Inspect the accepted source and its retained evidence."
                };
                for item in &evidence {
                    top_evidence.push(item.clone());
                }
                for item in &blockers {
                    push_unique(&mut top_blockers, item.clone());
                }
                let entry_activity = if !selected {
                    "alternative"
                } else if target.is_none() {
                    "needs_target"
                } else if adoption_ready {
                    "evidence_ready"
                } else if implementation_ready {
                    "awaiting_observation"
                } else {
                    "in_progress"
                };
                entries.push(json!({
                    "activity":entry_activity,
                    "candidate":{"id":candidate_id,"selector":candidate["selector"],"name":candidate["name"]},
                    "target":target,"selected":selected,"phase":phase,
                    "gates":{"implementation":implementation_gate,"adoption":adoption_gate},
                    "evidence":evidence,"blockers":blockers,"next_action":next_action
                }));
            }
        }
    }
    let selected_entries: Vec<_> = entries.iter().filter(|e| e["selected"] == true).collect();
    let activity = if entries.is_empty() {
        "no_candidates"
    } else if selected_entries.is_empty() {
        "needs_choice"
    } else if selected_entries
        .iter()
        .any(|e| e["activity"] == "evidence_ready")
    {
        "evidence_ready"
    } else if selected_entries
        .iter()
        .any(|e| e["activity"] == "awaiting_observation")
    {
        "awaiting_observation"
    } else {
        "in_progress"
    };
    let next_action = entries
        .iter()
        .find(|e| e["selected"] == true)
        .and_then(|e| e["next_action"].as_str())
        .or_else(|| entries.first().and_then(|e| e["next_action"].as_str()))
        .unwrap_or("Relate authored intent and candidate contracts with author alternatives.");
    author_status["details"]["workflow"] = json!({
        "activity":activity,"entries":entries,"evidence":top_evidence,"blockers":top_blockers,"next_action":next_action
    });
    Ok(())
}

fn workspace_context(root: &Path) -> Result<(Vec<String>, Value)> {
    // Reuse configured targets and canonical linked source identities; never infer targets.
    let (_, _, graph, targets) = crate::workspace::load(root, None, None, None)?;
    let targets = arr(&targets)
        .iter()
        .filter_map(|target| target["id"].as_str().map(str::to_owned))
        .collect();
    Ok((targets, graph))
}
