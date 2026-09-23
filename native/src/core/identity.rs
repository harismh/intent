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

/// Validate and retain a whole-file relocation before publishing its project
/// mapping. Intermediate records carry both project bodies; only matching final
/// project bytes complete the reconciliation. A retry reuses exact prior records.
pub(crate) fn reconcile_project(
    root: &std::path::Path,
    proposed: &Value,
    moves: &[(String, String, String, String)],
) -> Result<()> {
    store::require(!moves.is_empty(), "Identity reconciliation needs a move")?;
    let authority = Store::load(&root.join("intent-records"))?;
    let context = authority.context()?;
    let project = context
        .project
        .ok_or_else(|| store::invalid("Initialized project required"))?;
    let before = fs::read(&project)?;
    let config: Value = serde_json::from_slice(&before)?;
    let after = util::pretty(proposed).into_bytes();
    let temp = Temporary(
        project
            .parent()
            .unwrap()
            .join(format!(".intent-identity-{}.json", util::unique_id())),
    );
    fs::write(&temp.0, &after)?;
    let graph = frontend::to_linked(&allium::lower(&temp.0, None)?)?;
    let mut bases = Vec::new();
    let mut original_heads = BTreeMap::new();
    for (id, old, new, definition) in moves {
        let record_id = format!("identity:{id}");
        let previous = authority.head_record(&record_id)?;
        store::require(
            previous.as_ref().is_none_or(|r| {
                matches!(r.content.payload, RecordData::Identity(_))
                    && r.content.subject == *id
                    && r.content.target.is_none()
            }),
            "Identity navigation cannot replace another canonical record kind or scope",
        )?;
        for kind in ["requirement", "decision", "test_review"] {
            crate::review::native_id_available(&authority, &record_id, kind)?;
        }
        original_heads.insert(record_id, previous.map(|r| r.reference()));
        store::require(
            config["identities"][old] == *id
                && proposed["identities"][new] == *id
                && proposed["identities"].get(old) != Some(&Value::String(id.clone())),
            "Identity reconciliation changed its original mapping",
        )?;
        let matches: Vec<_> = util::a(&graph["nodes"])
            .iter()
            .filter(|n| n["id"] == *id)
            .collect();
        store::require(
            matches.len() == 1 && matches[0]["own_hash"] == *definition,
            "Reconciled declaration must uniquely preserve its retained meaning",
        )?;
        let initial = authority
            .head
            .initial_identities
            .get(id)
            .is_some_and(|b| b.locator == *old && b.definition == *definition);
        let supported = authority.records()?.into_iter().find(|r| {
            r.content.inputs.iter().any(|i| {
                i.kind == InputKind::Definition
                    && i.key == format!("own:{id}")
                    && i.digest == *definition
                    && i.resolver == "canonical:workspace"
            })
        });
        let basis = if initial {
            IdentitySupport::Initial {
                store_revision: authority.revision.clone(),
            }
        } else if let Some(record) = supported {
            IdentitySupport::Record {
                record: record.reference(),
            }
        } else if let Some(snapshot) =
            super::query::retained_identity_basis(&authority, id, old, definition)?
        {
            IdentitySupport::Snapshot { snapshot }
        } else {
            return Err(store::invalid(format!(
                "No independently retained identity basis for {old}"
            )));
        };
        bases.push(basis);
    }
    for (index, ((id, old, new, definition), basis)) in moves.iter().zip(bases).enumerate() {
        let authority = Store::load(&root.join("intent-records"))?;
        let record_id = format!("identity:{id}");
        let previous = authority.head_record(&record_id)?;
        store::require(
            previous.as_ref().map(|r| r.reference()) == original_heads[&record_id],
            "Identity authority changed after validation; inspect before retrying",
        )?;
        let last = index + 1 == moves.len();
        if !last&&previous.as_ref().is_some_and(|r|matches!(&r.content.payload,RecordData::Identity(d) if d.old_locator==*old&&d.new_locator==*new&&d.definition==*definition&&authority.body(&d.project_after).is_ok_and(|b|b==after))){continue;}
        let project_before = authority.put_body(&before, "application/json")?;
        let project_after = authority.put_body(&after, "application/json")?;
        let evidence = if let IdentitySupport::Record { record } = &basis {
            vec![record.clone()]
        } else {
            vec![]
        };
        authority.publish_with_file(RecordContent{schema:RECORD_SCHEMA.into(),id:record_id,predecessor:previous.map(|r|r.revision),category:Category::Derived,subject:id.clone(),target:None,inputs:vec![RetainedInput{kind:InputKind::Definition,key:format!("own:{id}"),path:None,digest:definition.clone(),resolver:"canonical:workspace".into()}],evidence,limits:vec!["Whole-project identity reconciliation is complete only while project bytes match the retained project_after body; navigation grants no review or adoption permission.".into()],payload:RecordData::Identity(IdentityData{basis,old_locator:old.clone(),new_locator:new.clone(),definition:definition.clone(),project_before,project_after})},if last{Some(FileChange{path:project.clone(),before:before.clone(),after:after.clone()})}else{None})?;
    }
    Ok(())
}
