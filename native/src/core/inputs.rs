use super::{
    authority,
    store::{self, Store},
    types::*,
};
use crate::{util, Result};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Compare the entire producing method's dependency set before projecting scope.
pub fn compare_dependencies(
    expected: &[RetainedInput],
    current: &[RetainedInput],
) -> Vec<DependencyChange> {
    let old: BTreeMap<_, _> = expected
        .iter()
        .map(|i| ((i.kind.clone(), i.key.clone()), i))
        .collect();
    let new: BTreeMap<_, _> = current
        .iter()
        .map(|i| ((i.kind.clone(), i.key.clone()), i))
        .collect();
    let mut keys: Vec<_> = old.keys().chain(new.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|(kind, key)| {
            let a = old.get(&(kind.clone(), key.clone()));
            let b = new.get(&(kind.clone(), key.clone()));
            (a != b).then(|| DependencyChange {
                kind,
                key,
                expected_digest: a.map(|i| i.digest.clone()),
                current_digest: b.map(|i| i.digest.clone()),
            })
        })
        .collect()
}

pub fn same_dependencies<T: Serialize, U: Serialize>(expected: &T, current: &U) -> bool {
    match (store::canonical(expected), store::canonical(current)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub(crate) fn file_input(
    context: &AuthorityContext,
    kind: InputKind,
    key: String,
    path: &Path,
) -> Result<RetainedInput> {
    let absolute = fs::canonicalize(if path.is_absolute() {
        path.to_path_buf()
    } else {
        context.root.join(path)
    })?;
    store::require(
        absolute.is_file(),
        "A retained file input must be a regular file",
    )?;
    let within = absolute.strip_prefix(&context.root).ok();
    Ok(RetainedInput {
        kind,
        key,
        path: Some(within.unwrap_or(&absolute).to_string_lossy().into_owned()),
        digest: util::sha256(&fs::read(&absolute)?),
        resolver: if within.is_some() {
            "workspace".into()
        } else {
            "external".into()
        },
    })
}

pub(crate) fn capture(store: &Store, selections: &[InputSelection]) -> Result<Vec<RetainedInput>> {
    let context = store.context()?;
    let mut inputs = Vec::new();
    for selection in selections {
        store::nonempty(&selection.key, "Input key")?;
        let input = if matches!(
            selection.kind,
            InputKind::Definition | InputKind::Candidate | InputKind::AcceptedBasis
        ) {
            authority::capture_canonical(&context, &selection.kind, &selection.key)?
        } else if let Some(path) = &selection.path {
            let input = file_input(
                &context,
                selection.kind.clone(),
                selection.key.clone(),
                Path::new(path),
            )?;
            let absolute = if input.resolver == "workspace" {
                context.root.join(input.path.as_ref().unwrap())
            } else {
                PathBuf::from(input.path.as_ref().unwrap())
            };
            store.put_body(&fs::read(absolute)?, "application/octet-stream")?;
            input
        } else if matches!(selection.kind, InputKind::Requirement | InputKind::Decision) {
            if let Some(record) = store.head_record(&selection.key)? {
                let valid = matches!(
                    (&selection.kind, &record.content.payload),
                    (InputKind::Requirement, RecordData::Requirement(_))
                        | (InputKind::Decision, RecordData::Decision(_))
                );
                store::require(valid, "Input reference points to the wrong record kind")?;
                RetainedInput {
                    kind: selection.kind.clone(),
                    key: selection.key.clone(),
                    path: None,
                    digest: record.revision,
                    resolver: "record:workspace".into(),
                }
            } else {
                authority::capture_canonical(&context, &selection.kind, &selection.key)?
            }
        } else {
            authority::capture_canonical(&context, &selection.kind, &selection.key)?
        };
        inputs.push(input);
    }
    normalize(inputs)
}

pub(crate) fn normalize(mut inputs: Vec<RetainedInput>) -> Result<Vec<RetainedInput>> {
    inputs.sort();
    inputs.dedup();
    for pair in inputs.windows(2) {
        store::require(
            pair[0].kind != pair[1].kind || pair[0].key != pair[1].key,
            "Conflicting dependency selections for one kind and key",
        )?;
    }
    Ok(inputs)
}

pub(crate) fn recapture(
    context: &AuthorityContext,
    store: Option<&Store>,
    input: &RetainedInput,
) -> Result<RetainedInput> {
    if input.resolver == "workspace" || input.resolver == "external" {
        let path = input
            .path
            .as_deref()
            .ok_or_else(|| store::invalid("File input has no path"))?;
        return file_input(
            context,
            input.kind.clone(),
            input.key.clone(),
            Path::new(path),
        );
    }
    if input.resolver == "record:workspace" {
        let store =
            store.ok_or_else(|| store::invalid("Record input requires its store authority"))?;
        let record = store
            .head_record(&input.key)?
            .ok_or_else(|| store::invalid("Retained input record is missing"))?;
        return Ok(RetainedInput {
            digest: record.revision,
            ..input.clone()
        });
    }
    if input.resolver == "invocation:workspace" {
        let store = store.ok_or_else(|| {
            store::invalid("Invocation input requires its original retained body")
        })?;
        let mut invocation: serde_json::Value =
            serde_json::from_slice(&store.body_by_digest(&input.digest)?)?;
        if invocation.get("execution_context").is_some() {
            let cwd = context.root.join(invocation["cwd"].as_str().ok_or_else(|| {
                store::invalid("Retained invocation lacks its working directory")
            })?);
            invocation["execution_context"] =
                crate::execution_context::capture(&cwd, &invocation["argv"], None)?;
            return Ok(RetainedInput {
                digest: store::hash(&invocation)?,
                ..input.clone()
            });
        }
        return Ok(input.clone());
    }
    if input.resolver == "correction:workspace" {
        let output = std::process::Command::new("git")
            .args([
                "rev-parse",
                "--verify",
                &format!("{}^{{commit}}", input.key),
            ])
            .current_dir(crate::execution_context::git_authority(&context.root)?)
            .output()?;
        store::require(
            output.status.success(),
            "Retained correcting commit is missing",
        )?;
        let digest = String::from_utf8(output.stdout)
            .map_err(|e| store::invalid(e.to_string()))?
            .trim()
            .to_owned();
        return Ok(RetainedInput {
            digest,
            ..input.clone()
        });
    }
    authority::capture_canonical(context, &input.kind, &input.key)
}

pub(crate) fn recapture_all(
    context: &AuthorityContext,
    store: Option<&Store>,
    inputs: &[RetainedInput],
) -> Vec<RetainedInput> {
    let canonical: Vec<_> = inputs
        .iter()
        .filter(|i| i.resolver == "canonical:workspace")
        .cloned()
        .collect();
    let mut current = if canonical.is_empty() {
        Vec::new()
    } else {
        authority::capture_many(context, &canonical).unwrap_or_default()
    };
    current.extend(
        inputs
            .iter()
            .filter(|i| i.resolver != "canonical:workspace")
            .filter_map(|i| recapture(context, store, i).ok()),
    );
    current
}

/// One read boundary recaptures every supporting claim's complete dependency set
/// before any caller projects subject/target scope.
pub(crate) struct Currentness<'a> {
    store: &'a Store,
    records: BTreeMap<RecordReference, Record>,
    current: BTreeMap<RetainedInput, Option<RetainedInput>>,
    canonical: Vec<RetainedInput>,
}

fn support_references(store: &Store, record: &Record) -> Result<Vec<RecordReference>> {
    let mut references = Vec::new();
    for reference in &record.content.evidence {
        let support = store.record(reference)?;
        // A finding cited by its resolving review is historical counterexample
        // provenance, not an assertion that the old finding must remain its head.
        if matches!(
            support.content.payload,
            RecordData::TestObservation(_)
                | RecordData::TestReview(_)
                | RecordData::ImplementationReview(_)
                | RecordData::Decision(_)
                | RecordData::Requirement(_)
        ) {
            references.push(reference.clone());
        }
    }
    if let RecordData::Finding(data) = &record.content.payload {
        if let Some(decision) = data.disposition.as_ref().and_then(|d| d.decision.as_ref()) {
            references.push(decision.clone());
        }
    }
    references.sort();
    references.dedup();
    Ok(references)
}

impl<'a> Currentness<'a> {
    pub(crate) fn new(store: &'a Store, selections: &[Record]) -> Result<Self> {
        let context = store.context()?;
        let mut records = BTreeMap::new();
        let mut pending = selections.to_vec();
        while let Some(record) = pending.pop() {
            let reference = record.reference();
            if records.contains_key(&reference) {
                continue;
            }
            for support in support_references(store, &record)? {
                pending.push(store.record(&support)?);
            }
            records.insert(reference, record);
        }
        let inputs: BTreeSet<_> = records
            .values()
            .flat_map(|r| r.content.inputs.iter().cloned())
            .collect();
        let selections: Vec<_> = inputs
            .iter()
            .filter(|i| i.resolver == "canonical:workspace")
            .cloned()
            .collect();
        let canonical = if selections.is_empty() {
            Vec::new()
        } else {
            authority::capture_many(&context, &selections).unwrap_or_default()
        };
        let current = inputs
            .into_iter()
            .filter(|i| i.resolver != "canonical:workspace")
            .map(|i| {
                let captured = recapture(&context, Some(store), &i).ok();
                (i, captured)
            })
            .collect();
        Ok(Self {
            store,
            records,
            current,
            canonical,
        })
    }

    fn own_diagnostics(&self, record: &Record) -> Vec<Diagnostic> {
        let selected: BTreeSet<_> = record
            .content
            .inputs
            .iter()
            .filter(|i| i.resolver == "canonical:workspace")
            .map(|i| (i.kind.clone(), i.key.clone()))
            .collect();
        let review_prefixes: BTreeSet<_> = record
            .content
            .inputs
            .iter()
            .filter(|i| i.resolver == "canonical:workspace")
            .filter_map(|i| {
                i.key
                    .strip_prefix("review:")
                    .and_then(|v| v.split_once(':'))
                    .map(|(id, _)| format!("review:{id}:"))
            })
            .collect();
        let mut current: Vec<_> = self
            .canonical
            .iter()
            .filter(|i| {
                selected.contains(&(i.kind.clone(), i.key.clone()))
                    || review_prefixes.iter().any(|p| i.key.starts_with(p))
            })
            .cloned()
            .collect();
        current.extend(
            record
                .content
                .inputs
                .iter()
                .filter_map(|i| self.current.get(i).cloned().flatten()),
        );
        let mut diagnostics = changes_diagnostics(
            &record.content.inputs,
            &current,
            &record.content.subject,
            record.content.target.as_deref(),
            Some(record.reference()),
        );
        if !self.store.current_head(record) {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::Contradicted,
                subject: record.content.subject.clone(),
                target: record.content.target.clone(),
                record: Some(record.reference()),
                input: None,
                expected_digest: Some(record.revision.clone()),
                current_digest: self.store.head.records.get(&record.content.id).cloned(),
                explanation: "A later record revision is the current authority".into(),
                next_action: "Use the current record head".into(),
            });
        }
        diagnostics
    }

    pub(crate) fn diagnostics(&self, record: &Record) -> Result<Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        let mut pending = vec![record.reference()];
        let mut seen = BTreeSet::new();
        while let Some(reference) = pending.pop() {
            if !seen.insert(reference.clone()) {
                continue;
            }
            let record = self
                .records
                .get(&reference)
                .ok_or_else(|| store::invalid("Currentness frame lacks the selected record"))?;
            diagnostics.extend(self.own_diagnostics(record));
            pending.extend(support_references(self.store, record)?);
        }
        let mut keyed = diagnostics
            .into_iter()
            .map(|d| Ok((store::canonical(&d)?, d)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        Ok(std::mem::take(&mut keyed).into_values().collect())
    }
}

