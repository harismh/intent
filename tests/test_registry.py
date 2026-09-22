"""Allium-only Git revision, adoption and authority boundaries."""
import copy
import json
from pathlib import Path
from unittest.mock import patch
from intent import git_registry as store
from intent.registry import load,show
from intent.graph import digest
from intent.catalog import read_json
from intent.service import write_json
from intent.context_graph import context,check_context,validate
from intent.errors import IntentError
from support import Fixture,SELECTIONS


class Registry(Fixture):
    def test_complete_workflow_preserves_dirty_checkout_and_history(self):
        """GIT-01 GIT-02 ADOPT-01: Allium candidates verify and adopt while preserving uncommitted files and the index."""
        self.init_repo();head=self.git('rev-parse','HEAD')
        (self.project/'note.txt').write_text('staged operator work');self.git('add','note.txt')
        (self.project/'private.txt').write_text('untracked operator work')
        before=(self.git('status','--porcelain'),self.git('diff','--cached'))
        attempt,evidence,result=self.accept()
        self.assertEqual(self.git('rev-parse','HEAD'),head)
        self.assertEqual(before,(self.git('status','--porcelain'),self.git('diff','--cached')))
        self.assertEqual(len([n for n in show(self.project)['nodes'] if n['kind']=='accepted_revision']),2)
        graph=store.graph(self.project,'HEAD',evidence);validate(graph)
        self.assertTrue(graph['roots']['accepted_head'])
        self.assertIn('billing.issue',context(graph,['billing.issue'],'history')['scope'])
        self.assertEqual(store.review(self.project,attempt,evidence)['adoption'],'blocked')

    def test_wrong_snapshot_and_configuration_are_rejected(self):
        """GIT-03: attempts and evidence must identify the current source and repository configuration."""
        self.init_repo();a=self.attempt();e=store.verify_candidate(self.project,'HEAD')
        e['source_snapshot']['commit']='0'*40
        self.assertIn('wrong_source_snapshot',{b['code'] for b in store.review(self.project,a,e)['blockers']})
        e=store.verify_candidate(self.project,'HEAD')
        cfg=store.configuration(self.project);cfg['manifest']='renamed-targets.json'
        (self.project/'renamed-targets.json').write_bytes(self.manifest.read_bytes());self.commit()
        # Configuration change uses a path present in the attempt snapshot so review can evaluate its pin.
        cfg['project']='./project.json';write_json(store.config_path(self.project),cfg|{'manifest':'targets.json'})
        review=store.review(self.project,a,e)
        self.assertIn('changed_configuration',{b['code'] for b in review['blockers']})
        g=store.graph(self.project,a['source_commit'],e,[a])
        self.assertTrue(any(n['kind']=='review' and n['data']['adoption']=='blocked' for n in g['nodes']))

    def test_tests_do_not_adopt_alternatives(self):
        """ADOPT-01: passing Allium implementation tests never select a refinement or advance an accepted ref."""
        self.init_repo();head=load(self.project)['basis_id'];a=self.attempt();e=store.verify_candidate(self.project,'HEAD')
        self.assertEqual(store.review(self.project,a,e)['adoption'],'ready-for-decision')
        self.assertEqual(load(self.project)['basis_id'],head)
        g=store.graph(self.project,'HEAD',e)
        self.assertTrue(all(n['data']['adoption']=='unselected' for n in g['nodes'] if n['kind']=='choice'))

    def test_implementation_only_change_can_be_adopted(self):
        """ADOPT-02: unchanged Allium behavior allows a new implementation revision after fresh passing tests."""
        self.init_repo();self.accept()
        self.edit('implementations/python/python_app.py','from copy import deepcopy','from copy import deepcopy\n# implementation maintenance')
        self.commit();a=self.attempt('implementation');e=store.verify_candidate(self.project,'HEAD')
        r=store.adopt(self.project,a,e,'Adopt reviewed implementation maintenance')
        self.assertEqual(r['adoption'],'adopted');self.assertFalse(r['policy_changed'])

    def test_changed_governing_intent_requires_policy_proposal(self):
        """ADOPT-02: changed organizational intent cannot pass as an implementation-only adoption, even with green tests."""
        self.init_repo();self.accept()
        data=read_json(self.project/'catalog.json');data['goals'][0]['meaning']+=' Preserve that record for dispute review.'
        write_json(self.project/'catalog.json',data);self.repin_reviewed_tests();self.commit()
        a=self.attempt('implementation');e=store.verify_candidate(self.project,'HEAD')
        self.assertEqual(e['summary']['passing-tests'],22)
        r=store.review(self.project,a,e)
        self.assertIn('policy_change_required',{b['code'] for b in r['blockers']})
        self.assertEqual(store.adopt(self.project,self.attempt('policy'),e,'Adopt reviewed goal revision')['adoption'],'adopted')

    def test_weakened_allium_contract_cannot_be_called_implementation_work(self):
        """ADOPT-02: weakening an Allium precondition still requires policy review when existing test results are green."""
        self.init_repo();self.accept()
        self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount >= -1')
        self.repin_reviewed_tests();self.commit();a=self.attempt('implementation');e=store.verify_candidate(self.project,'HEAD')
        self.assertEqual(e['summary']['passing-tests'],22)
        self.assertIn('policy_change_required',{b['code'] for b in store.review(self.project,a,e)['blockers']})

    def test_failing_or_uncovered_selected_obligations_block_adoption(self):
        """ADOPT-03: every selected Allium obligation needs current target evidence and full declared coverage."""
        self.init_repo()
        self.mutate_manifest(lambda d:d['targets'][1]['command'].append('--fault-empty'));self.commit()
        a=self.attempt();e=store.verify_candidate(self.project,'HEAD')
        self.assertEqual(store.adopt(self.project,a,e,'Cannot accept defect')['adoption'],'blocked')
        def no_coverage(d):
            d['targets'][1]['command'].remove('--fault-empty')
            for t in d['targets']:t['checks']=[c for c in t['checks'] if c['id']!='billing.issue']
        self.mutate_manifest(no_coverage);self.commit();a=self.attempt();e=store.verify_candidate(self.project,'HEAD')
        self.assertEqual(e['summary']['failing'],0)
        self.assertEqual(store.review(self.project,a,e)['adoption'],'blocked')

    def test_required_scope_cannot_be_shrunk(self):
        """ADOPT-03: candidate manifests cannot drop required target or goal scope."""
        self.init_repo();self.mutate_manifest(lambda d:d['targets'].pop());self.commit()
        a=self.attempt();e=store.verify_candidate(self.project,'HEAD')
        self.assertIn('missing_required_target',{b['code'] for b in store.review(self.project,a,e)['blockers']})
        with self.assertRaises(IntentError):store.prepare(self.project,'HEAD',{'billing.goal.issue':'billing.refinement.issue'},'policy')

    def test_concurrent_adoption_cannot_overwrite_accepted_ref(self):
        """GIT-02: a losing compare-and-swap preserves the competing accepted commit."""
        self.init_repo();a=self.attempt();e=store.verify_candidate(self.project,'HEAD');real=store.git;winner=[]
        def race(repo,*args,**kw):
            if args and args[0]=='update-ref' and not winner:
                body=store.revision(repo,args[2]);parents=real(repo,'rev-list','--parents','-n','1',args[2]).decode().split()[1:]
                competing=store.store_commit(repo,body['source_commit'],body,'Concurrent accepted revision',parents)
                winner.append(competing);real(repo,'update-ref',args[1],competing,args[3])
            return real(repo,*args,**kw)
        with patch('intent.git_registry.git',side_effect=race):r=store.adopt(self.project,a,e,'Losing adoption')
        self.assertEqual(r['adoption'],'blocked');self.assertEqual(load(self.project)['basis_id'],winner[0])

    def test_reinitialization_and_legacy_registry_configs_fail(self):
        """GIT-02 ONLY-01: initialization never replaces a registry; old backend configurations require migration."""
        initial=self.init_repo();before=store.config_path(self.project).read_bytes()
        with self.assertRaises(IntentError):self.init_existing()
        self.assertEqual(before,store.config_path(self.project).read_bytes())
        self.assertEqual(load(self.project)['basis_id'],initial['basis_id'])
        data=read_json(store.config_path(self.project));data['schema']='intent-git-registry/1';write_json(store.config_path(self.project),data)
        with self.assertRaises(IntentError):store.configuration(self.project)

    def init_existing(self):
        return store.initialize(self.project,'HEAD','project.json','targets.json','billing',list(SELECTIONS),['python','javascript'])

    def test_git_archive_attributes_do_not_change_inputs(self):
        """GIT-01: committed Allium input comes from exact Git blobs regardless of archive export attributes."""
        (self.project/'.gitattributes').write_text('specs/shared/money.allium export-ignore\n')
        self.init_repo();e=store.verify_candidate(self.project,'HEAD');self.assertEqual(e['summary']['passing-tests'],22)

    def test_sha256_repositories_are_supported(self):
        """GIT-01: the Allium workflow supports full SHA-256 Git object IDs."""
        self.init_repo(True);a,e,r=self.accept();self.assertEqual(len(r['accepted_basis_id']),64)

    def test_git_cli_roundtrip_and_preflight_before_mutation(self):
        """CLI-02: Git CLI protects imported sources before initialization and supports the full Allium adoption workflow."""
        self.git('init','-q');self.git('config','user.name','Fixture');self.git('config','user.email','fixture@example.invalid');self.commit()
        init=['git-init','--repository',self.project,'--project','project.json','--manifest','targets.json','--scope','billing','--required-goal','billing.goal.issue','--required-goal','arithmetic.goal.exact','--required-target','python','--required-target','javascript']
        original=(self.project/'specs/shared/money.allium').read_bytes()
        self.cli(*init,'--output',self.project/'specs/shared/money.allium',code=2)
        self.assertFalse(store.config_path(self.project).exists());self.assertEqual((self.project/'specs/shared/money.allium').read_bytes(),original)
        self.cli(*init)
        a,e,g=self.path/'a.json',self.path/'e.json',self.path/'g.json'
        self.cli('git-propose','--repository',self.project,'--kind','policy','--select','billing.goal.issue=billing.refinement.issue','--select','arithmetic.goal.exact=arithmetic.refinement.sum','--output',a)
        self.cli('git-verify','--repository',self.project,'--output',e)
        self.cli('git-review','--repository',self.project,'--attempt',a,'--evidence',e)
        self.cli('git-adopt','--repository',self.project,'--attempt',a,'--evidence',e,'--reason','Accept fictional example')
        self.cli('git-graph','--repository',self.project,'--evidence',e,'--output',g)
        self.cli('git-show','--repository',self.project)
        self.cli('graph-check','--graph',g)
        self.cli('git-verify','--repository',self.project,'--output',self.project/'.git/HEAD',code=2)
