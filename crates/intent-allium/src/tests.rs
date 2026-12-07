use crate::{analyze_workspace, toolchain_provenance};
use intent_model::{
    IntentError, MeaningStatus, ObligationOrigin, SpecSeverity, SubjectId, WorkspaceConfig,
    WorkspacePolicy,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "intent-allium-test-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn write(&self, rel: &str, content: &str) {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(full, content).unwrap();
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == ".intent" || name == ".allium-loop" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&src_path, &dst_path);
        } else {
            fs::copy(&src_path, &dst_path).unwrap();
        }
    }
}

fn examples_billing_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/billing")
}

fn billing_config() -> WorkspaceConfig {
    let mut aliases = BTreeMap::new();
    aliases.insert(
        "specs/shared/money.allium#Value:Money".to_string(),
        SubjectId::new("money.value").unwrap(),
    );
    aliases.insert(
        "specs/billing/invoices.allium#Rule:IssueInvoice".to_string(),
        SubjectId::new("billing.issue").unwrap(),
    );
    aliases.insert(
        "specs/arithmetic/totals.allium#Rule:TotalValues".to_string(),
        SubjectId::new("arithmetic.sum").unwrap(),
    );
    aliases.insert(
        "specs/telemetry/metrics.allium#Rule:RecordMetric".to_string(),
        SubjectId::new("telemetry.record").unwrap(),
    );
    WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "example.billing".into(),
        specs: vec!["specs".into()],
        aliases,
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    }
}

#[test]
fn toolchain_provenance_matches_pinned_build_env() {
    let prov = toolchain_provenance();
    assert_eq!(prov.parser_version, "3.6.1");
    assert_eq!(
        prov.parser_revision,
        "190ea5ce960785ba9a7caff58b673ce234ed41ca"
    );
    assert_eq!(prov.lock_sha256.as_str().len(), 64);
    assert_eq!(prov.vendor_sha256.as_str().len(), 64);
}

#[test]
fn analyze_examples_billing_resolves_cleanly_with_obligations() {
    let root = examples_billing_root();
    let cfg = billing_config();
    let snap = analyze_workspace(&root, &cfg).expect("analyze examples/billing");

    assert!(snap.unlinked_spec_files.is_empty());
    assert!(snap.module_diagnostics.is_empty());
    assert_eq!(snap.files.len(), 4);

    let money_id = SubjectId::new("money.value").unwrap();
    let issue_id = SubjectId::new("billing.issue").unwrap();
    let sum_id = SubjectId::new("arithmetic.sum").unwrap();
    let record_id = SubjectId::new("telemetry.record").unwrap();

    for id in [&money_id, &issue_id, &sum_id, &record_id] {
        let decl = &snap.declarations[id];
        assert_eq!(
            decl.meaning,
            MeaningStatus::Resolved,
            "expected {id} resolved, got diagnostics: {:?}",
            decl.diagnostics
        );
        assert!(decl.behavioral);
        assert!(
            decl.obligations
                .iter()
                .any(|o| o.id.as_str() == "behavior"
                    && o.origin == ObligationOrigin::DeclarationReview),
            "{id} missing DeclarationReview behavior obligation"
        );
        assert!(
            decl.obligations
                .iter()
                .any(|o| o.origin == ObligationOrigin::AlliumPlan),
            "{id} missing AlliumPlan obligations"
        );
    }

    assert!(snap.declarations[&money_id]
        .obligations
        .iter()
        .any(|o| o.id.as_str() == "value-equality.Money"));
    assert!(snap.declarations[&issue_id]
        .obligations
        .iter()
        .any(|o| o.id.as_str() == "rule-success.IssueInvoice"));
    assert!(snap.declarations[&sum_id]
        .obligations
        .iter()
        .any(|o| o.id.as_str() == "rule-success.TotalValues"));
    assert!(snap.declarations[&record_id]
        .obligations
        .iter()
        .any(|o| o.id.as_str() == "rule-success.RecordMetric"));

    // Clean up cache created in examples/billing if any
    let _ = fs::remove_dir_all(root.join(".intent"));
}

