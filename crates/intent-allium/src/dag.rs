use crate::cross_module::FileAnalysis;
use crate::discovery::{DiscoveredFile, DiscoveryOutput, UseTarget};
use crate::normalize::{declaration_own_hash, obligation_derivation_hash};
use crate::test_plan;
use allium_parser::ast::*;
use allium_parser::diagnostic::Severity;
use allium_parser::lexer::SourceMap;
use allium_parser::{Module, Span};
use intent_jcs::Digest;
use intent_model::{
    AlliumSnapshot, DeclarationInfo, DeclarationKind, IntentError, MeaningStatus, ObligationId,
    ObligationOrigin, PlannedObligation, Result, SemanticEdge, SourceAnchor, SpecDiagnostic,
    SpecSeverity, SubjectId, ToolchainProvenance, WorkspaceConfig,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Clone, Debug)]
struct DeclEntry {
    id: SubjectId,
    rel_file: String,
    locator: String,
    name: String,
    kind: DeclarationKind,
    behavioral: bool,
    source: SourceAnchor,
    own_hash: Digest,
    open_questions: Vec<String>,
    obligations: Vec<PlannedObligation>,
    local_diagnostics: Vec<SpecDiagnostic>,
    unresolved_use: bool,
    /// Index into `file.parse_result.module.declarations`, `None` for `Module`.
    ast_decl_index: Option<usize>,
}

type GivenBinding = (SubjectId, Vec<(Option<String>, String)>);

struct FileSymbolTable {
    module_id: SubjectId,
    use_by_alias: HashMap<String, (SubjectId, Option<String>)>,
    named_decls: HashMap<String, Vec<SubjectId>>,
    config_ids: Vec<SubjectId>,
    given_ids: Vec<SubjectId>,
    given_bindings: HashMap<String, GivenBinding>,
    open_question_ids: Vec<SubjectId>,
    emitted_triggers: HashMap<String, Vec<SubjectId>>,
    listened_triggers: HashMap<String, Vec<SubjectId>>,
    surface_param_types: HashMap<String, Vec<(Option<String>, String)>>,
    entity_statuses: HashMap<String, HashSet<String>>,
    behavioral_ids: Vec<SubjectId>,
    all_non_module_ids: Vec<SubjectId>,
}

pub fn build_snapshot(
    toolchain: ToolchainProvenance,
    config: &WorkspaceConfig,
    discovery: &DiscoveryOutput,
    analyses: &BTreeMap<String, FileAnalysis>,
) -> Result<AlliumSnapshot> {
    let mut entries: BTreeMap<SubjectId, DeclEntry> = BTreeMap::new();
    let mut locator_to_id: HashMap<String, SubjectId> = HashMap::new();
    let mut file_tables: BTreeMap<String, FileSymbolTable> = BTreeMap::new();
    let mut any_parse_errors = false;

    for (rel_path, df) in &discovery.files {
        if df
            .parse_result
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        {
            any_parse_errors = true;
        }
        let analysis = analyses
            .get(rel_path)
            .expect("missing file analysis for discovered file");
        let table = collect_file_declarations(
            rel_path,
            df,
            analysis,
            config,
            &mut entries,
            &mut locator_to_id,
        )?;
        file_tables.insert(rel_path.clone(), table);
    }

    if !any_parse_errors {
        for alias_locator in config.aliases.keys() {
            if !locator_to_id.contains_key(alias_locator) {
                return Err(IntentError::InvalidInput(format!(
                    "Stale alias in config.aliases matches no discovered declaration: {alias_locator}"
                )));
            }
        }
    }

    // Attach diagnostics & analyse findings to enclosing declarations (or module fallback).
    let mut module_diagnostics = Vec::new();
    for (rel_path, df) in &discovery.files {
        let analysis = analyses.get(rel_path).unwrap();
        let table = file_tables.get(rel_path).unwrap();
        attach_file_diagnostics(
            rel_path,
            df,
            analysis,
            table,
            &mut entries,
            &mut module_diagnostics,
        );
    }

    // Build directional symbol-level + reverse-contribution edges.
    let mut edges: BTreeSet<(SubjectId, SubjectId, String)> = BTreeSet::new();
    let mut adj: BTreeMap<SubjectId, BTreeSet<SubjectId>> = BTreeMap::new();
    for id in entries.keys() {
        adj.insert(id.clone(), BTreeSet::new());
    }

    build_dependency_edges(discovery, &file_tables, &entries, &mut edges, &mut adj);

    // Compute transitive closure, closure_hash, and MeaningStatus propagation.
    let mut declarations: BTreeMap<SubjectId, DeclarationInfo> = BTreeMap::new();
    for (id, entry) in &entries {
        let closure = compute_closure(id, &adj);
        let mut closure_hashes: BTreeMap<&SubjectId, &Digest> = BTreeMap::new();
        for member in &closure {
            if let Some(m_entry) = entries.get(member) {
                closure_hashes.insert(member, &m_entry.own_hash);
            }
        }
        let closure_hash = intent_jcs::digest_of(&closure_hashes)?;

        let (meaning, diagnostics) = propagate_meaning_and_diagnostics(id, &closure, &adj, &entries);

        let direct_dependencies = adj.get(id).cloned().unwrap_or_default();

        declarations.insert(
            id.clone(),
            DeclarationInfo {
                id: id.clone(),
                locator: entry.locator.clone(),
                name: entry.name.clone(),
                kind: entry.kind,
                behavioral: entry.behavioral,
                source: entry.source.clone(),
                own_hash: entry.own_hash.clone(),
                direct_dependencies,
                closure,
                closure_hash,
                meaning,
                open_questions: entry.open_questions.clone(),
                diagnostics,
                obligations: entry.obligations.clone(),
            },
        );
    }

    let relations: Vec<SemanticEdge> = edges
        .into_iter()
        .map(|(from, to, relation)| SemanticEdge { from, to, relation })
        .collect();

    sort_diagnostics(&mut module_diagnostics);

    let files = discovery.file_hashes.clone();
    let unlinked_spec_files = discovery.unlinked_spec_files.clone();
    let fingerprint = intent_jcs::digest_of(&(
        &toolchain,
        &files,
        &declarations,
        &relations,
        &module_diagnostics,
        &unlinked_spec_files,
    ))?;

    Ok(AlliumSnapshot {
        toolchain,
        files,
        declarations,
        relations,
        module_diagnostics,
        unlinked_spec_files,
        fingerprint,
    })
}

