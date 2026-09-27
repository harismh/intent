//! Thin authoring adapter for handing a selected Allium scope to the pinned host skill.
//! This module prepares a request only; it never starts an agent or adopts work.
use crate::{workflow, workspace, Result};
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
    let prepared = workflow::prepare_selected(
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
    );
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
    let (_, _, graph, _) = workspace::load(&root, None, None, None)?;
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
