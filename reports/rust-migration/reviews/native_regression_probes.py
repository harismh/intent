"""Independent, disposable review counterexamples; not part of frozen conformance.

Run from the project root with --label before/after. Synthetic phase records in
the receipt probe are integration inputs, never an executed semantic witness.
"""
from pathlib import Path
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    args = argparse.ArgumentParser()
    args.add_argument('--label', required=True)
    args = args.parse_args()
    root = Path(__file__).resolve().parents[3]
    binary = root / 'native/target/release/intent'
    original = Path('/Users/hareisu/Developer/intent-prototype')
    env = {**os.environ, 'INTENT_HOME': str(root),
           'INTENT_ALLIUM': str(original / '.tools/allium/bin/allium')}
    report = {'schema': 'intent-independent-review-probes/1',
              'binary_sha256': sha(binary), 'scope': 'Disposable counterexamples; not frozen test cases',
              'probes': {}}
    with tempfile.TemporaryDirectory(prefix='native-review-probes-') as tmp:
        tmp = Path(tmp)
        home = tmp / 'home'
        home.mkdir()
        project = tmp / 'project'
        shutil.copytree(root / 'examples/billing', project,
                        ignore=shutil.ignore_patterns('__pycache__'))
        paths = ['allium-tools.lock.json', 'allium-workflow.lock.json',
                 'native/src/verification.rs', 'native/vendor/allium-tools.source.json']
        for name in paths:
            dst = home / name
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(root / name, dst)
        overwrite = []
        for name in [paths[0], *paths[2:]]:
            shutil.copy2(root / paths[0], home / paths[0])
            dst = home / name
            before = dst.read_bytes()
            done = subprocess.run([str(binary), 'lower', '--project', str(project / 'project.json'),
                                   '--output', str(dst)], env={**env, 'INTENT_HOME': str(home)},
                                  capture_output=True, text=True, timeout=20)
            overwrite.append({'input': name, 'exit_code': done.returncode,
                              'bytes_unchanged': before == dst.read_bytes(), 'stderr': done.stderr})
        report['probes']['tool_input_overwrite'] = {
            'results': overwrite,
            'closed': all(x['exit_code'] == 2 and x['bytes_unchanged'] for x in overwrite)}

        runner = project / 'invalid_utf8_runner.py'
        runner.write_text('import json,sys\nr=json.load(sys.stdin)\n'
            'out={"schema":"intent-test-results/1","request_id":r["request_id"],'
            '"results":[{"check_id":c["id"],"outcome":"passed","details":"INVALID_UTF8"}'
            ' for c in r["checks"]]}\n'
            'sys.stdout.buffer.write(json.dumps(out).encode().replace(b"INVALID_UTF8",bytes([255])))\n')
        manifest = project / 'targets.json'
        targets = json.loads(manifest.read_text())
        targets['targets'] = targets['targets'][:1]
        target = targets['targets'][0]
        target['command'] = [sys.executable, str(runner)]
        target['artifacts'].append(runner.name)
        manifest.write_text(json.dumps(targets))
        output = tmp / 'evidence.json'
        done = subprocess.run([str(binary), 'verify', '--project', str(project / 'project.json'),
                               '--manifest', str(manifest), '--output', str(output)], env=env,
                              capture_output=True, text=True, timeout=25)
        evidence = json.loads(output.read_text()) if output.exists() else None
        report['probes']['invalid_utf8_runner'] = {
            'exit_code': done.returncode, 'stderr': done.stderr,
            'summary': evidence['summary'] if evidence else None,
            'details': sorted({r['details'] for r in evidence['records']}) if evidence else None,
            'closed': bool(evidence and done.returncode == 1
                           and evidence['summary']['passing-tests'] == 0
                           and evidence['summary']['blocked'] == len(target['checks']))}

        path_root = tmp / 'paths'
        path_root.mkdir()
        filename = 'literal\\name.allium'
        (path_root / filename).write_text('-- allium: 3\nentity Item {\n    id: String\n}\n')
        config = path_root / 'project.json'
        config.write_text(json.dumps({'schema': 'intent-allium-project/1', 'namespace': 'literal',
                                      'files': [filename], 'identities': {}, 'catalogs': []}))
        done = subprocess.run([str(binary), 'lower', '--project', str(config)], env=env,
                              capture_output=True, text=True, timeout=20)
        native = json.loads(done.stdout) if done.stdout else None
        reference = subprocess.run([sys.executable, '-c',
            'import json,sys;from intent.allium import lower;print(json.dumps(lower(sys.argv[1])))',
            str(config)], cwd=original, env={k: v for k, v in env.items() if k != 'INTENT_HOME'},
            capture_output=True, text=True, timeout=20)
        original_module = json.loads(reference.stdout) if reference.returncode == 0 else None
        expected_exit = (int(bool(original_module['diagnostics'])
                             or original_module['references_complete'] is not True)
                         if original_module else None)
        report['probes']['posix_backslash_path'] = {
            'native_exit_code': done.returncode, 'native_stderr': done.stderr,
            'reference_exit_code': reference.returncode,
            'expected_cli_exit_code': expected_exit,
            'expectation_note': 'Reference process calls the library and prints JSON; CLI exit is derived from the frozen lower diagnostic/completeness contract.',
            'native_snapshot': native['snapshot'] if native else None,
            'reference_snapshot': original_module['snapshot'] if original_module else None,
            'diagnostics_match': bool(native and original_module and native['diagnostics'] == original_module['diagnostics']),
            'closed': bool(native and original_module and done.returncode == expected_exit
                           and native['snapshot'] == original_module['snapshot']
                           and native['references_complete'] == original_module['references_complete']
                           and native['diagnostics'] == original_module['diagnostics'])}

    sys.path.insert(0, str(root / 'tests'))
    os.environ.update({'INTENT_ALLIUM': env['INTENT_ALLIUM'], 'INTENT_HOME': str(root)})
    from rust_facade import NativeFacade
    facade = NativeFacade(binary, root).install()
    from test_workflow import Workflow
    from intent import workflow
    Workflow.setUpClass()
    fixture = Workflow()
    fixture.setUp()
    try:
        fixture.edit('implementations/python/python_app.py', "status='issued'", "status='draft'")
        receipt = fixture.receipt()
        forged = {k: v for k, v in receipt.items() if k != 'fingerprint'}
        forged.update(blockers=[], status='witness-pass')
        forged = workflow.sealed(forged)
        observed = {'original_status': receipt['status'], 'original_blockers': receipt['blockers'],
                    'verification_summary': receipt['verification']['summary'],
                    'scope': 'Synthetic phase and witness fixtures, real target subprocesses'}
        try:
            workflow.validate_receipt(forged)
            observed['accepted'] = True
            observed['assessment'] = workflow.assess(fixture.project, forged, fixture.binary)
            observed['closed'] = observed['assessment']['status'] != 'witness-pass'
        except Exception as exc:
            from rust_facade import IntentError
            if not isinstance(exc, IntentError):
                raise
            observed['accepted'] = False
            observed['error'] = exc.detail
            observed['closed'] = True
        observed['callbacks'] = facade.callback_events
        report['probes']['retained_failing_receipt'] = observed
    finally:
        fixture.doCleanups()
    report['all_closed'] = all(value['closed'] for value in report['probes'].values())
    output = root / 'reports/rust-migration/reviews' / ('native-regression-probes-' + args.label + '.json')
    output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
