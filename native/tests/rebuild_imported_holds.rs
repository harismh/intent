//! CurrentHeadsAndPolicyFloor, ExistingWorkflowUsesTheSameCore, PreserveHostFencing.
//! Authority judgments must reach continuation without copying the owning checkout.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::Value;
use std::process::Command;

const SCENARIO: &str = r#"import copy,json,os,pathlib,sys
home,binary,scenario=pathlib.Path(sys.argv[1]),pathlib.Path(sys.argv[2]),sys.argv[3]
sys.path.insert(0,str(home/'tests'))
os.environ['INTENT_WORK_TEST_BINARY']=str(binary)
from work_execution_support import PublicWorkFixture,write_json,FOCUS,TEST_FILE
c=PublicWorkFixture();c.setUp()
def successor(record,**changes):
    result={key:copy.deepcopy(value) for key,value in record.items() if key!='fingerprint'}
    result.update(revision=record['revision']+1,previous=record['fingerprint'])
    result.update(changes)
    return result
def pins(focus):
    graph=c.cli('graph','--project',c.repo/'project.json')
    wanted=set()
    for node in graph['nodes']:
        if node['kind']=='resolution' and node['data']['intent_id'] in focus:
            wanted.update(node['data']['closure'])
    assert wanted,focus
    return {node['data']['intent_id']:node['data']['own_hash'] for node in graph['nodes']
        if node['kind']=='definition' and node['data']['intent_id'] in wanted}
def ordinary(focus=FOCUS,code=0):
    args=['review-check','--root',c.repo,'--phase','implementation']
    for name in focus:args+=['--focus',name]
    args+=['--target','python','--target','javascript']
    value=c.cli(*args,code=code)
    assert value['status']==('permitted' if code==0 else 'blocked'),value
    return value
def decision(identity,focus):
    return c.review_record({'schema':'intent-decision-revision/1','id':identity,
        'revision':1,'previous':None,'scope':sorted(focus),'definitions':pins(focus),
        'question':'Synthetic fixture policy requires an explicit choice.',
        'options':['retain','replace'],'requires_human':True,'blocking':True,
        'status':'open','resolution':None,'reason':'Locally asserted test metadata, not an authenticated human judgment.'})
def actual_launch(attempt,previous=None):
    c.configure_host(label=attempt)
    c.launch(attempt=attempt,previous=previous)
    capture=c.captured(attempt)
    assert capture['stdin'].strip(),capture
    if previous:
        assert 'resume' in capture['argv'] and 'fixture-session-0001' in capture['argv'],capture
    current=c.current(c.show())
    assert current['id']==attempt and current['observation']['outcome']=='succeeded',current
    return pathlib.Path(current['workspace'])
