//! Producer-owned canonical dependencies, resolved within the selected snapshot.
use super::{inputs, store, types::*};
use crate::{allium, git_registry, util::*, workspace, Result};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};

pub(crate) fn project(context: &AuthorityContext) -> Result<Option<String>> {
    if let Some(path) = &context.project {
        return Ok(Some(
            path.strip_prefix(&context.root)
                .map_err(|_| store::invalid("Project leaves authority root"))?
                .to_string_lossy()
                .into_owned(),
        ));
    }
    Ok(workspace::discover(&context.root, None, None)?["project"]
        .as_str()
        .map(str::to_owned))
}

struct Frame {
    root: std::path::PathBuf,
    graph: Value,
    targets: Value,
}
fn frame(context: &AuthorityContext) -> Result<Frame> {
    let project = project(context)?
        .ok_or_else(|| store::invalid("Canonical input requires a selected Allium project"))?;
    let (_, _, graph, targets) = workspace::load(&context.root, Some(&project), None, None)?;
    Ok(Frame {
        root: context.root.clone(),
        graph,
        targets,
    })
}
fn retained(kind: &InputKind, key: &str, digest: String) -> RetainedInput {
    RetainedInput {
        kind: kind.clone(),
        key: key.into(),
        path: None,
        digest,
        resolver: "canonical:workspace".into(),
    }
}
fn graph_input(frame: &Frame, kind: &InputKind, key: &str) -> Result<RetainedInput> {
    if let Some((id, _)) = review_key(key) {
        return review_current(frame, kind, key, id);
    }
    let own = key.strip_prefix("own:");
    let value = match kind {
        InputKind::Definition if own.is_some() => a(&frame.graph["nodes"])
            .iter()
            .find(|n| n["id"] == own.unwrap())
            .map(|node| node["own_hash"].clone()),
        InputKind::Definition => a(&frame.graph["nodes"])
            .iter()
            .find(|n| n["id"] == key)
            .map(|node| node["closure_hash"].clone()),
        InputKind::Target => a(&frame.targets)
            .iter()
            .find(|target| target["id"] == key)
            .map(|target| target["fingerprint"].clone()),
        _ => None,
    }
    .ok_or_else(|| store::invalid(format!("Unknown canonical {kind:?} {key}")))?;
    let hash = value
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| store::invalid("Canonical input lacks a digest"))?;
    Ok(retained(kind, key, hash.into()))
}
fn other(context: &AuthorityContext, kind: &InputKind, key: &str) -> Result<RetainedInput> {
    if let Some((id, _)) = review_key(key) {
        return review_current(&frame(context)?, kind, key, id);
    }
    let value = match kind {
        InputKind::Candidate => json!(git_registry::commit(&context.root, key)?),
        InputKind::AcceptedBasis => git_registry::load(&context.root)?["basis_id"].clone(),
        InputKind::Requirement | InputKind::Decision => {
            let schema = if *kind == InputKind::Requirement {
                "intent-requirement-revision/1"
            } else {
                "intent-decision-revision/1"
            };
            crate::review::current_record(&context.root, schema, key)?["fingerprint"].clone()
        }
        _ => {
            return Err(store::invalid(format!(
                "Input {kind:?} {key} needs an explicit producing resolver"
            )))
        }
    };
    Ok(retained(kind, key, digest(&value)))
}

pub(crate) fn capture_canonical(
    context: &AuthorityContext,
    kind: &InputKind,
    key: &str,
) -> Result<RetainedInput> {
    if matches!(kind, InputKind::Definition | InputKind::Target) || review_key(key).is_some() {
        graph_input(&frame(context)?, kind, key)
    } else {
        other(context, kind, key)
    }
}

pub(crate) fn capture_many(
    context: &AuthorityContext,
    selections: &[RetainedInput],
) -> Result<Vec<RetainedInput>> {
    let graph = if selections.iter().any(|i| {
        matches!(i.kind, InputKind::Definition | InputKind::Target) || review_key(&i.key).is_some()
    }) {
        Some(frame(context)?)
    } else {
        None
    };
    let mut result = Vec::new();
    let mut reviewed = BTreeSet::new();
    for input in selections {
        if let Some((id, _)) = review_key(&input.key) {
            if reviewed.insert(id) {
                // Recompute the complete producer basis, including newly added inputs.
                if let Ok(inputs) = review_projection(graph.as_ref().unwrap(), id, true) {
                    result.extend(inputs);
                }
            }
        } else {
            let observed = if matches!(input.kind, InputKind::Definition | InputKind::Target) {
                graph_input(graph.as_ref().unwrap(), &input.kind, &input.key)
            } else {
                other(context, &input.kind, &input.key)
            };
            if let Ok(input) = observed {
                result.push(input);
            }
        }
    }
    inputs::normalize(result)
}

