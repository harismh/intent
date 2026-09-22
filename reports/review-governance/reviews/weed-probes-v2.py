"""Revisit the four weed counterexamples and two bounded integration checks through the public native CLI.

Uses the frozen conformance fixture only for isolated repositories and command
construction. It does not call native internals or the test-only RPC transport.
The synthetic identities here test enforcement, not actual review quality.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import subprocess
import time


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    os.environ['INTENT_REVIEW_TEST_BINARY'] = str(args.binary.resolve())
    os.environ['PYTHONDONTWRITEBYTECODE'] = '1'
    sys.path.insert(0, str(args.root / 'tests'))
    from test_review_governance import ReviewGovernance, BILLING, ARITHMETIC, TEST, HELPER, write_json
    findings = []

    def run(name, probe):
        fixture = ReviewGovernance()
        fixture.setUp()
        try:
            observation = probe(fixture)
            selected = []
            for command in fixture.commands:
                if command['command'][0] not in {'review-check', 'loop-prepare', 'git-adopt', 'git-review'}:
                    continue
                retained = dict(command)
                for field in ('stdout', 'stderr'):
                    raw = retained[field]
                    retained[field + '_sha256'] = hashlib.sha256(raw.encode()).hexdigest()
                    if len(raw) > 8192:
                        value = json.loads(raw)
                        retained[field] = {key: value[key] for key in (
                            'schema', 'status', 'adoption', 'blockers', 'diagnostics', 'review_governance', 'commands', 'error') if key in value}
                        retained[field + '_compacted'] = True
                selected.append(retained)
            findings.append({'id': name, 'observation': observation, 'public_boundary_commands': selected})
        finally:
            fixture.doCleanups()

    def broad(f):
        baseline, _ = f.approve(targets=['python', 'javascript'])
        gate = f.gate()
        result = f.raw('loop-prepare', '--root', f.repo, '--goal', 'Use broad reviewed baseline narrowly',
                       '--slug', 'narrow', '--focus', BILLING, '--target', 'python')
        request = json.loads(result.stdout)
        return {'baseline_targets': sorted(baseline['inputs']['targets']),
                'review_check_status': gate['status'], 'loop_prepare_exit': result.returncode,
                'loop_prepare_schema': request.get('schema'), 'loop_prepare_status': request.get('status'),
                'diagnostics': request.get('diagnostics')}

    def late_opt_in(f):
        f.git_initialize()
        f.approve([BILLING, ARITHMETIC], identity='full', targets=['python', 'javascript'])
        f.commit('Opt into review after registry initialization')
        _, attempt, _, evidence = f.candidate()
        first = f.cli('git-adopt', '--repository', f.repo, '--attempt', attempt, '--evidence', evidence,
                      '--reason', 'Adopt newly reviewed profile')
        f.store_path.unlink()
        f.commit('Delete enabled profile after acceptance')
        _, attempt, _, evidence = f.candidate(kind='implementation')
        second = f.cli('git-review', '--repository', f.repo, '--attempt', attempt, '--evidence', evidence, code=1)
        prepare = f.raw('loop-prepare', '--root', f.repo, '--goal', 'Check persisted profile',
                        '--slug', 'probe', '--focus', BILLING, '--target', 'python')
        return {'initial_adoption': first.get('status', first.get('adoption')),
                'initial_gate_retained': 'review_governance' in first,
                'after_profile_deletion_adoption_status': second['adoption'],
                'blockers': second['blockers'], 'review_governance_present': 'review_governance' in second,
                'loop_prepare_exit': prepare.returncode,
                'loop_prepare_schema': json.loads(prepare.stdout).get('schema')}

    def overwritten_input(f):
        f.profile()
        f.record(f.requirement())
        reconciliation = 'reports/reconciliation.json'
        path = f.repo / reconciliation
        path.parent.mkdir()
        path.write_text('{"reviewed":"fixture source mapping"}\n')
        baseline, _ = f.output('review-baseline', '--root', f.repo, '--focus', BILLING, '--target', 'python',
                               '--test', TEST, '--helper', HELPER, '--reconciliation', reconciliation,
                               '--test-author', 'fixture-test-author', '--test-author-kind', 'agent')
        f.record(baseline)
        f.record(f.review(baseline))
        before = sha(path)
        result = f.raw('review-check', '--root', f.repo, '--phase', 'implementation', '--focus', BILLING,
                       '--target', 'python', '--output', path)
        return {'exit_code': result.returncode, 'before_sha256': before, 'after_sha256': sha(path),
                'reviewed_input_overwritten': before != sha(path),
                'resulting_file_schema': json.loads(path.read_text()).get('schema')}

    def moved_runner(f):
        baseline, _ = f.approve()
        before = f.prepare()
        alternate = f.repo / 'alternate'
        alternate.mkdir()
        shutil.copy(f.repo / 'targets.json', alternate / 'targets.json')
        shutil.copytree(f.repo / 'implementations', alternate / 'implementations')
        write_json(f.repo / 'allium-workspace.json', {
            'schema': 'intent-workspace-config/1', 'namespace': 'fixture',
            'project': 'project.json', 'manifest': 'alternate/targets.json'})
        gate = f.gate(code=1)
        after = f.prepare(phase='propagate')
        new_baseline = f.baseline()
        return {'old_runner_cwd': before['commands'][0]['cwd'],
                'new_runner_cwd': after['commands'][0]['cwd'], 'review_check_status': gate['status'],
                'baseline_identity_unchanged': baseline['id'] == new_baseline['id'],
                'captured_cwd_before': baseline['inputs']['targets']['python']['cwd'],
                'captured_cwd_after': new_baseline['inputs']['targets']['python']['cwd'],
                'reviewed_test_paths': baseline['inputs']['test_files'],
                'now_executed_test_file': 'alternate/' + TEST}

    def legacy_marker(f):
        _, accepted = f.adopt_profile_after_legacy_initialization()
        f.store_path.unlink()
        before = f.raw('review-check', '--root', f.repo, '--phase', 'implementation',
                       '--focus', BILLING, '--target', 'python')
        write_json(f.repo / 'registry.json', {})
        check = f.raw('review-check', '--root', f.repo, '--phase', 'implementation',
                      '--focus', BILLING, '--target', 'python')
        prepare = f.raw('loop-prepare', '--root', f.repo, '--goal', 'Required policy remains in Git',
                        '--slug', 'legacy-marker', '--focus', BILLING, '--target', 'python')
        gate = json.loads(check.stdout)
        return {'without_legacy_marker_exit': before.returncode,
                'with_legacy_marker_exit': check.returncode,
                'gate_status': gate.get('status'), 'baselines': gate.get('baselines'),
                'reviews': gate.get('reviews'), 'diagnostics': gate.get('diagnostics'),
                'prepare_exit': prepare.returncode, 'prepare_schema': json.loads(prepare.stdout).get('schema'),
                'accepted_ref_unchanged': f.git('rev-parse', 'refs/heads/intent-accepted') == accepted}

    def preflight(f):
        # A read through this symlink would block because no FIFO writer exists.
        # A three-second subprocess deadline prevents the probe from hanging.
        outside = f.path / 'unread-governance-fifo'
        os.mkfifo(outside)
        f.store_path.symlink_to(outside)
        command = ['review-check', '--root', str(f.repo), '--phase', 'implementation',
                   '--focus', BILLING, '--target', 'python', '--output', str(f.path / 'output.json')]
        start = time.monotonic()
        try:
            result = subprocess.run([str(f.binary), *command], cwd=args.root, env=f.env,
                                    capture_output=True, text=True, timeout=3)
        except subprocess.TimeoutExpired:
            return {'blocked_read_or_timeout': True, 'timeout_seconds': 3}
        f.commands.append({'command': command, 'exit_code': result.returncode,
                           'stdout': result.stdout, 'stderr': result.stderr})
        return {'blocked_read_or_timeout': False, 'exit_code': result.returncode,
                'elapsed_seconds': round(time.monotonic() - start, 4),
                'error': json.loads(result.stderr).get('error'),
                'output_created': (f.path / 'output.json').exists()}

    for name, probe in [('RG-WEED-01', broad), ('RG-WEED-02', late_opt_in),
                        ('RG-WEED-03', overwritten_input), ('RG-WEED-04', moved_runner),
                        ('RG-WEED-05', legacy_marker), ('PREFLIGHT-ORDER', preflight)]:
        run(name, probe)
    result = {'schema': 'intent-review-governance-weed-probes/1',
              'created_at': datetime.now(timezone.utc).isoformat(),
              'binary': str(args.binary.resolve()), 'binary_sha256': sha(args.binary),
              'fixture_source_sha256': sha(args.root / 'tests/test_review_governance.py'),
              'scope': 'Actual native public CLI in isolated temporary Git repositories.',
              'findings': findings}
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
    print(json.dumps({'output': str(args.output), 'sha256': sha(args.output),
                      'observations': [f['observation'] for f in findings]}, indent=2))


if __name__ == '__main__':
    main()
