"""Regression cases from the lifecycle/ownership trials, before implementation."""
import json
import io
from contextlib import redirect_stdout
from unittest.mock import patch
from support import Fixture
from test_workflow import Workflow
from intent import workflow
from intent.__main__ import main
from intent.catalog import read_json
from intent.errors import IntentError
from intent.service import analyze, write_json


class Readiness(Fixture):
    def setUp(self):
        super().setUp()
        path = self.project / 'specs/billing/invoices.allium'
        source = path.read_text()
        source = source.replace('surface Billing {', 'actor Customer {\n    identified_by: Invoice where status = draft\n}\n\nsurface Billing {')
        path.write_text(source)
        project = read_json(self.config)
        project['identities']['specs/billing/invoices.allium#Actor:Customer'] = 'billing.customer'
        write_json(self.config, project)
        self.repin_reviewed_tests()

    def add_actor_obligation(self):
        data = read_json(self.project / 'catalog.json')
        data['refinements'][0]['obligations'].append('billing.customer')
        write_json(self.project / 'catalog.json', data)

    def test_prepare_rejects_unresolved_selected_catalog_without_running_tests(self):
        """LOOP-06: an actor misused as a catalog obligation prevents dispatch, despite a valid canonical spec."""
        self.add_actor_obligation()
        with patch('intent.workflow.verify', side_effect=AssertionError('preflight must not execute tests')):
            with self.assertRaises(IntentError) as caught:
                workflow.prepare(self.project, 'Issue invoices', 'issue', ['billing.refinement.issue'], ['python'], self.binary)
        self.assertIn('billing.refinement.issue', str(caught.exception))
        self.assertIn('incomplete_context', str(caught.exception))
        self.assertFalse((self.project / '.allium-loop').exists())

    def test_ready_slice_can_proceed_beside_unrelated_unresolved_meaning(self):
        """LOOP-06: preflight follows the requested closure without imposing whole-repository readiness."""
        self.add_actor_obligation()
        request = workflow.prepare(self.project, 'Total values', 'total', ['arithmetic.sum'], ['python'], self.binary)
        self.assertTrue(request['context']['graph']['complete'])
        self.assertNotIn('billing.refinement.issue', request['context']['scope'])

    def test_prepare_rejects_unresolved_canonical_source(self):
        """LOOP-06: unresolved canonical Allium questions block dispatch independently of catalog validation."""
        source = self.project / 'specs/billing/invoices.allium'
        source.write_text(source.read_text() + '\nopen question "Which issuance policy should apply?"\n')
        with patch('intent.workflow.verify', side_effect=AssertionError('preflight must not execute tests')):
            with self.assertRaises(IntentError) as caught:
                workflow.prepare(self.project, 'Review issuance', 'issue', ['billing.module'], ['python'], self.binary)
        self.assertIn('incomplete_context', str(caught.exception))

    def test_requirements_identify_eligible_subjects_without_dropping_actors(self):
        """TEST-06: actor declarations remain discoverable and are explicitly ineligible for direct behavioral bindings."""
        result = json.loads(self.cli('requirements', '--project', self.config).stdout)
        subjects = {s['id']: s for s in result['subjects']}
        actor = subjects['billing.customer']
        self.assertEqual(actor['kind'], 'actor')
        self.assertFalse(actor['target_binding'])
        self.assertFalse(actor['catalog_obligation'])
        self.assertTrue(subjects['billing.issue']['target_binding'])
        self.assertTrue(subjects['billing.surface']['catalog_obligation'])
        self.assertEqual({i for i, s in subjects.items() if s['target_binding']}, set(result['requirements']))

    def test_invalid_binding_reports_target_id_and_kind(self):
        """TEST-06: unsupported actor bindings produce an actionable diagnostic before running targets."""
        self.mutate_manifest(lambda data: data['targets'][0]['bindings'].update({'billing.customer': 'app.customer'}))
        result = self.cli('verify', '--project', self.config, '--manifest', self.manifest,
                          '--output', self.path / 'evidence.json', code=2)
        message = json.loads(result.stderr)['error']['message']
        for part in ('python', 'billing.customer', 'actor', 'requirements'):
            self.assertIn(part, message)

    def test_check_reports_failure_with_passing_tests_and_unresolved_catalog(self):
        """CLI-01 LOOP-06: green tests do not turn an unresolved catalog into a successful check command."""
        self.add_actor_obligation()
        evidence = self.path / 'green.json'
        self.cli('verify', '--project', self.config, '--manifest', self.manifest, '--output', evidence)
        self.assertEqual(read_json(evidence)['summary']['passing-tests'], 22)
        result = json.loads(self.cli('check', '--project', self.config, '--manifest', self.manifest,
                                    '--evidence', evidence, code=1).stdout)
        self.assertTrue(any(d['code'] == 'unknown_obligation' for d in result['diagnostics']))

    def test_warning_only_status_keeps_successful_check_exit(self):
        """CLI-01: a diagnostic explicitly classified as warning is not an unresolved-meaning exit failure."""
        # Exercise the CLI status boundary with a warning-only analyzer response.
        # Upstream warnings lowered to unresolved meaning remain blockers instead.
        graph, targets, evidence = self.bundle()
        response = analyze(graph, targets, evidence)
        self.assertTrue(response['rows'])
        self.assertTrue(all(row['evidence'] == 'passing-tests' and row['freshness'] == 'current' for row in response['rows']))
        response['diagnostics'] = [{'code': 'advisory', 'severity': 'warning', 'message': 'Fixture warning'}]
        with patch('intent.__main__.analyze', return_value=response), redirect_stdout(io.StringIO()) as output:
            code = main(['check', '--project', str(self.config), '--manifest', str(self.manifest), '--allium', str(self.binary)])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(output.getvalue())['diagnostics'], response['diagnostics'])


class CheckpointReadiness(Fixture):
    # Reuse only the native fixture builder, not its existing acceptance cases.
    prepare_native = Workflow.prepare_native

    def test_checkpoint_rechecks_scope_after_preparation(self):
        """LOOP-06: catalog drift between dispatch and the final witness cannot reuse earlier readiness."""
        self.prepare_native()
        data = read_json(self.project / 'catalog.json')
        data['refinements'][0]['obligations'].append('billing.customer')
        write_json(self.project / 'catalog.json', data)
        with patch('intent.workflow.verify', side_effect=AssertionError('checkpoint preflight must not execute tests')):
            with self.assertRaises(IntentError) as caught:
                workflow.checkpoint(self.project, self.request, self.binary)
        self.assertIn('incomplete_context', str(caught.exception))

    def test_checkpoint_allows_ready_scope_beside_unrelated_catalog_error(self):
        """LOOP-06: checkpoint preflight is scoped even when an unrelated catalog becomes unresolved."""
        self.prepare_native(focus=['arithmetic.sum'])
        data = read_json(self.project / 'catalog.json')
        data['refinements'][0]['obligations'].append('billing.missing')
        write_json(self.project / 'catalog.json', data)
        with patch('intent.workflow.verify', side_effect=AssertionError('checkpoint preflight must not execute tests')):
            point = workflow.checkpoint(self.project, self.request, self.binary)
        self.assertIn('arithmetic.sum', point['scope'])
        self.assertNotIn('billing.refinement.issue', point['scope'])