#[test]
fn directional_isolation_across_billing_modules() {
    let ws = TempWorkspace::new("directional");
    copy_dir_recursive(&examples_billing_root(), &ws.path);
    let cfg = billing_config();

    let money_id = SubjectId::new("money.value").unwrap();
    let issue_id = SubjectId::new("billing.issue").unwrap();
    let sum_id = SubjectId::new("arithmetic.sum").unwrap();
    let record_id = SubjectId::new("telemetry.record").unwrap();

    let base = analyze_workspace(&ws.path, &cfg).unwrap();
    assert!(base.declarations[&issue_id].closure.contains(&money_id));
    assert!(!base.declarations[&money_id].closure.contains(&issue_id));

    let base_money_hash = base.declarations[&money_id].closure_hash.clone();
    let base_issue_hash = base.declarations[&issue_id].closure_hash.clone();
    let base_sum_hash = base.declarations[&sum_id].closure_hash.clone();
    let base_record_hash = base.declarations[&record_id].closure_hash.clone();

    // 1. Editing IssueInvoice changes billing.issue, NOT money.value, arithmetic.sum, or telemetry.record
    let invoices_orig = fs::read_to_string(ws.path.join("specs/billing/invoices.allium")).unwrap();
    let invoices_edited = invoices_orig.replace("invoice.amount.amount >= 0", "invoice.amount.amount > 0");
    assert_ne!(invoices_orig, invoices_edited);
    ws.write("specs/billing/invoices.allium", &invoices_edited);

    let after_issue_edit = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_ne!(
        after_issue_edit.declarations[&issue_id].closure_hash,
        base_issue_hash
    );
    assert_eq!(
        after_issue_edit.declarations[&money_id].closure_hash,
        base_money_hash,
        "editing IssueInvoice must NOT change money.value.closure_hash"
    );
    assert_eq!(
        after_issue_edit.declarations[&sum_id].closure_hash,
        base_sum_hash
    );
    assert_eq!(
        after_issue_edit.declarations[&record_id].closure_hash,
        base_record_hash
    );

    // Restore invoices.allium, edit Money -> must change BOTH money.value and billing.issue, NOT arithmetic or telemetry
    ws.write("specs/billing/invoices.allium", &invoices_orig);
    let money_orig = fs::read_to_string(ws.path.join("specs/shared/money.allium")).unwrap();
    let money_edited = money_orig.replace("this.amount >= 0", "this.amount > 0");
    ws.write("specs/shared/money.allium", &money_edited);

    let after_money_edit = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_ne!(
        after_money_edit.declarations[&money_id].closure_hash,
        base_money_hash
    );
    assert_ne!(
        after_money_edit.declarations[&issue_id].closure_hash,
        base_issue_hash
    );
    assert_eq!(
        after_money_edit.declarations[&sum_id].closure_hash,
        base_sum_hash
    );
    assert_eq!(
        after_money_edit.declarations[&record_id].closure_hash,
        base_record_hash
    );

    // Restore money.allium, edit telemetry/metrics.allium -> changes NEITHER billing NOR arithmetic
    ws.write("specs/shared/money.allium", &money_orig);
    let metrics_orig = fs::read_to_string(ws.path.join("specs/telemetry/metrics.allium")).unwrap();
    ws.write(
        "specs/telemetry/metrics.allium",
        &metrics_orig.replace("value: Decimal", "value: Integer"),
    );

    let after_metrics_edit = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_ne!(
        after_metrics_edit.declarations[&record_id].closure_hash,
        base_record_hash
    );
    assert_eq!(
        after_metrics_edit.declarations[&issue_id].closure_hash,
        base_issue_hash
    );
    assert_eq!(
        after_metrics_edit.declarations[&money_id].closure_hash,
        base_money_hash
    );
    assert_eq!(
        after_metrics_edit.declarations[&sum_id].closure_hash,
        base_sum_hash
    );
}

#[test]
fn early_cutoff_ignores_comments_and_whitespace() {
    let ws = TempWorkspace::new("early-cutoff");
    copy_dir_recursive(&examples_billing_root(), &ws.path);
    let cfg = billing_config();

    let snap1 = analyze_workspace(&ws.path, &cfg).unwrap();

    let orig = fs::read_to_string(ws.path.join("specs/billing/invoices.allium")).unwrap();
    let commented = format!(
        "{}\n\n-- Trailing comment\n",
        orig.replace("-- allium: 3", "-- allium: 3\n\n-- Header comment")
            .replace("rule IssueInvoice {", "-- Rule comment\n\nrule IssueInvoice {")
    );
    ws.write("specs/billing/invoices.allium", &commented);

    let snap2 = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_ne!(
        snap1.files["specs/billing/invoices.allium"],
        snap2.files["specs/billing/invoices.allium"]
    );
    assert_eq!(snap1.declarations.len(), snap2.declarations.len());
    for (id, d1) in &snap1.declarations {
        let d2 = &snap2.declarations[id];
        assert_eq!(d1.own_hash, d2.own_hash, "own_hash changed for {id}");
        assert_eq!(
            d1.closure_hash, d2.closure_hash,
            "closure_hash changed for {id}"
        );
    }
}

