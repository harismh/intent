"""Harness adapter. All observations come from the native NDJSON target."""
import io
import json
import os
from pathlib import Path
import sys
import unittest
from contract_suite import ContractTests

ROOT=Path(__file__).resolve().parents[1]
lang=sys.argv[1]
if lang not in ('go','rust'):raise SystemExit('choose go or rust')
os.environ['RETRIEVAL_COMMAND']=json.dumps([str(ROOT/'.build'/lang/'retrieval')])
request=json.load(sys.stdin)
if request.get('schema')!='intent-test-request/1':raise SystemExit('expected harness test request')

class Results(unittest.TextTestResult):
    def __init__(self,*a,**k):super().__init__(*a,**k);self.outcomes={}
    def addSuccess(self,t):super().addSuccess(t);self.outcomes[t._testMethodName]='passed'
    def addFailure(self,t,e):super().addFailure(t,e);self.outcomes[t._testMethodName]='failed'
    def addError(self,t,e):super().addError(t,e);self.outcomes[getattr(t,'_testMethodName',str(t))]='failed'
    def addSkip(self,t,r):super().addSkip(t,r);self.outcomes[t._testMethodName]='failed'

stream=io.StringIO()
r=unittest.TextTestRunner(stream=stream,resultclass=Results,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(ContractTests))
print(stream.getvalue(),file=sys.stderr)
groups=json.loads((ROOT/'tests/coverage.json').read_text())['subjects']
results=[]
for check in request['checks']:
    names=groups[check['intent_id']]
    infrastructure_failure=any(not hasattr(t,'_testMethodName') for t,_ in r.errors) or r.testsRun!=len(unittest.defaultTestLoader.getTestCaseNames(ContractTests))
    passed=not infrastructure_failure and all(r.outcomes.get(n)=='passed' for n in names)
    results.append(dict(check_id=check['id'],outcome='passed' if passed else 'failed',details=json.dumps({'native':lang,'groups':{n:r.outcomes.get(n,'not-run') for n in names},'suite_groups':r.testsRun})))
print(json.dumps(dict(schema='intent-test-results/1',request_id=request['request_id'],results=results)))
