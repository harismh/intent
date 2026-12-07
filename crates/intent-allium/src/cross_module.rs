use crate::discovery::{DiscoveredFile, UseTarget};
use allium_parser::{AmbiguousImports, Diagnostic, Finding, Module, ReverseContributions};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

pub struct FileAnalysis {
    pub diagnostics: Vec<Diagnostic>,
    pub findings: Vec<Finding>,
}

struct CrossModuleContext {
    external_refs: HashMap<PathBuf, HashSet<String>>,
    resolved_use_paths: HashMap<PathBuf, HashSet<String>>,
    imported_triggers: HashMap<PathBuf, HashMap<String, HashSet<String>>>,
    imported_entity_fields: HashMap<PathBuf, HashMap<String, HashMap<String, HashSet<String>>>>,
    imported_referenced_triggers: HashMap<PathBuf, HashMap<String, HashSet<String>>>,
    ambiguous_imports: HashMap<PathBuf, AmbiguousImports>,
    reverse_contributions: HashMap<PathBuf, ReverseContributions>,
    imported_entity_statuses: HashMap<PathBuf, HashMap<String, HashSet<String>>>,
    missing_use_paths: HashMap<PathBuf, HashSet<String>>,
}

/// Runs the 3-pass multi-file cross-module analysis matching upstream `allium analyse`.
pub fn run_cross_module_analysis(
    files: &BTreeMap<String, DiscoveredFile>,
) -> BTreeMap<String, FileAnalysis> {
    let ctx = build_cross_module_context(files);
    let no_ambiguity = AmbiguousImports::default();
    let no_reverse = ReverseContributions::default();

    let mut out = BTreeMap::new();
    for (rel_path, df) in files {
        let key = &df.canon_path;
        let external_refs = ctx.external_refs.get(key).cloned().unwrap_or_default();
        let resolved_use_paths = ctx.resolved_use_paths.get(key).cloned().unwrap_or_default();
        let imported_triggers = ctx.imported_triggers.get(key).cloned().unwrap_or_default();
        let imported_entity_fields = ctx
            .imported_entity_fields
            .get(key)
            .cloned()
            .unwrap_or_default();
        let ambiguous = ctx.ambiguous_imports.get(key).unwrap_or(&no_ambiguity);
        let reverse = ctx.reverse_contributions.get(key).unwrap_or(&no_reverse);
        let imported_referenced_triggers = ctx
            .imported_referenced_triggers
            .get(key)
            .cloned()
            .unwrap_or_default();
        let imported_entity_statuses = ctx
            .imported_entity_statuses
            .get(key)
            .cloned()
            .unwrap_or_default();
        let missing_use_paths = ctx.missing_use_paths.get(key).cloned().unwrap_or_default();

        let analyse_result = allium_parser::analyse_with_cross_module(
            &df.parse_result.module,
            &df.source,
            &external_refs,
            &resolved_use_paths,
            &imported_triggers,
            &imported_entity_fields,
            ambiguous,
            reverse,
            &imported_referenced_triggers,
            &imported_entity_statuses,
            &missing_use_paths,
        );

        out.insert(
            rel_path.clone(),
            FileAnalysis {
                diagnostics: analyse_result.diagnostics,
                findings: analyse_result.findings,
            },
        );
    }
    out
}

