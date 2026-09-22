"""Graph/query regressions using Allium-only fixtures."""
import copy
from intent.context_graph import build,validate,context,check_context,trace,node_id
from intent.graph import digest
from intent.frontend import to_linked
from intent.allium import lower
from intent.catalog import read_json
from intent.service import write_json
from intent import git_registry as store
from intent.errors import IntentError
from support import Fixture

class Graph(Fixture):
    def test_deterministic_inputs_and_provenance(self):
        """GRAPH-01: Allium graph identities are deterministic and retain authored, derived, observed and decided distinctions."""
        g,ts,e=self.bundle();first=build(g,ts,e);second=build(g,list(reversed(ts)),e)
        self.assertEqual(first,second);validate(first)
        self.assertTrue(all(n['data']['profile'] in ('allium-ast-3.6.1/1','intent-catalog/1') for n in first['nodes'] if n['kind']=='definition'))
        self.assertTrue(any(n['provenance']=='observed' for n in first['nodes']))
        self.assertTrue(all(n['data']['body']['kind']!='scenario' for n in first['nodes'] if n['kind']=='definition'))

    def test_scoped_context_and_frontier(self):
        """QUERY-01 QUERY-02: traversal includes relevant Allium imports, excludes independent modules and exposes truncation."""
        g,ts,e=self.bundle();graph=build(g,ts,e)
        p=context(graph,['billing.issue'],'implementation');self.assertTrue(p['graph']['complete'])
        self.assertIn('money.value',p['scope']);self.assertNotIn('arithmetic.sum',p['scope']);self.assertNotIn('telemetry.record',p['scope'])
        limited=context(graph,['billing.issue'],'implementation',1)
        self.assertFalse(limited['graph']['complete']);self.assertIn('incomplete_context',check_context(limited,graph)['reasons'])
        p['authority']['adopt']=True;p['id']=digest({k:v for k,v in p.items() if k!='id'})
        with self.assertRaises(IntentError):check_context(p,graph)

    def test_alternatives_remain_open_until_selection(self):
        """GRAPH-02: two valid refinements remain alternatives and appear in design queries without automatic adoption."""
        catalog=read_json(self.project/'catalog.json')
        alternative=copy.deepcopy(catalog['refinements'][0]);alternative['id']='billing.refinement.alternate';alternative['meaning']='Candidate operational interpretation, pending review.'
        catalog['refinements'].append(alternative);write_json(self.project/'catalog.json',catalog)
        g,ts,e=self.bundle();graph=build(g,ts,e)
        p=context(graph,['billing.goal.issue'],'design')
        self.assertIn('billing.refinement.issue',p['scope']);self.assertIn('billing.refinement.alternate',p['scope'])
        self.assertEqual(next(n['data']['adoption'] for n in graph['nodes'] if n['kind']=='choice' and n['data']['goal_id']=='billing.goal.issue'),'unselected')

    def test_old_and_new_accepted_definitions_coexist(self):
        """GRAPH-02 QUERY-01: history retains different accepted Allium revisions with contextual resolutions."""
        self.init_repo();self.accept();before=store.graph(self.project,'HEAD');packet=context(before,['billing.issue'],'implementation')
        self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount >= -1');self.repin_reviewed_tests();self.commit();self.accept()
        after=store.graph(self.project,'HEAD');history=context(after,['billing.issue'],'history')
        hashes={n['data']['own_hash'] for n in history['graph']['nodes'] if n['kind']=='definition' and n['data']['intent_id']=='billing.issue'}
        self.assertEqual(len(hashes),2);self.assertIn('accepted_basis_changed',check_context(packet,after)['reasons'])

    def test_graph_tampering_and_cross_subject_observation_are_rejected(self):
        """GRAPH-03: graph validation rejects altered content IDs and observations attached to a different Allium subject."""
        g,ts,e=self.bundle();graph=build(g,ts,e);bad=copy.deepcopy(graph)
        bad['nodes'][0]['provenance']='decided'
        with self.assertRaises(IntentError):validate(bad)
        bad=copy.deepcopy(graph);edge=next(x for x in bad['edges'] if x['relation']=='matches-resolution')
        resolutions=[n['id'] for n in bad['nodes'] if n['kind']=='resolution' and n['id']!=edge['to']]
        edge['to']=resolutions[0];bad['fingerprint']=digest({k:v for k,v in bad.items() if k!='fingerprint'})
        with self.assertRaises(IntentError):validate(bad)

    def test_stale_evidence_remains_observable_without_current_support(self):
        """GRAPH-03 EVID-02: changed Allium keeps historical observations but does not match their former closure."""
        g,ts,e=self.bundle();self.edit('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount > 0')
        new,targets,_=self.bundle(False);graph=build(new,targets,e);nodes={n['id']:n for n in graph['nodes']}
        observations={n['id'] for n in graph['nodes'] if n['kind']=='observation' and n['data']['record']['subject_id']=='billing.issue'}
        self.assertEqual(len(observations),2)
        self.assertFalse(any(edge['from'] in observations and edge['relation']=='matches-resolution' for edge in graph['edges']))
        neighborhood=trace(graph,'billing.issue');self.assertTrue(any(n['kind']=='evidence_run' for n in neighborhood['nodes']))

    def test_deleted_accepted_goal_remains_decision_work(self):
        """GRAPH-02: removing an accepted organizational goal leaves explicit policy-review work."""
        self.init_repo();self.accept();d=read_json(self.project/'catalog.json');d['goals']=[];d['refinements']=[];write_json(self.project/'catalog.json',d);self.commit()
        graph=store.graph(self.project,'HEAD')
        p=context(graph,['billing.goal.issue'],'policy')
        self.assertTrue(any(w['kind']=='review-policy' for w in p['work']))