#[test]
fn reverse_contribution_links_imported_entity_to_creating_rule() {
    let ws = TempWorkspace::new("reverse-contrib");
    ws.write(
        "specs/a.allium",
        "-- allium: 3\nentity Ticket {\n    title: String\n    status: open | closed\n}\nentity Unrelated {\n    label: String\n}\n",
    );
    ws.write(
        "specs/b.allium",
        "-- allium: 3\nuse \"./a.allium\" as a\nrule OpenTicket {\n    when: OpenTicket(title)\n    ensures: a/Ticket.created(title: title, status: open)\n}\nsurface Portal {\n    provides: OpenTicket(title: String)\n}\n",
    );

    let cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "test.rev".into(),
        specs: vec!["specs/a.allium".into(), "specs/b.allium".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };

    let snap = analyze_workspace(&ws.path, &cfg).unwrap();
    let ticket_id = SubjectId::new("test.rev:specs/a.allium#Entity:Ticket").unwrap();
    let unrelated_id = SubjectId::new("test.rev:specs/a.allium#Entity:Unrelated").unwrap();
    let open_rule_id = SubjectId::new("test.rev:specs/b.allium#Rule:OpenTicket").unwrap();

    assert!(
        snap.declarations[&ticket_id].closure.contains(&open_rule_id),
        "Ticket closure should include reverse-contributing rule OpenTicket: {:?}",
        snap.declarations[&ticket_id].closure
    );
    assert!(
        !snap.declarations[&unrelated_id]
            .closure
            .contains(&open_rule_id),
        "Unrelated entity must not depend on OpenTicket"
    );
    assert!(snap.relations.iter().any(|e| {
        e.from == ticket_id && e.to == open_rule_id && e.relation == "reverse-contributes"
    }));
}

#[test]
fn incompleteness_and_syntax_errors_report_status_and_1_based_anchors() {
    let ws = TempWorkspace::new("incompleteness");
    ws.write(
        "specs/oq.allium",
        "-- allium: 3\nentity Tax {\n    rate: Decimal\n}\nopen question \"Should tax apply to shipping?\"\n",
    );
    ws.write(
        "specs/def.allium",
        "-- allium: 3\nentity Order {\n    total: Decimal\n}\ndeferred Order.discounts \"discounts.allium\"\nrule CheckOrder {\n    when: CheckOrder(order)\n    requires: order.total >= 0\n    ensures: Order.created(total: order.total)\n}\n",
    );
    ws.write(
        "specs/missing.allium",
        "-- allium: 3\nuse \"./nope.allium\" as nope\nentity Wrapper {\n    item: nope/Item\n}\n",
    );
    ws.write(
        "specs/broken.allium",
        "-- allium: 3\nentity Broken {\n    ???\n}\n",
    );
    ws.write(
        "specs/remote.allium",
        "-- allium: 3\nuse \"github.com/example/spec/deadbeef\" as ext\nentity ExternalUser {\n    ref_id: ext/RemoteId\n}\n",
    );

    let cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "test.inc".into(),
        specs: vec!["specs".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };

    let snap = analyze_workspace(&ws.path, &cfg).unwrap();

    // OpenQuestion marks OQ and same-file behavioral Tax as Unresolved with 1-based line/col & dependency_path
    let oq_id = SubjectId::new("test.inc:specs/oq.allium#OpenQuestion:0").unwrap();
    let tax_id = SubjectId::new("test.inc:specs/oq.allium#Entity:Tax").unwrap();
    assert_eq!(snap.declarations[&oq_id].meaning, MeaningStatus::Unresolved);
    assert_eq!(snap.declarations[&oq_id].source.line, 5);
    assert_eq!(snap.declarations[&oq_id].source.column, 1);
    assert_eq!(snap.declarations[&tax_id].meaning, MeaningStatus::Unresolved);
    assert!(snap.declarations[&tax_id]
        .diagnostics
        .iter()
        .any(|d| d.dependency_path == vec![tax_id.clone(), oq_id.clone()]));

    // Deferred is Unresolved with 1-based anchor
    let def_id = SubjectId::new("test.inc:specs/def.allium#Deferred:Order.discounts").unwrap();
    assert_eq!(snap.declarations[&def_id].meaning, MeaningStatus::Unresolved);
    assert_eq!(snap.declarations[&def_id].source.line, 5);
    assert_eq!(snap.declarations[&def_id].source.column, 1);

    // Missing local .allium import produces error on Use and propagates Conflicting to Wrapper
    let missing_use_id =
        SubjectId::new("test.inc:specs/missing.allium#Use:./nope.allium").unwrap();
    let wrapper_id = SubjectId::new("test.inc:specs/missing.allium#Entity:Wrapper").unwrap();
    assert_eq!(
        snap.declarations[&missing_use_id].meaning,
        MeaningStatus::Conflicting
    );
    assert_eq!(
        snap.declarations[&wrapper_id].meaning,
        MeaningStatus::Conflicting
    );
    assert!(snap.declarations[&missing_use_id]
        .diagnostics
        .iter()
        .any(|d| d.severity == SpecSeverity::Error && d.line == 2 && d.column >= 5));
    assert!(snap.declarations[&wrapper_id]
        .diagnostics
        .iter()
        .any(|d| !d.dependency_path.is_empty()));

    // Syntax error produces Conflicting with 1-based line/col
    let broken_id = SubjectId::new("test.inc:specs/broken.allium#Entity:Broken").unwrap();
    assert_eq!(
        snap.declarations[&broken_id].meaning,
        MeaningStatus::Conflicting
    );
    assert!(snap.declarations[&broken_id]
        .diagnostics
        .iter()
        .any(|d| d.severity == SpecSeverity::Error && d.line >= 2 && d.column >= 1));

    // Remote registry coordinate stays Unresolved (not Conflicting)
    let ext_use_id =
        SubjectId::new("test.inc:specs/remote.allium#Use:github.com/example/spec/deadbeef").unwrap();
    let ext_user_id = SubjectId::new("test.inc:specs/remote.allium#Entity:ExternalUser").unwrap();
    assert_eq!(
        snap.declarations[&ext_use_id].meaning,
        MeaningStatus::Unresolved
    );
    assert_eq!(
        snap.declarations[&ext_user_id].meaning,
        MeaningStatus::Unresolved
    );
}

