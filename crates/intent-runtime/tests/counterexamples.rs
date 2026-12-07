//! Empirical counterexample and multi-target adversarial regression suite for Intent.

use intent_allium::analyze_workspace;
use intent_jcs::Digest;
use intent_model::{
    AcceptedBasis, AdapterKind, AdoptionKind, AlliumSnapshot, BlockerCode, CaseId, Contributor,
    ContributorKind, DecisionData, DecisionStatus, FindingData, FindingDisposition, FindingStatus,
    InputPin, InputPinKind, IntentError, ObligationId, ObligationMapping, ObservationState,
    RecordEnvelope, RecordPayload, RecordRef, ResolutionKind, ReviewState, RunOutcome,
    SelectionData, SubjectId, SupportState, TargetConfig, TargetId, TestReviewData,
    UnsignedRecord, Verdict, WitnessVerdict, WorkspaceAssessment, WorkspaceConfig, WorkspacePolicy,
};
use intent_runtime::{
    assess_workspace, build_test_baseline, determine_adoption_kind, execute_target,
    ingest_loop_artifacts, materialize_commit, publish_accepted, read_accepted, resolve_commit,
};
use intent_store::config::{init_workspace, save_config};
use intent_store::Store;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier};
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Shared Test Helpers
// ---------------------------------------------------------------------------

fn human(id: &str) -> Contributor {
    Contributor {
        id: id.into(),
        kind: ContributorKind::Human,
    }
}

fn agent(id: &str) -> Contributor {
    Contributor {
        id: id.into(),
        kind: ContributorKind::Agent,
    }
}

fn subj(id: &str) -> SubjectId {
    SubjectId::new(id).unwrap()
}

fn target(id: &str) -> TargetId {
    TargetId::new(id).unwrap()
}

fn case(id: &str) -> CaseId {
    CaseId::new(id).unwrap()
}

fn ob(id: &str) -> ObligationId {
    ObligationId::new(id).unwrap()
}

fn write_rel(root: &Path, rel: &str, content: &str) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(full, content).unwrap();
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn make_unsigned(
    id: &str,
    predecessor: Option<Digest>,
    subject: SubjectId,
    target_id: Option<TargetId>,
    inputs: Vec<InputPin>,
    evidence: Vec<RecordRef>,
    payload: RecordPayload,
) -> UnsignedRecord {
    UnsignedRecord {
        schema: "intent-record/2".into(),
        id: id.into(),
        predecessor,
        origin: payload.origin(),
        subject,
        target: target_id,
        inputs,
        evidence,
        limits: Vec::new(),
        payload,
    }
}

fn publish_one(
    store: &mut Store,
    actor: Contributor,
    action: &str,
    rec: UnsignedRecord,
) -> RecordEnvelope {
    let head_owned = store.head().cloned();
    let (_, mut envs) = store
        .publish_batch(Some(head_owned.as_ref()), action, actor, vec![rec])
        .unwrap();
    envs.pop().unwrap()
}

fn assess_store(
    root: &Path,
    cfg: &WorkspaceConfig,
    spec: &AlliumSnapshot,
    store: &Store,
    accepted: Option<&AcceptedBasis>,
) -> WorkspaceAssessment {
    let records = store.current_records().unwrap();
    assess_workspace(root, cfg, spec, &records, store.head(), accepted).unwrap()
}

fn assert_impl_ready(a: &WorkspaceAssessment, ctx: &str) {
    assert!(
        a.implementation_ready,
        "{ctx}: implementation_ready=false; blockers={:#?}; rows={:#?}",
        a.blockers, a.rows
    );
}

fn assert_adoption_ready(a: &WorkspaceAssessment, ctx: &str) {
    assert!(
        a.adoption_ready,
        "{ctx}: adoption_ready=false; blockers={:#?}; rows={:#?}",
        a.blockers, a.rows
    );
}

fn all_mapped_obligations(
    spec: &AlliumSnapshot,
    subject: &SubjectId,
    case_id: &CaseId,
) -> Vec<ObligationMapping> {
    let decl = &spec.declarations[subject];
    let mut mappings: Vec<ObligationMapping> = decl
        .obligations
        .iter()
        .map(|o| ObligationMapping {
            subject: subject.clone(),
            against_closure: decl.closure_hash.clone(),
            obligation: o.id.clone(),
            case: case_id.clone(),
        })
        .collect();
    if !decl
        .obligations
        .iter()
        .any(|o| o.id.as_str() == "behavior")
    {
        mappings.push(ObligationMapping {
            subject: subject.clone(),
            against_closure: decl.closure_hash.clone(),
            obligation: ob("behavior"),
            case: case_id.clone(),
        });
    }
    mappings
}

#[allow(clippy::too_many_arguments)]
fn publish_baseline_and_review(
    root: &Path,
    cfg: &WorkspaceConfig,
    spec: &AlliumSnapshot,
    store: &mut Store,
    target_id: &TargetId,
    subject: &SubjectId,
    cases: &[CaseId],
    mappings: &[ObligationMapping],
    test_paths: &[String],
    helper_paths: &[String],
    base_id: &str,
    rev_id: &str,
    author: Contributor,
    reviewer: Contributor,
) -> (RecordEnvelope, RecordEnvelope) {
    let (base_data, base_pins) = build_test_baseline(
        root,
        cfg,
        spec,
        target_id,
        std::slice::from_ref(subject),
        cases,
        mappings,
        test_paths,
        helper_paths,
        author.clone(),
        format!("Baseline for {subject} on {target_id}"),
    )
    .unwrap();

    let pred_base = store
        .head_record(base_id)
        .unwrap()
        .map(|e| e.revision);
    let base_env = publish_one(
        store,
        author.clone(),
        "baseline",
        make_unsigned(
            base_id,
            pred_base,
            subject.clone(),
            Some(target_id.clone()),
            base_pins,
            vec![],
            RecordPayload::TestBaseline(base_data),
        ),
    );

    let pred_rev = store
        .head_record(rev_id)
        .unwrap()
        .map(|e| e.revision);
    let rev_env = publish_one(
        store,
        reviewer.clone(),
        "review",
        make_unsigned(
            rev_id,
            pred_rev,
            subject.clone(),
            Some(target_id.clone()),
            vec![],
            vec![base_env.reference()],
            RecordPayload::TestReview(TestReviewData {
                baseline: base_env.reference(),
                verdict: Verdict::Approved,
                author,
                reviewer,
                summary: "Tests cover spec closure obligations".into(),
                expectations: None,
                coverage_notes: None,
            }),
        ),
    );

    (base_env, rev_env)
}

#[allow(clippy::too_many_arguments)]
fn run_and_publish_observation(
    root: &Path,
    cfg: &WorkspaceConfig,
    spec: &AlliumSnapshot,
    store: &mut Store,
    target_id: &TargetId,
    subject: &SubjectId,
    base_env: &RecordEnvelope,
    cases: &[CaseId],
    obs_id: &str,
) -> RecordEnvelope {
    let RecordPayload::TestBaseline(ref tb) = base_env.content.payload else {
        panic!("expected TestBaseline");
    };
    let mut closures = BTreeMap::new();
    closures.insert(
        subject.clone(),
        spec.declarations[subject].closure_hash.clone(),
    );

    let run = execute_target(
        root,
        target_id,
        &cfg.targets[target_id],
        &closures,
        &tb.test_files,
        &tb.helper_files,
        cases,
        |bytes, media| store.put_blob(bytes, media),
    )
    .unwrap();

    let pred_obs = store.head_record(obs_id).unwrap().map(|e| e.revision);
    publish_one(
        store,
        agent("runner"),
        "observe",
        make_unsigned(
            obs_id,
            pred_obs,
            subject.clone(),
            Some(target_id.clone()),
            run.input_pins,
            vec![],
            RecordPayload::TestObservation(run.observation),
        ),
    )
}

fn init_git_repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    assert!(Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap()
        .success());
    assert!(Command::new("git")
        .args(["config", "user.name", "Intent Test"])
        .current_dir(dir.path())
        .status()
        .unwrap()
        .success());
    assert!(Command::new("git")
        .args(["config", "user.email", "intent@example.com"])
        .current_dir(dir.path())
        .status()
        .unwrap()
        .success());
    dir
}

fn git_commit_all(repo: &Path, message: &str) -> String {
    assert!(Command::new("git")
        .args(["add", "-A"])
        .current_dir(repo)
        .status()
        .unwrap()
        .success());
    assert!(Command::new("git")
        .args(["commit", "-q", "-m", message])
        .current_dir(repo)
        .status()
        .unwrap()
        .success());
    resolve_commit(repo, "HEAD").unwrap()
}

fn intent_json_runner_script(body_py: &str) -> String {
    format!(
        "import json, sys\nreq = json.load(sys.stdin)\n{body_py}\nres = [{{'check_id': c['id'], 'outcome': 'passed'}} for c in req['checks']]\nprint(json.dumps({{'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}}))\n"
    )
}

// ---------------------------------------------------------------------------
// CE01: Competing Rounding Policies & Choice Switch
// ---------------------------------------------------------------------------

#[test]
fn ce01_competing_rounding_policies_and_choice_switch() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/rounding.allium",
        r#"-- allium: 3
entity LineItem {
    raw_amount: Decimal
}
entity Receipt {
    total: Decimal
}
rule RoundEachLine {
    when: ComputeTotal(items)
    requires: items.count >= 0
    ensures: Receipt.created(total: 0.02)
}
rule RoundAfterSum {
    when: ComputeTotal(items)
    requires: items.count >= 0
    ensures: Receipt.created(total: 0.01)
}
surface Rounding {
    provides: ComputeTotal(items: List<LineItem>)
}
"#,
    );

    write_rel(
        root,
        "app.py",
        r#"from decimal import Decimal, ROUND_HALF_UP

def round_each_line(items):
    return sum(
        (Decimal(str(x)).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP) for x in items),
        Decimal("0.00"),
    )

