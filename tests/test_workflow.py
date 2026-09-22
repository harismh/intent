"""Synthetic native phase records exercise integration; real target processes supply test evidence.

The fixture does not claim that an upstream agent was launched or performed weed/witness.
"""
import copy
import hashlib
import json
from pathlib import Path
from unittest.mock import patch
from support import Fixture,SELECTIONS
from intent import workflow,workspace,git_registry
from intent.catalog import read_json
from intent.context_graph import build,context,validate
from intent.errors import IntentError
from intent.graph import digest
from intent.service import write_json


class Workflow(Fixture):
    def prepare_native(self, focus=None, targets=None):
        self.request=workflow.prepare(self.project,'Exercise the fixture','fixture',
            focus or list(SELECTIONS.values()),targets or ['python','javascript'],self.binary)
        self.ledger=self.project/self.request['ledger'];self.ledger.parent.mkdir(exist_ok=True)
        tests=['implementations/python/python_tests.py','implementations/javascript/javascript_tests.mjs']
        hashes={p:hashlib.sha256((self.project/p).read_bytes()).hexdigest() for p in tests}
        data={'goal':self.request['goal'],'mode':'spec-first','tick':1,'open_questions':[],
              'generated_test_hashes':hashes,'reconciliation':'11 obligations, 11 covered, 0 uncovered',
              'last_results':{
                  'weed':{'phase':'weed','mode':'check','verdict':'clean','divergences':[], 'summary':'Synthetic clean fixture'},
                  'propagate':{'phase':'propagate','obligations':{'total':11,'covered':11,'uncovered':0},
                               'uncovered_obligations':[],'generated_tests':[{'path':p,'hash':h} for p,h in hashes.items()],
                               'summary':'Synthetic coverage fixture'}}}
        write_json(self.ledger,data)
        self.trace=self.ledger.with_suffix('.trace.jsonl')
        self.trace.write_text(json.dumps({'tick':1,'tests':{'passed':22,'failed':0},'weed':'clean',
                                         'uncovered_obligations':0,'open_questions':{'blocking':0,'parked':0}})+'\n')
        return self.request

    def witness(self, point, change=None):
        value={'phase':'witness','verdict':'PASS','checks':[{'name':n,'result':'pass','ground_truth':'Synthetic integration fixture, not an executed witness'}
              for n in ('tests-pass','no-test-weakened','coverage','weed-verdict','open-questions','convergence')],
               'violations':[],'record_path':point['witness_path'],'summary':'Synthetic passing witness fixture'}
        if change:change(value)
        write_json(self.project/point['witness_path'],value)
        return value

    def receipt(self, **kwargs):
        self.prepare_native(**kwargs)
        point=workflow.checkpoint(self.project,self.request,self.binary)
        self.witness(point)
        return workflow.ingest(self.project,point,self.binary)

    def test_runtime_pinned_and_upstream_schemas_enforced(self):
        """LOOP-01: runtime resource hashes and native phase schemas reject incompatible handoffs."""
        base,identity=workflow.runtime()
        self.assertEqual(identity['revision'],'4870af97e4d742c66158e82a44fabec00d7a120a')
        self.assertTrue((base/'skills/allium/SKILL.md').is_file())
        for record in ({'goal':'x','mode':'spec-first','tick':True},{'goal':'x','mode':'other','tick':1}):
            with self.assertRaises(IntentError):workflow.native(record,'ledger')
        with self.assertRaises(IntentError):workflow.native({'verdict':'clean','divergences':[],'summary':'x','made_up':1},'weed')
        with self.assertRaises(IntentError):workflow.validate_schema(3,{'type':'integer','minimum':0})

    def test_preparation_uses_upstream_host_contract_and_scoped_context(self):
        """LOOP-02: the host receives pinned skills, explicit targets and scoped read-only context; no agent is launched."""
        with patch('intent.workflow.verify',side_effect=AssertionError('prepare must not run tests')):
            request=workflow.prepare(self.project,'Implement billing','billing',['billing.issue'],['python'],self.binary)
        self.assertNotIn('telemetry.record',request['context']['scope'])
        self.assertEqual(request['targets'],['python']);self.assertFalse(request['authority']['adopt'])
        self.assertFalse((self.project/'.allium-loop').exists())
        with self.assertRaises(IntentError):workflow.prepare(self.project,'x','x',['billing.issue'],['missing'],self.binary)

    def test_receipt_preserves_native_records_and_reruns_tests(self):
        """LOOP-03 LOOP-04: ingestion retains native records and executes real target verification before accepting an observation."""
        receipt=self.receipt()
        self.assertEqual(receipt['status'],'witness-pass',receipt['blockers'])
        self.assertEqual(receipt['verification']['summary']['passing-tests'],22)
        self.assertEqual(receipt['checkpoint']['native']['ledger'],read_json(self.ledger))
        self.assertEqual(workflow.assess(self.project,receipt,self.binary)['freshness'],'current')
        w,m,g,ts=workspace.load(self.project,binary=self.binary)
        graph=build(g,ts,workspace=(w,self.project),loops=[(receipt,'current')]);validate(graph)
        packet=context(graph,['billing.issue'],'implementation')
        self.assertTrue(any(n['kind']=='loop_run' and n['provenance']=='observed' for n in packet['graph']['nodes']))
        self.assertIsNone(graph['roots']['accepted_head'])

    def test_input_edits_invalidate_witness_and_prior_receipt(self):
        """LOOP-03: comment, implementation, manifest and tool changes cannot reuse a current workflow receipt."""
        receipt=self.receipt();point=receipt['checkpoint']
        for path in ('specs/billing/invoices.allium','implementations/python/python_app.py'):
            p=self.project/path;original=p.read_text();p.write_text(original+'\n'+('-- comment' if path.endswith('.allium') else '# change')+'\n')
            self.assertEqual(workflow.assess(self.project,receipt,self.binary)['freshness'],'stale')
            with self.assertRaises(IntentError):workflow.ingest(self.project,point,self.binary)
            p.write_text(original)
        with patch('intent.workflow.verifier_hash',return_value='0'*64):
            self.assertEqual(workflow.assess(self.project,receipt,self.binary)['freshness'],'stale')

    def test_native_mutation_and_cross_run_witness_are_rejected(self):
        """LOOP-03: a different ledger, trace, goal or witness path cannot be attached to a completed checkpoint."""
        self.prepare_native();point=workflow.checkpoint(self.project,self.request,self.binary)
        self.witness(point,lambda w:w.update(record_path='.allium-loop/other.witness.json'))
        with self.assertRaises(IntentError):workflow.ingest(self.project,point,self.binary)
        self.witness(point);original=self.trace.read_text();self.trace.write_text(original.replace('"passed": 22','"passed": 23'))
        with self.assertRaises(IntentError):workflow.ingest(self.project,point,self.binary)
        with self.assertRaises(IntentError):workflow.checkpoint(self.project,self.request,self.binary)

    def test_vacuous_or_contradictory_success_stays_blocked(self):
        """LOOP-04: schema-valid PASS with no substantive checks cannot certify convergence."""
        self.prepare_native();point=workflow.checkpoint(self.project,self.request,self.binary)
        self.witness(point,lambda w:w.update(checks=[]))
        receipt=workflow.ingest(self.project,point,self.binary)
        self.assertEqual(receipt['status'],'blocked');self.assertIn('incomplete-witness',receipt['blockers'])
        forged=copy.deepcopy(receipt);forged.update(status='witness-pass',blockers=[])
        forged=workflow.sealed({k:v for k,v in forged.items() if k!='fingerprint'})
        with self.assertRaises(IntentError):workflow.validate_receipt(forged)

    def test_generated_test_baselines_and_gaps_remain_visible(self):
        """LOOP-04: altered test baselines and uncovered obligations block an otherwise green witness."""
        self.prepare_native();ledger=read_json(self.ledger)
        ledger['generated_test_hashes']['implementations/python/python_tests.py']='0'*64
        ledger['last_results']['propagate']['obligations']={'total':12,'covered':11,'uncovered':1}
        write_json(self.ledger,ledger)
        point=workflow.checkpoint(self.project,self.request,self.binary);self.witness(point)
        receipt=workflow.ingest(self.project,point,self.binary)
        self.assertIn('uncovered-obligations',receipt['blockers'])
        self.assertTrue(any(b.startswith('generated-test-hash-mismatch') for b in receipt['blockers']))

    def test_stale_receipt_does_not_observe_revised_definitions(self):
        """LOOP-03: historical loop subjects remain retrievable without certifying their revised definitions."""
        receipt=self.receipt()
        self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount > 0')
        w,m,g,ts=workspace.load(self.project,binary=self.binary)
        graph=build(g,ts,loops=[(receipt,'stale')]);validate(graph)
        nodes={n['id']:n for n in graph['nodes']}
        changed=next(n['id'] for n in graph['nodes'] if n['kind']=='definition' and n['data']['intent_id']=='billing.issue')
        self.assertFalse(any(e['relation']=='observes-definition' and e['to']==changed for e in graph['edges']))
        packet=context(graph,['billing.issue'],'implementation')
        self.assertTrue(any(n['kind']=='loop_run' and n['data']['freshness']=='stale' for n in packet['graph']['nodes']))

    def test_malformed_envelopes_fail_explicitly(self):
        """LOOP-01 LOOP-04: unsupported or malformed host envelopes cannot hide behind recomputed hashes."""
        receipt=self.receipt()
        for key,value in [('scope',False),('inputs',{}),('projection',{}),('source_commit',123)]:
            malformed=copy.deepcopy(receipt['checkpoint']);malformed[key]=value
            malformed=workflow.sealed({k:v for k,v in malformed.items() if k!='fingerprint'})
            with self.assertRaises(IntentError):workflow.validate_checkpoint(malformed)

    def test_loop_gate_requires_committed_scope_and_retains_adopted_receipt(self):
        """LOOP-05: opt-in Git policy requires current full-scope loop evidence and retains it at adoption."""
        self.git('init','-q');self.git('config','user.name','Fictional Reviewer');self.git('config','user.email','fictional@example.invalid')
        self.commit()
        git_registry.initialize(self.project,'HEAD','project.json','targets.json','billing',list(SELECTIONS),['python','javascript'],require_loop=True)
        receipt=self.receipt()
        attempt=self.attempt();evidence=git_registry.verify_candidate(self.project,'HEAD')
        self.assertEqual(git_registry.review(self.project,attempt,evidence)['blockers'][-1]['code'],'workflow_required')
        result=git_registry.review(self.project,attempt,evidence,receipt)
        self.assertEqual(result['adoption'],'ready-for-decision',result['blockers'])
        before=(self.git('rev-parse','HEAD'),self.git('diff','--cached'))
        result=git_registry.adopt(self.project,attempt,evidence,'Accept synthetic workflow fixture',receipt)
        self.assertEqual(result['adoption'],'adopted',result['blockers'])
        self.assertEqual(git_registry.load(self.project)['basis']['workflow'],receipt)
        graph=git_registry.graph(self.project,'HEAD',evidence);validate(graph)
        self.assertTrue(any(n['kind']=='loop_run' and n['data']['freshness']=='accepted-snapshot' for n in graph['nodes']))
        self.assertEqual(before,(self.git('rev-parse','HEAD'),self.git('diff','--cached')))

    def test_narrow_and_dirty_workflows_cannot_adopt_broader_commits(self):
        """LOOP-05: a witness for one behavior or uncommitted files cannot satisfy a broader Git adoption."""
        self.init_repo()
        receipt=self.receipt(focus=['billing.issue'])
        attempt=self.attempt();evidence=git_registry.verify_candidate(self.project,'HEAD')
        self.assertTrue(any('scope' in b['message'] for b in git_registry.review(self.project,attempt,evidence,receipt)['blockers']))
        (self.project/self.request['witness']).unlink()
        self.edit('implementations/python/python_app.py','from copy import deepcopy','from copy import deepcopy\n# uncommitted')
        point=workflow.checkpoint(self.project,self.request,self.binary)
        self.assertIsNone(point['source_commit'])

    def test_cli_roundtrip_and_artifact_protection(self):
        """CLI-03 LOOP-02: public workflow commands protect native records and produce inspectable receipts."""
        request=self.prepare_native();request_path=self.path/'request.json';write_json(request_path,request)
        point_path=self.path/'checkpoint.json'
        self.cli('loop-checkpoint','--root',self.project,'--request',request_path,'--output',self.ledger,code=2)
        self.cli('loop-checkpoint','--root',self.project,'--request',request_path,'--output',point_path)
        self.witness(read_json(point_path));receipt_path=self.path/'receipt.json'
        self.cli('loop-ingest','--root',self.project,'--checkpoint',point_path,'--output',receipt_path)
        self.cli('loop-check','--root',self.project,'--receipt',receipt_path)
        graph_path=self.path/'graph.json'
        self.cli('workspace-graph','--root',self.project,'--receipt',receipt_path,'--output',graph_path)
        self.cli('graph-check','--graph',graph_path)
