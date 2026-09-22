"""Independent migration checks supplement, and never replace, the original suite."""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import shlex
from unittest.mock import patch

from intent.allium import lower, tool
from intent.errors import IntentError
from intent.frontend import to_linked
from intent.graph import digest
from support import Fixture, ROOT

MODULE_PATHS = {'specs/billing/invoices.allium', 'specs/shared/money.allium',
                'specs/telemetry/metrics.allium', 'specs/arithmetic/totals.allium'}


class RustMigration(Fixture):
    def test_reconstructs_upstream_ast_without_native_normalizer(self):
        """ALLIUM-01: reconstruct exact official declarations using only JSON pointer insertion."""
        module = lower(self.config, self.binary)
        self.assertEqual({item['source']['file'] for item in module['definitions'] if item['kind'] == 'module'}, MODULE_PATHS)
        for relative in sorted(MODULE_PATHS):
            upstream = json.loads(subprocess.check_output([str(self.binary), 'parse', relative], cwd=self.project))
            definitions = sorted((item for item in module['definitions']
                                  if item['source']['file'] == relative and item['kind'] not in ('module', 'goal', 'refinement')),
                                 key=lambda item: item['source']['byte_start'])
            self.assertEqual(len(definitions), len(upstream['module']['declarations']))
            for definition, original in zip(definitions, upstream['module']['declarations']):
                restored = copy.deepcopy(definition['body']['allium_ast'])
                for pointer, span in definition['source']['ast_spans'].items():
                    pieces = [part.replace('~1', '/').replace('~0', '~') for part in pointer.split('/')[1:]]
                    cursor = restored
                    for piece in pieces[:-1]:
                        cursor = cursor[int(piece)] if isinstance(cursor, list) else cursor[piece]
                    self.assertNotIn(pieces[-1], cursor)
                    cursor[pieces[-1]] = span
                self.assertEqual(restored, original)

    def test_semantic_hashes_match_frozen_python_reference(self):
        """ALLIUM-04: unchanged fixture own/closure hashes equal the frozen preimplementation reference."""
        expected = json.loads((ROOT / 'reports/rust-migration/semantic-baseline.json').read_text())
        graph = to_linked(lower(self.config, self.binary))
        actual = {item['id']: {'own_hash': item['own_hash'], 'closure_hash': item['closure_hash']}
                  for item in graph['nodes']}
        self.assertEqual(actual, expected['hashes'])
        self.assertEqual(graph['fingerprint'], expected['graph_fingerprint'])

    def test_native_parser_provenance_is_explicit_and_exact(self):
        """ALLIUM-01 ALLIUM-06: parser crate identity is distinct from official CLI provenance."""
        module = lower(self.config, self.binary)
        lock = json.loads((ROOT / 'allium-tools.lock.json').read_text())
        fingerprint = hashlib.sha256((ROOT / 'native/vendor/allium-tools.source.json').read_bytes()).hexdigest()
        self.assertEqual(module['producer'], {'name': 'intent-allium-adapter', 'version': '0.8'})
        expected = {'name': 'allium-parser', 'version': lock['version'], 'method': 'in-process',
                    'source_revision': lock['revision'], 'source_fingerprint': fingerprint}
        self.assertEqual({item['source']['file'] for item in module['definitions'] if item['kind'] == 'module'}, MODULE_PATHS)
        for definition in module['definitions']:
            if definition['kind'] == 'module':
                tools = definition['source']['allium_tools']
                self.assertEqual(tools['parser'], expected)
                self.assertEqual(tools['version'], lock['version'])
                self.assertEqual(tools['binary_sha256'], hashlib.sha256(self.binary.read_bytes()).hexdigest())
                self.assertFalse(tools['implementation_verified'])

    def test_parser_never_invokes_cli_parse(self):
        """ALLIUM-01 ALLIUM-06: a CLI that rejects parse still supplies reports for in-process parsing."""
        wrapper = self.path / 'allium-report-only'
        log = self.path / 'allium-report-only.log'
        wrapper.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> ' + shlex.quote(str(log)) + '\n'
                           'if [ "$1" = parse ]; then exit 98; fi\nexec ' + shlex.quote(str(self.binary)) + ' "$@"\n')
        wrapper.chmod(0o755)
        module = lower(self.config, wrapper)
        self.assertTrue(module['references_complete'])
        calls = log.read_text().splitlines()
        self.assertNotIn('parse', calls)
        for command in ('--version', 'check', 'analyse', 'plan'):
            self.assertIn(command, calls)
        for definition in module['definitions']:
            if definition['kind'] == 'module':
                provenance = definition['source']['allium_tools']
                self.assertIsNone(provenance['source_revision'])
                self.assertEqual(provenance['parser']['source_revision'], '190ea5ce960785ba9a7caff58b673ce234ed41ca')

    def test_pinned_vendor_inventory_matches_every_captured_file(self):
        """ALLIUM-06: conformance verifies the complete captured upstream source inventory."""
        receipt = json.loads((ROOT / 'native/vendor/allium-tools.source.json').read_text())
        vendor = ROOT / 'native/vendor/allium-tools'
        self.assertEqual(receipt['revision'], '190ea5ce960785ba9a7caff58b673ce234ed41ca')
        expected = {item['path']: item['sha256'] for item in receipt['files']}
        self.assertTrue(expected)
        self.assertEqual(len(expected), len(receipt['files']))
        actual = {path.relative_to(vendor).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
                  for path in vendor.rglob('*') if path.is_file()}
        self.assertEqual(actual, expected)

    def test_runtime_lock_cannot_relabel_compiled_parser(self):
        """ALLIUM-06: an alternate runtime root cannot relabel the compiled parser revision/version."""
        runtime = self.path / 'runtime'
        runtime.mkdir()
        original = json.loads((ROOT / 'allium-tools.lock.json').read_text())
        for key, wrong in (('revision', '0' * 40), ('version', '99.0.0')):
            with self.subTest(field=key):
                (runtime / 'allium-tools.lock.json').write_text(json.dumps({**original, key: wrong}))
                with patch.dict(os.environ, {'INTENT_HOME': str(runtime)}):
                    with self.assertRaises(IntentError) as caught:
                        tool(self.binary)
                self.assertEqual(caught.exception.detail['code'], 'unsupported_allium_version')

    def test_canonical_digest_matches_independent_vectors(self):
        """GRAPH-01 ALLIUM-04: digest preserves Python canonical JSON, including escaped Unicode and number forms."""
        vectors = [None, True, False, 0, -1, 9007199254740993, 1.0, -0.0, 1e-7, 1e20,
                   {'z': ['日本語', 'café', '😀', None, False], 'a': {'b': 2, 'a': 1}},
                   {'empty': {}, 'list': [], 'quoted': '\\"\n\t'}]
        for value in vectors:
            with self.subTest(value=value):
                canonical = json.dumps(value, sort_keys=True, separators=(',', ':'), ensure_ascii=True)
                self.assertEqual(digest(value), hashlib.sha256(canonical.encode('utf-8')).hexdigest())

    def test_adapter_does_not_depend_on_python_commands(self):
        """ALLIUM-01: ordinary adapter lowering still works when PATH Python commands are rejected."""
        blocker = self.path / 'no-python'
        blocker.mkdir()
        marker = self.path / 'python-was-called'
        for name in ('python', 'python3'):
            path = blocker / name
            path.write_text('#!/bin/sh\nprintf called > "' + str(marker) + '"\nexit 97\n')
            path.chmod(0o755)
        with patch.dict(os.environ, {'PATH': str(blocker) + os.pathsep + os.environ.get('PATH', '')}):
            module = lower(self.config, self.binary)
        self.assertTrue(module['references_complete'])
        self.assertFalse(marker.exists(), 'The native adapter attempted to invoke a Python command')

    def test_partial_parse_remains_inspectable_before_graph_stage(self):
        """ALLIUM-05: parser errors retain a diagnostic and an explicitly incomplete native export."""
        (self.project / 'specs/billing/invoices.allium').write_text('-- allium: 3\nentity Broken {\n')
        module = lower(self.config, self.binary)
        self.assertFalse(module['references_complete'])
        self.assertTrue(any(item['code'] == 'allium_parse_error' for item in module['diagnostics']))
        self.assertTrue(module['definitions'])
