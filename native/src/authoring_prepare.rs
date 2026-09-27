//! Thin authoring adapter for handing a selected Allium scope to the pinned host skill.
//! This module prepares a request only; it never starts an agent or adopts work.
use crate::{
    util::{a, digest},
    workflow, workspace, Result,
};
use serde_json::{json, Value};
use std::path::Path;

const ELICITATION_FOCUS: [&str; 5] = [
    "Name the source behavior and its actual target boundary.",
    "Give one concrete input and expected result independent of the current implementation.",
    "Identify the corresponding native test or the test still to write.",
    "Record any unresolved meaning as an Allium question for review.",
    "Elicit observable precision, rounding, ordering, text normalization, time and error boundaries in Allium when relevant; do not assume host-language defaults.",
];

fn result(state: &str, summary: &str, next: &str, details: Value) -> Value {
    json!({"schema":"intent-authoring-result/1", "action":"prepare", "state":state,
        "summary":summary, "next_action":next, "details":details})
}

/// Prepare a host handoff using canonical Allium IDs supplied by the caller.
/// An unscoped/greenfield workspace is handed to Allium's elicit skill without
/// fabricating graph or target data. A selected scope uses the native workflow
/// preflight and request builder.
pub(crate) fn prepare(
    root: &Path,
    goal: &str,
    slug: &str,
    phase: Option<&str>,
    focus: &[String],
    targets: &[String],
) -> Result<Value> {
    let root = crate::util::resolve(root)?;
    let (skill_root, pin) = workflow::runtime()?;
    let entrypoint = skill_root.join("skills/allium/SKILL.md");
    let requested_phase = phase.unwrap_or("implementation");
    let slug_valid = !slug.is_empty()
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if goal.trim().is_empty() || !slug_valid {
        return Ok(result(
            "blocked",
            "A nonempty goal and lowercase hyphenated slug are required.",
            "Provide a goal and valid slug, then prepare again.",
            json!({"phase":requested_phase,
                "focus":focus,"targets":targets,"workflow":pin,"entrypoint":entrypoint}),
        ));
    }
    if !["elicit", "propagate", "review", "implementation"].contains(&requested_phase) {
        return Ok(result(
            "blocked",
            "The requested phase is unsupported.",
            "Choose elicit, propagate, review, or implementation.",
            json!({"phase":requested_phase,
                "focus":focus,"targets":targets,"workflow":pin,"entrypoint":entrypoint}),
        ));
    }
    let discovered = workspace::discover(&root, None, None)?;
    let scoped = !discovered["project"].is_null() && !focus.is_empty();

    if !scoped {
        if phase.is_some_and(|p| p != "elicit")
            || (discovered["project"].is_null() && !focus.is_empty())
            || !targets.is_empty()
        {
            let why = if discovered["project"].is_null() && !focus.is_empty() {
                "Focus IDs cannot be resolved because this workspace has no configured Allium project."
            } else if !targets.is_empty() {
                "Target IDs cannot be selected until an Allium scope is prepared."
            } else {
                "The requested phase needs an existing project and nonempty focus; use elicit to start discovery."
            };
            return Ok(result(
                "blocked",
                why,
                "Elicit and configure an Allium project, then prepare again.",
                json!({"phase":requested_phase,"focus":focus,"targets":targets,"workflow":pin,
                    "entrypoint":entrypoint,"diagnostic":why}),
            ));
        }
        let details = json!({
            "phase":"elicit", "focus":[], "targets":[], "workflow":pin,
            "entrypoint":entrypoint,
            "handoff":{
                "root":root, "goal":goal, "slug":slug, "phase":"elicit",
                "entrypoint":entrypoint,
                "elicitation_focus":ELICITATION_FOCUS,
                "host_contract":[
                    "Run the pinned upstream Allium skill in this workspace, beginning with elicit.",
                    "Elicit one observable example: source behavior, input and expected result, an existing or intended native test, and any unresolved semantics. Keep these as Allium and review inputs, not a second harness specification.",
                    "Discover and discuss the intended graph and target manifest with the user; do not invent declarations or runner bindings.",
                    "After the user has authored and selected an Allium scope, prepare again with its canonical focus and target IDs.",
                    "This result grants no adoption, merge, or deployment authority."
                ]
            }
        });
        return Ok(result(
            "ready",
            "Pinned Allium elicitation handoff is ready.",
            "Run the pinned Allium skill at the handoff entrypoint and elicit the intended scope.",
            details,
        ));
    }

    let phase = if phase.is_some() {
        requested_phase
    } else {
        "implementation"
    };
    let focus_value = json!(focus);
    let target_value = json!(targets);
    let (_, _, graph, configured_targets) = workspace::load(&root, None, None, None)?;
    let mut checks = Vec::new();
    if phase == "implementation" {
        for subject in focus {
            if a(&graph["nodes"])
                .iter()
                .any(|node| node["id"] == format!("author.refinement:{subject}"))
            {
                for target in targets {
                    checks.push(crate::authoring::implementation_gate(
                        &root,
                        &graph,
                        &configured_targets,
                        subject,
                        target,
                    )?);
                }
            }
        }
    }
    let blocked_gate = checks
        .iter()
        .find(|check| check["status"] == "blocked")
        .cloned();
    let prepared = if let Some(gate) = blocked_gate {
        Ok(gate)
    } else {
        workflow::prepare_selected(
            &root,
            goal,
            slug,
            &focus_value,
            &target_value,
            None,
            "full",
            1_000_000,
            Some(phase),
            discovered["project"].as_str(),
            discovered["manifest"].as_str(),
            false,
        )
    };
    let request = match prepared {
        Ok(value) => value,
        Err(error) => {
            let details = json!({"phase":phase,"focus":focus,"targets":targets,
                "workflow":pin,"diagnostic":error.detail,"entrypoint":entrypoint});
            return Ok(result(
                "blocked",
                "The selected Allium scope could not be prepared.",
                "Correct the scope or workspace issue and prepare again.",
                details,
            ));
        }
    };
    let blocked = request["status"] == "blocked";
    let mut details = json!({"phase":phase,"focus":focus,"targets":targets,"workflow":pin,
    "entrypoint":entrypoint,"request":request,
    "handoff":{"root":root,"goal":goal,"slug":slug,"phase":phase,"entrypoint":entrypoint,
        "host_contract":[
            "Run the pinned upstream Allium skill for this goal in the selected workspace or worktree.",
            "Follow Allium's own native routing and phase schemas; this host preparation does not route or run agents.",
            "Read the prepared context and relevant source and evidence before acting.",
            "Reuse propagate reconciliation and existing tests. Export exact subject, closure revision, obligation and native case links as intent-reconciliation/1 for intent tests --reconciliation; aggregate phase counts are not those links.",
            "Keep observable cross-language precision, ordering, text, time and errors in Allium. Native runners report observations and infrastructure gaps, never infer business semantics.",
            "Readiness grants no adoption, merge, or deployment authority."
        ]}});
    let selected: std::collections::BTreeSet<_> = focus.iter().map(String::as_str).collect();
    let closure: std::collections::BTreeSet<_> = crate::util::a(&graph["nodes"])
        .iter()
        .filter(|node| selected.contains(crate::util::s(&node["id"])))
        .flat_map(|node| crate::util::a(&node["closure"]).iter().map(crate::util::s))
        .collect();
    details["handoff"]["obligation_refs"] =
        json!(crate::util::a(&crate::traceability::obligations(&graph)?)
            .iter()
            .filter(|reference| closure.contains(crate::util::s(&reference["subject"])))
            .collect::<Vec<_>>());
    details["handoff"]["reconciliation_schema"] = json!("intent-reconciliation/1");
    details["implementation_checks"] = json!(checks);
    details["handoff"]["scope_context"] =
        crate::review::scope_context(&root, &graph, &focus_value)?;
    details["handoff"]["project_entries"] = discovered["entry_files"].clone();
    details["handoff"]["scope_guidance"] = json!("Only selected project entries and their imports supply behavioral context. Keep unrelated uncertainty in its own Allium context when justified; excluded files/questions remain unresolved. Do not remove a relevant question merely to pass a gate.");
    details["handoff"]["phase_admission"] =
        phase_admission(&root, &skill_root, goal, slug, phase, focus, targets);
    if root.join("intent-records/HEAD").is_file() {
        let store = crate::core::store::Store::load(&root.join("intent-records"))?;
        let mut records = store
            .records()?
            .into_iter()
            .filter(|record| {
                focus.contains(&record.content.subject)
                    && record
                        .content
                        .target
                        .as_ref()
                        .is_none_or(|target| targets.contains(target))
                    && matches!(
                        record.content.payload,
                        crate::core::RecordData::TestObservation(_)
                            | crate::core::RecordData::PhaseResult(_)
                    )
            })
            .map(|record| Ok((store.publication_sequence(&record.reference())?, record)))
            .collect::<Result<Vec<_>>>()?;
        records.sort_by_key(|(sequence, _)| std::cmp::Reverse(*sequence));
        details["handoff"]["phase_admission"]["retained_evidence"] = json!({
            "total":records.len(),"limit":16,
            "records":records.iter().take(16).map(|(_, record)| json!({"record":record.reference(),
                "subject":record.content.subject,"target":record.content.target})).collect::<Vec<_>>(),
            "guidance":"These are exact retained references, not automatically applicable evidence. Inspect their bodies and freshness before attaching them to an actual phase result."});
    }
    details["handoff"]["test_transport"] = json!({
        "protocol":"intent-test-request/1 -> intent-test-results/1",
        "guide":crate::util::root_path()?.join("docs/NATIVE_TEST_TRANSPORT.md"),
        "rules":["Run actual requested native cases; reject unknown identities, load failures and zero assertions.",
            "Report each observed case separately. Send runner noise to stderr and exactly one result JSON to stdout.",
            "Before reviewing a new transport, run a real failing assertion as well as green: parse each entire stdout as one JSON value, confirm the failed case and stderr diagnostics, then restore green without weakening tests.",
            "A process exit, planned obligation count, native case group and assertion count are distinct evidence."]});
    if phase == "elicit" {
        details["handoff"]["elicitation_focus"] = json!(ELICITATION_FOCUS);
    }
    if blocked {
        Ok(result(
            "blocked",
            "The selected Allium scope is blocked by workflow preflight.",
            "Resolve the blocking findings and prepare again.",
            details,
        ))
    } else {
        Ok(result(
            "ready",
            "Pinned Allium host handoff is ready.",
            "Run the pinned Allium skill using the prepared request.",
            details,
        ))
    }
}