#[test]
fn cache_unlinked_files_stale_aliases_and_path_traversal_guards() {
    let ws = TempWorkspace::new("guards");
    ws.write(
        "specs/main.allium",
        "-- allium: 3\nvalue Id {\n    raw: String\n}\n",
    );
    ws.write("specs/extra/orphan.allium", "-- allium: 3\nvalue Orphan {\n    v: String\n}\n");
    ws.write("target/ignored.allium", "-- allium: 3\nvalue Ignored { x: String }\n");
    ws.write("vendor/ignored.allium", "-- allium: 3\nvalue Ignored { x: String }\n");

    let cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "test.guard".into(),
        specs: vec!["specs/main.allium".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };

    let s1 = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_eq!(s1.unlinked_spec_files, vec!["specs/extra/orphan.allium"]);

    // Verify cache file exists and second run returns identical snapshot from cache
    let cache_dir = ws.path.join(".intent/cache/allium");
    assert!(cache_dir.exists());
    let cached_entries: Vec<_> = fs::read_dir(&cache_dir).unwrap().collect();
    assert_eq!(cached_entries.len(), 1);
    let s2 = analyze_workspace(&ws.path, &cfg).unwrap();
    assert_eq!(s1, s2);

    // Reject parent traversal and .git in config.specs
    let bad_parent = WorkspaceConfig {
        specs: vec!["../escape.allium".into()],
        ..cfg.clone()
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &bad_parent),
        Err(IntentError::InvalidInput(_))
    ));

    let bad_git = WorkspaceConfig {
        specs: vec![".git/config".into()],
        ..cfg.clone()
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &bad_git),
        Err(IntentError::InvalidInput(_))
    ));

    // Reject stale alias when no parse errors occurred
    let mut stale_aliases = BTreeMap::new();
    stale_aliases.insert(
        "specs/main.allium#Value:DoesNotExist".to_string(),
        SubjectId::new("stale.id").unwrap(),
    );
    let bad_alias = WorkspaceConfig {
        aliases: stale_aliases,
        ..cfg.clone()
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &bad_alias),
        Err(IntentError::InvalidInput(_))
    ));

    // Escaping local `use` import records an Error diagnostic on the Use declaration
    ws.write(
        "specs/escape_use.allium",
        "-- allium: 3\nuse \"../../outside.allium\" as out\nentity E {\n    x: out/X\n}\n",
    );
    let esc_cfg = WorkspaceConfig {
        specs: vec!["specs/escape_use.allium".into()],
        ..cfg
    };
    let esc_snap = analyze_workspace(&ws.path, &esc_cfg).unwrap();
    let esc_use_id =
        SubjectId::new("test.guard:specs/escape_use.allium#Use:../../outside.allium").unwrap();
    assert_eq!(
        esc_snap.declarations[&esc_use_id].meaning,
        MeaningStatus::Conflicting
    );
    assert!(esc_snap.declarations[&esc_use_id]
        .diagnostics
        .iter()
        .any(|d| d.code == "intent.use.escapesRoot" && d.severity == SpecSeverity::Error));
}