def round_after_sum(items):
    return sum((Decimal(str(x)) for x in items), Decimal("0.00")).quantize(
        Decimal("0.01"), rounding=ROUND_HALF_UP
    )
"#,
    );

    write_rel(
        root,
        "tests_each.py",
        &intent_json_runner_script(
            "import app\nassert str(app.round_each_line(['0.005', '0.005'])) == '0.02'",
        ),
    );
    write_rel(
        root,
        "tests_after.py",
        &intent_json_runner_script(
            "import app\nassert str(app.round_after_sum(['0.005', '0.005'])) == '0.01'",
        ),
    );

    let mut cfg = init_workspace(root, "ce01", vec!["specs/rounding.allium".into()]).unwrap();
    let each_id = subj("rounding.each_line");
    let after_id = subj("rounding.after_sum");
    let intent_id = subj("rounding.policy");
    cfg.aliases.insert(
        "specs/rounding.allium#Rule:RoundEachLine".into(),
        each_id.clone(),
    );
    cfg.aliases.insert(
        "specs/rounding.allium#Rule:RoundAfterSum".into(),
        after_id.clone(),
    );

    let t_id = target("python");
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests_each.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["app.py".into(), "tests_each.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    cfg.policy.required_targets = vec![t_id.clone()];
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();

    // 1. Unselected choice blocks readiness with UnselectedChoice.
    let sel_none = publish_one(
        &mut store,
        human("alice"),
        "propose-choices",
        make_unsigned(
            "sel-rounding",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![each_id.clone(), after_id.clone()],
                selected: None,
                rationale: "Two competing rounding rules need a policy choice".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );

    let a_unselected = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_unselected.implementation_ready);
    assert!(!a_unselected.adoption_ready);
    assert!(a_unselected
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::UnselectedChoice));

    // 2. Choose RoundEachLine, map/review/pass it -> adoption_ready == true.
    let sel_each = publish_one(
        &mut store,
        human("alice"),
        "select-round-each",
        make_unsigned(
            "sel-rounding",
            Some(sel_none.revision.clone()),
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![each_id.clone(), after_id.clone()],
                selected: Some(each_id.clone()),
                rationale: "Round each line item independently".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );

    let c_each = case("rounding.each_line.half_up");
    let m_each = all_mapped_obligations(&spec, &each_id, &c_each);
    let (base_each, rev_each) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &each_id,
        std::slice::from_ref(&c_each),
        &m_each,
        &["tests_each.py".into()],
        &[],
        "base-each",
        "rev-each",
        agent("coder"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &each_id,
        &base_each,
        &[c_each],
        "obs-each",
    );

    let a_each_ready = assess_store(root, &cfg, &spec, &store, None);
    assert!(a_each_ready.implementation_ready);
    assert!(a_each_ready.adoption_ready);

    // 3. Switch Selection to RoundAfterSum.
    let _sel_after = publish_one(
        &mut store,
        human("alice"),
        "switch-round-after",
        make_unsigned(
            "sel-rounding",
            Some(sel_each.revision.clone()),
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![each_id.clone(), after_id.clone()],
                selected: Some(after_id.clone()),
                rationale: "Switch policy to round after summing".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );

    // RoundEachLine's baseline and review remain intact in Store.
    assert_eq!(
        store.head_record("base-each").unwrap().unwrap().revision,
        base_each.revision
    );
    assert_eq!(
        store.head_record("rev-each").unwrap().unwrap().revision,
        rev_each.revision
    );

    // RoundAfterSum requires its own support.
    let a_switched = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_switched.implementation_ready);
    assert!(!a_switched.adoption_ready);
    assert!(a_switched
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::MissingMapping && b.subject.as_ref() == Some(&after_id)));

    // 4. Switch target command to tests_after.py (intentionally making RoundEachLine's runner stale/untested),
    // and map/review/pass RoundAfterSum. Stale/unreviewed RoundEachLine MUST NOT block adoption_ready!
    cfg.targets.get_mut(&t_id).unwrap().command = vec!["python3".into(), "tests_after.py".into()];
    cfg.targets.get_mut(&t_id).unwrap().artifacts =
        vec!["app.py".into(), "tests_after.py".into()];
    save_config(root, &cfg).unwrap();

    // Also mutate tests_each.py so RoundEachLine's historical review & baseline are explicitly stale on disk.
    write_rel(root, "tests_each.py", "# stale unselected test\n");

    let c_after = case("rounding.after_sum.half_up");
    let m_after = all_mapped_obligations(&spec, &after_id, &c_after);
    let (base_after, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &after_id,
        std::slice::from_ref(&c_after),
        &m_after,
        &["tests_after.py".into()],
        &[],
        "base-after",
        "rev-after",
        agent("coder"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &after_id,
        &base_after,
        &[c_after],
        "obs-after",
    );

    let a_after_ready = assess_store(root, &cfg, &spec, &store, None);
    assert!(a_after_ready.implementation_ready);
    assert!(a_after_ready.adoption_ready);
    assert!(!a_after_ready.active_closure.contains(&each_id));
}

// ---------------------------------------------------------------------------
// CE02: Weakened Policy vs Implementation-Only Adoption
// ---------------------------------------------------------------------------

#[test]
fn ce02_weakened_policy_vs_implementation_only_adoption() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/charge.allium",
        r#"-- allium: 3