/// Concrete requests for existing core APIs. Templates are not phase evidence.
fn phase_admission(
    root: &Path,
    skill_root: &Path,
    goal: &str,
    slug: &str,
    phase: &str,
    focus: &[String],
    targets: &[String],
) -> Value {
    let phase = match phase {
        "elicit" => "tend",
        "propagate" => "propagate",
        _ => "weed",
    };
    let target_values: Vec<Value> = if targets.is_empty() {
        vec![Value::Null]
    } else {
        targets.iter().map(|t| json!(t)).collect()
    };
    let mut submissions = Vec::new();
    let mut projections = Vec::new();
    for subject in focus {
        for target in &target_values {
            // A native ledger has one result per phase/tick. Keep independent
            // subject/target runs separate instead of overwriting their projections.
            let run_id = format!("{slug}-{}", &digest(&json!([subject, target]))[..12]);
            let key = format!("{run_id}-{phase}");
            let input = format!(".intent/phase-inputs/{key}.json");
            let result_path = format!(".allium-loop/{key}.result.json");
            submissions.push(json!({
                "request_file":input,
                "result_schema":skill_root.join(format!("skills/allium/references/schemas/{phase}-result.schema.json")),
                "request":{"id":format!("{key}-1"),"run_id":run_id,"goal":goal,
                    "mode":"spec-first","tick":1,"phase":phase,"reason":"Retain the actual pinned Allium phase result for this scope.",
                    "subject":subject,"target":target,"result_path":result_path,"evidence":[]},
                "argv":["intent","advanced","core","phase","--store",root.join("intent-records").to_str().unwrap_or(""),"--input",input]
            }));
            let projection_file = format!(".intent/phase-inputs/{run_id}-projection.json");
            projections.push(json!({"subject":subject,"target":target,
                "request_file":projection_file,"request":{"run_id":run_id},
                "argv":["intent","advanced","core","projection","--store",root.join("intent-records").to_str().unwrap_or(""),"--input",projection_file]}));
        }
    }
    json!({"provenance":"request-template-not-evidence","cwd":root,
        "instructions":[
            "Run the pinned skill and save its actual typed result at result_path. Do not manufacture a verdict or result from this template.",
            "This example starts a spec-first run at tick 1. Use code-first for distillation; retain that mode and goal for the run. Set the actual phase/tick and a unique record id for later submissions, using the matching pinned schema.",
            "A tick is one loop iteration, not a phase counter: distill, propagate and weed in the same iteration all use tick 1; advance to tick 2 only when the loop begins its next iteration. Use distinct record IDs and result paths for every submission.",
            "Write each request to request_file, then execute its argv from cwd. Add exact retained host/test record references to evidence when available; an empty evidence list asserts only a submitted result, not independently observed execution.",
            "Project the retained run with the existing projection request. Incomplete projections name missing facts; neither submission nor projection creates witness approval or adoption."],
        "question_classification":{"owner":"Allium loop host",
            "guidance":skill_root.join("skills/allium/references/driving-the-loop.md"),
            "trace_schema":skill_root.join("skills/allium/references/schemas/trace-entry.schema.json"),
            "limits":"Phase question strings carry no per-question classification. Projection does not infer parked status or admit trace counts as decisions; in-scope meaning remains blocking."},
        "supported_phases":["distill","tend","propagate","weed","witness"],
        "submissions":submissions,"projections":projections})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_templates_keep_target_ledgers_separate_without_fabricating_results() {
        let value = phase_admission(
            Path::new("/workspace"),
            Path::new("/pinned-allium"),
            "Same behavior",
            "same-behavior",
            "propagate",
            &["contract".into()],
            &["rust".into(), "javascript".into()],
        );
        let submissions = a(&value["submissions"]);
        let projections = a(&value["projections"]);
        assert_eq!(submissions.len(), 2);
        assert_ne!(
            submissions[0]["request"]["run_id"],
            submissions[1]["request"]["run_id"]
        );
        for (submission, projection) in submissions.iter().zip(projections) {
            assert_eq!(
                submission["request"]["run_id"],
                projection["request"]["run_id"]
            );
            assert_eq!(submission["request"]["target"], projection["target"]);
            assert_eq!(submission["request"]["evidence"], json!([]));
            assert!(submission.get("result").is_none());
        }
    }
}