#[test]
fn variant_and_invariant_bidirectional_edges_and_duplicate_subject_id() {
    let ws = TempWorkspace::new("variant-inv");
    ws.write(
        "specs/pay.allium",
        "-- allium: 3\nentity Payment {\n    amount: Decimal\n}\nvariant CardPayment : Payment {\n    last4: String\n}\ninvariant PositivePayment {\n    for p in Payments: p.amount > 0\n}\n",
    );

    let cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "test.vi".into(),
        specs: vec!["specs/pay.allium".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };

    let snap = analyze_workspace(&ws.path, &cfg).unwrap();
    let payment_id = SubjectId::new("test.vi:specs/pay.allium#Entity:Payment").unwrap();
    let card_id = SubjectId::new("test.vi:specs/pay.allium#Variant:CardPayment").unwrap();
    let inv_id = SubjectId::new("test.vi:specs/pay.allium#Invariant:PositivePayment").unwrap();

    assert!(snap.declarations[&payment_id].closure.contains(&card_id));
    assert!(snap.declarations[&card_id].closure.contains(&payment_id));
    assert!(snap.declarations[&payment_id].closure.contains(&inv_id));
    assert!(snap.declarations[&inv_id].closure.contains(&payment_id));

    // Duplicate SubjectId via aliases is rejected
    let mut dup_aliases = BTreeMap::new();
    let shared_id = SubjectId::new("shared.dup").unwrap();
    dup_aliases.insert("specs/pay.allium#Entity:Payment".into(), shared_id.clone());
    dup_aliases.insert("specs/pay.allium#Variant:CardPayment".into(), shared_id);
    let dup_cfg = WorkspaceConfig {
        aliases: dup_aliases,
        ..cfg
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &dup_cfg),
        Err(IntentError::InvalidInput(_))
    ));
}

#[cfg(unix)]
#[test]
fn symlink_escape_rejected_in_specs_and_diagnosed_in_use() {
    let outside = TempWorkspace::new("outside");
    outside.write("secret.allium", "-- allium: 3\nvalue Secret { s: String }\n");
    let ws = TempWorkspace::new("sym");
    ws.write("specs/ok.allium", "-- allium: 3\nvalue Ok { v: String }\n");

    std::os::unix::fs::symlink(
        outside.path.join("secret.allium"),
        ws.path.join("specs/sym_secret.allium"),
    )
    .unwrap();

    // Symlink inside directory passed to config.specs is rejected
    let dir_cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "test.sym".into(),
        specs: vec!["specs".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &dir_cfg),
        Err(IntentError::InvalidInput(_))
    ));

    // Direct symlink in config.specs is rejected
    let file_cfg = WorkspaceConfig {
        specs: vec!["specs/sym_secret.allium".into()],
        ..dir_cfg.clone()
    };
    assert!(matches!(
        analyze_workspace(&ws.path, &file_cfg),
        Err(IntentError::InvalidInput(_))
    ));

    // Symlink target in `use` is diagnosed as escaping root and NOT loaded
    ws.write(
        "specs/importer.allium",
        "-- allium: 3\nuse \"./sym_secret.allium\" as sec\nentity Holder {\n    s: sec/Secret\n}\n",
    );
    let imp_cfg = WorkspaceConfig {
        specs: vec!["specs/importer.allium".into()],
        ..dir_cfg
    };
    let snap = analyze_workspace(&ws.path, &imp_cfg).unwrap();
    assert!(!snap.files.contains_key("specs/sym_secret.allium"));
    let use_id =
        SubjectId::new("test.sym:specs/importer.allium#Use:./sym_secret.allium").unwrap();
    assert_eq!(snap.declarations[&use_id].meaning, MeaningStatus::Conflicting);
    assert!(snap.declarations[&use_id]
        .diagnostics
        .iter()
        .any(|d| d.code == "intent.use.escapesRoot" && d.severity == SpecSeverity::Error));
}