fn build_cross_module_context(files: &BTreeMap<String, DiscoveredFile>) -> CrossModuleContext {
    let declared: HashMap<PathBuf, HashSet<String>> = files
        .values()
        .map(|df| {
            (
                df.canon_path.clone(),
                allium_parser::collect_declared_names(&df.parse_result.module),
            )
        })
        .collect();

    let trigger_outputs: HashMap<PathBuf, HashSet<String>> = files
        .values()
        .map(|df| {
            (
                df.canon_path.clone(),
                allium_parser::collect_trigger_outputs(&df.parse_result.module),
            )
        })
        .collect();

    let entity_field_outputs: HashMap<PathBuf, HashMap<String, HashSet<String>>> = files
        .values()
        .map(|df| {
            (
                df.canon_path.clone(),
                allium_parser::collect_entity_field_schemas(&df.parse_result.module),
            )
        })
        .collect();

    let entity_status_outputs: HashMap<PathBuf, HashMap<String, HashSet<String>>> = files
        .values()
        .map(|df| {
            (
                df.canon_path.clone(),
                allium_parser::collect_entity_status_schemas(&df.parse_result.module),
            )
        })
        .collect();

    let referenced_triggers: HashMap<PathBuf, HashSet<String>> = files
        .values()
        .map(|df| {
            (
                df.canon_path.clone(),
                allium_parser::collect_referenced_trigger_names(&df.parse_result.module),
            )
        })
        .collect();

    let module_by_key: HashMap<PathBuf, &Module> = files
        .values()
        .map(|df| (df.canon_path.clone(), &df.parse_result.module))
        .collect();

    let mut external_refs: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut resolved_use_paths: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut imported_triggers: HashMap<PathBuf, HashMap<String, HashSet<String>>> = HashMap::new();
    let mut imported_referenced_triggers: HashMap<PathBuf, HashMap<String, HashSet<String>>> =
        HashMap::new();
    let mut reverse_contributions: HashMap<PathBuf, ReverseContributions> = HashMap::new();
    let mut imported_entity_fields: HashMap<
        PathBuf,
        HashMap<String, HashMap<String, HashSet<String>>>,
    > = HashMap::new();
    let mut imported_entity_statuses: HashMap<PathBuf, HashMap<String, HashSet<String>>> =
        HashMap::new();
    let mut ambiguous_imports: HashMap<PathBuf, AmbiguousImports> = HashMap::new();
    let mut missing_use_paths: HashMap<PathBuf, HashSet<String>> = HashMap::new();

    for df in files.values() {
        let file_key = &df.canon_path;
        let mut alias_targets: HashMap<&str, PathBuf> = HashMap::new();
        let mut resolved_for_file: HashSet<String> = HashSet::new();
        let mut missing_for_file: HashSet<String> = HashSet::new();

        for ur in &df.use_resolutions {
            match &ur.target {
                UseTarget::Resolved { canon_path, .. } => {
                    resolved_for_file.insert(ur.path_text.clone());
                    if let Some(alias) = &ur.alias {
                        alias_targets.insert(alias.as_str(), canon_path.clone());
                    }
                }
                UseTarget::MissingLocal { .. } | UseTarget::EscapesRoot { .. } => {
                    missing_for_file.insert(ur.path_text.clone());
                }
                UseTarget::ExternalRegistry => {}
            }
        }
        missing_use_paths.insert(file_key.clone(), missing_for_file);

        // 0. Reverse contributions
        for (alias, target_key) in &alias_targets {
            if let Some(target_module) = module_by_key.get(target_key) {
                let contrib = allium_parser::collect_reverse_contributions(
                    &df.parse_result.module,
                    alias,
                    target_module,
                );
                if !contrib.is_empty() {
                    reverse_contributions
                        .entry(target_key.clone())
                        .or_default()
                        .merge(contrib);
                }
            }
        }

        // 1. Qualified references
        let qrefs = allium_parser::collect_qualified_references(&df.parse_result.module);
        for (qualifier, name) in &qrefs {
            if let Some(target_key) = alias_targets.get(qualifier.as_str()) {
                external_refs
                    .entry(target_key.clone())
                    .or_default()
                    .insert(name.clone());
            }
        }

        // 2. Unqualified references
        let all_idents = allium_parser::collect_all_referenced_idents(&df.parse_result.module);
        let local_names = allium_parser::collect_declared_names(&df.parse_result.module);
        let imported_idents: HashSet<&String> = all_idents.difference(&local_names).collect();
        for target_key in alias_targets.values() {
            if let Some(target_decls) = declared.get(target_key) {
                for name in &imported_idents {
                    if target_decls.contains(name.as_str()) {
                        external_refs
                            .entry(target_key.clone())
                            .or_default()
                            .insert((*name).clone());
                    }
                }
            }
        }

        // 3. Imported triggers
        let mut imported_for_file: HashMap<String, HashSet<String>> = HashMap::new();
        for (alias, target_key) in &alias_targets {
            if let Some(triggers) = trigger_outputs.get(target_key) {
                imported_for_file.insert((*alias).to_string(), triggers.clone());
            }
        }
        imported_triggers.insert(file_key.clone(), imported_for_file);

        // 3a. Referenced triggers
        let mut referenced_for_file: HashMap<String, HashSet<String>> = HashMap::new();
        for (alias, target_key) in &alias_targets {
            if let Some(triggers) = referenced_triggers.get(target_key) {
                referenced_for_file.insert((*alias).to_string(), triggers.clone());
            }
        }
        imported_referenced_triggers.insert(file_key.clone(), referenced_for_file);

        // 3b. Imported entity fields
        let mut imported_fields_for_file: HashMap<String, HashMap<String, HashSet<String>>> =
            HashMap::new();
        for (alias, target_key) in &alias_targets {
            if let Some(fields) = entity_field_outputs.get(target_key) {
                imported_fields_for_file.insert((*alias).to_string(), fields.clone());
            }
        }
        imported_entity_fields.insert(file_key.clone(), imported_fields_for_file);

        // 3c. Imported entity status vocabularies
        let mut imported_statuses_for_file: HashMap<String, HashSet<String>> = HashMap::new();
        for target_key in alias_targets.values() {
            if let Some(statuses) = entity_status_outputs.get(target_key) {
                for (entity, values) in statuses {
                    imported_statuses_for_file
                        .entry(entity.clone())
                        .or_default()
                        .extend(values.iter().cloned());
                }
            }
        }
        imported_entity_statuses.insert(file_key.clone(), imported_statuses_for_file);

        // 4. Ambiguous imports
        let mut name_sources: HashMap<&String, BTreeMap<&PathBuf, &str>> = HashMap::new();
        let mut trigger_sources: HashMap<&String, BTreeMap<&PathBuf, &str>> = HashMap::new();
        for (alias, target_key) in &alias_targets {
            if let Some(decls) = declared.get(target_key) {
                for name in decls {
                    let by_target = name_sources.entry(name).or_default();
                    let entry = by_target.entry(target_key).or_insert(alias);
                    if *alias < *entry {
                        *entry = alias;
                    }
                }
            }
            if let Some(triggers) = trigger_outputs.get(target_key) {
                for name in triggers {
                    let by_target = trigger_sources.entry(name).or_default();
                    let entry = by_target.entry(target_key).or_insert(alias);
                    if *alias < *entry {
                        *entry = alias;
                    }
                }
            }
        }
        let collapse = |sources: HashMap<&String, BTreeMap<&PathBuf, &str>>| -> HashMap<String, Vec<String>> {
            sources
                .into_iter()
                .filter(|(_, by_target)| by_target.len() >= 2)
                .map(|(name, by_target)| {
                    let mut aliases: Vec<String> =
                        by_target.values().map(|a| a.to_string()).collect();
                    aliases.sort();
                    (name.clone(), aliases)
                })
                .collect()
        };
        ambiguous_imports.insert(
            file_key.clone(),
            AmbiguousImports {
                names: collapse(name_sources),
                triggers: collapse(trigger_sources),
            },
        );

        resolved_use_paths.insert(file_key.clone(), resolved_for_file);
    }

    CrossModuleContext {
        external_refs,
        resolved_use_paths,
        imported_triggers,
        imported_entity_fields,
        imported_referenced_triggers,
        ambiguous_imports,
        reverse_contributions,
        imported_entity_statuses,
        missing_use_paths,
    }
}
