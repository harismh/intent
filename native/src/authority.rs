//! Read-only ownership inventory and exact views of canonical Allium annotations.
use crate::{
    util::{self, read_json, resolve},
    workspace, IntentError, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Behavior {
    path: String,
    scope: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Interface {
    path: String,
    owner: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Generated {
    path: String,
    source: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    schema: String,
    behaviors: Vec<Behavior>,
    interfaces: Vec<Interface>,
    generated: Vec<Generated>,
}
#[derive(Serialize)]
struct Diagnostic {
    path: String,
    reason: String,
}
#[derive(Serialize)]
struct Report {
    schema: &'static str,
    status: &'static str,
    behaviors: Vec<Behavior>,
    interfaces: Vec<Interface>,
    generated: Vec<Generated>,
    diagnostics: Vec<Diagnostic>,
}

fn load(root: &Path) -> Result<Inventory> {
    let file = workspace::relative(root, "authority.json", true)?;
    let inventory: Inventory = serde_json::from_value(read_json(&file)?)
        .map_err(|e| IntentError::new("invalid_authority", e.to_string()))?;
    util::require(
        inventory.schema == "intent-authority/1",
        "Unsupported authority inventory",
        "invalid_authority",
    )?;
    Ok(inventory)
}

fn note(diagnostics: &mut Vec<Diagnostic>, path: &str, reason: impl Into<String>) {
    diagnostics.push(Diagnostic {
        path: if path.is_empty() {
            "authority.json"
        } else {
            path
        }
        .into(),
        reason: reason.into(),
    });
}

fn source(root: &Path, name: &str, diagnostics: &mut Vec<Diagnostic>) -> Option<PathBuf> {
    match workspace::relative(root, name, true) {
        Ok(path) if path.is_file() => Some(path),
        Ok(_) => {
            note(diagnostics, name, "Expected a regular file");
            None
        }
        Err(e) => {
            note(diagnostics, name, e.to_string());
            None
        }
    }
}

/// The projection marker has no semantic role. The official parser owns Allium.
pub fn project(name: &str, text: &str) -> Result<String> {
    let lines: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("-- | "))
        .collect();
    util::require(
        !lines.is_empty(),
        "Source has no document projection lines",
        "invalid_authority",
    )?;
    Ok(format!(
        "<!-- Generated from {name}; edit the Allium source. -->\n\n{}\n",
        lines.join("\n")
    ))
}

pub fn protected_paths(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let root = resolve(root)?;
    let inventory = load(&root)?;
    let mut paths = BTreeSet::from([root.join("authority.json")]);
    for name in inventory
        .behaviors
        .iter()
        .map(|b| &b.path)
        .chain(inventory.interfaces.iter().map(|i| &i.path))
        .chain(inventory.generated.iter().map(|g| &g.path))
    {
        paths.insert(resolve(&root.join(name))?);
    }
    Ok(paths)
}

pub fn inspect(root: &Path) -> Result<Value> {
    let root = resolve(root)?;
    let inventory = load(&root)?;
    let mut diagnostics = Vec::new();
    let mut sources = BTreeSet::new();
    let mut scopes = BTreeSet::new();
    let mut files = BTreeMap::new();
    for behavior in &inventory.behaviors {
        if !sources.insert(behavior.path.clone()) {
            note(
                &mut diagnostics,
                &behavior.path,
                "Duplicate behavioral source",
            );
        }
        if behavior.scope.trim().is_empty() || !scopes.insert(behavior.scope.clone()) {
            note(
                &mut diagnostics,
                &behavior.path,
                "Behavioral scope must have exactly one owner",
            );
        }
        if !behavior.path.ends_with(".allium") {
            note(
                &mut diagnostics,
                &behavior.path,
                "Behavioral source must be Allium",
            );
        }
        if let Some(path) = source(&root, &behavior.path, &mut diagnostics) {
            files.insert(behavior.path.clone(), path);
        }
    }
    let mut interfaces = BTreeMap::new();
    for interface in &inventory.interfaces {
        if interfaces
            .insert(interface.path.clone(), interface.owner.clone())
            .is_some()
        {
            note(
                &mut diagnostics,
                &interface.path,
                "Duplicate interface ownership",
            );
        }
        if !sources.contains(&interface.owner) {
            note(
                &mut diagnostics,
                &interface.path,
                "Interface owner is not a listed behavioral source",
            );
        }
        source(&root, &interface.path, &mut diagnostics);
    }
    let mut generated = BTreeSet::new();
    for document in &inventory.generated {
        if !generated.insert(document.path.clone()) || sources.contains(&document.path) {
            note(
                &mut diagnostics,
                &document.path,
                "Duplicate or behavioral generated destination",
            );
        }
        if interfaces
            .get(&document.path)
            .is_some_and(|owner| owner != &document.source)
        {
            note(
                &mut diagnostics,
                &document.path,
                "Generated document and interface have different owners",
            );
        }
        let destination = source(&root, &document.path, &mut diagnostics);
        if !sources.contains(&document.source) {
            note(
                &mut diagnostics,
                &document.path,
                "Generation source is not a listed behavioral source",
            );
            continue;
        }
        let Some(input) = files.get(&document.source) else {
            note(
                &mut diagnostics,
                &document.path,
                "Generation source is unavailable",
            );
            continue;
        };
        let expected = fs::read_to_string(input)
            .map_err(IntentError::from)
            .and_then(|text| project(&document.source, &text));
        match (expected, destination) {
            (Ok(expected), Some(path)) => match fs::read(path) {
                Ok(actual) if actual == expected.as_bytes() => {}
                Ok(_) => note(
                    &mut diagnostics,
                    &document.path,
                    "Generated view differs from canonical Allium projection",
                ),
                Err(e) => note(&mut diagnostics, &document.path, e.to_string()),
            },
            (Err(e), _) => note(&mut diagnostics, &document.path, e.to_string()),
            (_, None) => {}
        }
    }
    let report = Report {
        schema: "intent-authority-report/1",
        status: if diagnostics.is_empty() {
            "current"
        } else {
            "drift"
        },
        behaviors: inventory.behaviors,
        interfaces: inventory.interfaces,
        generated: inventory.generated,
        diagnostics,
    };
    serde_json::to_value(report).map_err(|e| IntentError::new("invalid_authority", e.to_string()))
}