fn collect_file_declarations(
    rel_path: &str,
    df: &DiscoveredFile,
    _analysis: &FileAnalysis,
    config: &WorkspaceConfig,
    entries: &mut BTreeMap<SubjectId, DeclEntry>,
    locator_to_id: &mut HashMap<String, SubjectId>,
) -> Result<FileSymbolTable> {
    let module = &df.parse_result.module;
    let source_map = SourceMap::new(&df.source);

    let module_selector = "Module".to_string();
    let module_locator = format!("{rel_path}#{module_selector}");
    let module_id = resolve_subject_id(&module_locator, config)?;
    let module_own_hash = declaration_own_hash(
        module.version,
        DeclarationKind::Module,
        serde_json::json!({
            "version": module.version,
            "file": rel_path,
        }),
    )?;

    let (m_line, m_col) = source_map.line_col(module.span.start);
    insert_decl_entry(
        entries,
        locator_to_id,
        DeclEntry {
            id: module_id.clone(),
            rel_file: rel_path.to_string(),
            locator: module_locator,
            name: rel_path.to_string(),
            kind: DeclarationKind::Module,
            behavioral: false,
            source: SourceAnchor {
                file: rel_path.to_string(),
                line: m_line + 1,
                column: m_col + 1,
                byte_start: module.span.start,
                byte_end: module.span.end,
                selector: module_selector,
            },
            own_hash: module_own_hash,
            open_questions: Vec::new(),
            obligations: Vec::new(),
            local_diagnostics: Vec::new(),
            unresolved_use: false,
            ast_decl_index: None,
        },
    )?;

    let mut table = FileSymbolTable {
        module_id: module_id.clone(),
        use_by_alias: HashMap::new(),
        named_decls: HashMap::new(),
        config_ids: Vec::new(),
        given_ids: Vec::new(),
        given_bindings: HashMap::new(),
        open_question_ids: Vec::new(),
        emitted_triggers: HashMap::new(),
        listened_triggers: HashMap::new(),
        surface_param_types: HashMap::new(),
        entity_statuses: HashMap::new(),
        behavioral_ids: Vec::new(),
        all_non_module_ids: Vec::new(),
    };

    let mut unnamed_counts: HashMap<&'static str, usize> = HashMap::new();
    let mut use_path_counts: HashMap<String, usize> = HashMap::new();
    let mut use_idx = 0usize;

    for (decl_idx, decl) in module.declarations.iter().enumerate() {
        let mut open_questions = Vec::new();
        let mut unresolved_use = false;
        let (kind, selector, display_name, span) = match decl {
            Decl::Block(b) => {
                collect_block_open_questions(&b.items, &mut open_questions);
                let (kind, prefix) = match b.kind {
                    BlockKind::Entity => (DeclarationKind::Entity, "Entity"),
                    BlockKind::ExternalEntity => {
                        (DeclarationKind::ExternalEntity, "ExternalEntity")
                    }
                    BlockKind::Value => (DeclarationKind::Value, "Value"),
                    BlockKind::Enum => (DeclarationKind::Enum, "Enum"),
                    BlockKind::Rule => (DeclarationKind::Rule, "Rule"),
                    BlockKind::Surface => (DeclarationKind::Surface, "Surface"),
                    BlockKind::Contract => (DeclarationKind::Contract, "Contract"),
                    BlockKind::Invariant => (DeclarationKind::Invariant, "Invariant"),
                    BlockKind::Actor => (DeclarationKind::Actor, "Actor"),
                    BlockKind::Config => (DeclarationKind::Config, "Config"),
                    BlockKind::Given => (DeclarationKind::Config, "Given"),
                };
                let (sel, name) = match &b.name {
                    Some(n) => (format!("{prefix}:{}", n.name), n.name.clone()),
                    None => {
                        let ord = unnamed_counts.entry(prefix).or_insert(0);
                        let cur = *ord;
                        *ord += 1;
                        (format!("{prefix}:{cur}"), format!("{prefix}:{cur}"))
                    }
                };
                (kind, sel, name, b.span)
            }
            Decl::Variant(v) => {
                collect_block_open_questions(&v.items, &mut open_questions);
                (
                    DeclarationKind::Variant,
                    format!("Variant:{}", v.name.name),
                    v.name.name.clone(),
                    v.span,
                )
            }
            Decl::Default(d) => (
                DeclarationKind::Default,
                format!("Default:{}", d.name.name),
                d.name.name.clone(),
                d.span,
            ),
            Decl::Use(u) => {
                let p = u.path.text();
                let count = use_path_counts.entry(p.clone()).or_insert(0);
                let sel = if *count == 0 {
                    format!("Use:{p}")
                } else {
                    format!("Use:{p}@{count}")
                };
                *count += 1;

                if let Some(ur) = df.use_resolutions.get(use_idx) {
                    unresolved_use = !matches!(ur.target, UseTarget::Resolved { .. });
                }
                use_idx += 1;

                (DeclarationKind::Use, sel, p, u.span)
            }
            Decl::Deferred(d) => {
                let d_name = expr_dotted_name(&d.path).unwrap_or_else(|| {
                    let ord = unnamed_counts.entry("Deferred").or_insert(0);
                    let cur = *ord;
                    *ord += 1;
                    cur.to_string()
                });
                (
                    DeclarationKind::Deferred,
                    format!("Deferred:{d_name}"),
                    d_name,
                    d.span,
                )
            }
            Decl::OpenQuestion(q) => {
                let text = q.text.text();
                open_questions.push(text.clone());
                let ord = unnamed_counts.entry("OpenQuestion").or_insert(0);
                let cur = *ord;
                *ord += 1;
                (
                    DeclarationKind::OpenQuestion,
                    format!("OpenQuestion:{cur}"),
                    text,
                    q.span,
                )
            }
            Decl::Invariant(inv) => (
                DeclarationKind::Invariant,
                format!("Invariant:{}", inv.name.name),
                inv.name.name.clone(),
                inv.span,
            ),
        };

        let locator = format!("{rel_path}#{selector}");
        let id = resolve_subject_id(&locator, config)?;
        let own_hash = declaration_own_hash(module.version, kind, serde_json::to_value(decl)?)?;
        let behavioral = kind.is_behavioral();
        let (line, col) = source_map.line_col(span.start);

        let mut obligations = Vec::new();
        if behavioral {
            obligations.push(PlannedObligation {
                id: ObligationId::new("behavior")?,
                origin: ObligationOrigin::DeclarationReview,
                category: "declaration".into(),
                description: format!("Whole-declaration semantic review for {display_name}"),
                derivation_hash: own_hash.clone(),
            });
        }

        let mut local_diagnostics = Vec::new();
        if let Decl::Use(_) = decl {
            // Find matching UseResolution by span
            if let Some(ur) = df.use_resolutions.iter().find(|r| r.span == span) {
                let (u_line, u_col) = source_map.line_col(ur.path_span.start);
                match &ur.target {
                    UseTarget::Resolved { rel_path: tgt, .. } => {
                        if let Some(alias) = &ur.alias {
                            table
                                .use_by_alias
                                .insert(alias.clone(), (id.clone(), Some(tgt.clone())));
                        }
                    }
                    UseTarget::MissingLocal { reason } => {
                        if let Some(alias) = &ur.alias {
                            table.use_by_alias.insert(alias.clone(), (id.clone(), None));
                        }
                        local_diagnostics.push(SpecDiagnostic {
                            code: "intent.use.missingImport".into(),
                            severity: SpecSeverity::Error,
                            message: reason.clone(),
                            file: rel_path.to_string(),
                            line: u_line + 1,
                            column: u_col + 1,
                            dependency_path: Vec::new(),
                        });
                    }
                    UseTarget::EscapesRoot { reason } => {
                        if let Some(alias) = &ur.alias {
                            table.use_by_alias.insert(alias.clone(), (id.clone(), None));
                        }
                        local_diagnostics.push(SpecDiagnostic {
                            code: "intent.use.escapesRoot".into(),
                            severity: SpecSeverity::Error,
                            message: reason.clone(),
                            file: rel_path.to_string(),
                            line: u_line + 1,
                            column: u_col + 1,
                            dependency_path: Vec::new(),
                        });
                    }
                    UseTarget::ExternalRegistry => {
                        if let Some(alias) = &ur.alias {
                            table.use_by_alias.insert(alias.clone(), (id.clone(), None));
                        }
                    }
                }
            }
        }

        insert_decl_entry(
            entries,
            locator_to_id,
            DeclEntry {
                id: id.clone(),
                rel_file: rel_path.to_string(),
                locator,
                name: display_name.clone(),
                kind,
                behavioral,
                source: SourceAnchor {
                    file: rel_path.to_string(),
                    line: line + 1,
                    column: col + 1,
                    byte_start: span.start,
                    byte_end: span.end,
                    selector,
                },
                own_hash,
                open_questions,
                obligations,
                local_diagnostics,
                unresolved_use,
                ast_decl_index: Some(decl_idx),
            },
        )?;

        table.all_non_module_ids.push(id.clone());
        if behavioral {
            table.behavioral_ids.push(id.clone());
        }

        // Populate symbol tables for intra- and cross-module edge resolution.
        match decl {
            Decl::Block(b) => match b.kind {
                BlockKind::Config => table.config_ids.push(id.clone()),
                BlockKind::Given => {
                    table.given_ids.push(id.clone());
                    for item in &b.items {
                        if let BlockItemKind::Assignment { name, value } = &item.kind {
                            let mut types = Vec::new();
                            collect_type_refs_from_expr(value, &mut types);
                            table
                                .given_bindings
                                .insert(name.name.clone(), (id.clone(), types));
                        }
                    }
                }
                BlockKind::Entity => {
                    if let Some(n) = &b.name {
                        table
                            .named_decls
                            .entry(n.name.clone())
                            .or_default()
                            .push(id.clone());
                        let statuses = extract_entity_statuses(b);
                        if !statuses.is_empty() {
                            table.entity_statuses.insert(n.name.clone(), statuses);
                        }
                    }
                }
                BlockKind::ExternalEntity
                | BlockKind::Value
                | BlockKind::Enum
                | BlockKind::Actor
                | BlockKind::Contract
                | BlockKind::Invariant => {
                    if let Some(n) = &b.name {
                        table
                            .named_decls
                            .entry(n.name.clone())
                            .or_default()
                            .push(id.clone());
                    }
                }
                BlockKind::Rule => {
                    if let Some(n) = &b.name {
                        table
                            .named_decls
                            .entry(n.name.clone())
                            .or_default()
                            .push(id.clone());
                    }
                    for trig in extract_rule_emitted_triggers(b) {
                        if trig.0.is_none() {
                            table
                                .emitted_triggers
                                .entry(trig.1)
                                .or_default()
                                .push(id.clone());
                        }
                    }
                    for (qual, trig, _) in extract_rule_when_triggers(b) {
                        if qual.is_none() {
                            table
                                .listened_triggers
                                .entry(trig)
                                .or_default()
                                .push(id.clone());
                        }
                    }
                }
                BlockKind::Surface => {
                    if let Some(n) = &b.name {
                        table
                            .named_decls
                            .entry(n.name.clone())
                            .or_default()
                            .push(id.clone());
                    }
                    collect_surface_param_types(b, &mut table.surface_param_types);
                }
            },
            Decl::Variant(v) => {
                table
                    .named_decls
                    .entry(v.name.name.clone())
                    .or_default()
                    .push(id.clone());
            }
            Decl::Default(d) => {
                table
                    .named_decls
                    .entry(d.name.name.clone())
                    .or_default()
                    .push(id.clone());
            }
            Decl::Invariant(inv) => {
                table
                    .named_decls
                    .entry(inv.name.name.clone())
                    .or_default()
                    .push(id.clone());
            }
            Decl::Deferred(d) => {
                if let Some(root_ident) = extract_leading_ident(&d.path) {
                    table
                        .named_decls
                        .entry(root_ident)
                        .or_default()
                        .push(id.clone());
                }
            }
            Decl::OpenQuestion(_) => {
                table.open_question_ids.push(id.clone());
            }
            Decl::Use(_) => {}
        }
    }

    // Generate test_plan obligations and attach to smallest enclosing behavioral decl (or Module).
    let plan = test_plan::generate_test_plan(module, &df.source);
    let mut attached_by_target: BTreeMap<SubjectId, Vec<test_plan::Obligation>> = BTreeMap::new();

    for ob in plan.obligations {
        let target_id = table
            .behavioral_ids
            .iter()
            .filter_map(|id| {
                let entry = entries.get(id)?;
                if ob.source_span.start >= entry.source.byte_start
                    && ob.source_span.end <= entry.source.byte_end
                {
                    let len = entry.source.byte_end.saturating_sub(entry.source.byte_start);
                    Some((len, id))
                } else {
                    None
                }
            })
            .min_by_key(|(len, _)| *len)
            .map(|(_, id)| id.clone())
            .unwrap_or_else(|| module_id.clone());

        attached_by_target.entry(target_id).or_default().push(ob);
    }

    for (target_id, obs) in attached_by_target {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for ob in &obs {
            *counts.entry(ob.id.clone()).or_insert(0) += 1;
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        let entry = entries.get_mut(&target_id).unwrap();
        for ob in &obs {
            let total = counts[&ob.id];
            let final_id = if total > 1 {
                let idx = seen.entry(ob.id.clone()).or_insert(0);
                *idx += 1;
                format!("{}@{}", ob.id, *idx)
            } else {
                ob.id.clone()
            };
            let category = serde_json::to_value(&ob.category)?
                .as_str()
                .unwrap_or("unknown")
                .to_string();
            entry.obligations.push(PlannedObligation {
                id: ObligationId::new(final_id)?,
                origin: ObligationOrigin::AlliumPlan,
                category,
                description: ob.description.clone(),
                derivation_hash: obligation_derivation_hash(ob)?,
            });
        }
    }

    Ok(table)
}

fn resolve_subject_id(locator: &str, config: &WorkspaceConfig) -> Result<SubjectId> {
    if let Some(alias_id) = config.aliases.get(locator) {
        Ok(alias_id.clone())
    } else {
        SubjectId::new(format!("{}:{locator}", config.namespace))
    }
}

fn insert_decl_entry(
    entries: &mut BTreeMap<SubjectId, DeclEntry>,
    locator_to_id: &mut HashMap<String, SubjectId>,
    entry: DeclEntry,
) -> Result<()> {
    if entries.contains_key(&entry.id) {
        return Err(IntentError::InvalidInput(format!(
            "Duplicate SubjectId '{}' for locator '{}'",
            entry.id, entry.locator
        )));
    }
    locator_to_id.insert(entry.locator.clone(), entry.id.clone());
    entries.insert(entry.id.clone(), entry);
    Ok(())
}

fn attach_file_diagnostics(
    rel_path: &str,
    df: &DiscoveredFile,
    analysis: &FileAnalysis,
    table: &FileSymbolTable,
    entries: &mut BTreeMap<SubjectId, DeclEntry>,
    module_diagnostics: &mut Vec<SpecDiagnostic>,
) {
    let source_map = SourceMap::new(&df.source);

    let parse_diags = df.parse_result.diagnostics.iter().map(|d| (d, true));
    let check_diags = analysis.diagnostics.iter().map(|d| (d, false));

    for (d, is_parse) in parse_diags.chain(check_diags) {
        let (line_0, col_0) = source_map.line_col(d.span.start);
        let code = d
            .code
            .unwrap_or(if is_parse {
                "allium.parse.error"
            } else {
                "allium.diagnostic"
            })
            .to_string();
        let diag = SpecDiagnostic {
            code,
            severity: match d.severity {
                Severity::Error => SpecSeverity::Error,
                Severity::Warning => SpecSeverity::Warning,
                Severity::Info => SpecSeverity::Info,
            },
            message: d.message.clone(),
            file: rel_path.to_string(),
            line: line_0 + 1,
            column: col_0 + 1,
            dependency_path: Vec::new(),
        };

        if let Some(target_id) = find_enclosing_decl(d.span, &table.all_non_module_ids, entries) {
            entries
                .get_mut(&target_id)
                .unwrap()
                .local_diagnostics
                .push(diag);
        } else {
            module_diagnostics.push(diag.clone());
            entries
                .get_mut(&table.module_id)
                .unwrap()
                .local_diagnostics
                .push(diag.clone());
            for id in &table.behavioral_ids {
                entries
                    .get_mut(id)
                    .unwrap()
                    .local_diagnostics
                    .push(diag.clone());
            }
        }
    }

    for finding in &analysis.findings {
        let ftype = finding["type"].as_str().unwrap_or("finding");
        let summary = finding["summary"]
            .as_str()
            .unwrap_or("Allium process analysis finding");
        let code = format!("allium.analyse.{ftype}");

        let mut names: BTreeSet<String> = BTreeSet::new();
        if let Some(arr) = finding["affected_entities"].as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    names.insert(s.to_string());
                }
            }
        }
        for key in ["rule", "rule_a", "rule_b", "invariant"] {
            if let Some(s) = finding[key].as_str() {
                names.insert(s.to_string());
            }
        }
        if let Some(arr) = finding["listening_rules"].as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    names.insert(s.to_string());
                }
            }
        }
        if let Some(s) = finding["requires"]["rule"].as_str() {
            names.insert(s.to_string());
        }

        let mut matched_ids: BTreeSet<SubjectId> = BTreeSet::new();
        for n in &names {
            if let Some(ids) = table.named_decls.get(n) {
                matched_ids.extend(ids.iter().cloned());
            }
        }

        if matched_ids.is_empty() {
            let mod_entry = entries.get_mut(&table.module_id).unwrap();
            let diag = SpecDiagnostic {
                code,
                severity: SpecSeverity::Warning,
                message: summary.to_string(),
                file: rel_path.to_string(),
                line: mod_entry.source.line,
                column: mod_entry.source.column,
                dependency_path: Vec::new(),
            };
            mod_entry.local_diagnostics.push(diag.clone());
            module_diagnostics.push(diag);
        } else {
            for id in matched_ids {
                let entry = entries.get_mut(&id).unwrap();
                entry.local_diagnostics.push(SpecDiagnostic {
                    code: code.clone(),
                    severity: SpecSeverity::Warning,
                    message: summary.to_string(),
                    file: rel_path.to_string(),
                    line: entry.source.line,
                    column: entry.source.column,
                    dependency_path: Vec::new(),
                });
            }
        }
    }
}

