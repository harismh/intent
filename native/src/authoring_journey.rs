//! Read-only workflow projection layered onto the established intent status.
//! Choices, reviews, observations and acceptance remain owned by their existing authorities.
use crate::{
    core::{self, store::Store, RecordData},
    workspace, Result,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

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

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn entry_command(root_arg: &str, entry: &Value) -> Option<String> {
    if entry["selected"] != true
        || entry["target"].is_null()
        || entry["gates"]["implementation"] != "permitted"
    {
        return None;
    }
    let candidate = text(&entry["candidate"]["selector"]);
    let target = text(&entry["target"]);
    if candidate.is_empty() || target.is_empty() {
        return None;
    }
    // Passing evidence is already sufficient for the next assessment; failed evidence
    // needs diagnosis and repair before another execution command can be recommended.
    if entry["evidence"].as_array().is_some_and(|evidence| {
        evidence.iter().any(|item| {
            item["kind"] == "observation"
                && item["current"] == true
                && ["failed", "passed"].contains(&text(&item["outcome"]))
        })
    }) {
        return None;
    }
    if !entry["evidence"].as_array().is_some_and(|evidence| {
        evidence.iter().any(|item| {
            item["kind"] == "review" && item["state"] == "approved" && item["current"] == true
        })
    }) {
        return None;
    }
    if entry["phase"]["name"] != "implementation" || entry["phase"]["current"] != true {
        let goal = format!("Implement {}", text(&entry["candidate"]["name"]));
        Some(format!(
            "intent prepare{root_arg} --goal {} --phase implementation --focus {} --target {}",
            shell_quote(&goal),
            shell_quote(candidate),
            shell_quote(target)
        ))
    } else if entry["gates"]["implementation"] == "permitted"
        && entry["activity"] == "awaiting_observation"
    {
        Some(format!(
            "intent run{root_arg} --candidate {} --target {}",
            shell_quote(candidate),
            shell_quote(target)
        ))
    } else {
        None
    }
}

/// Adds a workflow reading to the established intent status without changing its fields.
pub(crate) fn augment(
    root: &Path,
    author_status: &mut Value,
    candidate_filter: Option<&str>,
    target_filter: Option<&str>,
) -> Result<()> {
    let root_arg = if workspace::default_root(Path::new("."))? == root {
        String::new()
    } else {
        format!(" --root {}", shell_quote(&root.display().to_string()))
    };
    if !root.join("intent-records/HEAD").is_file() {
        let discovery = workspace::discover(root, None, None)?;
        let source_files = if discovery["project"].is_string() {
            arr(&discovery["entry_files"])
        } else {
            arr(&discovery["project_draft"]["files"])
        };
        let ambiguity =
            arr(&discovery["warnings"])
                .iter()
                .find_map(|warning| match text(&warning["code"]) {
                    "project-selection-required" => Some("project"),
                    "target-selection-required" => Some("manifest"),
                    _ => None,
                });
        let starter_source = root.join("specs/main.allium");
        let starter_only = source_files.len() == 1
            && starter_source.is_file()
            && std::fs::read_to_string(&starter_source)?.trim()
                == "-- allium: 3\n\nopen question \"Which domain behavior should this workspace specify?\"";
        let can_setup = !source_files.is_empty() && ambiguity.is_none() && !starter_only;
        let command = can_setup.then(|| format!("intent setup{root_arg}"));
        let next_action = if starter_only {
            "Start in specs/main.allium: replace the starter question with one concrete behavior, then run intent setup."
        } else if ambiguity == Some("project") {
            "Choose the intended project with intent setup --project PATH."
        } else if ambiguity == Some("manifest") {
            "Choose the intended target manifest with intent setup --manifest PATH."
        } else if can_setup {
            "Run intent setup to configure the discovered Allium sources."
        } else {
            "Author an Allium source, then run intent setup --spec PATH."
        };
        author_status["details"]["workflow"] = json!({
            "activity":"not_configured", "entries":[], "evidence":[], "raw_observations":[],
            "blockers":["Allium authoring is not configured."],
            "next_action":next_action,
            "next_command":command
        });
        author_status["details"]["next_command"] = json!(command);
        author_status["details"]["next_actions"] = json!([next_action]);
        author_status["next_action"] = json!(next_action);
        author_status["state"] = json!(if starter_only {
            "needs-behavior"
        } else if !source_files.is_empty() {
            "needs-setup"
        } else {
            "needs-source"
        });
        author_status["summary"] = json!(if starter_only {
            "The starter workspace has no authored behavior yet."
        } else if !source_files.is_empty() {
            "Allium sources are discoverable; authoring setup is still needed."
        } else {
            "No ready Allium source is configured for authoring."
        });
        return Ok(());
    }

    let details = &author_status["details"];
    let choices = arr(&details["choices"]);
    let reviews = arr(&details["reviews"]);
    let observations = arr(&details["observations"]);
    let accepted = &details["accepted"];
    let (targets, graph, configured_targets) = workspace_context(root)?;
    let authority = Store::load(&root.join("intent-records"))?;
    let mut sequenced = authority
        .records()?
        .into_iter()
        .map(|record| Ok((authority.publication_sequence(&record.reference())?, record)))
        .collect::<Result<Vec<_>>>()?;
    sequenced.sort_by_key(|(sequence, _)| *sequence);
    let records: Vec<_> = sequenced.into_iter().map(|(_, record)| record).collect();
    let mut entries = Vec::new();
    let mut top_evidence = Vec::new();
    let mut top_blockers = Vec::new();
    let mut visible_candidates = BTreeSet::new();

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
            if !candidate_id.is_empty() {
                visible_candidates.insert(candidate_id.to_owned());
            }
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
                let review = reviews.iter().find(|item| {
                    item["candidate"]["selector"] == candidate["selector"] && target_matches(item)
                });
                // Author status already orders retained observations newest first.
                // Select the current head; an older stale failure must not mask a
                // newer passing observation.
                let observation = observations.iter().find(|item| {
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
                // Present each pinned upstream phase independently. The record body keeps
                // Allium's typed result; this view only projects provenance and a few
                // navigational fields, without reinterpreting its semantic verdict.
                let mut phases = Vec::new();
                let active_run = phase_record.and_then(|record| {
                    if let RecordData::PhaseResult(data) = &record.content.payload {
                        Some(data.run_id.as_str())
                    } else {
                        None
                    }
                });
                for phase_name in ["distill", "tend", "propagate", "weed", "witness"] {
                    let matching = |record: &&core::Record| {
                        record.content.subject == candidate_id
                            && matches!(&record.content.payload,
                                RecordData::PhaseResult(data) if data.phase.name() == phase_name
                                    && active_run == Some(data.run_id.as_str()))
                    };
                    let record = records
                        .iter()
                        .rev()
                        .find(|record| {
                            matching(record)
                                && record.content.target.as_deref() == target.as_deref()
                        })
                        .or_else(|| {
                            records
                                .iter()
                                .rev()
                                .find(|record| matching(record) && record.content.target.is_none())
                        });
                    if let Some(record) = record {
                        let RecordData::PhaseResult(data) = &record.content.payload else {
                            unreachable!()
                        };
                        let native: Value = serde_json::from_slice(&authority.body(&data.result)?)?;
                        let current =
                            core::inputs_current(root, &record.content.inputs)?.is_empty();
                        let item = json!({"kind":"phase","phase":phase_name,"run_id":data.run_id,
                            "tick":data.tick,"target":record.content.target,"record":record.reference(),
                            "current":current,"result":data.result,
                            "summary":native["summary"],"obligations":native["obligations"],
                            "verdict":native["verdict"]});
                        phases.push(item.clone());
                        evidence.push(item);
                    }
                }
                let phase = if let Some(record) = phase_record {
                    let RecordData::PhaseResult(data) = &record.content.payload else {
                        unreachable!()
                    };
                    let current = core::inputs_current(root, &record.content.inputs)?.is_empty();
                    json!({"name":data.phase.name(),"mode":data.mode,"run_id":data.run_id,"current":current,"tick":data.tick})
                } else {
                    json!({"name":null,"mode":null,"run_id":null,"current":null,"tick":null})
                };
                let accepted_candidate = accepted["state"] == "accepted"
                    && arr(&accepted["selections"])
                        .iter()
                        .any(|s| s["candidate"]["selector"] == candidate["selector"]);
                for item in &phases {
                    if item["current"] == false {
                        push_unique(
                            &mut blockers,
                            format!("{} phase evidence is stale.", text(&item["phase"])),
                        );
                    }
                }
                let phase_current = phases.iter().all(|item| item["current"] == true)
                    && phase["current"].as_bool().unwrap_or(true);
                let implementation_check = if let Some(target) = &target {
                    crate::authoring::implementation_gate(
                        root,
                        &graph,
                        &configured_targets,
                        candidate_id,
                        target,
                    )?
                } else {
                    json!({"status":"blocked","diagnostics":[]})
                };
                for diagnostic in arr(&implementation_check["diagnostics"]) {
                    push_unique(&mut blockers, crate::review::diagnostic_text(diagnostic));
                }
                let implementation_ready = implementation_check["status"] == "permitted";
                let support_rows: Vec<_> = arr(&details["assessment"]["rows"])
                    .iter()
                    .filter(|row| {
                        row["reference"]["subject"] == candidate_id
                            && target.as_ref().is_some_and(|id| row["target"] == *id)
                    })
                    .collect();
                let adoption_ready = implementation_ready
                    && observation_current
                    && observation_state == "passed"
                    && !support_rows.is_empty()
                    && support_rows.iter().all(|row| row["passing"] == true);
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
                    "Configure an implementation target with intent setup."
                } else if review_state != "approved" {
                    "Prepare or independently review current tests for this candidate and target."
                } else if !phase_current {
                    "Refresh stale Allium phase evidence for this candidate and target."
                } else if !implementation_ready {
                    "Resolve the listed implementation gate diagnostics, then prepare again."
                } else if observation_current && observation_state == "passed" && accepted_candidate
                {
                    "Inspect the accepted source and its retained evidence."
                } else if observation_current && observation_state == "passed" {
                    "Review the current evidence, commit the candidate, then explicitly accept it if ready."
                } else if observation_current && observation_state == "failed" {
                    "Inspect the failed test output, repair the behavior or execution issue, then reassess."
                } else if phase["name"] != "implementation" || phase["current"] != true {
                    "Prepare the implementation handoff for this selected behavior and target."
                } else if !observation_current || observation_state != "passed" {
                    "Run the current reviewed tests and inspect their retained observation."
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
                let mut entry = json!({
                    "activity":entry_activity,
                    "candidate":{"id":candidate_id,"selector":candidate["selector"],"name":candidate["name"]},
                    "target":target,"selected":selected,"phase":phase,
                    "phases":phases,
                    "gates":{"implementation":implementation_gate,"adoption":adoption_gate},
                    "implementation_check":implementation_check,
                    "evidence":evidence,"blockers":blockers,"next_action":next_action,
                    "next_command":null
                });
                if let Some(command) = entry_command(&root_arg, &entry) {
                    entry["next_command"] = json!(command);
                }
                entries.push(entry);
            }
        }
    }
    let selected_entries: Vec<_> = entries.iter().filter(|e| e["selected"] == true).collect();
    let mut raw_latest = BTreeMap::new();
    for record in &records {
        let RecordData::TestObservation(data) = &record.content.payload else {
            continue;
        };
        if data.adapter != core::Adapter::ExitStatus
            || !visible_candidates.contains(&record.content.subject)
            || target_filter.is_some_and(|target| record.content.target.as_deref() != Some(target))
        {
            continue;
        }
        let value = json!({
            "kind":"raw_command", "subject":record.content.subject,
            "target":record.content.target, "record":record.reference(),
            "outcome":data.outcome, "captured_inputs_current":
                core::inputs_current(root, &record.content.inputs)?.is_empty(),
            "captured_input_count":record.content.inputs.len(),
            "coverage":"unverified"
        });
        let key = (
            record.content.subject.clone(),
            record.content.target.clone(),
        );
        let sequence = authority.publication_sequence(&record.reference())?;
        if raw_latest
            .get(&key)
            .is_none_or(|(previous, _): &(u64, Value)| sequence > *previous)
        {
            raw_latest.insert(key, (sequence, value));
        }
    }
    let raw_observations: Vec<_> = raw_latest.into_values().map(|(_, value)| value).collect();
    let available_sources: Vec<_> = arr(&graph["nodes"]).iter()
        .filter(|n| text(&n["source"]["file"]).ends_with(".allium")
            && ["contract", "rule", "surface", "invariant", "entity", "value-type", "enum"].contains(&text(&n["kind"])))
        .map(|n| json!({"id":n["id"],"name":n["name"],"selector":format!("{}#{}",text(&n["source"]["file"]),text(&n["source"]["selector"]))})).collect();
    let source_diagnostics: Vec<_> =
        if entries.is_empty() && candidate_filter.is_none() && target_filter.is_none() {
            arr(&graph["diagnostics"])
                .iter()
                .filter(|d| d["severity"] != "info")
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
    for diagnostic in &source_diagnostics {
        push_unique(
            &mut top_blockers,
            format!(
                "{}:{} [{}] {}",
                text(&diagnostic["source"]["file"]),
                diagnostic["source"]["line"],
                text(&diagnostic["code"]),
                text(&diagnostic["message"])
            ),
        );
    }
    let activity = if entries.is_empty() && !source_diagnostics.is_empty() {
        "source_blocked"
    } else if entries.is_empty() && !available_sources.is_empty() {
        "needs_choice"
    } else if entries.is_empty() {
        "no_candidates"
    } else if selected_entries.is_empty() {
        "needs_choice"
    } else if selected_entries
        .iter()
        .any(|e| e["activity"] == "needs_target")
    {
        "needs_target"
    } else if selected_entries
        .iter()
        .all(|e| e["activity"] == "evidence_ready")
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
    let no_candidate_action = if !source_diagnostics.is_empty() {
        "Resolve the reported Allium diagnostics at their source locations, then inspect intent status again."
    } else if !available_sources.is_empty() {
        "Select an authored behavior with intent select --source FILE#SELECTOR --by NAME --kind human|agent --reason TEXT."
    } else if root.join("specs/main.allium").is_file() {
        "Author a concrete behavior in specs/main.allium, then inspect intent status again."
    } else {
        "Author a concrete Allium behavior, then inspect intent status again."
    };
    let next_action = entries
        .iter()
        .find(|e| e["selected"] == true)
        .and_then(|e| e["next_action"].as_str())
        .or_else(|| entries.first().and_then(|e| e["next_action"].as_str()))
        .unwrap_or(no_candidate_action);
    let direct_single = choices.len() == 1
        && arr(&choices[0]["candidates"]).len() == 1
        && selected_entries.len() == 1;
    let commands: std::collections::BTreeSet<_> = entries
        .iter()
        .filter_map(|entry| entry["next_command"].as_str())
        .collect();
    let next_command = if commands.len() == 1 {
        commands.iter().next().copied()
    } else {
        None
    };
    author_status["details"]["workflow"] = json!({
        "activity":activity,"entries":entries,"evidence":top_evidence,"blockers":top_blockers,"next_action":next_action,
        "next_command":next_command,"raw_observations":raw_observations,"available_sources":available_sources,"source_diagnostics":source_diagnostics
    });
    author_status["details"]["next_command"] = json!(next_command);
    if author_status["state"] == "ready" {
        let (state, summary) = match activity {
            "source_blocked" => ("blocked", "Authored Allium sources have unresolved diagnostics; inspect the reported locations."),
            "needs_choice" => ("needs-choice", "Authored Allium behavior is available; select a behavior to work on."),
            "no_candidates" => (
                "needs-behavior",
                "Allium sources are configured; author a selectable behavior to work on.",
            ),
            "needs_target" => (
                "needs-target",
                "Allium behavior is selected; no implementation target is configured.",
            ),
            "evidence_ready" => (
                "ready",
                "Current target evidence is ready for assessment; adoption remains explicit.",
            ),
            _ => (
                "needs-evidence",
                "Allium behavior is configured; implementation evidence is still pending.",
            ),
        };
        author_status["state"] = json!(state);
        author_status["summary"] = json!(summary);
    }
    if entries.is_empty() {
        author_status["next_action"] = json!(next_action);
        author_status["details"]["next_actions"] = json!([next_action]);
    }
    if entries.iter().any(|entry| {
        entry["selected"] == true
            && entry["implementation_check"]["status"] == "blocked"
            && arr(&entry["evidence"])
                .iter()
                .any(|item| item["kind"] == "review" && item["state"] == "approved")
    }) {
        author_status["state"] = json!("blocked");
        author_status["summary"] = json!(
            "Selected implementation is blocked; inspect the source and review gate diagnostics."
        );
        author_status["next_action"] = json!(next_action);
    }
    if direct_single && author_status["state"] != "blocked" {
        author_status["details"]["next_actions"] = json!([next_action]);
        author_status["next_action"] = json!(next_action);
    }
    Ok(())
}

fn workspace_context(root: &Path) -> Result<(Vec<String>, Value, Value)> {
    // Reuse configured targets and canonical linked source identities; never infer targets.
    let (_, _, graph, targets) = crate::workspace::load(root, None, None, None)?;
    let target_ids = arr(&targets)
        .iter()
        .filter_map(|target| target["id"].as_str().map(str::to_owned))
        .collect();
    Ok((target_ids, graph, targets))
}

#[cfg(test)]
mod tests {
    use super::entry_command;
    use serde_json::json;

    fn implementation_entry() -> serde_json::Value {
        json!({
            "activity":"awaiting_observation", "selected":true, "target":"python",
            "candidate":{"selector":"specs/invoice.allium#Contract:InvoiceTotals","name":"InvoiceTotals"},
            "gates":{"implementation":"permitted"},
            "phase":{"name":"implementation","current":true},
            "evidence":[{"kind":"review","state":"approved","current":true}]
        })
    }

    #[test]
    fn run_command_requires_permitted_current_implementation_and_no_current_failure() {
        let entry = implementation_entry();
        assert_eq!(entry_command("", &entry).as_deref(), Some(
            "intent run --candidate 'specs/invoice.allium#Contract:InvoiceTotals' --target 'python'"));

        assert_eq!(entry_command(" --root '/tmp/project with spaces'", &entry).as_deref(), Some(
            "intent run --root '/tmp/project with spaces' --candidate 'specs/invoice.allium#Contract:InvoiceTotals' --target 'python'"));

        let mut blocked = entry.clone();
        blocked["gates"]["implementation"] = json!("blocked");
        assert_eq!(entry_command("", &blocked), None);

        let mut stale = entry.clone();
        stale["phase"]["current"] = json!(false);
        assert!(entry_command("", &stale)
            .unwrap()
            .starts_with("intent prepare "));
        stale["gates"]["implementation"] = json!("blocked");
        assert_eq!(entry_command("", &stale), None);

        let mut missing_phase = entry.clone();
        missing_phase["phase"] = json!({"name":null,"current":null});
        assert!(entry_command("", &missing_phase)
            .unwrap()
            .starts_with("intent prepare "));

        let mut failed = entry.clone();
        failed["evidence"] = json!([{"kind":"observation","current":true,"outcome":"failed"}]);
        assert_eq!(entry_command("", &failed), None);

        let mut passed = entry;
        passed["activity"] = json!("evidence_ready");
        passed["evidence"] = json!([{"kind":"observation","current":true,"outcome":"passed"}]);
        assert_eq!(entry_command("", &passed), None);
    }
}
