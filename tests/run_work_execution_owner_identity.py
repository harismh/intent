"""Run one separately reviewed ambiguous-owner case with two subcases."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tests'))
from rust_facade import native_file
from test_work_execution_owner_identity import WorkExecutionOwnerIdentity


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        parser.error('Retained evidence exists; use a new --output path')
    manifest_path = ROOT / 'reports/work-execution/owner-identity-regression/test-coverage-v1.json'
    manifest = json.loads(manifest_path.read_text())
    review_path = ROOT / manifest['independent_review']
    review = json.loads(review_path.read_text())
    if review.get('verdict') != 'approved' or review.get('manifest_sha256') != sha(manifest_path):
        parser.error('Independent review must approve this exact supplemental manifest')
    def changes():
        return [name for name, expected in manifest['baseline_files'].items()
                if not (ROOT / name).is_file() or sha(ROOT / name) != expected]
    if changes():
        parser.error('Reviewed input changed: ' + ', '.join(changes()))
    binary = native_file(args.binary)
    binary_hash = sha(binary)
    os.environ['INTENT_WORK_TEST_BINARY'] = str(binary)
    cases = [WorkExecutionOwnerIdentity(name) for name in unittest.defaultTestLoader.getTestCaseNames(WorkExecutionOwnerIdentity)]
    if [case.id() for case in cases] != manifest['tests']:
        parser.error('Unexpected supplemental test identities')
    result = unittest.TextTestRunner(verbosity=2).run(unittest.TestSuite(cases))
    success = result.wasSuccessful() and result.testsRun == 1 and not result.skipped and not changes() and sha(binary) == binary_hash
    failures = []
    for test, detail, is_error in ([(*value, False) for value in result.failures] + [(*value, True) for value in result.errors]):
        parent = getattr(test, 'test_case', test)
        subcases = getattr(parent, 'observation', {}).get('subcases', [])
        shape = getattr(test, 'params', {}).get('owner_identity')
        subcases = [case for case in subcases if shape is not None and case['shape'] == shape]
        false_quiescence = False
        for case in subcases:
            recovered = case.get('recovered', {})
            current = next((attempt for attempt in recovered.get('attempts', [])
                            if attempt.get('id') == recovered.get('current_attempt')), {})
            false_quiescence |= bool(case.get('admitted_public_state') and case.get('exact_parent_prefix_retained') and
                case.get('recovery_preserves_record_prefix') and case.get('non_work_authority_unchanged') and
                case.get('existing_evidence_unchanged') and case.get('new_fixture_effects') == [] and
                case.get('public_command', {}).get('exit_code') == 0 and
                recovered.get('schema') == 'intent-work-status/1' and current.get('status') == 'stopped' and
                current.get('observation', {}).get('quiescent') is True)
        classification = ('conformance-error' if is_error else 'unimplemented-public-interface'
            if 'Unknown command:' in detail else 'meaningful-semantic-red' if false_quiescence else 'conformance-failure')
        failures.append({'test': test.id(), 'traceback': detail, 'classification': classification})
    report = {'schema': 'intent-work-owner-identity-conformance/1', 'created_at': datetime.now(timezone.utc).isoformat(),
        'scope': 'One missing/malformed supervisor-birth case; synthetic historical projection, no live race claim',
        'binary': str(binary), 'binary_sha256': binary_hash, 'binary_unchanged': sha(binary) == binary_hash,
        'manifest_sha256': sha(manifest_path), 'independent_review_sha256': sha(review_path),
        'tests_run': result.testsRun, 'failures': len(result.failures), 'errors': len(result.errors),
        'skipped': len(result.skipped), 'baseline_changes': changes(), 'regression_passes': success,
        'failures_and_errors': failures,
        'observations': [{'test': case.id(), 'public_state': getattr(case, 'observation', None), 'commands': case.commands} for case in cases],
        'limits': manifest['limits']}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open('x') as handle:
        handle.write(json.dumps(report, indent=2) + '\n')
    return 0 if success else 1


if __name__ == '__main__':
    raise SystemExit(main())