fn find_enclosing_decl(
    span: Span,
    candidates: &[SubjectId],
    entries: &BTreeMap<SubjectId, DeclEntry>,
) -> Option<SubjectId> {
    let strict = candidates
        .iter()
        .filter_map(|id| {
            let entry = entries.get(id)?;
            if span.start >= entry.source.byte_start && span.end <= entry.source.byte_end {
                let len = entry.source.byte_end.saturating_sub(entry.source.byte_start);
                Some((len, id))
            } else {
                None
            }
        })
        .min_by_key(|(len, _)| *len)
        .map(|(_, id)| id.clone());

    if strict.is_some() {
        return strict;
    }

    candidates
        .iter()
        .filter_map(|id| {
            let entry = entries.get(id)?;
            if span.start >= entry.source.byte_start && span.start <= entry.source.byte_end {
                let len = entry.source.byte_end.saturating_sub(entry.source.byte_start);
                Some((len, id))
            } else {
                None
            }
        })
        .min_by_key(|(len, _)| *len)
        .map(|(_, id)| id.clone())
}

fn add_edge(
    from: &SubjectId,
    to: &SubjectId,
    relation: &str,
    edges: &mut BTreeSet<(SubjectId, SubjectId, String)>,
    adj: &mut BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) {
    if from == to {
        return;
    }
    edges.insert((from.clone(), to.clone(), relation.to_string()));
    adj.entry(from.clone()).or_default().insert(to.clone());
}

