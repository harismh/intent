//! Source: CompletionMatchesPurpose, ExistingWorkflowUsesTheSameCore, and PreserveExactGitAdoption.
//! Reuses the existing public-process host/work fixture; no implementation import or private RPC.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::Value;
use std::process::Command;

const WORK_SCENARIO: &str = r#"import json,os,pathlib,sys
home,binary,scenario=pathlib.Path(sys.argv[1]),pathlib.Path(sys.argv[2]),sys.argv[3]
sys.path.insert(0,str(home/'tests'))
os.environ['INTENT_WORK_TEST_BINARY']=str(binary)
from work_execution_support import PublicWorkFixture,write_json
c=PublicWorkFixture();c.setUp()
serial=0
def core(operation,value,rejected=False,root=None):
    global serial
    serial+=1;root=root or c.repo
    path=c.path/f'core-request-{serial}.json';write_json(path,value)
    args=['core',operation,'--store',root/'intent-records','--input',path]
    if not rejected:return c.cli(*args)
    result=c.raw(*args)
    assert result.returncode in (1,2),(result.returncode,result.stdout,result.stderr)
    assert 'panicked at' not in result.stderr
    error=json.loads(result.stderr or result.stdout)
    assert isinstance(error,dict) and isinstance(error.get('error'),dict),error
    assert error['error'].get('code') and error['error'].get('message'),error
    return error
try:
    core('init',{'root':str(c.repo),'project':'project.json'})
    c.prepare_repository()
    if scenario=='delivery':
        earlier=c.adopt(c.base)
        (c.repo/'planned-revision.txt').write_text('A distinct candidate with the same required behavior.\n')
        c.base=c.commit('Exact later candidate for the delivery task')
        c.create()
        task=core('task',{'id':'deliver-change','purpose':'delivery','subject':'billing.refinement.issue','target':'python',
            'requirements':[],'findings':[],'dependencies':[],'work_id':'work'})['record']
        c.launch();c.handoff()
        accepted=c.adopt(c.base)
        work=c.complete(accepted)
        assert work['status']=='completed'
        assert work['completion']['source_commit']==c.base
        assert work['completion']['accepted_basis']==accepted
        assert accepted!=earlier
        request={'id':'deliver-change','expected_revision':task['revision'],'deliverable':'accepted:'+earlier,'limits':[]}
        core('complete',request,rejected=True)
        request['deliverable']='accepted:'+accepted
        complete=core('complete',request)['record']
        assert complete['data']['status']=='completed',complete
        assert complete['predecessor']==task['revision']
        assert c.accepted_basis()==accepted,'Task completion must not manufacture another adoption'
        request['expected_revision']=complete['revision']
        core('complete',request,rejected=True)
    elif scenario=='continuation':
        c.create();c.launch()
        c.configure_host(label='second')
        c.launch(attempt='second',previous='first')
        first_capture,second_capture=c.captured('first'),c.captured('second')
        assert first_capture['stdin'].strip() and second_capture['stdin'].strip()
        assert 'resume' in second_capture['argv'] and 'fixture-session-0001' in second_capture['argv'],second_capture
        assert c.current(c.show())['observation']['outcome']=='succeeded'
        before_workspace=pathlib.Path(c.current(c.show())['workspace'])
        before_head=c.git('rev-parse','HEAD',root=before_workspace)
        model=c.repo/'implementations/python/python_app.py'
        model.write_text(model.read_text()+'''\n_original_money_for_fixture = money
def money(amount, currency='USD'):
    if currency == '': raise ValueError('Injected isolated fixture discrepancy')
    return _original_money_for_fixture(amount, currency)
''')
        probe=c.repo/'.fixture-tests/empty_currency.py';probe.parent.mkdir()
        probe.write_text('import sys,unittest\nsys.path.insert(0,'+repr(str(model.parent))+')\nfrom python_app import money\n'
            'class CurrencyCase(unittest.TestCase):\n'
            '    def test_positive_control(self): self.assertEqual(money(1,"USD")["currency"],"USD")\n'
            '    def test_empty_currency(self): self.assertEqual(money(1,"")["currency"],"")\n'
            'if __name__=="__main__": unittest.main(verbosity=2)\n')
        run=core('run',{'id':'currency-counterexample','subject':'money.value','target':'python',
            'argv':['python3','-B',str(probe)],'cwd':str(c.repo),'timeout_ms':5000,'adapter':'unittest',
            'inputs':[{'kind':'test','key':'currency-probe','path':str(probe)},
                {'kind':'implementation','key':'python-money','path':str(model)}]})['record']
        assert run['data']['outcome']=='failed'
        assert run['data']['tests']['passed']==1 and run['data']['tests']['failed']==1,run
        finding=core('finding',{'action':'open','id':'authority-currency-finding','subject':'money.value','target':'python',
            'observed_revision':c.pins()['money.value'],'evidence':[run['id']],
            'counterexample':'Money currency is String without a nonempty constraint, but empty currency raises.','blocking':True})['record']
        assert finding['data']['status']=='open'
        evidence,_=c.output('verify','--project',c.repo/'project.json','--manifest',c.repo/'targets.json')
        assert evidence['summary']['blocked']==0 and evidence['summary']['failing']==0,evidence
        c.configure_host(label='blocked-third')
        rejection=c.reject(c.launch_args(attempt='third',previous='second'))
        assert 'authority-currency-finding' in json.dumps(rejection),rejection
        assert c.git('rev-parse','HEAD',root=before_workspace)==before_head
        assert c.show()['current_attempt']=='second'
        assert not (c.path/'blocked-third-captured.json').exists(),'Rejected continuation must not deliver a host goal'
    else:raise AssertionError(scenario)
    print(json.dumps({'status':'passed','scenario':scenario}))
finally:
    c.doCleanups()
"#;

fn scenario(name: &str) {
    let f = Fixture::new(name);
    let script = f.write("work-scenario.py", WORK_SCENARIO);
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
fn delivery_task_requires_the_actual_matching_git_acceptance_for_its_bound_work() {
    scenario("delivery");
}

#[test]
fn existing_work_continuation_rechecks_durable_authority_findings_before_host_delivery() {
    scenario("continuation");
}