entity Payment {
    amount: Decimal
    status: pending | settled

    transitions status {
        pending -> settled
        terminal: settled
    }
}
rule CreatePayment {
    when: CreatePayment(amount)
    ensures: Payment.created(amount: amount, status: pending)
}
rule SettlePayment {
    when: SettlePayment(payment)
    requires: payment.status = pending
    requires: payment.amount >= 0
    ensures: payment.status = settled
}
surface Payments {
    provides: CreatePayment(amount: Decimal)
    provides: SettlePayment(payment: Payment)
}
"#,
    );
    write_rel(
        root,
        "app.py",
        "def settle(amount):\n    assert amount >= 0\n    return 'settled'\n",
    );
    write_rel(
        root,
        "tests.py",
        &intent_json_runner_script("import app\nassert app.settle(10) == 'settled'"),
    );

    let mut cfg = init_workspace(root, "ce02", vec!["specs/charge.allium".into()]).unwrap();
    let settle_id = subj("payments.settle");
    let intent_id = subj("payments.intent");
    let t_id = target("python");
    cfg.aliases
        .insert("specs/charge.allium#Rule:SettlePayment".into(), settle_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["app.py".into(), "tests.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec1 = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select",
        make_unsigned(
            "sel-1",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![settle_id.clone()],
                selected: Some(settle_id.clone()),
                rationale: "Adopt SettlePayment".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("payments.settle.non_negative");
    let mappings = all_mapped_obligations(&spec1, &settle_id, &c_id);
    let (base1, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec1,
        &mut store,
        &t_id,
        &settle_id,
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &[],
        "base-1",
        "rev-1",
        agent("coder"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec1,
        &mut store,
        &t_id,
        &settle_id,
        &base1,
        &[c_id],
        "obs-1",
    );

    let mut selections_map = BTreeMap::new();
    selections_map.insert(intent_id.clone(), settle_id.clone());
    let mut closures1 = BTreeMap::new();
    closures1.insert(
        settle_id.clone(),
        spec1.declarations[&settle_id].closure_hash.clone(),
    );

    // Initial adoption has no previous basis -> Policy.
    assert_eq!(
        determine_adoption_kind(None, &selections_map, &closures1),
        AdoptionKind::Policy
    );
    let basis1 = AcceptedBasis {
        schema: "intent-accepted/2".into(),
        revision: 1,
        parent_basis: None,
        source_commit: "0000000000000000000000000000000000000001".into(),
        kind: AdoptionKind::Policy,
        selections: selections_map.clone(),
        subject_closures: closures1.clone(),
        targets: vec![t_id.clone()],
        store_head: store.head().unwrap().clone(),
        loop_receipt: None,
        reason: "Initial adoption".into(),
        adopted_by: human("alice"),
        adopted_at: "2026-11-29T00:00:00Z".into(),
    };

    // 1. Change ONLY implementation bytes -> AdoptionKind::Implementation & TestReview stays Approved.
    write_rel(
        root,
        "app.py",
        "def settle(amount):\n    if amount < 0:\n        raise ValueError('neg')\n    return 'settled'\n",
    );
    let spec_after_impl = analyze_workspace(root, &cfg).unwrap();
    let mut closures_after_impl = BTreeMap::new();
    closures_after_impl.insert(
        settle_id.clone(),
        spec_after_impl.declarations[&settle_id]
            .closure_hash
            .clone(),
    );
    assert_eq!(
        determine_adoption_kind(Some(&basis1), &selections_map, &closures_after_impl),
        AdoptionKind::Implementation
    );
    let a_impl = assess_store(root, &cfg, &spec_after_impl, &store, Some(&basis1));
    assert_impl_ready(&a_impl, "ce02 after impl");
    assert!(!a_impl.adoption_ready);
    assert!(a_impl
        .rows
        .iter()
        .all(|r| r.review == ReviewState::Approved && r.observation == ObservationState::Stale));

    // 2. Weaken Allium rule condition (`>= 0` -> `>= -100`) -> closure_hash changes,
    // determine_adoption_kind flips to Policy, and Baseline/Review/Observation all become Stale!
    let orig_spec = fs::read_to_string(root.join("specs/charge.allium")).unwrap();
    write_rel(
        root,
        "specs/charge.allium",
        &orig_spec.replace("payment.amount >= 0", "payment.amount >= -100"),
    );
    let spec_weakened = analyze_workspace(root, &cfg).unwrap();
    let new_closure = spec_weakened.declarations[&settle_id]
        .closure_hash
        .clone();
    assert_ne!(new_closure, closures1[&settle_id]);

    let mut closures_weakened = BTreeMap::new();
    closures_weakened.insert(settle_id.clone(), new_closure);
    assert_eq!(
        determine_adoption_kind(Some(&basis1), &selections_map, &closures_weakened),
        AdoptionKind::Policy
    );

    let a_weak = assess_store(root, &cfg, &spec_weakened, &store, Some(&basis1));
    assert!(!a_weak.implementation_ready);
    assert!(!a_weak.adoption_ready);
    assert!(a_weak.rows.iter().all(|r| {
        r.mapping == SupportState::Stale
            && r.review == ReviewState::Stale
            && r.observation == ObservationState::Stale
    }));
}

// ---------------------------------------------------------------------------
// CE03: Empty Currency Durable Finding Outlives Green Runs
// ---------------------------------------------------------------------------

#[test]
fn ce03_empty_currency_durable_finding_outlives_green_runs() {
    let git_dir = init_git_repo();
    let root = git_dir.path();

    write_rel(
        root,
        "specs/money.allium",
        r#"-- allium: 3
value Money {
    amount: Decimal
    currency: String
    invariant NonNegative { this.amount >= 0 }
}
entity Receipt {
    total: Money
}
rule RecordReceipt {
    when: RecordReceipt(total)
    ensures: Receipt.created(total: total)
}
surface MoneyApi {
    provides: RecordReceipt(total: Money)
}
"#,
    );
    write_rel(
        root,
        "app.py",
        "def make_money(amount, currency):\n    if currency == '':\n        raise ValueError('empty currency rejected by impl')\n    return (amount, currency)\n",
    );
    write_rel(
        root,
        "tests.py",
        &intent_json_runner_script("import app\nassert app.make_money(10, 'USD') == (10, 'USD')"),
    );

    let mut cfg = init_workspace(root, "ce03", vec!["specs/money.allium".into()]).unwrap();
    let money_id = subj("money.value");
    let intent_id = subj("money.intent");
    let t_id = target("python");
    cfg.aliases
        .insert("specs/money.allium#Value:Money".into(), money_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["app.py".into(), "tests.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select-money",
        make_unsigned(
            "sel-money",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![money_id.clone()],
                selected: Some(money_id.clone()),
                rationale: "Verify Money value".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("money.valid");
    let mappings = all_mapped_obligations(&spec, &money_id, &c_id);
    let (base1, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &money_id,
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &[],
        "base-money",
        "rev-money",
        agent("coder"),
        human("bob"),
    );
    let obs1 = run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &money_id,
        &base1,
        std::slice::from_ref(&c_id),
        "obs-money",
    );
    assert_adoption_ready(&assess_store(root, &cfg, &spec, &store, None), "ce03 initial");

    // 1. Open blocking Finding on Money.
    let finding_open = publish_one(
        &mut store,
        human("bob"),
        "open-finding",
        make_unsigned(
            "find-empty-currency",
            None,
            money_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Open,
                observed_closure: spec.declarations[&money_id].closure_hash.clone(),
                counterexample: "Empty currency \"\" accepted by spec String but rejected by implementation".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: None,
            }),
        ),
    );

    // 2. Publish a brand-new passing TestObservation -> OpenFinding MUST outlive green runs!
    let obs2 = run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &money_id,
        &base1,
        std::slice::from_ref(&c_id),
        "obs-money",
    );
    assert_ne!(obs2.revision, obs1.revision);
    let after_green = assess_store(root, &cfg, &spec, &store, None);
    assert!(!after_green.implementation_ready);
    assert!(!after_green.adoption_ready);
    assert!(after_green
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::OpenFinding));
    assert_eq!(after_green.open_findings.len(), 1);

    // 3. Resolve via ImplementationCorrection (correcting commit pin + fresh passing observation).
    write_rel(
        root,
        "app.py",
        "def make_money(amount, currency):\n    if not isinstance(currency, str):\n        raise TypeError('currency must be str')\n    return (amount, currency)\n",
    );
    let fix_oid = git_commit_all(root, "Allow empty currency string per spec");
    let obs3 = run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &money_id,
        &base1,
        std::slice::from_ref(&c_id),
        "obs-money",
    );
    let _finding_resolved_impl = publish_one(
        &mut store,
        human("bob"),
        "resolve-finding-impl",
        make_unsigned(
            "find-empty-currency",
            Some(finding_open.revision.clone()),
            money_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![obs3.reference()],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Resolved,
                observed_closure: spec.declarations[&money_id].closure_hash.clone(),
                counterexample: "Empty currency \"\" accepted by spec String but rejected by implementation".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: Some(FindingDisposition {
                    rationale: "Implementation updated to accept any String matching spec".into(),
                    resolution_kind: Some(ResolutionKind::ImplementationCorrection),
                    correcting_change: Some(InputPin {
                        kind: InputPinKind::GitCommit,
                        key: "HEAD".into(),
                        path: None,
                        digest: Digest::from_bytes(fix_oid.as_bytes()),
                    }),
                    decision: None,
                    successor: None,
                }),
            }),
        ),
    );
    let cleared = assess_store(root, &cfg, &spec, &store, None);
    assert!(cleared.open_findings.is_empty());
    assert!(cleared.adoption_ready);

    // 4. Test ResolutionKind::IntentChange paired with an Open vs Resolved Decision.
    let finding2_open = publish_one(
        &mut store,
        human("bob"),
        "open-finding-2",
        make_unsigned(
            "find-currency-policy",
            None,
            money_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Open,
                observed_closure: spec.declarations[&money_id].closure_hash.clone(),
                counterexample: "Currency ISO code rule undecided".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: None,
            }),
        ),
    );
    let dec_open = publish_one(
        &mut store,
        human("alice"),
        "open-decision",
        make_unsigned(
            "dec-currency",
            None,
            money_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Open,
                question: "Should Money require non-empty ISO currency?".into(),
                options: vec!["allow-any-string".into(), "require-non-empty".into()],
                choice: None,
                rationale: "Needs product decision".into(),
                supplier: human("alice"),
                human_required: true,
                blocking: true,
            }),
        ),
    );
    let finding2_intent_change = publish_one(
        &mut store,
        human("bob"),
        "resolve-via-intent-change",
        make_unsigned(
            "find-currency-policy",
            Some(finding2_open.revision),
            money_id.clone(),
            Some(t_id),
            vec![],
            vec![dec_open.reference()],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Resolved,
                observed_closure: spec.declarations[&money_id].closure_hash.clone(),
                counterexample: "Currency ISO code rule undecided".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: Some(FindingDisposition {
                    rationale: "Deferred to intent change decision".into(),
                    resolution_kind: Some(ResolutionKind::IntentChange),
                    correcting_change: None,
                    decision: Some(dec_open.reference()),
                    successor: None,
                }),
            }),
        ),
    );

    // While the linked Decision is Open, workspace remains blocked by OpenDecision.
    let blocked_by_dec = assess_store(root, &cfg, &spec, &store, None);
    assert!(!blocked_by_dec.implementation_ready);
    assert!(!blocked_by_dec.adoption_ready);
    assert!(blocked_by_dec
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::OpenDecision));

    // Resolve the Decision and link the resolved Decision -> workspace becomes adoption_ready!
    let dec_resolved = publish_one(
        &mut store,
        human("alice"),
        "resolve-decision",
        make_unsigned(
            "dec-currency",
            Some(dec_open.revision),
            money_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Resolved,
                question: "Should Money require non-empty ISO currency?".into(),
                options: vec!["allow-any-string".into(), "require-non-empty".into()],
                choice: Some("allow-any-string".into()),
                rationale: "Keep generic String for now".into(),
                supplier: human("alice"),
                human_required: true,
                blocking: true,
            }),
        ),
    );
    let _finding2_updated = publish_one(
        &mut store,
        human("bob"),
        "link-resolved-decision",
        make_unsigned(
            "find-currency-policy",
            Some(finding2_intent_change.revision),
            money_id.clone(),
            None,
            vec![],
            vec![dec_resolved.reference()],
            RecordPayload::Finding(FindingData {
                status: FindingStatus::Resolved,
                observed_closure: spec.declarations[&money_id].closure_hash.clone(),
                counterexample: "Currency ISO code rule undecided".into(),
                blocking: true,
                supplier: human("bob"),
                disposition: Some(FindingDisposition {
                    rationale: "Intent change decision resolved as allow-any-string".into(),
                    resolution_kind: Some(ResolutionKind::IntentChange),
                    correcting_change: None,
                    decision: Some(dec_resolved.reference()),
                    successor: None,
                }),
            }),
        ),
    );

    let after_dec_resolved = assess_store(root, &cfg, &spec, &store, None);
    assert!(after_dec_resolved.adoption_ready);
}

// ---------------------------------------------------------------------------
// CE04: Independent Test Design Review & Three-Boundary Freshness
// ---------------------------------------------------------------------------

#[test]
fn ce04_independent_test_design_review_and_three_boundary_freshness() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/calc.allium",
        r#"-- allium: 3