fn build_dependency_edges(
    discovery: &DiscoveryOutput,
    file_tables: &BTreeMap<String, FileSymbolTable>,
    entries: &BTreeMap<SubjectId, DeclEntry>,
    edges: &mut BTreeSet<(SubjectId, SubjectId, String)>,
    adj: &mut BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) {
    // 1. Use -> TargetModule ("imports"), OpenQuestion -> Behavioral & Module ("open_question")
    for (rel_path, table) in file_tables {
        for (use_id, target_opt) in table.use_by_alias.values() {
            if let Some(target_rel) = target_opt {
                if let Some(target_table) = file_tables.get(target_rel) {
                    add_edge(use_id, &target_table.module_id, "imports", edges, adj);
                }
            }
        }
        // Also handle un-aliased `use "./foo.allium"` declarations
        let df = &discovery.files[rel_path];
        for id in &table.all_non_module_ids {
            let entry = &entries[id];
            if entry.kind == DeclarationKind::Use {
                if let Some(ur) = df
                    .use_resolutions
                    .iter()
                    .find(|r| r.span.start == entry.source.byte_start && r.span.end == entry.source.byte_end)
                {
                    if let UseTarget::Resolved {
                        rel_path: target_rel,
                        ..
                    } = &ur.target
                    {
                        if let Some(target_table) = file_tables.get(target_rel) {
                            add_edge(id, &target_table.module_id, "imports", edges, adj);
                        }
                    }
                }
            }
        }

        for oq_id in &table.open_question_ids {
            add_edge(&table.module_id, oq_id, "open_question", edges, adj);
            for beh_id in &table.behavioral_ids {
                add_edge(beh_id, oq_id, "open_question", edges, adj);
            }
        }
    }

    // 2. Per-declaration symbol references (same-file + cross-module)
    for (id, entry) in entries {
        let Some(decl_idx) = entry.ast_decl_index else {
            continue;
        };
        let rel_path = &entry.rel_file;
        let df = &discovery.files[rel_path];
        let decl = &df.parse_result.module.declarations[decl_idx];
        let table = &file_tables[rel_path];

        if matches!(decl, Decl::Use(_) | Decl::OpenQuestion(_)) {
            continue;
        }

        let refs = extract_decl_refs(decl, &table.use_by_alias);

        // 2a. Qualified references (alias/Name or alias.Name)
        for (qual, name) in &refs.qualified {
            if let Some((use_id, target_opt)) = table.use_by_alias.get(qual) {
                add_edge(id, use_id, "references", edges, adj);
                if let Some(target_rel) = target_opt {
                    let target_table = &file_tables[target_rel];
                    resolve_name_or_plural_in_table(
                        id,
                        name,
                        target_table,
                        "references",
                        edges,
                        adj,
                    );
                }
            }
        }

        // 2b. Unqualified / local identifier references
        for ident in &refs.idents {
            if ident == "config" {
                for cfg_id in &table.config_ids {
                    add_edge(id, cfg_id, "references", edges, adj);
                }
                continue;
            }
            if resolve_name_or_plural_in_table(id, ident, table, "references", edges, adj) {
                continue;
            }
            if ident.starts_with(|c: char| c.is_uppercase()) {
                for (use_id, target_opt) in table.use_by_alias.values() {
                    if let Some(target_rel) = target_opt {
                        let target_table = &file_tables[target_rel];
                        if resolve_name_or_plural_in_table(
                            id,
                            ident,
                            target_table,
                            "references",
                            edges,
                            adj,
                        ) {
                            add_edge(id, use_id, "references", edges, adj);
                        }
                    }
                }
            }
        }

        // 2c. Rule-specific dependencies: chained triggers, surface param typing, given & status attribution
        if let Decl::Block(b) = decl {
            if b.kind == BlockKind::Rule {
                for (qual, trig, _params) in &refs.when_triggers {
                    if let Some(q) = qual {
                        if let Some((use_id, Some(target_rel))) = table.use_by_alias.get(q) {
                            add_edge(id, use_id, "references", edges, adj);
                            let target_table = &file_tables[target_rel];
                            if let Some(emitted) = target_table.emitted_triggers.get(trig) {
                                for e_id in emitted {
                                    add_edge(id, e_id, "references", edges, adj);
                                }
                            }
                            if let Some(param_types) = target_table.surface_param_types.get(trig) {
                                for (p_qual, p_type) in param_types {
                                    resolve_type_ref(
                                        id,
                                        p_qual.as_deref(),
                                        p_type,
                                        target_table,
                                        file_tables,
                                        edges,
                                        adj,
                                    );
                                }
                            }
                        }
                    } else {
                        if let Some(emitters) = table.emitted_triggers.get(trig) {
                            for emitter_id in emitters {
                                add_edge(id, emitter_id, "references", edges, adj);
                            }
                        }
                        if let Some(param_types) = table.surface_param_types.get(trig) {
                            for (p_qual, p_type) in param_types {
                                resolve_type_ref(
                                    id,
                                    p_qual.as_deref(),
                                    p_type,
                                    table,
                                    file_tables,
                                    edges,
                                    adj,
                                );
                            }
                        }
                    }
                }

                // Given bindings used in this rule
                for ident in &refs.idents {
                    if let Some((given_id, types)) = table.given_bindings.get(ident) {
                        add_edge(id, given_id, "references", edges, adj);
                        for (t_qual, t_name) in types {
                            resolve_type_ref(
                                id,
                                t_qual.as_deref(),
                                t_name,
                                table,
                                file_tables,
                                edges,
                                adj,
                            );
                        }
                    }
                    // Case-insensitive match to local entity/value/enum (e.g. `invoice` -> `Invoice`)
                    if ident.starts_with(|c: char| c.is_lowercase()) {
                        let cap = capitalize_ascii(ident);
                        if let Some(targets) = table.named_decls.get(&cap) {
                            for t_id in targets {
                                if matches!(
                                    entries[t_id].kind,
                                    DeclarationKind::Entity
                                        | DeclarationKind::ExternalEntity
                                        | DeclarationKind::Value
                                        | DeclarationKind::Enum
                                ) {
                                    add_edge(id, t_id, "references", edges, adj);
                                }
                            }
                        }
                    }
                }

                // Status comparison attribution (`binding.status = value`)
                for status_val in &refs.status_values {
                    let matching: Vec<&String> = table
                        .entity_statuses
                        .iter()
                        .filter(|(_, vals)| vals.contains(status_val))
                        .map(|(ename, _)| ename)
                        .collect();
                    if matching.len() == 1 {
                        if let Some(targets) = table.named_decls.get(matching[0]) {
                            for t_id in targets {
                                add_edge(id, t_id, "references", edges, adj);
                            }
                        }
                    }
                }
            }
        }

        // 2d. Variant <-> Base Entity bidirectional edges
        if let Decl::Variant(v) = decl {
            let mut base_refs = Vec::new();
            collect_type_refs_from_expr(&v.base, &mut base_refs);
            for (b_qual, b_name) in base_refs {
                let mut resolved_bases = Vec::new();
                collect_resolved_type_ref_ids(
                    b_qual.as_deref(),
                    &b_name,
                    table,
                    file_tables,
                    &mut resolved_bases,
                );
                for base_id in resolved_bases {
                    add_edge(id, &base_id, "extends", edges, adj);
                    add_edge(&base_id, id, "variant", edges, adj);
                }
            }
        }

        // 2e. Invariant <-> Entity/Value bidirectional edges
        let is_invariant = matches!(decl, Decl::Invariant(_))
            || matches!(decl, Decl::Block(b) if b.kind == BlockKind::Invariant);
        if is_invariant {
            let referenced_targets: Vec<SubjectId> =
                adj.get(id).cloned().unwrap_or_default().into_iter().collect();
            for target_id in referenced_targets {
                if let Some(target_entry) = entries.get(&target_id) {
                    if matches!(
                        target_entry.kind,
                        DeclarationKind::Entity
                            | DeclarationKind::ExternalEntity
                            | DeclarationKind::Value
                            | DeclarationKind::Variant
                            | DeclarationKind::Enum
                    ) {
                        add_edge(&target_id, id, "invariant", edges, adj);
                    }
                }
            }
        }
    }

    // 3. Targeted cross-module ReverseContributions (per declaration, alias, target module)
    for (importer_rel, df) in &discovery.files {
        let importer_table = &file_tables[importer_rel];
        let importer_module = &df.parse_result.module;

        let surface_decls: Vec<Decl> = importer_module
            .declarations
            .iter()
            .filter(|d| matches!(d, Decl::Block(b) if b.kind == BlockKind::Surface))
            .cloned()
            .collect();

        for (alias, (_use_id, target_opt)) in &importer_table.use_by_alias {
            let Some(target_rel) = target_opt else {
                continue;
            };
            let target_module = &discovery.files[target_rel].parse_result.module;
            let target_table = &file_tables[target_rel];

            for id in &importer_table.all_non_module_ids {
                let entry = &entries[id];
                let Some(decl_idx) = entry.ast_decl_index else {
                    continue;
                };
                let decl = &importer_module.declarations[decl_idx];
                match decl {
                    Decl::Block(b) if b.kind == BlockKind::Surface => {
                        let synth = Module {
                            span: importer_module.span,
                            version: importer_module.version,
                            declarations: vec![decl.clone()],
                        };
                        let contrib = allium_parser::collect_reverse_contributions(
                            &synth,
                            alias,
                            target_module,
                        );
                        for trig in &contrib.provided_triggers {
                            if let Some(listeners) = target_table.listened_triggers.get(trig) {
                                for target_id in listeners {
                                    add_edge(target_id, id, "reverse-contributes", edges, adj);
                                }
                            }
                            if let Some(named) = target_table.named_decls.get(trig) {
                                for target_id in named {
                                    add_edge(target_id, id, "reverse-contributes", edges, adj);
                                }
                            }
                        }
                    }
                    Decl::Block(b) if b.kind == BlockKind::Rule => {
                        let mut decls = surface_decls.clone();
                        decls.push(decl.clone());
                        let synth = Module {
                            span: importer_module.span,
                            version: importer_module.version,
                            declarations: decls,
                        };
                        let contrib = allium_parser::collect_reverse_contributions(
                            &synth,
                            alias,
                            target_module,
                        );
                        let mut target_entities: BTreeSet<String> = BTreeSet::new();
                        target_entities.extend(contrib.assigned_statuses.keys().cloned());
                        target_entities.extend(contrib.witnessed_transitions.keys().cloned());

                        // Also include direct `ensures: alias/Entity.created(...)` even when
                        // the target entity has no `status` field.
                        for (q, ent) in extract_rule_ensures_created(b) {
                            if q.as_deref() == Some(alias.as_str()) {
                                target_entities.insert(ent);
                            }
                        }

                        for ent in target_entities {
                            if let Some(targets) = target_table.named_decls.get(&ent) {
                                for target_id in targets {
                                    add_edge(target_id, id, "reverse-contributes", edges, adj);
                                }
                            }
                        }

                        // Emitted triggers targeting imported listeners: `ensures: alias/Trigger(...)`
                        for (q, trig) in extract_rule_emitted_triggers(b) {
                            if q.as_deref() == Some(alias.as_str()) {
                                if let Some(listeners) = target_table.listened_triggers.get(&trig) {
                                    for target_id in listeners {
                                        add_edge(target_id, id, "reverse-contributes", edges, adj);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn has_name_in_table(name: &str, table: &FileSymbolTable) -> bool {
    table.named_decls.contains_key(name)
        || (name == "config" && !table.config_ids.is_empty())
        || table.emitted_triggers.contains_key(name)
}

fn resolve_name_or_plural_in_table(
    from: &SubjectId,
    name: &str,
    table: &FileSymbolTable,
    relation: &str,
    edges: &mut BTreeSet<(SubjectId, SubjectId, String)>,
    adj: &mut BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) -> bool {
    if has_name_in_table(name, table) {
        resolve_name_in_table(from, name, table, relation, edges, adj);
        return true;
    }
    if name.starts_with(|c: char| c.is_uppercase()) {
        for cand in singular_candidates(name) {
            if table.named_decls.contains_key(&cand) {
                resolve_name_in_table(from, &cand, table, relation, edges, adj);
                return true;
            }
        }
    }
    false
}

fn singular_candidates(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(stem) = name.strip_suffix("ies") {
        if !stem.is_empty() {
            out.push(format!("{stem}y"));
        }
    }
    if let Some(stem) = name.strip_suffix("es") {
        if !stem.is_empty() {
            out.push(stem.to_string());
        }
    }
    if let Some(stem) = name.strip_suffix('s') {
        if !stem.is_empty() {
            out.push(stem.to_string());
        }
    }
    out
}

fn resolve_name_in_table(
    from: &SubjectId,
    name: &str,
    table: &FileSymbolTable,
    relation: &str,
    edges: &mut BTreeSet<(SubjectId, SubjectId, String)>,
    adj: &mut BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) {
    if name == "config" {
        for cfg_id in &table.config_ids {
            add_edge(from, cfg_id, relation, edges, adj);
        }
    }
    if let Some(targets) = table.named_decls.get(name) {
        for t in targets {
            add_edge(from, t, relation, edges, adj);
        }
    }
    if let Some(emitters) = table.emitted_triggers.get(name) {
        for e in emitters {
            add_edge(from, e, relation, edges, adj);
        }
    }
}

fn resolve_type_ref(
    from: &SubjectId,
    qualifier: Option<&str>,
    name: &str,
    local_table: &FileSymbolTable,
    file_tables: &BTreeMap<String, FileSymbolTable>,
    edges: &mut BTreeSet<(SubjectId, SubjectId, String)>,
    adj: &mut BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) {
    if let Some(q) = qualifier {
        if let Some((use_id, target_opt)) = local_table.use_by_alias.get(q) {
            add_edge(from, use_id, "references", edges, adj);
            if let Some(target_rel) = target_opt {
                resolve_name_in_table(from, name, &file_tables[target_rel], "references", edges, adj);
            }
        }
    } else if local_table.named_decls.contains_key(name) {
        resolve_name_in_table(from, name, local_table, "references", edges, adj);
    } else {
        for (use_id, target_opt) in local_table.use_by_alias.values() {
            if let Some(target_rel) = target_opt {
                let target_table = &file_tables[target_rel];
                if has_name_in_table(name, target_table) {
                    add_edge(from, use_id, "references", edges, adj);
                    resolve_name_in_table(from, name, target_table, "references", edges, adj);
                }
            }
        }
    }
}

fn collect_resolved_type_ref_ids(
    qualifier: Option<&str>,
    name: &str,
    local_table: &FileSymbolTable,
    file_tables: &BTreeMap<String, FileSymbolTable>,
    out: &mut Vec<SubjectId>,
) {
    if let Some(q) = qualifier {
        if let Some((_, Some(target_rel))) = local_table.use_by_alias.get(q) {
            if let Some(ids) = file_tables[target_rel].named_decls.get(name) {
                out.extend(ids.iter().cloned());
            }
        }
    } else if let Some(ids) = local_table.named_decls.get(name) {
        out.extend(ids.iter().cloned());
    } else {
        for (_, target_opt) in local_table.use_by_alias.values() {
            if let Some(target_rel) = target_opt {
                if let Some(ids) = file_tables[target_rel].named_decls.get(name) {
                    out.extend(ids.iter().cloned());
                }
            }
        }
    }
}

fn compute_closure(
    start: &SubjectId,
    adj: &BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) -> BTreeSet<SubjectId> {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start.clone());
    queue.push_back(start.clone());
    while let Some(cur) = queue.pop_front() {
        if let Some(neighbors) = adj.get(&cur) {
            for next in neighbors {
                if visited.insert(next.clone()) {
                    queue.push_back(next.clone());
                }
            }
        }
    }
    visited
}

fn shortest_path(
    start: &SubjectId,
    goal: &SubjectId,
    adj: &BTreeMap<SubjectId, BTreeSet<SubjectId>>,
) -> Vec<SubjectId> {
    if start == goal {
        return Vec::new();
    }
    let mut parent: HashMap<SubjectId, SubjectId> = HashMap::new();
    let mut visited: HashSet<SubjectId> = HashSet::new();
    let mut queue: VecDeque<SubjectId> = VecDeque::new();
    visited.insert(start.clone());
    queue.push_back(start.clone());

    while let Some(cur) = queue.pop_front() {
        if let Some(neighbors) = adj.get(&cur) {
            for next in neighbors {
                if visited.insert(next.clone()) {
                    parent.insert(next.clone(), cur.clone());
                    if next == goal {
                        let mut path = vec![goal.clone()];
                        let mut back = cur;
                        while &back != start {
                            path.push(back.clone());
                            back = parent[&back].clone();
                        }
                        path.push(start.clone());
                        path.reverse();
                        return path;
                    }
                    queue.push_back(next.clone());
                }
            }
        }
    }
    vec![start.clone(), goal.clone()]
}

fn propagate_meaning_and_diagnostics(
    self_id: &SubjectId,
    closure: &BTreeSet<SubjectId>,
    adj: &BTreeMap<SubjectId, BTreeSet<SubjectId>>,
    entries: &BTreeMap<SubjectId, DeclEntry>,
) -> (MeaningStatus, Vec<SpecDiagnostic>) {
    let mut has_error = false;
    let mut has_unresolved = false;
    let mut diagnostics = entries[self_id].local_diagnostics.clone();

    for member_id in closure {
        let Some(m) = entries.get(member_id) else {
            continue;
        };
        let m_has_error = m
            .local_diagnostics
            .iter()
            .any(|d| d.severity == SpecSeverity::Error);
        let m_has_warning = m
            .local_diagnostics
            .iter()
            .any(|d| d.severity == SpecSeverity::Warning);
        let m_kind_unresolved = matches!(
            m.kind,
            DeclarationKind::OpenQuestion | DeclarationKind::Deferred
        ) || (m.kind == DeclarationKind::Use && m.unresolved_use)
            || !m.open_questions.is_empty();

        if m_has_error {
            has_error = true;
        }
        if m_has_warning || m_kind_unresolved {
            has_unresolved = true;
        }

        if member_id != self_id {
            let path = shortest_path(self_id, member_id, adj);
            let mut emitted_for_member = false;
            for d in &m.local_diagnostics {
                if matches!(d.severity, SpecSeverity::Error | SpecSeverity::Warning) {
                    let mut cloned = d.clone();
                    cloned.dependency_path = path.clone();
                    diagnostics.push(cloned);
                    emitted_for_member = true;
                }
            }
            if !emitted_for_member && m_kind_unresolved {
                let (code, msg) = if m.kind == DeclarationKind::OpenQuestion
                    || !m.open_questions.is_empty()
                {
                    let q = m
                        .open_questions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| m.name.clone());
                    ("intent.open_question".to_string(), format!("Open question: {q}"))
                } else if m.kind == DeclarationKind::Deferred {
                    (
                        "intent.deferred".to_string(),
                        format!("Deferred specification: {}", m.name),
                    )
                } else {
                    (
                        "intent.use.unresolved".to_string(),
                        format!("Unresolved import: {}", m.name),
                    )
                };
                diagnostics.push(SpecDiagnostic {
                    code,
                    severity: SpecSeverity::Warning,
                    message: msg,
                    file: m.source.file.clone(),
                    line: m.source.line,
                    column: m.source.column,
                    dependency_path: path,
                });
            }
        }
    }

    sort_diagnostics(&mut diagnostics);
    let status = if has_error {
        MeaningStatus::Conflicting
    } else if has_unresolved {
        MeaningStatus::Unresolved
    } else {
        MeaningStatus::Resolved
    };
    (status, diagnostics)
}

fn sort_diagnostics(diags: &mut Vec<SpecDiagnostic>) {
    diags.sort_by(|a, b| {
        (
            &a.file,
            a.line,
            a.column,
            a.severity,
            &a.code,
            &a.message,
            &a.dependency_path,
        )
            .cmp(&(
                &b.file,
                b.line,
                b.column,
                b.severity,
                &b.code,
                &b.message,
                &b.dependency_path,
            ))
    });
    diags.dedup();
}

// ---------------------------------------------------------------------------
// AST Extraction Helpers
// ---------------------------------------------------------------------------

struct DeclRefs {
    qualified: Vec<(String, String)>,
    idents: BTreeSet<String>,
    when_triggers: Vec<(Option<String>, String, Vec<String>)>,
    status_values: Vec<String>,
}

fn extract_decl_refs(
    decl: &Decl,
    use_by_alias: &HashMap<String, (SubjectId, Option<String>)>,
) -> DeclRefs {
    let mut out = DeclRefs {
        qualified: Vec::new(),
        idents: BTreeSet::new(),
        when_triggers: Vec::new(),
        status_values: Vec::new(),
    };

    match decl {
        Decl::Block(b) => {
            let is_contract = b.kind == BlockKind::Contract;
            for item in &b.items {
                walk_item_refs(&item.kind, is_contract, use_by_alias, &mut out);
            }
            if b.kind == BlockKind::Rule {
                out.when_triggers = extract_rule_when_triggers(b);
                out.status_values = extract_rule_status_values(b);
            }
        }
        Decl::Variant(v) => {
            walk_expr_refs(&v.base, false, use_by_alias, &mut out);
            for item in &v.items {
                walk_item_refs(&item.kind, false, use_by_alias, &mut out);
            }
        }
        Decl::Default(d) => {
            if let Some(tn) = &d.type_name {
                if let Some(ta) = &d.type_alias {
                    out.qualified.push((ta.name.clone(), tn.name.clone()));
                } else {
                    out.idents.insert(tn.name.clone());
                }
            }
            walk_expr_refs(&d.value, false, use_by_alias, &mut out);
        }
        Decl::Deferred(d) => {
            walk_expr_refs(&d.path, false, use_by_alias, &mut out);
        }
        Decl::Invariant(inv) => {
            walk_expr_refs(&inv.body, false, use_by_alias, &mut out);
        }
        Decl::Use(_) | Decl::OpenQuestion(_) => {}
    }
    out
}

fn walk_item_refs(
    kind: &BlockItemKind,
    is_contract: bool,
    use_by_alias: &HashMap<String, (SubjectId, Option<String>)>,
    out: &mut DeclRefs,
) {
    match kind {
        BlockItemKind::Clause { value, .. }
        | BlockItemKind::Assignment { value, .. }
        | BlockItemKind::ParamAssignment { value, .. }
        | BlockItemKind::Let { value, .. }
        | BlockItemKind::InvariantBlock { body: value, .. } => {
            walk_expr_refs(value, is_contract, use_by_alias, out);
        }
        BlockItemKind::PathAssignment { path, value } => {
            walk_expr_refs(path, is_contract, use_by_alias, out);
            walk_expr_refs(value, is_contract, use_by_alias, out);
        }
        BlockItemKind::FieldWithWhen { value, .. } => {
            walk_expr_refs(value, is_contract, use_by_alias, out);
        }
        BlockItemKind::ForBlock {
            collection,
            filter,
            items,
            ..
        } => {
            walk_expr_refs(collection, is_contract, use_by_alias, out);
            if let Some(f) = filter {
                walk_expr_refs(f, is_contract, use_by_alias, out);
            }
            for item in items {
                walk_item_refs(&item.kind, is_contract, use_by_alias, out);
            }
        }
        BlockItemKind::IfBlock {
            branches,
            else_items,
        } => {
            for br in branches {
                walk_expr_refs(&br.condition, is_contract, use_by_alias, out);
                for item in &br.items {
                    walk_item_refs(&item.kind, is_contract, use_by_alias, out);
                }
            }
            if let Some(els) = else_items {
                for item in els {
                    walk_item_refs(&item.kind, is_contract, use_by_alias, out);
                }
            }
        }
        BlockItemKind::ContractsClause { entries } => {
            for c in entries {
                if let Some(q) = &c.qualifier {
                    out.qualified.push((q.clone(), c.name.name.clone()));
                } else {
                    out.idents.insert(c.name.name.clone());
                }
            }
        }
        BlockItemKind::EnumVariant { .. }
        | BlockItemKind::OpenQuestion { .. }
        | BlockItemKind::Annotation(_)
        | BlockItemKind::TransitionsBlock(_) => {}
    }
}

fn walk_expr_refs(
    expr: &Expr,
    is_contract: bool,
    use_by_alias: &HashMap<String, (SubjectId, Option<String>)>,
    out: &mut DeclRefs,
) {
    match expr {
        Expr::Ident(id) => {
            out.idents.insert(id.name.clone());
        }
        Expr::QualifiedName(q) => {
            if let Some(qual) = &q.qualifier {
                out.qualified.push((qual.clone(), q.name.clone()));
            } else {
                out.idents.insert(q.name.clone());
            }
        }
        Expr::MemberAccess { object, field, .. } => {
            if let Expr::Ident(obj_id) = object.as_ref() {
                if use_by_alias.contains_key(&obj_id.name) {
                    out.qualified
                        .push((obj_id.name.clone(), field.name.clone()));
                    return;
                }
            }
            walk_expr_refs(object, is_contract, use_by_alias, out);
        }
        Expr::OptionalAccess { object, .. } => {
            walk_expr_refs(object, is_contract, use_by_alias, out);
        }
        Expr::Call { function, args, .. } => {
            walk_expr_refs(function, is_contract, use_by_alias, out);
            for arg in args {
                match arg {
                    CallArg::Positional(e) => walk_expr_refs(e, is_contract, use_by_alias, out),
                    CallArg::Named(n) => walk_expr_refs(&n.value, is_contract, use_by_alias, out),
                }
            }
        }
        Expr::JoinLookup { entity, fields, .. } => {
            walk_expr_refs(entity, is_contract, use_by_alias, out);
            for jf in fields {
                if let Some(v) = &jf.value {
                    walk_expr_refs(v, is_contract, use_by_alias, out);
                }
            }
        }
        Expr::BinaryOp { left, right, .. }
        | Expr::Comparison { left, right, .. }
        | Expr::LogicalOp { left, right, .. }
        | Expr::Pipe { left, right, .. }
        | Expr::NullCoalesce { left, right, .. } => {
            walk_expr_refs(left, is_contract, use_by_alias, out);
            walk_expr_refs(right, is_contract, use_by_alias, out);
        }
        Expr::Not { operand, .. }
        | Expr::Exists { operand, .. }
        | Expr::NotExists { operand, .. }
        | Expr::TypeOptional { inner: operand, .. } => {
            walk_expr_refs(operand, is_contract, use_by_alias, out);
        }
        Expr::In {
            element,
            collection,
            ..
        }
        | Expr::NotIn {
            element,
            collection,
            ..
        } => {
            walk_expr_refs(element, is_contract, use_by_alias, out);
            walk_expr_refs(collection, is_contract, use_by_alias, out);
        }
        Expr::Where {
            source, condition, ..
        }
        | Expr::With {
            source,
            predicate: condition,
            ..
        } => {
            walk_expr_refs(source, is_contract, use_by_alias, out);
            walk_expr_refs(condition, is_contract, use_by_alias, out);
        }
        Expr::WhenGuard {
            action, condition, ..
        } => {
            walk_expr_refs(action, is_contract, use_by_alias, out);
            walk_expr_refs(condition, is_contract, use_by_alias, out);
        }
        Expr::Block { items, .. } => {
            for e in items {
                walk_expr_refs(e, is_contract, use_by_alias, out);
            }
        }
        Expr::Binding { value, .. } | Expr::LetExpr { value, .. } => {
            walk_expr_refs(value, is_contract, use_by_alias, out);
        }
        Expr::Conditional {
            branches,
            else_body,
            ..
        } => {
            for b in branches {
                walk_expr_refs(&b.condition, is_contract, use_by_alias, out);
                walk_expr_refs(&b.body, is_contract, use_by_alias, out);
            }
            if let Some(eb) = else_body {
                walk_expr_refs(eb, is_contract, use_by_alias, out);
            }
        }
        Expr::For {
            collection,
            filter,
            body,
            ..
        } => {
            walk_expr_refs(collection, is_contract, use_by_alias, out);
            if let Some(f) = filter {
                walk_expr_refs(f, is_contract, use_by_alias, out);
            }
            walk_expr_refs(body, is_contract, use_by_alias, out);
        }
        Expr::Lambda { body, .. } => {
            walk_expr_refs(body, is_contract, use_by_alias, out);
        }
        Expr::SetLiteral { elements, .. } | Expr::ListLiteral { elements, .. } => {
            for e in elements {
                walk_expr_refs(e, is_contract, use_by_alias, out);
            }
        }
        Expr::ObjectLiteral { fields, .. } => {
            for f in fields {
                walk_expr_refs(&f.value, is_contract, use_by_alias, out);
            }
        }
        Expr::GenericType { name, args, .. } => {
            walk_expr_refs(name, is_contract, use_by_alias, out);
            for a in args {
                walk_expr_refs(a, is_contract, use_by_alias, out);
            }
        }
        Expr::ProjectionMap { source, field, .. } => {
            walk_expr_refs(source, is_contract, use_by_alias, out);
            if is_contract {
                out.idents.insert(field.name.clone());
            }
        }
        Expr::TransitionsTo {
            subject, new_state, ..
        }
        | Expr::Becomes {
            subject, new_state, ..
        } => {
            walk_expr_refs(subject, is_contract, use_by_alias, out);
            walk_expr_refs(new_state, is_contract, use_by_alias, out);
        }
        Expr::StringLiteral(_)
        | Expr::BacktickLiteral { .. }
        | Expr::NumberLiteral { .. }
        | Expr::BoolLiteral { .. }
        | Expr::Null { .. }
        | Expr::Now { .. }
        | Expr::This { .. }
        | Expr::Within { .. }
        | Expr::DurationLiteral { .. } => {}
    }
}

fn collect_block_open_questions(items: &[BlockItem], out: &mut Vec<String>) {
    for item in items {
        match &item.kind {
            BlockItemKind::OpenQuestion { text } => out.push(text.text()),
            BlockItemKind::ForBlock { items: inner, .. } => {
                collect_block_open_questions(inner, out);
            }
            BlockItemKind::IfBlock {
                branches,
                else_items,
            } => {
                for br in branches {
                    collect_block_open_questions(&br.items, out);
                }
                if let Some(els) = else_items {
                    collect_block_open_questions(els, out);
                }
            }
            _ => {}
        }
    }
}

fn expr_dotted_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Ident(id) => Some(id.name.clone()),
        Expr::QualifiedName(q) => match &q.qualifier {
            Some(qual) => Some(format!("{qual}/{}", q.name)),
            None => Some(q.name.clone()),
        },
        Expr::MemberAccess { object, field, .. } => {
            expr_dotted_name(object).map(|base| format!("{base}.{}", field.name))
        }
        _ => None,
    }
}

fn extract_leading_ident(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Ident(id) => Some(id.name.clone()),
        Expr::MemberAccess { object, .. } => extract_leading_ident(object),
        _ => None,
    }
}

fn extract_entity_statuses(entity: &BlockDecl) -> HashSet<String> {
    let mut out = HashSet::new();
    for item in &entity.items {
        if let BlockItemKind::Assignment { name, value } = &item.kind {
            if name.name == "status" {
                let mut idents = Vec::new();
                collect_pipe_idents(value, &mut idents);
                if idents.len() >= 2 && !idents.iter().any(|s| s.starts_with(|c: char| c.is_uppercase())) {
                    out.extend(idents);
                }
            }
        }
    }
    out
}

fn collect_pipe_idents(expr: &Expr, out: &mut Vec<String>) {
    match expr {
        Expr::Pipe { left, right, .. } => {
            collect_pipe_idents(left, out);
            collect_pipe_idents(right, out);
        }
        Expr::Ident(id) => out.push(id.name.clone()),
        _ => {}
    }
}

fn extract_rule_when_triggers(rule: &BlockDecl) -> Vec<(Option<String>, String, Vec<String>)> {
    let mut out = Vec::new();
    for item in &rule.items {
        if let BlockItemKind::Clause { keyword, value } = &item.kind {
            if keyword == "when" {
                collect_when_calls(value, &mut out);
            }
        }
    }
    out
}

fn collect_when_calls(expr: &Expr, out: &mut Vec<(Option<String>, String, Vec<String>)>) {
    match expr {
        Expr::Call { function, args, .. } => {
            let params: Vec<String> = args
                .iter()
                .filter_map(|a| match a {
                    CallArg::Positional(Expr::Ident(id)) => Some(id.name.clone()),
                    CallArg::Named(n) => Some(n.name.name.clone()),
                    _ => None,
                })
                .collect();
            match function.as_ref() {
                Expr::Ident(id) => out.push((None, id.name.clone(), params)),
                Expr::QualifiedName(q) => out.push((q.qualifier.clone(), q.name.clone(), params)),
                _ => {}
            }
        }
        Expr::LogicalOp { left, right, .. } => {
            collect_when_calls(left, out);
            collect_when_calls(right, out);
        }
        _ => {}
    }
}

fn extract_rule_emitted_triggers(rule: &BlockDecl) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    walk_rule_clauses(&rule.items, "ensures", &mut |expr| {
        collect_emitted_calls(expr, &mut out);
    });
    out
}

fn collect_emitted_calls(expr: &Expr, out: &mut Vec<(Option<String>, String)>) {
    match expr {
        Expr::Call { function, .. } => match function.as_ref() {
            Expr::Ident(id) if id.name.starts_with(|c: char| c.is_uppercase()) => {
                out.push((None, id.name.clone()));
            }
            Expr::QualifiedName(q) if q.name.starts_with(|c: char| c.is_uppercase()) => {
                out.push((q.qualifier.clone(), q.name.clone()));
            }
            _ => {}
        },
        Expr::Block { items, .. } => {
            for e in items {
                collect_emitted_calls(e, out);
            }
        }
        Expr::Conditional {
            branches,
            else_body,
            ..
        } => {
            for b in branches {
                collect_emitted_calls(&b.body, out);
            }
            if let Some(eb) = else_body {
                collect_emitted_calls(eb, out);
            }
        }
        Expr::For { body, .. } => collect_emitted_calls(body, out),
        _ => {}
    }
}

fn extract_rule_ensures_created(rule: &BlockDecl) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    walk_rule_clauses(&rule.items, "ensures", &mut |expr| {
        collect_created_calls(expr, &mut out);
    });
    out
}

fn collect_created_calls(expr: &Expr, out: &mut Vec<(Option<String>, String)>) {
    match expr {
        Expr::Call { function, .. } => {
            if let Expr::MemberAccess { object, field, .. } = function.as_ref() {
                if field.name == "created" {
                    match object.as_ref() {
                        Expr::Ident(id) => out.push((None, id.name.clone())),
                        Expr::QualifiedName(q) => out.push((q.qualifier.clone(), q.name.clone())),
                        _ => {}
                    }
                }
            }
        }
        Expr::Block { items, .. } => {
            for e in items {
                collect_created_calls(e, out);
            }
        }
        Expr::Conditional {
            branches,
            else_body,
            ..
        } => {
            for b in branches {
                collect_created_calls(&b.body, out);
            }
            if let Some(eb) = else_body {
                collect_created_calls(eb, out);
            }
        }
        Expr::For { body, .. } => collect_created_calls(body, out),
        _ => {}
    }
}

fn extract_rule_status_values(rule: &BlockDecl) -> Vec<String> {
    let mut out = Vec::new();
    for kw in ["requires", "ensures"] {
        walk_rule_clauses(&rule.items, kw, &mut |expr| {
            collect_status_values_from_expr(expr, &mut out);
        });
    }
    out
}

fn collect_status_values_from_expr(expr: &Expr, out: &mut Vec<String>) {
    match expr {
        Expr::Comparison {
            left,
            op: ComparisonOp::Eq,
            right,
            ..
        } => {
            if let Expr::MemberAccess { field, .. } = left.as_ref() {
                if field.name == "status" {
                    if let Expr::Ident(val) = right.as_ref() {
                        out.push(val.name.clone());
                    }
                }
            }
        }
        Expr::In {
            element,
            collection,
            ..
        } => {
            if let Expr::MemberAccess { field, .. } = element.as_ref() {
                if field.name == "status" {
                    if let Expr::SetLiteral { elements, .. } = collection.as_ref() {
                        for el in elements {
                            if let Expr::Ident(val) = el {
                                out.push(val.name.clone());
                            }
                        }
                    }
                }
            }
        }
        Expr::LogicalOp { left, right, .. } => {
            collect_status_values_from_expr(left, out);
            collect_status_values_from_expr(right, out);
        }
        Expr::Block { items, .. } => {
            for e in items {
                collect_status_values_from_expr(e, out);
            }
        }
        Expr::Conditional {
            branches,
            else_body,
            ..
        } => {
            for b in branches {
                collect_status_values_from_expr(&b.body, out);
            }
            if let Some(eb) = else_body {
                collect_status_values_from_expr(eb, out);
            }
        }
        _ => {}
    }
}

fn walk_rule_clauses(items: &[BlockItem], target_kw: &str, f: &mut impl FnMut(&Expr)) {
    for item in items {
        match &item.kind {
            BlockItemKind::Clause { keyword, value } if keyword == target_kw => {
                f(value);
            }
            BlockItemKind::IfBlock {
                branches,
                else_items,
            } => {
                for b in branches {
                    walk_rule_clauses(&b.items, target_kw, f);
                }
                if let Some(els) = else_items {
                    walk_rule_clauses(els, target_kw, f);
                }
            }
            BlockItemKind::ForBlock { items: inner, .. } => {
                walk_rule_clauses(inner, target_kw, f);
            }
            _ => {}
        }
    }
}

fn collect_surface_param_types(
    surface: &BlockDecl,
    out: &mut HashMap<String, Vec<(Option<String>, String)>>,
) {
    let mut context_types: HashMap<String, Vec<(Option<String>, String)>> = HashMap::new();
    for item in &surface.items {
        if let BlockItemKind::Clause { keyword, value } = &item.kind {
            if keyword == "context" || keyword == "facing" {
                collect_context_type_bindings(value, &mut context_types);
            }
        }
    }
    for item in &surface.items {
        if let BlockItemKind::Clause { keyword, value } = &item.kind {
            if keyword == "provides" {
                collect_provides_types(value, &context_types, out);
            }
        }
    }
}

fn collect_context_type_bindings(
    expr: &Expr,
    out: &mut HashMap<String, Vec<(Option<String>, String)>>,
) {
    match expr {
        Expr::Binding { name, value, .. } => {
            let mut types = Vec::new();
            collect_type_refs_from_expr(value, &mut types);
            if !types.is_empty() {
                out.insert(name.name.clone(), types);
            }
        }
        Expr::Block { items, .. } => {
            for e in items {
                collect_context_type_bindings(e, out);
            }
        }
        _ => {}
    }
}

fn collect_provides_types(
    expr: &Expr,
    context_types: &HashMap<String, Vec<(Option<String>, String)>>,
    out: &mut HashMap<String, Vec<(Option<String>, String)>>,
) {
    match expr {
        Expr::Call { function, args, .. } => {
            let trig_name = match function.as_ref() {
                Expr::Ident(id) => Some(id.name.clone()),
                Expr::QualifiedName(q) => Some(q.name.clone()),
                _ => None,
            };
            if let Some(t) = trig_name {
                let entry = out.entry(t).or_default();
                for arg in args {
                    match arg {
                        CallArg::Named(n) => {
                            collect_type_refs_from_expr(&n.value, entry);
                        }
                        CallArg::Positional(Expr::Ident(id)) => {
                            if let Some(ctx_t) = context_types.get(&id.name) {
                                entry.extend(ctx_t.iter().cloned());
                            } else {
                                entry.push((None, id.name.clone()));
                            }
                        }
                        CallArg::Positional(e) => {
                            collect_type_refs_from_expr(e, entry);
                        }
                    }
                }
            }
        }
        Expr::Block { items, .. } => {
            for e in items {
                collect_provides_types(e, context_types, out);
            }
        }
        Expr::WhenGuard { action, .. } => collect_provides_types(action, context_types, out),
        Expr::Conditional {
            branches,
            else_body,
            ..
        } => {
            for b in branches {
                collect_provides_types(&b.body, context_types, out);
            }
            if let Some(eb) = else_body {
                collect_provides_types(eb, context_types, out);
            }
        }
        Expr::For { body, .. } => collect_provides_types(body, context_types, out),
        _ => {}
    }
}

fn collect_type_refs_from_expr(expr: &Expr, out: &mut Vec<(Option<String>, String)>) {
    match expr {
        Expr::Ident(id) => out.push((None, id.name.clone())),
        Expr::QualifiedName(q) => out.push((q.qualifier.clone(), q.name.clone())),
        Expr::TypeOptional { inner, .. } => collect_type_refs_from_expr(inner, out),
        Expr::GenericType { name, args, .. } => {
            collect_type_refs_from_expr(name, out);
            for a in args {
                collect_type_refs_from_expr(a, out);
            }
        }
        Expr::Pipe { left, right, .. } => {
            collect_type_refs_from_expr(left, out);
            collect_type_refs_from_expr(right, out);
        }
        Expr::JoinLookup { entity, .. } => {
            collect_type_refs_from_expr(entity, out);
        }
        _ => {}
    }
}

fn capitalize_ascii(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
    }
}