pub(crate) fn record_diagnostics(store: &Store, record: &Record) -> Result<Vec<Diagnostic>> {
    Currentness::new(store, std::slice::from_ref(record))?.diagnostics(record)
}

pub fn inputs_current(root: &Path, inputs: &[RetainedInput]) -> Result<Vec<Diagnostic>> {
    let context = AuthorityContext {
        root: fs::canonicalize(root)?,
        project: root
            .join("project.json")
            .is_file()
            .then(|| root.join("project.json")),
    };
    let store = if root.join("intent-records/HEAD").is_file() {
        Some(Store::load(&root.join("intent-records"))?)
    } else {
        None
    };
    let current = recapture_all(&context, store.as_ref(), inputs);
    Ok(changes_diagnostics(inputs, &current, "", None, None))
}

fn changes_diagnostics(
    expected: &[RetainedInput],
    current: &[RetainedInput],
    subject: &str,
    target: Option<&str>,
    record: Option<RecordReference>,
) -> Vec<Diagnostic> {
    compare_dependencies(expected, current)
        .into_iter()
        .map(|change| Diagnostic {
            code: if change.current_digest.is_none() {
                DiagnosticCode::Missing
            } else {
                DiagnosticCode::Stale
            },
            subject: subject.into(),
            target: target.map(str::to_owned),
            record: record.clone(),
            input: expected
                .iter()
                .find(|i| i.kind == change.kind && i.key == change.key)
                .cloned(),
            expected_digest: change.expected_digest,
            current_digest: change.current_digest,
            explanation: format!(
                "Retained {:?} dependency {} is no longer current",
                change.kind, change.key
            ),
            next_action: "Recapture the complete producing method and review the changed input"
                .into(),
        })
        .collect()
}