try:
    request=c.path/'core-init.json';write_json(request,{'root':str(c.repo),'project':'project.json'})
    c.cli('core','init','--store',c.repo/'intent-records','--input',request)
    c.prepare_repository();c.create()
    original_requirements=ordinary()['requirements']
    workspace=actual_launch('initial-approved')
    workspace_head=c.git('rev-parse','HEAD',root=workspace)
    workspace_governance=(workspace/'review-governance.json').read_bytes()
    telemetry=['telemetry.record']
    assert not set(pins(telemetry)).intersection(pins(FOCUS)), 'Scope control must be genuinely unrelated'
    unrelated=decision('decision.telemetry',telemetry)
    if scenario=='review':
        requirement={key:copy.deepcopy(value) for key,value in c.requirement.items() if key!='fingerprint'}
        requirement.update(id='need.telemetry',revision=1,previous=None,scope=telemetry,
            definitions=pins(telemetry),outcome='Synthetic unrelated telemetry requirement.')
        c.review_record(requirement)
        baseline,_=c.output('review-baseline','--root',c.repo,'--focus',telemetry[0],
            '--target','python','--target','javascript','--test',TEST_FILE,
            '--test','implementations/javascript/javascript_tests.mjs',
            '--reconciliation','work-reconciliation.json','--test-author','telemetry-test-author','--test-author-kind','agent')
        c.review_record(baseline)
        telemetry_review={key:copy.deepcopy(value) for key,value in c.review.items() if key!='fingerprint'}
        telemetry_review.update(id='review.telemetry',revision=1,previous=None,baseline=baseline['id'],
            verdict='changes-requested',summary='Synthetic current adverse judgment about unrelated telemetry.')
        c.review_record(telemetry_review)
        c.review=c.review_record(successor(c.review,verdict='approved',
            summary='Synthetic current approved successor on the same unchanged work baseline.'))
    unrelated_gate=ordinary(telemetry,code=1)
    unrelated_codes={item['code'] for item in unrelated_gate['diagnostics']}
    assert unrelated_gate['decisions'][unrelated['id']]==unrelated['fingerprint'],unrelated_gate
    assert 'human_decision_required' in unrelated_codes and 'decision_stale' not in unrelated_codes,unrelated_gate
    if scenario=='review':
        assert 'review_not_approved' in unrelated_codes and 'review_stale' not in unrelated_codes,unrelated_gate
    permitted=ordinary()
    assert permitted['requirements']==original_requirements,permitted
    owning_test=c.repo/TEST_FILE
    owning_bytes=owning_test.read_bytes()
    workspace_test_bytes=(workspace/TEST_FILE).read_bytes()
    owning_test.write_bytes(owning_bytes+b'\n# Uncommitted owning-checkout comment; isolated work inputs are unchanged.\n')
    try:
        owning_gate=ordinary(code=1)
        assert 'review_stale' in {item['code'] for item in owning_gate['diagnostics']},owning_gate
        assert actual_launch('scoped-positive',previous='initial-approved')==workspace
        assert (workspace/TEST_FILE).read_bytes()==workspace_test_bytes
    finally:owning_test.write_bytes(owning_bytes)
    # Settle our restored file's Git stat cache before the unchanged preservation observer.
    c.git('status','--porcelain')
    assert (workspace/'review-governance.json').read_bytes()==workspace_governance
    if scenario=='review':
        adverse=c.review_record(successor(c.review,verdict='changes-requested',
            summary='Synthetic current adverse judgment for the same work baseline.'))
        assert adverse['baseline']==c.review['baseline']
        needed_code='review_not_approved'
    elif scenario=='decision':
        adverse=decision('decision.current-work',FOCUS)
        needed_code='human_decision_required'
    else:raise AssertionError(scenario)
    blocked=ordinary(code=1)
    assert blocked['requirements']==original_requirements, 'No changed requirement may confound this hold'
    codes={item['code'] for item in blocked['diagnostics']}
    assert needed_code in codes,blocked
    if scenario=='review':assert 'review_stale' not in codes,blocked
    before=c.show()
    c.configure_host(label='must-not-launch')
    rejected=c.reject(c.launch_args(attempt='blocked-negative',previous='scoped-positive'))
    assert needed_code in json.dumps(rejected),rejected
    assert adverse['id'] in json.dumps(rejected),rejected
    assert c.show()==before,'Rejection must preserve attempt, fence and work revision'
    assert c.git('rev-parse','HEAD',root=workspace)==workspace_head
    assert (workspace/'review-governance.json').read_bytes()==workspace_governance
    assert not (c.path/'must-not-launch-captured.json').exists()
    print(json.dumps({'status':'passed','scenario':scenario}))
finally:c.doCleanups()
"#;

fn scenario(name: &str) {
    let f = Fixture::new(name);
    let script = f.write("imported-holds.py", SCENARIO);
    let result = Command::new("python3")
        .args(["-I", "-B"])
        .arg(script)
        .arg(Fixture::home())
        .arg(env!("CARGO_BIN_EXE_intent"))
        .arg(name)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{name}: stdout={} stderr={}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let value: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["status"], "passed");
    assert_eq!(value["scenario"], name);
}

#[test]
fn current_imported_adverse_review_blocks_continuation_while_unrelated_and_approved_heads_do_not() {
    scenario("review");
}

#[test]
fn current_imported_blocking_decision_reaches_continuation_without_copying_the_authority_checkout() {
    scenario("decision");
}