pub(crate) fn snapshot_inputs(context: &AuthorityContext) -> Result<(Value, Vec<RetainedInput>)> {
    let frame = frame(context)?;
    let mut pins = Vec::new();
    for node in a(&frame.graph["nodes"]) {
        pins.push(graph_input(&frame, &InputKind::Definition, s(&node["id"]))?);
        pins.push(graph_input(
            &frame,
            &InputKind::Definition,
            &format!("own:{}", s(&node["id"])),
        )?);
    }
    for target in a(&frame.targets) {
        pins.push(graph_input(&frame, &InputKind::Target, s(&target["id"]))?);
    }
    Ok((frame.graph, inputs::normalize(pins)?))
}

fn review_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("review:")?.split_once(':')
}
fn review_projection(frame: &Frame, id: &str, current: bool) -> Result<Vec<RetainedInput>> {
    let basis =
        crate::review::baseline_inputs(&frame.root, &frame.graph, &frame.targets, id, current)?;
    Ok(crate::dependencies::review(&basis)
        .into_iter()
        .map(|input| RetainedInput {
            key: format!("review:{id}:{}", input.key),
            resolver: "canonical:workspace".into(),
            ..input
        })
        .collect())
}
fn review_current(frame: &Frame, kind: &InputKind, key: &str, id: &str) -> Result<RetainedInput> {
    review_projection(frame, id, true)?
        .into_iter()
        .find(|i| i.kind == *kind && i.key == key)
        .ok_or_else(|| store::invalid(format!("Missing reviewed dependency {key}")))
}
pub(crate) fn review_inputs(
    context: &AuthorityContext,
    baseline: &str,
) -> Result<Vec<RetainedInput>> {
    let frame = frame(context)?;
    let captured = review_projection(&frame, baseline, false)?;
    let current = review_projection(&frame, baseline, true)?;
    store::require(
        inputs::compare_dependencies(&captured, &current).is_empty(),
        "Test review requires its complete current canonical baseline",
    )?;
    Ok(captured)
}

pub(crate) fn mandatory_inputs(
    context: &AuthorityContext,
    subject: &str,
    target: Option<&str>,
    method: &str,
) -> Result<Vec<RetainedInput>> {
    if project(context)?.is_none() {
        return Ok(Vec::new());
    }
    // Test design retains the complete canonical baseline through review_inputs;
    // implementation bodies are expected to change after that design approval.
    if method == "test_review" {
        return Ok(Vec::new());
    }
    let frame = frame(context)?;
    let Some(subject_node) = a(&frame.graph["nodes"]).iter().find(|n| n["id"] == subject) else {
        return Ok(Vec::new()); // Standalone experiments retain explicit inputs and cannot supply mapped coverage.
    };
    let mut result = Vec::new();
    for id in a(&subject_node["closure"])
        .iter()
        .map(s)
        .chain(std::iter::once(subject))
    {
        result.push(graph_input(
            &frame,
            &InputKind::Definition,
            &format!("own:{id}"),
        )?);
    }
    result.push(graph_input(&frame, &InputKind::Definition, subject)?);
    if matches!(
        method,
        "test_run" | "run" | "implementation_review" | "observation"
    ) {
        if let Some(target) = target.and_then(|id| a(&frame.targets).iter().find(|t| t["id"] == id))
        {
            let target_id = s(&target["id"]);
            result.push(graph_input(&frame, &InputKind::Target, target_id)?);
            for name in a(&target["artifacts"]).iter().map(s) {
                let path = Path::new(s(&target["cwd"])).join(name);
                result.push(inputs::file_input(
                    context,
                    InputKind::Implementation,
                    format!("{target_id}:{name}"),
                    &path,
                )?);
            }
        }
    }
    let tool = allium::tool(None)?.0;
    result.push(inputs::file_input(
        context,
        InputKind::Tool,
        "official-allium".into(),
        &tool,
    )?);
    result.push(inputs::file_input(
        context,
        InputKind::Tool,
        "native-harness".into(),
        &std::env::current_exe()?,
    )?);
    inputs::normalize(result)
}

/// Resolve logical scope conservatively through the official frontend's closures.
pub(crate) fn expanded_pairs(
    context: &AuthorityContext,
    pairs: &[SubjectTarget],
) -> Result<(Value, Value, Vec<SubjectTarget>)> {
    let frame = frame(context)?;
    let mut expanded = BTreeSet::new();
    for pair in pairs {
        let node = a(&frame.graph["nodes"])
            .iter()
            .find(|n| n["id"] == pair.subject)
            .ok_or_else(|| store::invalid(format!("Unknown Allium subject {}", pair.subject)))?;
        for id in a(&node["closure"])
            .iter()
            .map(s)
            .chain(std::iter::once(pair.subject.as_str()))
        {
            expanded.insert(SubjectTarget {
                subject: id.into(),
                target: pair.target.clone(),
            });
            // Untargeted findings retain their obligation as implementations are selected.
            expanded.insert(SubjectTarget {
                subject: id.into(),
                target: None,
            });
        }
    }
    Ok((frame.graph, frame.targets, expanded.into_iter().collect()))
}
