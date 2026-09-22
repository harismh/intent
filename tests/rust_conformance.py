"""Run frozen, unmodified service tests against a native engine through rust_facade.

The full gate rejects missing, skipped or unexecuted tests and changed baseline files.
A stage-one selection is useful evidence but never sufficient to switch the default.
"""
import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'reports/rust-migration/test-coverage.json'
sys.path.insert(0, str(ROOT / 'tests'))
from rust_facade import NativeFacade, TransportError


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def baseline_changes(manifest):
    return [relative for relative, expected in manifest['baseline_files'].items()
            if not (ROOT / relative).is_file() or sha(ROOT / relative) != expected]


class ObservedResult(unittest.TextTestResult):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.started = []
        self.passed = []

    def startTest(self, test):
        self.started.append(test.id())
        super().startTest(test)

    def addSuccess(self, test):
        self.passed.append(test.id())
        super().addSuccess(test)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path)
    parser.add_argument('--scope', choices=('full', 'stage1'), default='full')
    parser.add_argument('--test', action='append', default=[])
    parser.add_argument('--output', type=Path, default=ROOT / 'reports/rust-migration/native-conformance.json')
    parser.add_argument('--list', action='store_true')
    args = parser.parse_args(argv)
    manifest = json.loads(MANIFEST.read_text())
    all_ids = [test['id'] for test in manifest['tests']]
    selected = args.test or (manifest['stage1_tests'] if args.scope == 'stage1' else all_ids)
    if len(set(selected)) != len(selected) or set(selected) - set(all_ids):
        parser.error('Requested test identities must be distinct members of the reviewed manifest')
    if args.list:
        print('\n'.join(selected))
        return 0
    if args.binary is None:
        parser.error('--binary must name the actual compiled ELF or Mach-O executable')
    changed_before = baseline_changes(manifest)
    if changed_before:
        parser.error('Reviewed baseline changed; new independent review is required: ' + ', '.join(changed_before))
    facade = NativeFacade(args.binary, ROOT).install()
    from support import Fixture
    from test_allium import Allium
    facade.bind_cli_helpers(Fixture, Allium)
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(identity) for identity in selected)
    runner = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult)
    result = runner.run(suite)
    changed_after = baseline_changes(manifest)
    expected = Counter(selected)
    started = Counter(result.started)
    execution_exact = started == expected
    full_scope = expected == Counter(all_ids)
    selected_pass = (result.wasSuccessful() and not result.skipped and execution_exact
                     and Counter(result.passed) == expected and not changed_after)
    report = {
        'schema': 'intent-rust-conformance/1',
        'created_at': datetime.now(timezone.utc).isoformat(),
        'binary': str(facade.binary), 'binary_sha256': sha(facade.binary),
        'coverage_manifest_sha256': sha(MANIFEST),
        'scope': 'full' if full_scope else 'selected',
        'original_tests_expected': manifest['original_test_count'],
        'selected_tests': selected, 'started_tests': result.started, 'passed_tests': result.passed,
        'tests_run': result.testsRun, 'failures': len(result.failures), 'errors': len(result.errors),
        'skipped': [test.id() for test, _ in result.skipped],
        'missing_or_unexecuted': sorted((expected - started).elements()),
        'unexpected_or_duplicate': sorted((started - expected).elements()),
        'baseline_changes': changed_after,
        'selected_conformance_passes': selected_pass,
        'full_conformance_passes': full_scope and selected_pass,
        'rpc_operations': dict(sorted(Counter(facade.operations).items())),
        'callback_events': dict(sorted(Counter(facade.callback_events).items())),
        'configured_seams': sorted({hook for request in facade.requests for hook in request['callbacks']}),
        'native_cli_invocations': facade.cli_events,
        'limits': manifest['limits'],
        'failures_and_errors': [{'test': test.id(), 'traceback': detail}
                                for test, detail in result.failures + result.errors],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    return 0 if selected_pass else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except TransportError as error:
        print('Native conformance transport error: ' + str(error), file=sys.stderr)
        sys.exit(2)
