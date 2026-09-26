//! Compatibility boundaries project their complete producing inputs into one typed evaluator.
//! Policies choose inputs here; the evaluator never guesses what a claim depends on.
use crate::{
    core::{InputKind, RetainedInput},
    util::*,
};
use serde_json::Value;

pub(crate) fn pin(kind: InputKind, key: impl Into<String>, value: &Value) -> RetainedInput {
    RetainedInput {
        kind,
        key: key.into(),
        path: None,
        digest: if hash_string(value) {
            s(value).into()
        } else {
            digest(value)
        },
        resolver: "projection".into(),
    }
}
pub(crate) fn review(value: &Value) -> Vec<RetainedInput> {
    let mut out = Vec::new();
    for (field, kind) in [
        ("scope", InputKind::Definition),
        ("requirements", InputKind::Requirement),
        ("decisions", InputKind::Decision),
    ] {
        if let Some(values) = value[field].as_object() {
            for (key, v) in values {
                out.push(pin(kind.clone(), format!("{field}:{key}"), v));
            }
        }
    }
    if let Some(targets) = value["targets"].as_object() {
        for (id, target) in targets {
            for field in ["cwd", "command", "runner"] {
                if let Some(v) = target.get(field) {
                    out.push(pin(InputKind::Runner, format!("{id}:{field}"), v));
                }
            }
            for field in ["artifacts", "bindings", "checks", "artifact_links"] {
                if field == "artifact_links" && target.get(field).is_none() {
                    continue;
                }
                out.push(pin(
                    InputKind::Target,
                    format!("{id}:{field}"),
                    &target[field],
                ));
            }
        }
    }
    if let Some(files) = value["files"].as_object() {
        for (name, hash) in files {
            let kind = if a(&value["test_files"]).contains(&Value::String(name.clone())) {
                InputKind::Test
            } else if a(&value["helper_files"]).contains(&Value::String(name.clone())) {
                InputKind::Helper
            } else {
                InputKind::Configuration
            };
            out.push(pin(kind, name, hash));
        }
    }
    for field in [
        "focus",
        "test_files",
        "helper_files",
        "test_author",
        "reconciliation",
    ] {
        out.push(pin(InputKind::Configuration, field, &value[field]));
    }
    out.sort();
    out
}
pub(crate) fn reading(value: &Value) -> Vec<RetainedInput> {
    let mut out = Vec::new();
    for field in ["files", "targets", "tool_binaries"] {
        if let Some(values) = value[field].as_object() {
            for (key, v) in values {
                let kind = if field == "tool_binaries" {
                    InputKind::Tool
                } else if field == "targets" {
                    InputKind::Target
                } else {
                    InputKind::Source
                };
                out.push(pin(kind, format!("{field}:{key}"), v));
            }
        }
    }
    out.push(pin(
        InputKind::Tool,
        "tool_binaries",
        &value["tool_binaries"],
    ));
    for field in [
        "project",
        "manifest",
        "graph_fingerprint",
        "source_snapshot",
        "workflow",
        "verifier",
    ] {
        out.push(pin(InputKind::Navigation, field, &value[field]));
    }
    out.sort();
    out
}
