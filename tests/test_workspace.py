"""Workspace navigation must not alter behavioral authority or execute guessed commands."""
import copy
import json
from pathlib import Path
from unittest.mock import patch
from support import Fixture
from intent import workspace
from intent.catalog import read_json
from intent.context_graph import build,context,validate
from intent.errors import IntentError
from intent.service import write_json


class Workspace(Fixture):
    def test_discovery_is_read_only_and_advisory(self):
        """WORK-01: discover canonical sources and native runner hints without executing or adopting them."""
        p=self.project/'implementations/javascript/package.json'
        p.write_text('{"scripts":{"test":"touch should-not-exist"}}')
        before={p.relative_to(self.project).as_posix():p.read_bytes() for p in self.project.rglob('*') if p.is_file()}
        with patch('subprocess.run',side_effect=AssertionError('Discovery must not execute')):
            found=workspace.discover(self.project)
        self.assertEqual(len([f for f in found['files'] if f['role']=='spec']),4)
        self.assertEqual(found['project'],'project.json')
        self.assertTrue(found['implementation_hints'])
        self.assertEqual(before,{p.relative_to(self.project).as_posix():p.read_bytes() for p in self.project.rglob('*') if p.is_file()})
        self.assertEqual(found,workspace.discover(self.project))

    def test_explicit_roots_and_unincluded_specs(self):
        """WORK-02: unconventional folders remain usable; discovered but unlinked behavior stays visible."""
        (self.project/'contracts').mkdir()
        (self.project/'contracts/unselected.allium').write_text('-- allium: 3\nentity Other { name: String }\n')
        write_json(self.project/workspace.CONFIG,{'schema':'intent-workspace-config/1','spec_roots':['contracts'], 'project':'project.json'})
        found,_,linked,_=workspace.load(self.project,binary=self.binary)
        self.assertTrue(any(w['code']=='spec-not-in-project' for w in found['warnings']))
        self.assertTrue(any(w['code']=='import-outside-discovery-roots' for w in found['warnings']))
        self.assertNotIn('Other',{n['name'] for n in linked['nodes']})
        self.assertIn('billing.issue',{n['id'] for n in linked['nodes']})

    def test_ambiguous_projects_need_selection(self):
        """WORK-02: discovery reports multiple candidates and never silently merges project authorities."""
        root=self.path/'multi';root.mkdir()
        for name in ('one','two'):
            (root/name).mkdir();write_json(root/name/'project.json',read_json(self.config))
        found=workspace.discover(root)
        self.assertIsNone(found['project'])
        self.assertEqual(found['warnings'][0]['code'],'project-selection-required')
        with self.assertRaises(IntentError):workspace.load(root,binary=self.binary)

    def test_paths_do_not_escape_or_follow_symlinks(self):
        """WORK-02: explicit inputs stay inside the workspace and ignored trees are not inferred."""
        (self.project/'specs/outside').symlink_to(self.path,target_is_directory=True)
        (self.project/'.allium-loop').mkdir()
        (self.project/'.allium-loop/ignored.allium').write_text('invalid spec')
        self.assertEqual(len([f for f in workspace.discover(self.project)['files'] if f['role']=='spec']),4)
        for roots in (['..'],['specs/outside'],['missing']):
            write_json(self.project/workspace.CONFIG,{'schema':'intent-workspace-config/1','spec_roots':roots})
            with self.assertRaises(IntentError):workspace.discover(self.project)

    def test_explicit_hidden_root_is_supported(self):
        """WORK-02: an explicitly selected unconventional root overrides discovery exclusions."""
        root=self.project/'.contracts';root.mkdir();(root/'model.allium').write_text('-- allium: 3\n')
        write_json(self.project/workspace.CONFIG,{'schema':'intent-workspace-config/1','spec_roots':['.contracts']})
        result=workspace.discover(self.project)
        self.assertEqual([f['path'] for f in result['files'] if f['role']=='spec'],['.contracts/model.allium'])
        self.cli('discover','--root',self.project,'--output',root/'model.allium',code=2)

    def test_navigation_and_decisions_do_not_change_semantics(self):
        """WORK-03: folder/decision views link canonical definitions without creating behavior or adoption."""
        w,m,g,ts=workspace.load(self.project,binary=self.binary)
        views=workspace.views(w,g,ts)['views']
        self.assertIn('billing',views['context']);self.assertIn('arithmetic.total',views['quality'])
        self.assertIn('billing.invoice',views['lifecycle']);self.assertEqual(set(views['target']),{'python','javascript'})
        graph=build(g,ts,workspace=(w,self.project));validate(graph)
        packet=context(graph,['arithmetic.sum'],'implementation')
        self.assertTrue(any(n['kind']=='workspace_file' and n['data']['role']=='decision' for n in packet['graph']['nodes']))
        self.assertNotIn('telemetry.record',packet['scope']);self.assertIsNone(graph['roots']['accepted_head'])
        p=self.project/'decisions/0001-exact-totals.md';p.write_text(p.read_text()+'\nEditorial rationale.\n')
        w2,m2,g2,ts2=workspace.load(self.project,binary=self.binary)
        self.assertEqual(m,m2);self.assertEqual(g['fingerprint'],g2['fingerprint'])
        self.assertNotEqual(graph['fingerprint'],build(g2,ts2,workspace=(w2,self.project))['fingerprint'])

    def test_scaffold_is_honestly_incomplete_and_non_destructive(self):
        """WORK-04: scaffolding is opt-in, refuses nonempty folders, and leaves an explicit Allium question."""
        root=self.path/'new';workspace.scaffold(root,'payments')
        found,module,linked,targets=workspace.load(root,binary=self.binary)
        self.assertTrue(linked['diagnostics']);self.assertFalse(targets)
        self.assertTrue(any(n['kind']=='question' for n in linked['nodes']))
        original=(root/'project.json').read_bytes()
        with self.assertRaises(IntentError):workspace.scaffold(root,'payments')
        self.assertEqual(original,(root/'project.json').read_bytes())

    def test_public_commands_and_output_protection(self):
        """CLI-03 WORK-01: workspace commands produce inspectable graphs and cannot overwrite input documents."""
        for command in ('discover','workspace-view','workspace-graph'):
            result=self.cli(command,'--root',self.project)
            self.assertIsInstance(json.loads(result.stdout),dict)
            self.cli(command,'--root',self.project,'--output',self.config,code=2)
        exported=self.path/'graph.json'
        self.cli('workspace-graph','--root',self.project,'--output',exported)
        self.cli('graph-check','--graph',exported)
