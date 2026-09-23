//! Source: CurrentHeadsAndPolicyFloor, ExistingWorkflowUsesTheSameCore and PreserveExactGitAdoption.
//! A real initialized accepted baseline retains its hold after the candidate omits local records.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::Value;
use std::process::Command;

const SCENARIO: &str = r#"import json,os,pathlib,shutil,sys
home,binary=map(pathlib.Path,sys.argv[1:3])
sys.path.insert(0,str(home/'tests'));os.environ['INTENT_WORK_TEST_BINARY']=str(binary)
from work_execution_support import PublicWorkFixture,SELECTIONS,write_json
c=PublicWorkFixture();c.setUp();serial=0
def core(operation,value):
    global serial
    serial+=1;path=c.path/f'core-{serial}.json';write_json(path,value)
    return c.cli('core',operation,'--store',c.repo/'intent-records','--input',path)
def blocked(*args):
    result=c.raw(*args)
    assert result.returncode in (1,2),(result.returncode,result.stdout,result.stderr)
    assert 'panicked at' not in result.stderr
    value=json.loads(result.stderr or result.stdout)
    assert isinstance(value,dict)
    assert value.get('error') or value.get('diagnostics') or value.get('adoption'),value
    assert 'inherited-currency-hold' in json.dumps(value),value
    return value
try:
    core('init',{'root':str(c.repo),'project':'project.json'})
    model=c.repo/'implementations/python/python_app.py'
    model.write_text(model.read_text()+'''\n_original_money_for_fixture = money
def money(amount, currency='USD'):
    if currency == '': raise ValueError('Injected inherited fixture discrepancy')
    return _original_money_for_fixture(amount, currency)
''')
    probe=c.repo/'currency_probe.py'
    probe.write_text('import sys,unittest\nsys.path.insert(0,'+repr(str(model.parent))+')\nfrom python_app import money\n'
        'class Case(unittest.TestCase):\n'
        '    def test_control(self): self.assertEqual(money(1,"USD")["currency"],"USD")\n'
        '    def test_empty(self): self.assertEqual(money(1,"")["currency"],"")\n'
        'if __name__=="__main__": unittest.main(verbosity=2)\n')
    run=core('run',{'id':'observed-currency-gap','subject':'money.value','target':'python',
        'argv':['python3','-B',str(probe)],'cwd':str(c.repo),'timeout_ms':5000,'adapter':'unittest',
        'inputs':[{'kind':'test','key':'currency-probe','path':str(probe)},
            {'kind':'implementation','key':'money-code','path':str(model)}]})['record']
    assert run['data']['tests']=={'passed':1,'failed':1,'skipped':0,'total':2}
    finding=core('finding',{'action':'open','id':'inherited-currency-hold','subject':'money.value','target':'python',
        'observed_revision':c.pins()['money.value'],'evidence':[run['id']],
        'counterexample':'Unrestricted String currency permits empty text but the implementation rejects it.','blocking':True})['record']
    assert finding['data']['status']=='open'
    c.prepare_repository()
    accepted=c.accepted_basis()
    # git-init is a real accepted baseline initialization, not a fabricated decision-bearing adoption.
    shutil.rmtree(c.repo/'intent-records')
    c.base=c.commit('Candidate deliberately omits retained finding records')
    assert not (c.repo/'intent-records').exists()
    c.create('omitted-record-work')
    refs=c.git('show-ref')
    arguments=['git-propose','--repository',c.repo,'--candidate',c.base,'--kind','policy']
    for goal,refinement in SELECTIONS.items():arguments.extend(['--select',goal+'='+refinement])
    attempt,attempt_path=c.output(*arguments)
    evidence,evidence_path=c.output('git-verify','--repository',c.repo,'--candidate',c.base)
    assert evidence['summary']['blocked']==0 and evidence['summary']['failing']==0,evidence
    assert evidence['summary']['passing-tests']==22
    blocked('git-review','--repository',c.repo,'--attempt',attempt_path,'--evidence',evidence_path)
    blocked('git-adopt','--repository',c.repo,'--attempt',attempt_path,'--evidence',evidence_path,
        '--reason','Negative inherited-hold control must not publish')
    assert c.accepted_basis()==accepted and c.git('show-ref')==refs
    c.configure_host(label='forbidden-launch')
    rejection=c.reject(c.launch_args('omitted-record-work','first'))
    assert 'inherited-currency-hold' in json.dumps(rejection),rejection
    assert not (c.path/'forbidden-launch-captured.json').exists()
    assert not (c.path/'forbidden-launch-version.json').exists(),'Hold admission precedes even the host probe'
    assert c.show('omitted-record-work')['current_attempt'] is None
    assert c.accepted_basis()==accepted and c.git('show-ref')==refs
    print(json.dumps({'status':'passed','finding':finding['id']}))
finally:c.doCleanups()
"#;

#[test]
fn omitted_local_records_cannot_erase_an_inherited_finding_or_deliver_a_host_goal() {
    let f = Fixture::new("inherited-hold");
    let script = f.write("inherited-hold.py", SCENARIO);
    let result = Command::new("python3")
        .args(["-I", "-B"])
        .arg(script)
        .arg(Fixture::home())
        .arg(env!("CARGO_BIN_EXE_intent"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let output: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(output["status"], "passed");
    assert_eq!(output["finding"], "inherited-currency-hold");
}