entity CalcResult {
    x: Decimal
    doubled: Decimal
}
rule DoubleValue {
    when: DoubleValue(x)
    ensures: CalcResult.created(x: x, doubled: x * 2)
}
surface CalcApi {
    provides: DoubleValue(x: Decimal)
}
"#,
    );
    let impl_v1 = "def double(x):\n    return x * 2\n";
    let test_v1 = intent_json_runner_script("import app, helpers\nassert app.double(helpers.SEED) == 6");
    let helper_v1 = "SEED = 3\n";
    write_rel(root, "app.py", impl_v1);
    write_rel(root, "tests.py", &test_v1);
    write_rel(root, "helpers.py", helper_v1);

    let mut cfg = init_workspace(root, "ce04", vec!["specs/calc.allium".into()]).unwrap();
    let calc_id = subj("calc.double");
    let intent_id = subj("calc.intent");
    let t_id = target("python");
    cfg.aliases
        .insert("specs/calc.allium#Rule:DoubleValue".into(), calc_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["app.py".into(), "tests.py".into(), "helpers.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select",
        make_unsigned(
            "sel-calc",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![calc_id.clone()],
                selected: Some(calc_id.clone()),
                rationale: "Select Calc".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );

    let c_id = case("calc.double");
    let mappings = all_mapped_obligations(&spec, &calc_id, &c_id);
    let (base_data, base_pins) = build_test_baseline(
        root,
        &cfg,
        &spec,
        &t_id,
        std::slice::from_ref(&calc_id),
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &["helpers.py".into()],
        agent("coder-1"),
        "Baseline with helper".into(),
    )
    .unwrap();
    let base_env = publish_one(
        &mut store,
        agent("coder-1"),
        "baseline",
        make_unsigned(
            "base-calc",
            None,
            calc_id.clone(),
            Some(t_id.clone()),
            base_pins,
            vec![],
            RecordPayload::TestBaseline(base_data),
        ),
    );

    // 1. Self-review MUST fail to produce ReviewState::Approved -> AdverseReview blocks implementation_ready.
    let self_rev = publish_one(
        &mut store,
        agent("coder-1"),
        "self-review",
        make_unsigned(
            "rev-calc",
            None,
            calc_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: base_env.reference(),
                verdict: Verdict::Approved,
                author: agent("coder-1"),
                reviewer: agent("coder-1"),
                summary: "Self approval".into(),
                expectations: None,
                coverage_notes: None,
            }),
        ),
    );
    let a_self = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_self.implementation_ready);
    assert!(a_self
        .rows
        .iter()
        .all(|r| r.review == ReviewState::Adverse));
    assert!(a_self
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::AdverseReview));

    // 2. ChangesRequested yields ReviewState::Adverse and blocks implementation_ready.
    let changes_rev = publish_one(
        &mut store,
        human("bob"),
        "changes-requested",
        make_unsigned(
            "rev-calc",
            Some(self_rev.revision),
            calc_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: base_env.reference(),
                verdict: Verdict::ChangesRequested,
                author: agent("coder-1"),
                reviewer: human("bob"),
                summary: "Need negative value coverage".into(),
                expectations: None,
                coverage_notes: None,
            }),
        ),
    );
    let a_changes = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_changes.implementation_ready);
    assert!(a_changes
        .rows
        .iter()
        .all(|r| r.review == ReviewState::Adverse));

    // 3. Independent Approved review + passing observation.
    let _good_rev = publish_one(
        &mut store,
        human("bob"),
        "approve-review",
        make_unsigned(
            "rev-calc",
            Some(changes_rev.revision),
            calc_id.clone(),
            Some(t_id.clone()),
            vec![],
            vec![],
            RecordPayload::TestReview(TestReviewData {
                baseline: base_env.reference(),
                verdict: Verdict::Approved,
                author: agent("coder-1"),
                reviewer: human("bob"),
                summary: "Independent approval".into(),
                expectations: None,
                coverage_notes: None,
            }),
        ),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &calc_id,
        &base_env,
        &[c_id],
        "obs-calc",
    );
    assert_adoption_ready(&assess_store(root, &cfg, &spec, &store, None), "ce03 initial");

    // 4a. Mutate implementation file (`app.py`): Observation becomes Stale, Review stays Approved!
    write_rel(root, "app.py", "def double(x):\n    return x + x\n");
    let a_impl = assess_store(root, &cfg, &spec, &store, None);
    assert!(a_impl.implementation_ready);
    assert!(!a_impl.adoption_ready);
    assert!(a_impl.rows.iter().all(|r| {
        r.review == ReviewState::Approved && r.observation == ObservationState::Stale
    }));
    write_rel(root, "app.py", impl_v1);
    assert_adoption_ready(&assess_store(root, &cfg, &spec, &store, None), "ce03 initial");

    // 4b. Mutate test file (`tests.py`) -> Review immediately becomes Stale!
    write_rel(root, "tests.py", "# mutated test\n");
    let a_test = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_test.implementation_ready);
    assert!(a_test.rows.iter().all(|r| r.review == ReviewState::Stale));
    write_rel(root, "tests.py", &test_v1);
    assert_adoption_ready(&assess_store(root, &cfg, &spec, &store, None), "ce03 initial");

    // 4c. Mutate helper file (`helpers.py`) -> Review immediately becomes Stale!
    write_rel(root, "helpers.py", "SEED = 99\n");
    let a_helper = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_helper.implementation_ready);
    assert!(a_helper.rows.iter().all(|r| r.review == ReviewState::Stale));
    write_rel(root, "helpers.py", helper_v1);
    assert_adoption_ready(&assess_store(root, &cfg, &spec, &store, None), "ce03 initial");

    // 4d. Mutate runner command -> Review immediately becomes Stale!
    cfg.targets.get_mut(&t_id).unwrap().command =
        vec!["python3".into(), "-B".into(), "tests.py".into()];
    let a_runner = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_runner.implementation_ready);
    assert!(a_runner.rows.iter().all(|r| r.review == ReviewState::Stale));
}

// ---------------------------------------------------------------------------
// CE05: Comment & Whitespace Edits Trigger Semantic Early Cutoff
// ---------------------------------------------------------------------------

