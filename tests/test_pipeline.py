"""Allium-driven implementation checks, coverage, stale evidence and failure handling."""
import copy
import json
from pathlib import Path
import subprocess
from unittest.mock import patch
from intent.allium import lower
from intent.frontend import to_linked,validate as validate_module
from intent.verification import requirements,verify,load_manifest,validate_evidence
from intent.service import analyze,plan,write_json
from intent.graph import digest
from intent.errors import IntentError
from intent.context_graph import build
from support import Fixture,ROOT


class Pipeline(Fixture):
    def test_python_and_javascript_execute_reviewed_allium_tests(self):
        """TEST-01 TEST-02: two independent implementations pass reviewed Allium test mappings and exact decimal cases."""
        g,ts,e=self.bundle();self.assertEqual(e['summary'],{'blocked':0,'failing':0,'passing-tests':22})
        report=analyze(g,ts,e)
        self.assertTrue(all(r['evidence']=='passing-tests' and not r['uncovered'] for r in report['rows']))
        self.assertFalse(any(t['purpose']=='implementation' for t in plan(report)['tasks']))
        self.assertEqual(len([n for n in build(g,ts,e)['nodes'] if n['kind']=='observation']),22)

    def test_known_target_defect_fails_only_its_implementation(self):
        """TEST-02: an empty-total defect fails the JavaScript implementation while Python remains passing."""
        self.mutate_manifest(lambda d:d['targets'][1]['command'].append('--fault-empty'))
        g,ts,e=self.bundle();fail=[r for r in e['records'] if r['outcome']=='failing']
        self.assertEqual({r['target_id'] for r in fail},{'javascript'})
        self.assertEqual({r['subject_id'] for r in fail},{'arithmetic.sum','arithmetic.total','arithmetic.surface'})
        self.assertTrue(all(r['outcome']=='passing-tests' for r in e['records'] if r['target_id']=='python'))
        self.assertIn('repair',{t['kind'] for t in plan(analyze(g,ts,e))['tasks']})

    def test_changed_allium_cannot_relabel_old_tests_as_current(self):
        """TEST-03: changed Allium meaning blocks execution until the reviewed test specification pins are updated."""
        old,ts,e=self.bundle()
        self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount > 0')
        new,targets,_=self.bundle(False)
        rows=analyze(new,targets,e)['rows']
        self.assertTrue(all(r['freshness']=='stale' for r in rows if r['intent_id']=='billing.issue'))
        fresh=verify(new,targets)
        self.assertEqual(fresh['summary']['passing-tests'],0)
        self.assertTrue(any('different Allium revision' in r['details'] for r in fresh['records']))

    def test_comment_only_change_preserves_test_review_pins(self):
        """TEST-03: comments update source provenance while semantic test review pins and evidence stay current."""
        g,ts,e=self.bundle();self.edit('specs/billing/invoices.allium','-- allium: 3','-- allium: 3\n-- editorial clarification')
        new,targets,new_e=self.bundle();self.assertEqual(new_e['summary']['passing-tests'],22)
        self.assertTrue(all(r['evidence']=='passing-tests' for r in analyze(new,targets,e)['rows']))

    def test_allium_plan_duplicate_ids_are_not_collapsed(self):
        """TEST-04: repeated upstream planner IDs retain independent coverage obligations."""
        g,_,_=self.bundle(False);needed=[r['id'] for r in requirements(g)['billing.surface']]
        self.assertIn('surface-provides.Billing@1',needed);self.assertIn('surface-provides.Billing@2',needed)

    def test_passing_test_with_missing_coverage_is_insufficient(self):
        """TEST-04: passing results cannot satisfy omitted Allium planner obligations."""
        def weaken(d):
            for t in d['targets']:
                next(c for c in t['checks'] if c['id']=='billing.issue')['covers']=['behavior']
        self.mutate_manifest(weaken);g,ts,e=self.bundle()
        self.assertEqual(e['summary']['passing-tests'],22)
        rows=[r for r in analyze(g,ts,e)['rows'] if r['intent_id']=='billing.issue']
        self.assertTrue(all(r['evidence']=='none' and r['uncovered'] for r in rows))

    def test_no_tests_do_not_pass_vacuously(self):
        """TEST-04: an empty target suite remains uncovered and the verification CLI returns failure."""
        self.mutate_manifest(lambda d:[t.update(checks=[]) for t in d['targets']])
        g,ts,e=self.bundle();self.assertFalse(e['records'])
        self.assertTrue(all(r['evidence']=='none' for r in analyze(g,ts,e)['rows']))
        self.cli('verify','--project',self.config,'--manifest',self.manifest,'--output',self.path/'e.json',code=1)

    def test_unbound_and_missing_artifacts_block_tests(self):
        """TEST-05: missing implementation bindings or declared artifacts block target execution."""
        self.mutate_manifest(lambda d:d['targets'][0]['bindings'].pop('billing.issue'))
        g,ts,e=self.bundle();self.assertEqual(e['summary']['blocked'],11)
        (self.project/'implementations/javascript/javascript_app.mjs').unlink()
        g,ts,e=self.bundle();self.assertEqual(e['summary']['blocked'],22)

    def test_implementation_and_test_artifact_edits_stale_evidence(self):
        """EVID-01: implementation or test source edits invalidate evidence for the changed target."""
        g,ts,e=self.bundle()
        self.edit('implementations/python/python_tests.py','import json','import json\n# revised tests')
        _,targets,_=self.bundle(False)
        rows=analyze(g,targets,e)['rows']
        self.assertTrue(all(r['freshness']=='stale' for r in rows if r['target_id']=='python'))
        self.assertTrue(all(r['evidence']=='passing-tests' for r in rows if r['target_id']=='javascript'))

    def test_frontend_and_verifier_changes_stale_evidence(self):
        """EVID-01: upstream tool or service verifier changes prevent reuse of prior observations."""
        g,ts,e=self.bundle();changed=copy.deepcopy(g)
        next(n for n in changed['nodes'] if n['kind']=='module')['source']['allium_tools']['binary_sha256']='0'*64
        self.assertTrue(all(r['freshness']=='stale' for r in analyze(changed,ts,e)['rows']))
        with patch('intent.verification.verifier_hash',return_value='1'*64):
            self.assertTrue(all(r['freshness']=='stale' for r in analyze(g,ts,e)['rows']))

    def test_wrong_subject_and_coverage_do_not_match(self):
        """EVID-02: a passing record cannot be reassigned to another Allium declaration or coverage set."""
        g,ts,e=self.bundle();record=next(r for r in e['records'] if r['subject_id']=='billing.issue')
        record['subject_id']='billing.create'
        row=next(r for r in analyze(g,ts,e)['rows'] if r['intent_id']=='billing.issue' and r['target_id']==record['target_id'])
        self.assertEqual(row['freshness'],'stale')
        e['records'].append(copy.deepcopy(record))
        with self.assertRaises(IntentError):validate_evidence(e)

    def test_legacy_schemas_and_expression_expectations_are_rejected(self):
        """ONLY-01 TEST-05: the service rejects old behavioral profiles and expectation-bearing manifests."""
        g,ts,e=self.bundle();e['schema']='intent-evidence/1'
        with self.assertRaises(IntentError):validate_evidence(e)
        self.mutate_manifest(lambda d:d['targets'][0]['checks'][0].update(expected=42))
        with self.assertRaises(IntentError):self.bundle(False)
        module=lower(self.config,self.binary);module['definitions'][0]['profile']='intent-expressions/1'
        with self.assertRaises(IntentError):validate_module(module)

    def fake_runner(self,mode):
        g,ts,_=self.bundle(False)
        def fake(command,**kw):
            request=json.loads(kw['input'])
            results=[{'check_id':c['id'],'outcome':'passed','details':'fixture'} for c in request['checks']]
            response={'schema':'intent-test-results/1','request_id':request['request_id'],'results':results}
            code=0
            if mode=='omit':results.pop()
            elif mode=='duplicate':results.append(results[0])
            elif mode=='nonce':response['request_id']='old request'
            elif mode=='skip':results[0]['outcome']='skipped'
            elif mode=='exit':code=7
            elif mode=='json':return subprocess.CompletedProcess(command,0,'not json','')
            elif mode=='timeout':raise subprocess.TimeoutExpired(command,10)
            return subprocess.CompletedProcess(command,code,json.dumps(response),'')
        with patch('intent.verification.subprocess.run',side_effect=fake):return g,ts,verify(g,ts)

    def test_incomplete_duplicate_or_replayed_runner_output_is_blocked(self):
        """TEST-05: missing, duplicate and previous-request test results cannot create passing evidence."""
        for mode in ('omit','duplicate','nonce','exit','json','timeout'):
            with self.subTest(mode=mode):self.assertEqual(self.fake_runner(mode)[2]['summary']['blocked'],22)

    def test_skipped_tests_are_blocked(self):
        """TEST-05: a skipped target test is never treated as passing."""
        g,ts,e=self.fake_runner('skip');self.assertEqual(e['summary']['blocked'],2)
        self.assertTrue(any(r['evidence']=='blocked' for r in analyze(g,ts,e)['rows']))

    def test_mutating_test_artifacts_during_run_is_blocked(self):
        """TEST-05: test processes cannot change their fingerprinted artifacts and retain a pass."""
        g,ts,_=self.bundle(False);real=subprocess.run
        def mutate(*a,**kw):
            result=real(*a,**kw)
            p=self.project/'implementations/python/python_app.py';p.write_text(p.read_text()+'\n# mutation\n')
            return result
        with patch('intent.verification.subprocess.run',side_effect=mutate):e=verify(g,ts)
        self.assertTrue(any(r['outcome']=='blocked' and 'changed' in r['details'] for r in e['records']))

    def test_malformed_manifests_fail_early(self):
        """TEST-05: duplicate mappings, unknown Allium IDs and outside-project artifacts are rejected."""
        original=json.loads(self.manifest.read_text())
        mutations=[lambda d:d['targets'][0]['checks'].append(d['targets'][0]['checks'][0]),
                   lambda d:d['targets'][0]['checks'][0].update(intent_id='unknown'),
                   lambda d:d['targets'][0]['artifacts'].append('../outside.py')]
        for mutation in mutations:
            data=copy.deepcopy(original);mutation(data);write_json(self.manifest,data)
            with self.assertRaises(IntentError):self.bundle(False)

    def test_cli_allium_only_roundtrip_and_output_protection(self):
        """CLI-01: all active behavioral commands require an Allium project and preserve their inputs."""
        evidence=self.path/'evidence.json';graph=self.path/'graph.json';packet=self.path/'context.json'
        self.cli('verify','--project',self.config,'--manifest',self.manifest,'--output',evidence)
        self.cli('check','--project',self.config,'--manifest',self.manifest,'--evidence',evidence)
        self.cli('requirements','--project',self.config)
        self.cli('graph','--project',self.config,'--manifest',self.manifest,'--evidence',evidence,'--output',graph)
        self.cli('context','--graph',graph,'--focus','billing.issue','--purpose','implementation','--output',packet)
        self.cli('context-check','--graph',graph,'--packet',packet)
        for path in [self.config,self.manifest,self.project/'specs/shared/money.allium',self.project/'implementations/python/python_app.py']:
            before=path.read_bytes();self.cli('verify','--project',self.config,'--manifest',self.manifest,'--output',path,code=2)
            self.assertEqual(path.read_bytes(),before)
        self.cli('parse','old.intent',code=2)
        self.assertFalse((ROOT/'intent/syntax.py').exists());self.assertFalse((ROOT/'intent/runtime.py').exists())
        self.assertFalse(list((ROOT/'examples').rglob('*.intent')))
