"""Integration tests use the real pinned upstream Allium CLI, never a replacement parser."""
import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from intent.allium import lower, lower_commit, tool, normalize_ast, documents
from intent.catalog import read_json
from intent.context_graph import build, context, check_context, validate
from intent.frontend import to_linked, validate as validate_module
from intent.graph import digest
from intent.verification import load_manifest
from intent.service import analyze, write_json
from intent.errors import IntentError

ROOT = Path(__file__).resolve().parents[1]


class Allium(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary, cls.producer = tool()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='intent-allium-test-')
        self.addCleanup(self.tmp.cleanup)
        self.path = Path(self.tmp.name).resolve()
        self.project = self.path / 'project'
        shutil.copytree(ROOT / 'examples/billing', self.project)
        self.config = self.project / 'project.json'

    def lower(self):
        return lower(self.config, self.binary)

    def modify(self, name, old, new):
        path = self.project / name
        data = path.read_text()
        self.assertIn(old, data)
        path.write_text(data.replace(old, new))

    def config_update(self, **changes):
        data = read_json(self.config)
        data.update(changes)
        write_json(self.config, data)

    def cli(self, *args, code=0):
        result = subprocess.run([sys.executable, '-m', 'intent', *map(str,args)], cwd=ROOT, text=True, capture_output=True,
                                env={**os.environ, 'INTENT_ALLIUM': str(self.binary)})
        self.assertEqual(result.returncode, code, result.stderr + result.stdout[:1000])
        return result

    def git(self, *args):
        return subprocess.check_output(['git', '-C', str(self.project), *args], text=True, stderr=subprocess.STDOUT).strip()

    def test_upstream_ast_roundtrip_and_provenance(self):
        """ALLIUM-01: every declaration roundtrips the real upstream AST and source spans."""
        module = self.lower()
        validate_module(module)
        self.assertEqual(module['diagnostics'], [])
        self.assertTrue(module['references_complete'])
        self.assertEqual(module, self.lower())
        for path in ('specs/billing/invoices.allium', 'specs/shared/money.allium', 'specs/telemetry/metrics.allium'):
            raw = json.loads(subprocess.check_output([str(self.binary), 'parse', path], cwd=self.project))
            defs = sorted((d for d in module['definitions'] if d['source']['file'] == path and d['kind'] != 'module'), key=lambda d: d['source']['byte_start'])
            self.assertEqual(len(defs), len(raw['module']['declarations']))
            for d, original in zip(defs, raw['module']['declarations']):
                spans = {}
                self.assertEqual(d['body']['allium_ast'], normalize_ast(original, spans))
                self.assertEqual(d['source']['ast_spans'], spans)
                self.assertNotIn('span', json.dumps(d['body']['allium_ast']))
        report = next(d for d in module['definitions'] if d['id'] == 'billing.module')['source']['allium_tools']
        self.assertEqual(report['binary_sha256'], self.producer['binary_sha256'])
        self.assertEqual(report['version'], '3.6.1')
        self.assertGreater(len(report['reports']['plan']['obligations']), 5)
        self.assertFalse(report['implementation_verified'])

    def test_imports_catalog_and_scoped_context(self):
        """ALLIUM-02 ALLIUM-03: imports and organizational goals join the graph without losing module context."""
        module = self.lower()
        graph = build(to_linked(module))
        validate(graph)
        packet = context(graph, ['billing.issue'], 'implementation')
        self.assertTrue(packet['graph']['complete'])
        self.assertIn('money.value', packet['scope'])
        self.assertIn('billing.invoice', packet['scope'])
        self.assertIn('billing.goal.issue', packet['scope'])
        self.assertNotIn('telemetry.record', packet['scope'])
        self.assertIn('billing.issue', context(graph, ['money.value'], 'implementation')['scope'])
        self.assertEqual(check_context(packet, graph)['status'], 'current')
        design = context(graph, ['billing.goal.issue'], 'design')
        self.assertIn('billing.refinement.issue', design['scope'])
        self.assertFalse(context(graph, ['billing.issue'], 'implementation', 1)['graph']['complete'])

    def test_comments_preserve_semantic_hashes_and_unicode_spans(self):
        """ALLIUM-01 ALLIUM-04: comments change source snapshots but not semantic identity; UTF-8 anchors are exact."""
        before = self.lower()
        self.modify('specs/billing/invoices.allium', '-- allium: 3', '-- allium: 3\n-- 日本語 café\n')
        after = self.lower()
        self.assertNotEqual(before['snapshot'], after['snapshot'])
        self.assertEqual(to_linked(before)['fingerprint'], to_linked(after)['fingerprint'])
        d = next(d for d in after['definitions'] if d['id'] == 'billing.issue')
        data = (self.project / 'specs/billing/invoices.allium').read_bytes()
        self.assertTrue(data[d['source']['byte_start']:d['source']['byte_end']].startswith(b'rule IssueInvoice'))
        self.assertEqual(d['source']['line'], data[:d['source']['byte_start']].count(b'\n') + 1)

    def test_behavior_change_invalidates_connected_closure(self):
        """ALLIUM-04: behavior edits invalidate the import component, while unrelated modules retain hashes."""
        before = to_linked(self.lower())
        self.modify('specs/billing/invoices.allium', 'invoice.amount.amount >= 0', 'invoice.amount.amount > 0')
        after = to_linked(self.lower())
        old, new = ({n['id']: n for n in g['nodes']} for g in (before, after))
        self.assertNotEqual(old['billing.issue']['own_hash'], new['billing.issue']['own_hash'])
        self.assertNotEqual(old['money.value']['closure_hash'], new['money.value']['closure_hash'])
        self.assertEqual(old['telemetry.record']['closure_hash'], new['telemetry.record']['closure_hash'])

    def test_explicit_ids_survive_rename_and_relocation(self):
        """ALLIUM-03: sidecar mappings maintain logical identity across Allium declaration/file renames."""
        before = self.lower()
        self.modify('specs/telemetry/metrics.allium', 'RecordMetric', 'CaptureMetric')
        (self.project / 'specs/telemetry/metrics.allium').rename(self.project / 'specs/telemetry/observability.allium')
        cfg = read_json(self.config)
        cfg['files'] = ['specs/billing/invoices.allium', 'specs/telemetry/observability.allium', 'specs/arithmetic/totals.allium']
        cfg['identities'] = {k.replace('specs/telemetry/metrics.allium', 'specs/telemetry/observability.allium').replace('RecordMetric','CaptureMetric'): v for k,v in cfg['identities'].items()}
        write_json(self.config, cfg)
        after = self.lower()
        self.assertEqual({d['id'] for d in before['definitions']}, {d['id'] for d in after['definitions']})
        d = next(d for d in after['definitions'] if d['id'] == 'telemetry.record')
        self.assertEqual(d['name'], 'CaptureMetric')

    def test_parse_error_retains_partial_graph_and_nonzero_exit(self):
        """ALLIUM-05: upstream parse errors stay visible and cannot appear as an empty successful spec."""
        (self.project / 'specs/billing/invoices.allium').write_text('-- allium: 3\nentity Broken {\n')
        module = self.lower()
        self.assertFalse(module['references_complete'])
        self.assertTrue(any(d['code'] == 'allium_parse_error' for d in module['diagnostics']))
        validate(build(to_linked(module)))
        output = self.path / 'partial.json'
        self.cli('allium-lower', '--project', self.config, '--output', output, code=1)
        self.assertFalse(read_json(output)['references_complete'])

    def test_missing_and_external_imports_are_unresolved_frontiers(self):
        """ALLIUM-02 ALLIUM-05: unavailable imports remain explicit; no remote spec is fetched implicitly."""
        (self.project / 'specs/shared/money.allium').unlink()
        module = self.lower()
        self.assertFalse(module['references_complete'])
        self.assertTrue(any(d['code'] == 'allium_unresolved_import' for d in module['diagnostics']))
        packet = context(build(to_linked(module)), ['billing.issue'], 'implementation')
        self.assertTrue(any(f['reason'] == 'unresolved-reference' for f in packet['graph']['frontier']))
        self.modify('specs/billing/invoices.allium', '../shared/money.allium', 'github.com/example/contracts/commit')
        cfg = read_json(self.config)
        cfg['identities'] = {k.replace('Use:../shared/money.allium','Use:github.com/example/contracts/commit'):v for k,v in cfg['identities'].items()}
        write_json(self.config,cfg)
        self.assertTrue(any('github.com/example' in d['message'] for d in self.lower()['diagnostics']))

    def test_outside_root_import_is_not_read(self):
        """ALLIUM-02: source snapshots do not incorporate imports outside their declared root."""
        outside = self.path / 'outside.allium'
        outside.write_text('-- allium: 3\nentity SecretName { value: String }\n')
        self.modify('specs/billing/invoices.allium', '../shared/money.allium', '../../../outside.allium')
        cfg=read_json(self.config)
        cfg['identities']={k.replace('Use:../shared/money.allium','Use:../../../outside.allium'):v for k,v in cfg['identities'].items()}
        write_json(self.config,cfg)
        module=self.lower()
        self.assertNotIn('SecretName', json.dumps(module))
        self.assertTrue(any(d['code']=='allium_unresolved_import' for d in module['diagnostics']))

    def test_deferred_questions_and_nested_semantics_are_preserved(self):
        """ALLIUM-01 ALLIUM-05: nested invariants, questions and deferred behavior survive import."""
        path=self.project/'specs/shared/money.allium'
        path.write_text(path.read_text()+'\nopen question "Which currencies are supported?"\ndeferred Money.exchange_rate\n')
        module=self.lower()
        self.assertTrue(any(d['kind']=='deferred' for d in module['definitions']))
        self.assertTrue(any('Which currencies are supported?' in d['body']['questions'] for d in module['definitions']))
        self.assertTrue(any(d['code']=='allium_deferred' for d in module['diagnostics']))
        self.assertIn('InvariantBlock',json.dumps(next(d['body'] for d in module['definitions'] if d['id']=='money.value')))

    def test_import_cycle_terminates(self):
        """ALLIUM-02: cyclic imports produce a finite, validated graph and traversal."""
        self.modify('specs/shared/money.allium','-- allium: 3','-- allium: 3\nuse "../billing/invoices.allium" as billing')
        module=self.lower()
        self.assertEqual(len([d for d in module['definitions'] if d['kind']=='module']),4)
        graph=build(to_linked(module));validate(graph)
        self.assertIn('billing.issue',context(graph,['money.value'],'implementation')['scope'])

    def test_tool_and_mapping_mismatches_fail_explicitly(self):
        """ALLIUM-06: incompatible CLI versions, malformed JSON and conflicting identity mappings are rejected."""
        with patch('intent.allium.run',return_value=subprocess.CompletedProcess([],0,'allium 99.0.0 (language versions: 3)','')):
            with self.assertRaises(IntentError) as raised: tool(self.binary)
        self.assertEqual(raised.exception.detail['code'],'unsupported_allium_version')
        with self.assertRaises(IntentError): documents('not JSON')
        cfg=read_json(self.config);cfg['identities']['specs/billing/invoices.allium#Rule:NoSuchRule']='wrong'
        write_json(self.config,cfg)
        with self.assertRaises(IntentError):self.lower()
        cfg['identities'].pop('specs/billing/invoices.allium#Rule:NoSuchRule')
        cfg['identities']['specs/billing/invoices.allium#Rule:IssueInvoice']='billing.invoice'
        write_json(self.config,cfg)
        with self.assertRaises(IntentError):self.lower()

    def test_plan_does_not_verify_an_implementation(self):
        """ALLIUM-07: upstream test plans and clean diagnostics do not become passing implementation evidence."""
        linked=to_linked(self.lower())
        manifest=self.project/'targets.json'
        data=read_json(manifest)
        for t in data['targets']:t['checks']=[]
        write_json(manifest,data)
        targets=load_manifest(manifest,linked)
        report=analyze(linked,targets)
        row=next(r for r in report['rows'] if r['intent_id']=='billing.issue')
        self.assertEqual(row['specified'],'resolved')
        self.assertEqual(row['implementation']['status'],'bound')
        self.assertEqual(row['verification']['status'],'none')
        self.assertTrue(row['uncovered'])
        self.assertEqual(row['evidence'],'none')
        graph=build(linked,targets)
        self.assertFalse(any(n['kind']=='observation' for n in graph['nodes']))

    def test_cli_roundtrip_and_protected_inputs(self):
        """ALLIUM-06: public CLI produces usable graphs/contexts and protects all discovered source inputs."""
        module=self.path/'module.json';graph=self.path/'graph.json';packet=self.path/'context.json'
        self.cli('allium-lower','--project',self.config,'--output',module)
        self.cli('module-check','--module',module)
        self.cli('module-graph','--module',module,'--output',graph)
        self.cli('graph-check','--graph',graph)
        self.cli('context','--graph',graph,'--focus','billing.issue','--purpose','implementation','--output',packet)
        self.cli('context-check','--graph',graph,'--packet',packet)
        for name in ['project.json','specs/shared/money.allium','catalog.json']:
            path=self.project/name;before=path.read_bytes()
            self.cli('allium-lower','--project',self.config,'--output',path,code=2)
            self.assertEqual(path.read_bytes(),before)

    def test_committed_snapshot_pins_sources_and_preserves_checkout(self):
        """ALLIUM-08: committed import uses exact blobs, attaches Git provenance and leaves dirty work intact."""
        before=self.lower()
        self.git('init','-q');self.git('config','user.name','Fictional');self.git('config','user.email','fictional@example.invalid')
        self.git('add','.');self.git('commit','-qm','Allium fixture')
        head=self.git('rev-parse','HEAD')
        self.modify('specs/billing/invoices.allium','invoice.amount.amount >= 0','invoice.amount.amount > 0')
        self.git('add','specs/billing/invoices.allium')
        status=self.git('status','--porcelain');diff=self.git('diff','--cached');data=(self.project/'specs/billing/invoices.allium').read_bytes()
        committed=lower_commit(self.project,'HEAD','project.json',self.binary)
        self.assertEqual(to_linked(before)['fingerprint'],to_linked(committed)['fingerprint'])
        self.assertTrue(all(d['source'].get('commit')==head for d in committed['definitions']))
        self.assertEqual(status,self.git('status','--porcelain'));self.assertEqual(diff,self.git('diff','--cached'))
        self.assertEqual(data,(self.project/'specs/billing/invoices.allium').read_bytes())
        self.cli('allium-lower','--repository',self.project,'--candidate','HEAD','--project','project.json','--output',self.path/'committed.json')
        self.cli('allium-lower','--repository',self.project,'--project','project.json','--output',self.project/'.git/HEAD',code=2)
        self.assertEqual(head,self.git('rev-parse','HEAD'))