#[test]
fn ce05_comment_and_whitespace_edits_trigger_semantic_early_cutoff() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    let spec_orig = r#"-- allium: 3
entity Account {
    balance: Decimal
}
rule Deposit {
    when: Deposit(acc, amt)
    requires: amt > 0
    ensures: acc.balance = acc.balance + amt
}
surface Ledger {
    provides: Deposit(acc: Account, amt: Decimal)
}
"#;
    write_rel(root, "specs/ledger.allium", spec_orig);
    write_rel(
        root,
        "tests.py",
        &intent_json_runner_script("assert 10 + 5 == 15"),
    );

    let mut cfg = init_workspace(root, "ce05", vec!["specs/ledger.allium".into()]).unwrap();
    let dep_id = subj("ledger.deposit");
    let intent_id = subj("ledger.intent");
    let t_id = target("python");
    cfg.aliases
        .insert("specs/ledger.allium#Rule:Deposit".into(), dep_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["tests.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec1 = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select",
        make_unsigned(
            "sel-dep",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![dep_id.clone()],
                selected: Some(dep_id.clone()),
                rationale: "Select Deposit".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("ledger.deposit.positive");
    let mappings = all_mapped_obligations(&spec1, &dep_id, &c_id);
    let (base1, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec1,
        &mut store,
        &t_id,
        &dep_id,
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &[],
        "base-dep",
        "rev-dep",
        agent("coder"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec1,
        &mut store,
        &t_id,
        &dep_id,
        &base1,
        &[c_id],
        "obs-dep",
    );
    assert!(assess_store(root, &cfg, &spec1, &store, None).adoption_ready);

    // Add comments, doc lines, and blank lines to specs/ledger.allium.
    let spec_commented = r#"-- allium: 3

-- Documentation header comment about ledger invariants
-- Another doc line

entity Account {
    -- Account balance in base currency
    balance: Decimal
}


rule Deposit {
    -- Ensure deposits are strictly positive
    when: Deposit(acc, amt)
    requires: amt > 0

    ensures: acc.balance = acc.balance + amt
}

surface Ledger {
    provides: Deposit(acc: Account, amt: Decimal)
}

-- Trailing whitespace & comment
"#;
    write_rel(root, "specs/ledger.allium", spec_commented);
    let spec2 = analyze_workspace(root, &cfg).unwrap();

    // Raw file SHA-256 changed.
    assert_ne!(
        spec1.files["specs/ledger.allium"],
        spec2.files["specs/ledger.allium"]
    );
    // Semantic own_hash & closure_hash remain 100% identical.
    assert_eq!(
        spec1.declarations[&dep_id].own_hash,
        spec2.declarations[&dep_id].own_hash
    );
    assert_eq!(
        spec1.declarations[&dep_id].closure_hash,
        spec2.declarations[&dep_id].closure_hash
    );

    // Existing ReviewState::Approved, ObservationState::Passed, and adoption_ready == true stay intact!
    let a2 = assess_store(root, &cfg, &spec2, &store, None);
    assert!(a2.adoption_ready);
    assert!(a2.rows.iter().all(|r| {
        r.review == ReviewState::Approved && r.observation == ObservationState::Passed
    }));
}

// ---------------------------------------------------------------------------
// CE06: Directional Import Isolation & Reverse Contributions
// ---------------------------------------------------------------------------

#[test]
fn ce06_directional_import_isolation_and_reverse_contributions() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    let shared_orig = "-- allium: 3\nvalue Money {\n    amount: Decimal\n    currency: String\n}\n";
    let billing_orig = r#"-- allium: 3
use "./shared.allium" as shared
entity Invoice {
    amount: shared/Money
    status: draft | issued
}
rule IssueInvoice {
    when: IssueInvoice(inv)
    requires: inv.status = draft
    ensures: inv.status = issued
}
"#;
    let plugin_orig = r#"-- allium: 3
use "./billing.allium" as billing
rule CreatePluginInvoice {
    when: CreatePluginInvoice(amt)
    ensures: billing/Invoice.created(amount: amt, status: draft)
}
surface PluginApi {
    provides: CreatePluginInvoice(amt: billing/shared/Money)
}
"#;
    let telemetry_orig = r#"-- allium: 3
entity Event {
    name: String
}
rule LogEvent {
    when: LogEvent(name)
    ensures: Event.created(name: name)
}
"#;

    write_rel(root, "specs/shared.allium", shared_orig);
    write_rel(root, "specs/billing.allium", billing_orig);
    write_rel(root, "specs/plugin.allium", plugin_orig);
    write_rel(root, "specs/telemetry.allium", telemetry_orig);

    let cfg = WorkspaceConfig {
        schema: "intent-config/2".into(),
        namespace: "ce06".into(),
        specs: vec!["specs".into()],
        aliases: BTreeMap::new(),
        policy: WorkspacePolicy::default(),
        targets: BTreeMap::new(),
    };

    let base = analyze_workspace(root, &cfg).unwrap();
    let money_id = subj("ce06:specs/shared.allium#Value:Money");
    let invoice_id = subj("ce06:specs/billing.allium#Entity:Invoice");
    let plugin_rule_id = subj("ce06:specs/plugin.allium#Rule:CreatePluginInvoice");
    let log_event_id = subj("ce06:specs/telemetry.allium#Rule:LogEvent");

    assert!(base.declarations[&invoice_id].closure.contains(&money_id));
    assert!(base.declarations[&invoice_id].closure.contains(&plugin_rule_id));
    assert!(!base.declarations[&money_id].closure.contains(&invoice_id));
    assert!(!base.declarations[&money_id].closure.contains(&plugin_rule_id));

    let base_money_hash = base.declarations[&money_id].closure_hash.clone();
    let base_invoice_hash = base.declarations[&invoice_id].closure_hash.clone();
    let base_log_hash = base.declarations[&log_event_id].closure_hash.clone();

    // 1. Editing telemetry.allium does NOT change shared::Money or billing::Invoice.
    write_rel(
        root,
        "specs/telemetry.allium",
        &telemetry_orig.replace("name: String", "name: String\n    level: Decimal"),
    );
    let after_tel = analyze_workspace(root, &cfg).unwrap();
    assert_ne!(after_tel.declarations[&log_event_id].closure_hash, base_log_hash);
    assert_eq!(after_tel.declarations[&money_id].closure_hash, base_money_hash);
    assert_eq!(after_tel.declarations[&invoice_id].closure_hash, base_invoice_hash);
    write_rel(root, "specs/telemetry.allium", telemetry_orig);

    // 2. Editing billing.allium does NOT change shared::Money's closure_hash.
    write_rel(
        root,
        "specs/billing.allium",
        &billing_orig.replace("status: draft | issued", "status: draft | issued | void"),
    );
    let after_billing = analyze_workspace(root, &cfg).unwrap();
    assert_ne!(after_billing.declarations[&invoice_id].closure_hash, base_invoice_hash);
    assert_eq!(after_billing.declarations[&money_id].closure_hash, base_money_hash);
    write_rel(root, "specs/billing.allium", billing_orig);

    // 3. Editing plugin.allium's reverse-contributing rule DOES update billing::Invoice's closure_hash,
    // while leaving shared::Money and telemetry untouched.
    write_rel(
        root,
        "specs/plugin.allium",
        &plugin_orig.replace(
            "ensures: billing/Invoice.created(amount: amt, status: draft)",
            "ensures: billing/Invoice.created(amount: amt, status: issued)",
        ),
    );
    let after_plugin = analyze_workspace(root, &cfg).unwrap();
    assert_ne!(after_plugin.declarations[&invoice_id].closure_hash, base_invoice_hash);
    assert_eq!(after_plugin.declarations[&money_id].closure_hash, base_money_hash);
    assert_eq!(after_plugin.declarations[&log_event_id].closure_hash, base_log_hash);
}

// ---------------------------------------------------------------------------
// CE07: Newer Passing Observation Supersedes Historical Failure
// ---------------------------------------------------------------------------

#[test]
fn ce07_newer_passing_observation_supersedes_historical_failure() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/math.allium",
        r#"-- allium: 3
entity SumResult {
    a: Decimal
    b: Decimal
    total: Decimal
}
rule AddValues {
    when: AddValues(a, b)
    ensures: SumResult.created(a: a, b: b, total: a + b)
}
surface MathApi {
    provides: AddValues(a: Decimal, b: Decimal)
}
"#,
    );
    write_rel(root, "app.py", "def add(a, b):\n    return a - b\n");
    write_rel(
        root,
        "tests.py",
        &intent_json_runner_script("import app\nassert app.add(2, 3) == 5"),
    );

    let mut cfg = init_workspace(root, "ce07", vec!["specs/math.allium".into()]).unwrap();
    let sum_id = subj("math.sum");
    let intent_id = subj("math.intent");
    let t_id = target("python");
    cfg.aliases
        .insert("specs/math.allium#Rule:AddValues".into(), sum_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["app.py".into(), "tests.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select",
        make_unsigned(
            "sel-sum",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![sum_id.clone()],
                selected: Some(sum_id.clone()),
                rationale: "Select Sum".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("math.sum.basic");
    let mappings = all_mapped_obligations(&spec, &sum_id, &c_id);
    let (_base_env, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &sum_id,
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &[],
        "base-sum",
        "rev-sum",
        agent("coder"),
        human("bob"),
    );

    // 1. Failing observation blocks adoption_ready with FailedObservation / Unverified.
    // Use explicit failing JSON output so RunOutcome::Failed is recorded cleanly.
    write_rel(
        root,
        "tests_fail_wrapper.py",
        r#"import json, sys, subprocess
req = json.load(sys.stdin)
try:
    import app
    assert app.add(2, 3) == 5
    res = [{'check_id': c['id'], 'outcome': 'passed'} for c in req['checks']]
    code = 0
except AssertionError as e:
    res = [{'check_id': c['id'], 'outcome': 'failed', 'details': str(e)} for c in req['checks']]
    code = 1
print(json.dumps({'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}))
sys.exit(code)
"#,
    );
    // Both runs can occur within one second of a same-size edit to app.py.
    cfg.targets.get_mut(&t_id).unwrap().command =
        vec!["python3".into(), "-B".into(), "tests_fail_wrapper.py".into()];
    cfg.targets.get_mut(&t_id).unwrap().artifacts =
        vec!["app.py".into(), "tests.py".into(), "tests_fail_wrapper.py".into()];
    // Rebuild baseline/review against wrapper command so review is Approved.
    let (base_env, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &sum_id,
        std::slice::from_ref(&c_id),
        &mappings,
        &["tests.py".into()],
        &["tests_fail_wrapper.py".into()],
        "base-sum",
        "rev-sum",
        agent("coder"),
        human("bob"),
    );

    let obs_fail = run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &sum_id,
        &base_env,
        std::slice::from_ref(&c_id),
        "obs-sum",
    );
    let RecordPayload::TestObservation(ref fail_data) = obs_fail.content.payload else {
        panic!("expected observation");
    };
    assert_eq!(fail_data.outcome, RunOutcome::Failed);

    let a_fail = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_fail.adoption_ready);
    assert!(a_fail
        .rows
        .iter()
        .all(|r| r.observation == ObservationState::Failed));
    assert!(a_fail
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::FailedObservation));

    // 2. Fix app.py and publish successor passing observation -> supersedes historical failure!
    write_rel(root, "app.py", "def add(a, b):\n    return a + b\n");
    let obs_pass = run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &sum_id,
        &base_env,
        &[c_id],
        "obs-sum",
    );
    assert_eq!(obs_pass.content.predecessor, Some(obs_fail.revision.clone()));
    assert_eq!(store.record_history("obs-sum").unwrap().len(), 2);

    let a_pass = assess_store(root, &cfg, &spec, &store, None);
    assert_adoption_ready(&a_pass, "ce07 after fix");
    assert!(a_pass.blockers.is_empty());
    assert!(a_pass
        .rows
        .iter()
        .all(|r| r.observation == ObservationState::Passed && r.passing));
}

// ---------------------------------------------------------------------------
// CE08: Open Questions & Unresolved Decisions Block Implementation
// ---------------------------------------------------------------------------

#[test]
fn ce08_open_questions_and_unresolved_decisions_block_implementation() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/tax.allium",
        r#"-- allium: 3
entity Tax {
    rate: Decimal
}
open question "Should tax be inclusive?"
"#,
    );
    write_rel(
        root,
        "specs/other.allium",
        r#"-- allium: 3
entity UnselectedThing {
    label: String
}
open question "Unselected module open question"
"#,
    );
    write_rel(
        root,
        "specs/clean.allium",
        r#"-- allium: 3
entity CleanRate {
    rate: Decimal
}
rule SetCleanRate {
    when: SetCleanRate(rate)
    requires: rate >= 0
    ensures: CleanRate.created(rate: rate)
}
surface CleanRates {
    provides: SetCleanRate(rate: Decimal)
}
"#,
    );
    write_rel(root, "tests.py", &intent_json_runner_script("assert True"));

    let mut cfg = init_workspace(
        root,
        "ce08",
        vec![
            "specs/tax.allium".into(),
            "specs/other.allium".into(),
            "specs/clean.allium".into(),
        ],
    )
    .unwrap();
    let t_id = target("python");
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "tests.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::IntentJson,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["tests.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let tax_id = subj("ce08:specs/tax.allium#Entity:Tax");
    let clean_id = subj("ce08:specs/clean.allium#Rule:SetCleanRate");
    let intent_id = subj("ce08.intent");

    let mut store = Store::open(root).unwrap();

    // 1. Selected closure containing `open question` blocks implementation_ready with 1-based line anchor.
    let sel_tax = publish_one(
        &mut store,
        human("alice"),
        "select-tax",
        make_unsigned(
            "sel-ce08",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id.clone(),
                candidates: vec![tax_id.clone(), clean_id.clone()],
                selected: Some(tax_id),
                rationale: "Select Tax with open question".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let a_oq = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_oq.implementation_ready);
    let oq_blocker = a_oq
        .blockers
        .iter()
        .find(|b| b.code == BlockerCode::OpenQuestion)
        .expect("expected OpenQuestion blocker");
    let loc = oq_blocker.location.as_ref().expect("1-based line anchor");
    assert_eq!(loc.file, "specs/tax.allium");
    assert!(loc.line >= 1);

    // 2. Selecting clean.allium ignores the open question in unimported/unselected specs/other.allium & tax.allium!
    let _sel_clean = publish_one(
        &mut store,
        human("alice"),
        "select-clean",
        make_unsigned(
            "sel-ce08",
            Some(sel_tax.revision),
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![tax_id_const(), clean_id.clone()],
                selected: Some(clean_id.clone()),
                rationale: "Switch to clean module".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("clean.rate");
    let mappings = all_mapped_obligations(&spec, &clean_id, &c_id);
    publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &t_id,
        &clean_id,
        &[c_id],
        &mappings,
        &["tests.py".into()],
        &[],
        "base-clean",
        "rev-clean",
        agent("coder"),
        human("bob"),
    );
    let a_clean = assess_store(root, &cfg, &spec, &store, None);
    assert_impl_ready(&a_clean, "ce08 clean");
    assert!(!a_clean
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::OpenQuestion));

    // 3. Open blocking Decision record on CleanRate blocks implementation_ready with OpenDecision.
    let dec_open = publish_one(
        &mut store,
        human("alice"),
        "open-decision",
        make_unsigned(
            "dec-ce08",
            None,
            clean_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Open,
                question: "Precision of CleanRate?".into(),
                options: vec!["2dp".into(), "4dp".into()],
                choice: None,
                rationale: "Pending".into(),
                supplier: human("alice"),
                human_required: true,
                blocking: true,
            }),
        ),
    );
    let a_dec = assess_store(root, &cfg, &spec, &store, None);
    assert!(!a_dec.implementation_ready);
    assert!(a_dec
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::OpenDecision));

    // Resolving the Decision clears OpenDecision.
    publish_one(
        &mut store,
        human("alice"),
        "resolve-decision",
        make_unsigned(
            "dec-ce08",
            Some(dec_open.revision),
            clean_id,
            None,
            vec![],
            vec![],
            RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Resolved,
                question: "Precision of CleanRate?".into(),
                options: vec!["2dp".into(), "4dp".into()],
                choice: Some("2dp".into()),
                rationale: "Use 2 decimal places".into(),
                supplier: human("alice"),
                human_required: true,
                blocking: true,
            }),
        ),
    );
    let a_dec_resolved = assess_store(root, &cfg, &spec, &store, None);
    assert!(a_dec_resolved.implementation_ready);
    assert!(!a_dec_resolved
        .blockers
        .iter()
        .any(|b| b.code == BlockerCode::OpenDecision));
}

