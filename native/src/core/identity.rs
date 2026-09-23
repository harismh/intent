//! Explicit navigation repair through the existing official Allium frontend.
use super::{
    store::{self, FileChange, Store, RECORD_SCHEMA},
    types::*,
};
use crate::{allium, frontend, util, Result};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};

pub(crate) fn capture_initial(
    context: &AuthorityContext,
) -> Result<BTreeMap<String, IdentityBasis>> {
    let Some(project) = &context.project else {
        return Ok(BTreeMap::new());
    };
    let config = util::read_json(project)?;
    let graph = frontend::to_linked(&allium::lower(project, None)?)?;
    let mut result = BTreeMap::new();
    for (locator, id) in config["identities"]
        .as_object()
        .ok_or_else(|| store::invalid("Project identities must be an object"))?
    {
        let id = id
            .as_str()
            .ok_or_else(|| store::invalid("Project identity must be a string"))?;
        if let Some(node) = util::a(&graph["nodes"]).iter().find(|n| n["id"] == id) {
            let definition = node["own_hash"]
                .as_str()
                .ok_or_else(|| store::invalid("Official definition has no identity"))?;
            store::require(
                !result.contains_key(id),
                "Project maps one identity to multiple locators",
            )?;
            result.insert(
                id.into(),
                IdentityBasis {
                    locator: locator.clone(),
                    definition: definition.into(),
                },
            );
        }
    }
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    old_locator: String,
    new_locator: String,
    expected_definition: String,
    expected_store_revision: Option<String>,
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn execute(store: &Store, value: &Value) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    store.check_expected(request.expected_store_revision.as_deref())?;
    store::require(
        request.old_locator != request.new_locator,
        "Identity repair requires a distinct locator",
    )?;
    let context = store.context()?;
    let project = context.project.as_ref().ok_or_else(|| {
        store::invalid("Identity repair requires the initialized project authority")
    })?;
    store::require(
        fs::canonicalize(project)? == *project,
        "Identity mapping destination must not be a symlink alias",
    )?;
    let record_id = format!("identity:{}", request.id);
    let previous = store.head_record(&record_id)?;
    store::require(
        previous
            .as_ref()
            .is_none_or(|record| matches!(record.content.payload, RecordData::Identity(_))),
        "Identity record collides with another record kind",
    )?;
    let key = format!("own:{}", request.id);
    let mut basis_record = None;
    let basis = if let Some(previous) = previous.as_ref().filter(|record| {
        matches!(&record.content.payload,RecordData::Identity(data) if data.new_locator==request.old_locator&&data.definition==request.expected_definition)
    }) {
        basis_record = Some(previous.reference());
        IdentitySupport::Record { record:previous.reference() }
    } else if store.head.initial_identities.get(&request.id).is_some_and(|basis|basis.locator==request.old_locator&&basis.definition==request.expected_definition) {
        IdentitySupport::Initial { store_revision:store.revision.clone() }
    } else if let Some(record) = store.records()?.into_iter().find(|record|record.content.inputs.iter().any(|i|
        i.kind==InputKind::Definition&&i.key==key&&i.digest==request.expected_definition&&i.resolver=="canonical:workspace")) {
        basis_record = Some(record.reference());
        IdentitySupport::Record { record:record.reference() }
    } else if let Some(snapshot) = super::query::retained_identity_basis(store,&request.id,&request.old_locator,&request.expected_definition)? {
        IdentitySupport::Snapshot { snapshot }
    } else {
        return Err(store::invalid("No independently retained prior definition identity; capture a canonical snapshot or producer-owned definition input before moving this revision"));
    };
    let before = fs::read(project)?;
    let mut config =
        util::parse_json(std::str::from_utf8(&before).map_err(|e| store::invalid(e.to_string()))?)?;
    let mappings = config["identities"]
        .as_object_mut()
        .ok_or_else(|| store::invalid("Project has no explicit identity mapping"))?;
    store::require(
        mappings.get(&request.old_locator).and_then(Value::as_str) == Some(&request.id),
        "Old locator no longer names this identity",
    )?;
    store::require(
        !mappings.contains_key(&request.new_locator),
        "Destination locator already has an identity",
    )?;
    store::require(
        mappings
            .values()
            .filter(|v| v.as_str() == Some(&request.id))
            .count()
            == 1,
        "Stable identity has ambiguous mappings",
    )?;
    let (file, _) = request
        .new_locator
        .split_once('#')
        .ok_or_else(|| store::invalid("New locator must include an official declaration anchor"))?;
    let file = fs::canonicalize(context.root.join(file))?;
    store::require(
        file.starts_with(&context.root) && file.is_file(),
        "New source locator must resolve uniquely inside the project root",
    )?;
    mappings.remove(&request.old_locator);
    mappings.insert(
        request.new_locator.clone(),
        Value::String(request.id.clone()),
    );
    let after = util::pretty(&config).into_bytes();
    let temporary = Temporary(
        project
            .parent()
            .unwrap()
            .join(format!(".intent-identity-{}.json", util::unique_id())),
    );
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary.0)?;
    output.write_all(&after)?;
    output.sync_all()?;
    drop(output);
    let graph = frontend::to_linked(&allium::lower(&temporary.0, None)?)?;
    let definitions: Vec<_> = util::a(&graph["nodes"])
        .iter()
        .filter(|n| n["id"] == request.id)
        .collect();
    store::require(
        definitions.len() == 1,
        "New locator does not resolve to one official definition",
    )?;
    store::require(definitions[0]["own_hash"]==request.expected_definition,"Definition meaning changed; relocation cannot preserve this identity without an explicit revision")?;
    let project_before = store.put_body(&before, "application/json")?;
    let project_after = store.put_body(&after, "application/json")?;
    let content = RecordContent {
        schema: RECORD_SCHEMA.into(),
        id: record_id,
        predecessor: previous.map(|r| r.revision),
        category: Category::Derived,
        subject: request.id,
        target: None,
        inputs: vec![RetainedInput {
            kind: InputKind::Definition,
            key,
            path: None,
            digest: request.expected_definition.clone(),
            resolver: "canonical:workspace".into(),
        }],
        evidence: basis_record.into_iter().collect(),
        limits: vec![],
        payload: RecordData::Identity(IdentityData {
            old_locator: request.old_locator,
            new_locator: request.new_locator,
            definition: request.expected_definition,
            basis,
            project_before,
            project_after,
        }),
    };
    store.response(store.publish_with_file(
        content,
        Some(FileChange {
            path: project.clone(),
            before,
            after,
        }),
    )?)
}