fn tax_id_const() -> SubjectId {
    subj("ce08:specs/tax.allium#Entity:Tax")
}

// ---------------------------------------------------------------------------
// CE09: Vacuous, Skipped, Malformed, and ExitStatus Runs Rejected
// ---------------------------------------------------------------------------

#[test]
fn ce09_vacuous_skipped_malformed_and_exit_status_runs_rejected() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/svc.allium",
        r#"-- allium: 3
entity Health {
    ok: Boolean
}
rule CheckHealth {
    when: CheckHealth(ok)
    ensures: Health.created(ok: ok)
}
surface HealthApi {
    provides: CheckHealth(ok: Boolean)
}
"#,
    );
    write_rel(root, "cargo_empty.py", "print('running 0 tests')\n");
    write_rel(
        root,
        "intent_skip.py",
        "import json, sys\nreq = json.load(sys.stdin)\nres = [{'check_id': c['id'], 'outcome': 'skipped', 'details': 'todo'} for c in req['checks']]\nprint(json.dumps({'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}))\n",
    );
    write_rel(
        root,
        "intent_nonzero.py",
        "import json, sys\nreq = json.load(sys.stdin)\nres = [{'check_id': c['id'], 'outcome': 'passed'} for c in req['checks']]\nprint(json.dumps({'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}))\nsys.exit(1)\n",
    );
    write_rel(root, "exit_zero.py", "print('all good')\n");

    let mut cfg = init_workspace(root, "ce09", vec!["specs/svc.allium".into()]).unwrap();
    let health_id = subj("svc.health");
    let intent_id = subj("svc.intent");
    let t_id = target("runner");
    cfg.aliases
        .insert("specs/svc.allium#Rule:CheckHealth".into(), health_id.clone());
    cfg.targets.insert(
        t_id.clone(),
        TargetConfig {
            command: vec!["python3".into(), "cargo_empty.py".into()],
            cwd: ".".into(),
            adapter: AdapterKind::CargoTest,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec!["cargo_empty.py".into()],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select",
        make_unsigned(
            "sel-svc",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![health_id.clone()],
                selected: Some(health_id.clone()),
                rationale: "Verify Health".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );
    let c_id = case("svc.health.ok");
    let mappings = all_mapped_obligations(&spec, &health_id, &c_id);

    let cases_to_reject = [
        (
            "cargo_empty.py",
            AdapterKind::CargoTest,
            RunOutcome::NoTests,
            ObservationState::Unverified,
        ),
        (
            "intent_skip.py",
            AdapterKind::IntentJson,
            RunOutcome::Succeeded,
            ObservationState::Failed,
        ),
        (
            "intent_nonzero.py",
            AdapterKind::IntentJson,
            RunOutcome::Malformed,
            ObservationState::Unverified,
        ),
        (
            "exit_zero.py",
            AdapterKind::ExitStatus,
            RunOutcome::Succeeded,
            ObservationState::Unverified,
        ),
    ];

    for (script, adapter, expected_run_outcome, expected_obs_state) in cases_to_reject {
        let t_cfg = cfg.targets.get_mut(&t_id).unwrap();
        t_cfg.command = vec!["python3".into(), script.into()];
        t_cfg.adapter = adapter;
        t_cfg.artifacts = vec![script.into()];

        let (base_env, _) = publish_baseline_and_review(
            root,
            &cfg,
            &spec,
            &mut store,
            &t_id,
            &health_id,
            std::slice::from_ref(&c_id),
            &mappings,
            &[script.into()],
            &[],
            "base-svc",
            "rev-svc",
            agent("coder"),
            human("bob"),
        );

        let obs_env = run_and_publish_observation(
            root,
            &cfg,
            &spec,
            &mut store,
            &t_id,
            &health_id,
            &base_env,
            std::slice::from_ref(&c_id),
            "obs-svc",
        );
        let RecordPayload::TestObservation(ref obs_data) = obs_env.content.payload else {
            panic!("expected TestObservation");
        };
        assert_eq!(obs_data.outcome, expected_run_outcome, "script={script}");

        let assessed = assess_store(root, &cfg, &spec, &store, None);
        assert!(!assessed.adoption_ready, "script={script} must not pass");
        assert!(
            assessed
                .rows
                .iter()
                .all(|r| !r.passing && r.observation == expected_obs_state),
            "script={script} rows={:?}",
            assessed.rows
        );
    }
}

// ---------------------------------------------------------------------------
// CE10: Artifact Mutation During Test Execution Rejected
// ---------------------------------------------------------------------------

#[test]
fn ce10_artifact_mutation_during_test_execution_rejected() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(root, "app.py", "VALUE = 1\n");
    write_rel(
        root,
        "mutator.py",
        r#"import json, sys
req = json.load(sys.stdin)
with open('app.py', 'w') as f:
    f.write('VALUE = 2\n')
res = [{'check_id': c['id'], 'outcome': 'passed'} for c in req['checks']]
print(json.dumps({'schema': 'intent-test-results/1', 'request_id': req['request_id'], 'results': res}))
"#,
    );

    let t_id = target("python");
    let t_cfg = TargetConfig {
        command: vec!["python3".into(), "mutator.py".into()],
        cwd: ".".into(),
        adapter: AdapterKind::IntentJson,
        junit_path: None,
        timeout_ms: 5_000,
        artifacts: vec!["app.py".into(), "mutator.py".into()],
        bindings: BTreeMap::new(),
        links: vec![],
    };
    let mut closures = BTreeMap::new();
    closures.insert(subj("app.rule"), Digest::from_bytes(b"app"));
    let mut test_files = BTreeMap::new();
    test_files.insert("mutator.py".into(), Digest::from_bytes(b"mut"));

    let run = execute_target(
        root,
        &t_id,
        &t_cfg,
        &closures,
        &test_files,
        &BTreeMap::new(),
        &[case("app.check")],
        |bytes, media| {
            Ok(intent_model::BlobRef {
                digest: Digest::from_bytes(bytes),
                byte_length: bytes.len() as u64,
                media_type: media.into(),
            })
        },
    )
    .unwrap();

    assert_eq!(run.observation.outcome, RunOutcome::Malformed);
    assert!(!run.observation.coverage_verified);
}

// ---------------------------------------------------------------------------
// CE11: Tampered Allium Loop Witness and Contradictions Blocked
// ---------------------------------------------------------------------------

#[test]
fn ce11_tampered_allium_loop_witness_and_contradictions_blocked() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/trial.allium",
        "-- allium: 3\nvalue Trial {\n    ok: Boolean\n}\n",
    );
    let test_body = "assert True\n";
    write_rel(root, "test_trial.py", test_body);
    let test_hash = Digest::from_bytes(test_body.as_bytes()).as_str().to_string();

    let cfg = init_workspace(root, "ce11", vec!["specs/trial.allium".into()]).unwrap();
    let spec = analyze_workspace(root, &cfg).unwrap();
    let trial_id = subj("ce11:specs/trial.allium#Value:Trial");
    let t_id = target("python");
    let store = Store::open(root).unwrap();

    let write_trial = |ledger: serde_json::Value,
                       trace: serde_json::Value,
                       witness: serde_json::Value| {
        write_rel(
            root,
            ".allium-loop/trial.json",
            &serde_json::to_string_pretty(&ledger).unwrap(),
        );
        write_rel(
            root,
            ".allium-loop/trial.trace.jsonl",
            &serde_json::to_string(&trace).unwrap(),
        );
        write_rel(
            root,
            ".allium-loop/trial.witness.json",
            &serde_json::to_string_pretty(&witness).unwrap(),
        );
    };

    let base_ledger = |hash: &str, weed_verdict: &str, uncovered: Vec<&str>| {
        serde_json::json!({
            "goal": "Verify Trial",
            "mode": "spec-first",
            "tick": 1,
            "open_questions": [],
            "generated_test_hashes": {
                "test_trial.py": format!("sha256:{hash}")
            },
            "reconciliation": format!("1 obligations, {} covered, {} uncovered", if uncovered.is_empty() { 1 } else { 0 }, uncovered.len()),
            "last_results": {
                "weed": {
                    "phase": "weed",
                    "verdict": weed_verdict,
                    "divergences": [],
                    "summary": weed_verdict
                },
                "propagate": {
                    "phase": "propagate",
                    "obligations": {"total": 1, "covered": if uncovered.is_empty() { 1 } else { 0 }, "uncovered": uncovered.len()},
                    "uncovered_obligations": uncovered,
                    "summary": "reconciled"
                }
            }
        })
    };

    let clean_trace = serde_json::json!({
        "tick": 1,
        "phases": [{"name": "weed"}],
        "tests": {"passed": 1, "failed": 0},
        "weed": "clean",
        "uncovered_obligations": 0,
        "open_questions": {"blocking": 0, "parked": 0}
    });

    let full_checks = serde_json::json!([
        {"name": "tests-pass", "result": "pass", "ground_truth": "exit 0"},
        {"name": "no-test-weakened", "result": "pass", "ground_truth": "match"},
        {"name": "coverage", "result": "pass", "ground_truth": "1/1"},
        {"name": "weed-verdict", "result": "pass", "ground_truth": "clean"},
        {"name": "open-questions", "result": "pass", "ground_truth": "0"},
        {"name": "convergence", "result": "pass", "ground_truth": "converged"}
    ]);
    let clean_witness = serde_json::json!({
        "phase": "witness",
        "verdict": "PASS",
        "checks": full_checks,
        "violations": [],
        "record_path": ".allium-loop/trial.witness.json",
        "summary": "All 6 checks passed"
    });

    // 1. Clean 6-check PASS -> WitnessPass.
    write_trial(
        base_ledger(&test_hash, "clean", vec![]),
        clean_trace.clone(),
        clean_witness.clone(),
    );
    let pass_receipt = ingest_loop_artifacts(
        root,
        &repo_root(),
        &spec,
        "trial",
        std::slice::from_ref(&trial_id),
        std::slice::from_ref(&t_id),
        |b, m| store.put_blob(b, m),
    )
    .unwrap();
    assert_eq!(pass_receipt.verdict, WitnessVerdict::WitnessPass);
    assert!(pass_receipt.blockers.is_empty());

    // 2. Tamper generated test file on disk -> Blocked.
    write_rel(root, "test_trial.py", "assert False\n");
    let tampered = ingest_loop_artifacts(
        root,
        &repo_root(),
        &spec,
        "trial",
        std::slice::from_ref(&trial_id),
        std::slice::from_ref(&t_id),
        |b, m| store.put_blob(b, m),
    )
    .unwrap();
    assert_eq!(tampered.verdict, WitnessVerdict::Blocked);
    write_rel(root, "test_trial.py", test_body);

    // 3. Leaving weed dirty -> Blocked.
    write_trial(
        base_ledger(&test_hash, "dirty", vec![]),
        clean_trace.clone(),
        clean_witness.clone(),
    );
    let dirty_weed = ingest_loop_artifacts(
        root,
        &repo_root(),
        &spec,
        "trial",
        std::slice::from_ref(&trial_id),
        std::slice::from_ref(&t_id),
        |b, m| store.put_blob(b, m),
    )
    .unwrap();
    assert_eq!(dirty_weed.verdict, WitnessVerdict::Blocked);

    // 4. Leaving uncovered_obligations non-empty -> Blocked.
    write_trial(
        base_ledger(&test_hash, "clean", vec!["ob.missing"]),
        clean_trace.clone(),
        clean_witness.clone(),
    );
    let uncovered = ingest_loop_artifacts(
        root,
        &repo_root(),
        &spec,
        "trial",
        std::slice::from_ref(&trial_id),
        std::slice::from_ref(&t_id),
        |b, m| store.put_blob(b, m),
    )
    .unwrap();
    assert_eq!(uncovered.verdict, WitnessVerdict::Blocked);

    // 5. Omitting one of the 6 required check names -> Blocked.
    let missing_check_witness = serde_json::json!({
        "phase": "witness",
        "verdict": "PASS",
        "checks": [
            {"name": "tests-pass", "result": "pass", "ground_truth": "exit 0"},
            {"name": "no-test-weakened", "result": "pass", "ground_truth": "match"},
            {"name": "coverage", "result": "pass", "ground_truth": "1/1"},
            {"name": "weed-verdict", "result": "pass", "ground_truth": "clean"},
            {"name": "open-questions", "result": "pass", "ground_truth": "0"}
        ],
        "violations": [],
        "record_path": ".allium-loop/trial.witness.json",
        "summary": "Missing convergence check"
    });
    write_trial(
        base_ledger(&test_hash, "clean", vec![]),
        clean_trace,
        missing_check_witness,
    );
    let missing_check = ingest_loop_artifacts(
        root,
        &repo_root(),
        &spec,
        "trial",
        &[trial_id],
        &[t_id],
        |b, m| store.put_blob(b, m),
    )
    .unwrap();
    assert_eq!(missing_check.verdict, WitnessVerdict::Blocked);
}

// ---------------------------------------------------------------------------
// CE12: Git Snapshot Isolation, Symlink Rejection, and Clean Checkout
// ---------------------------------------------------------------------------

#[test]
fn ce12_git_snapshot_isolation_symlink_rejection_and_clean_checkout() {
    let git_dir = init_git_repo();
    let root = git_dir.path();

    write_rel(root, "specs/main.allium", "-- allium: 3\nvalue Ok { v: String }\n");
    write_rel(root, "app.py", "VERSION = 'committed-v1'\n");
    let head_oid = git_commit_all(root, "Initial clean commit");

    // Dirty BOTH working tree AND .git/index.
    write_rel(root, "app.py", "VERSION = 'dirty-working-tree'\n");
    write_rel(root, "staged_only.txt", "staged-uncommitted\n");
    assert!(Command::new("git")
        .args(["add", "staged_only.txt"])
        .current_dir(root)
        .status()
        .unwrap()
        .success());

    // 1. materialize_commit reads exact committed blobs (ignores dirty working tree & staged index).
    let snap = materialize_commit(root, &head_oid).unwrap();
    assert_eq!(
        fs::read_to_string(snap.path().join("app.py")).unwrap(),
        "VERSION = 'committed-v1'\n"
    );
    assert!(!snap.path().join("staged_only.txt").exists());

    // 2. publish_accepted advances refs/heads/intent-accepted while leaving HEAD, working tree, and .git/index untouched.
    let mut selections = BTreeMap::new();
    selections.insert(subj("ok.intent"), subj("ok.value"));
    let mut closures = BTreeMap::new();
    closures.insert(subj("ok.value"), Digest::from_bytes(b"ok"));
    let basis = AcceptedBasis {
        schema: "intent-accepted/2".into(),
        revision: 1,
        parent_basis: None,
        source_commit: head_oid.clone(),
        kind: AdoptionKind::Policy,
        selections,
        subject_closures: closures,
        targets: vec![target("python")],
        store_head: Digest::from_bytes(b"store-head"),
        loop_receipt: None,
        reason: "Adopt clean commit".into(),
        adopted_by: human("alice"),
        adopted_at: "2026-11-29T00:00:00Z".into(),
    };

    let (ref_oid, _) = publish_accepted(root, "refs/heads/intent-accepted", None, &basis).unwrap();
    assert_eq!(
        read_accepted(root, "refs/heads/intent-accepted")
            .unwrap()
            .unwrap()
            .0,
        ref_oid
    );

    assert_eq!(resolve_commit(root, "HEAD").unwrap(), head_oid);
    assert_eq!(
        fs::read_to_string(root.join("app.py")).unwrap(),
        "VERSION = 'dirty-working-tree'\n"
    );
    assert!(!root.join("intent-accepted.json").exists());
    let status_out = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .unwrap();
    let status = String::from_utf8_lossy(&status_out.stdout);
    assert!(status.contains(" M app.py"));
    assert!(status.contains("A  staged_only.txt"));

    // 3. materialize_commit rejects commits containing Git symlinks (mode 120000).
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc/passwd", root.join("bad_symlink")).unwrap();
        let sym_oid = git_commit_all(root, "Commit with symlink");
        let err = materialize_commit(root, &sym_oid).unwrap_err();
        assert!(matches!(err, IntentError::InvalidInput(_)));
    }
}

// ---------------------------------------------------------------------------
// CE13: Concurrent CAS Fencing in Store and Git Adoption
// ---------------------------------------------------------------------------

#[test]
fn ce13_concurrent_cas_fencing_in_store_and_git_adoption() {
    let git_dir = init_git_repo();
    let root = git_dir.path();
    write_rel(root, "specs/main.allium", "-- allium: 3\nvalue V { x: Decimal }\n");
    let head_oid = git_commit_all(root, "Initial commit");

    Store::init(root).unwrap();
    let store_a = Store::open(root).unwrap();
    let store_b = Store::open(root).unwrap();

    // 1. Two Store instances opened at the same HEAD racing publish_batch(Some(store.head()), ...).
    let barrier = Arc::new(Barrier::new(2));
    let (res_a, res_b) = std::thread::scope(|s| {
        let ba = Arc::clone(&barrier);
        let bb = Arc::clone(&barrier);
        let mut sa = store_a;
        let mut sb = store_b;

        let ha = s.spawn(move || {
            let expected = sa.head().cloned();
            let rec = make_unsigned(
                "rec-race",
                None,
                subj("v.intent"),
                None,
                vec![],
                vec![],
                RecordPayload::Selection(SelectionData {
                    intent: subj("v.intent"),
                    candidates: vec![subj("v.value")],
                    selected: Some(subj("v.value")),
                    rationale: "Worker A".into(),
                    contributor: human("alice"),
                    relationships: vec![],
                }),
            );
            ba.wait();
            sa.publish_batch(Some(expected.as_ref()), "race-a", human("alice"), vec![rec])
        });

        let hb = s.spawn(move || {
            let expected = sb.head().cloned();
            let rec = make_unsigned(
                "rec-race",
                None,
                subj("v.intent"),
                None,
                vec![],
                vec![],
                RecordPayload::Selection(SelectionData {
                    intent: subj("v.intent"),
                    candidates: vec![subj("v.value")],
                    selected: Some(subj("v.value")),
                    rationale: "Worker B".into(),
                    contributor: human("bob"),
                    relationships: vec![],
                }),
            );
            bb.wait();
            sb.publish_batch(Some(expected.as_ref()), "race-b", human("bob"), vec![rec])
        });

        (ha.join().unwrap(), hb.join().unwrap())
    });

    match (res_a, res_b) {
        (Ok(_), Err(IntentError::Conflict(_))) | (Err(IntentError::Conflict(_)), Ok(_)) => {}
        other => panic!("expected exactly one Ok and one Conflict, got {:?}", other),
    }

    let reopened = Store::open(root).unwrap();
    assert_eq!(reopened.generation(), 1);
    assert_eq!(reopened.all_operations().unwrap().len(), 1);

    // 2. Git adoption CAS fencing: stale expected_ref_oid fails with Conflict without moving ref.
    let mut selections = BTreeMap::new();
    selections.insert(subj("v.intent"), subj("v.value"));
    let mut closures = BTreeMap::new();
    closures.insert(subj("v.value"), Digest::from_bytes(b"v"));
    let basis1 = AcceptedBasis {
        schema: "intent-accepted/2".into(),
        revision: 1,
        parent_basis: None,
        source_commit: head_oid.clone(),
        kind: AdoptionKind::Policy,
        selections: selections.clone(),
        subject_closures: closures.clone(),
        targets: vec![target("python")],
        store_head: reopened.head().unwrap().clone(),
        loop_receipt: None,
        reason: "Basis 1".into(),
        adopted_by: human("alice"),
        adopted_at: "2026-11-29T00:00:00Z".into(),
    };
    let (oid1, dig1) = publish_accepted(root, "refs/heads/intent-accepted", None, &basis1).unwrap();

    let basis2 = AcceptedBasis {
        revision: 2,
        parent_basis: Some(dig1),
        reason: "Stale CAS attempt".into(),
        ..basis1
    };
    let err_none = publish_accepted(root, "refs/heads/intent-accepted", None, &basis2).unwrap_err();
    assert!(matches!(err_none, IntentError::Conflict(_)));

    let err_wrong =
        publish_accepted(root, "refs/heads/intent-accepted", Some(&head_oid), &basis2).unwrap_err();
    assert!(matches!(err_wrong, IntentError::Conflict(_)));

    assert_eq!(
        read_accepted(root, "refs/heads/intent-accepted")
            .unwrap()
            .unwrap()
            .0,
        oid1
    );
}

// ---------------------------------------------------------------------------
// CE14: Multi-Target Independent Adapters & Selective Invalidation
// ---------------------------------------------------------------------------

#[test]
fn ce14_multi_target_independent_adapters_and_selective_invalidation() {
    let ws = TempDir::new().unwrap();
    let root = ws.path();

    write_rel(
        root,
        "specs/totals.allium",
        r#"-- allium: 3
entity Totals {
    values: List<Decimal>
    amount: Decimal
    invariant ExactTotal { this.amount = this.values.sum }
}
rule ComputeTotals {
    when: ComputeTotals(values)
    ensures: Totals.created(values: values, amount: values.sum)
}
surface TotalsApi {
    provides: ComputeTotals(values: List<Decimal>)
}
"#,
    );

    // Target A: Python unittest
    write_rel(
        root,
        "impl_a/totals_a.py",
        "def compute_total(values):\n    return sum(values)\n",
    );
    write_rel(
        root,
        "impl_a/test_totals_a.py",
        r#"import sys, unittest
sys.path.insert(0, '.')
import totals_a

class TestTotals(unittest.TestCase):
    def test_exact_total(self):
        self.assertEqual(totals_a.compute_total([1, 2, 3]), 6)

if __name__ == '__main__':
    unittest.main()
"#,
    );

    // Target B: Python generating JUnit XML
    write_rel(
        root,
        "impl_b/totals_b.py",
        "def compute_total(values):\n    return sum(values)\n",
    );
    write_rel(
        root,
        "impl_b/run_junit_b.py",
        r#"import os, sys
sys.path.insert(0, '.')
import totals_b

assert totals_b.compute_total([1, 2, 3]) == 6
os.makedirs('reports', exist_ok=True)
with open('reports/totals-junit.xml', 'w') as f:
    f.write('<testsuite tests="1"><testcase classname="TotalsSuite" name="test_exact_total"/></testsuite>')
"#,
    );

    let mut cfg = init_workspace(root, "ce14", vec!["specs/totals.allium".into()]).unwrap();
    let totals_id = subj("totals.entity");
    let intent_id = subj("totals.intent");
    let target_a = target("py-unittest");
    let target_b = target("py-junit");
    cfg.aliases
        .insert("specs/totals.allium#Entity:Totals".into(), totals_id.clone());
    cfg.targets.insert(
        target_a.clone(),
        TargetConfig {
            command: vec![
                "python3".into(),
                "-m".into(),
                "unittest".into(),
                "test_totals_a.py".into(),
                "-v".into(),
            ],
            cwd: "impl_a".into(),
            adapter: AdapterKind::Unittest,
            junit_path: None,
            timeout_ms: 5_000,
            artifacts: vec![
                "impl_a/totals_a.py".into(),
                "impl_a/test_totals_a.py".into(),
            ],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    cfg.targets.insert(
        target_b.clone(),
        TargetConfig {
            command: vec!["python3".into(), "run_junit_b.py".into()],
            cwd: "impl_b".into(),
            adapter: AdapterKind::JunitXml,
            junit_path: Some("impl_b/reports/totals-junit.xml".into()),
            timeout_ms: 5_000,
            artifacts: vec![
                "impl_b/totals_b.py".into(),
                "impl_b/run_junit_b.py".into(),
            ],
            bindings: BTreeMap::new(),
            links: vec![],
        },
    );
    cfg.policy.required_targets = vec![target_a.clone(), target_b.clone()];
    save_config(root, &cfg).unwrap();

    let spec = analyze_workspace(root, &cfg).unwrap();
    let mut store = Store::open(root).unwrap();
    publish_one(
        &mut store,
        human("alice"),
        "select-totals",
        make_unsigned(
            "sel-totals",
            None,
            intent_id.clone(),
            None,
            vec![],
            vec![],
            RecordPayload::Selection(SelectionData {
                intent: intent_id,
                candidates: vec![totals_id.clone()],
                selected: Some(totals_id.clone()),
                rationale: "Verify Totals across two targets".into(),
                contributor: human("alice"),
                relationships: vec![],
            }),
        ),
    );

    let case_a = case("test_totals_a.TestTotals.test_exact_total");
    let mappings_a = all_mapped_obligations(&spec, &totals_id, &case_a);
    let (base_a, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &target_a,
        &totals_id,
        std::slice::from_ref(&case_a),
        &mappings_a,
        &["impl_a/test_totals_a.py".into()],
        &[],
        "base-a",
        "rev-a",
        agent("coder-a"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &target_a,
        &totals_id,
        &base_a,
        &[case_a],
        "obs-a",
    );

    let case_b = case("TotalsSuite::test_exact_total");
    let mappings_b = all_mapped_obligations(&spec, &totals_id, &case_b);
    let (base_b, _) = publish_baseline_and_review(
        root,
        &cfg,
        &spec,
        &mut store,
        &target_b,
        &totals_id,
        std::slice::from_ref(&case_b),
        &mappings_b,
        &["impl_b/run_junit_b.py".into()],
        &[],
        "base-b",
        "rev-b",
        agent("coder-b"),
        human("bob"),
    );
    run_and_publish_observation(
        root,
        &cfg,
        &spec,
        &mut store,
        &target_b,
        &totals_id,
        &base_b,
        &[case_b],
        "obs-b",
    );

    let both_ready = assess_store(root, &cfg, &spec, &store, None);
    assert_adoption_ready(&both_ready, "ce14 both_ready");
    assert!(both_ready.rows.iter().all(|r| r.passing));

    // Modify ONLY Target B's implementation file.
    write_rel(
        root,
        "impl_b/totals_b.py",
        "def compute_total(values):\n    total = 0\n    for v in values:\n        total += v\n    return total\n",
    );

    let after_b_edit = assess_store(root, &cfg, &spec, &store, None);
    assert!(after_b_edit.implementation_ready);
    assert!(!after_b_edit.adoption_ready);

    let rows_a: Vec<_> = after_b_edit
        .rows
        .iter()
        .filter(|r| r.target == target_a)
        .collect();
    let rows_b: Vec<_> = after_b_edit
        .rows
        .iter()
        .filter(|r| r.target == target_b)
        .collect();
    assert!(!rows_a.is_empty());
    assert!(!rows_b.is_empty());

    // Target A stays Passed & Approved!
    assert!(rows_a.iter().all(|r| {
        r.review == ReviewState::Approved
            && r.observation == ObservationState::Passed
            && r.passing
    }));
    // Only Target B flips to ObservationState::Stale (while keeping ReviewState::Approved)!
    assert!(rows_b.iter().all(|r| {
        r.review == ReviewState::Approved
            && r.observation == ObservationState::Stale
            && !r.passing
    }));
}
