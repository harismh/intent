"""Finite independent controls for the weed fixes, outside frozen conformance."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

root = Path(__file__).resolve().parents[3]
binary = root / 'native/target/release/intent'
allium = Path('/Users/hareisu/Developer/intent-prototype/.tools/allium/bin/allium')
env = {**os.environ, 'INTENT_HOME': str(root), 'INTENT_ALLIUM': str(allium)}
result = {'binary_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(),
          'scope': 'Disposable review controls; not frozen conformance cases', 'probes': {}}
with tempfile.TemporaryDirectory(prefix='native-review-extended-') as tmp:
    tmp = Path(tmp)
    project = tmp / 'project'
    shutil.copytree(root / 'examples/billing', project, ignore=shutil.ignore_patterns('__pycache__'))
    config, manifest = project / 'project.json', project / 'targets.json'
    original_targets = json.loads(manifest.read_text())
    prefix = ('import json,sys,subprocess\nr=json.load(sys.stdin)\n'
              'out={"schema":"intent-test-results/1","request_id":r["request_id"],'
              '"results":[{"check_id":c["id"],"outcome":"passed","details":"fixture"}'
              ' for c in r["checks"]]}\n'
              'sys.stdout.write(json.dumps(out));sys.stdout.flush()\n')
    for label, suffix in [('invalid_runner_stderr', 'sys.stderr.buffer.write(bytes([255]))\n'),
                          ('verifier_inherited_pipe_timeout', "subprocess.Popen(['sleep','12'])\n")]:
        runner = project / (label + '.py')
        runner.write_text(prefix + suffix)
        targets = json.loads(json.dumps(original_targets))
        targets['targets'] = targets['targets'][:1]
        target = targets['targets'][0]
        target['command'] = [sys.executable, str(runner)]
        target['artifacts'].append(runner.name)
        manifest.write_text(json.dumps(targets))
        output = tmp / (label + '.json')
        started = time.monotonic()
        p = subprocess.run([str(binary), 'verify', '--project', str(config), '--manifest', str(manifest),
                            '--output', str(output)], env=env, capture_output=True, text=True, timeout=15)
        elapsed = time.monotonic() - started
        evidence = json.loads(output.read_text())
        passed = p.returncode == 1 and evidence['summary'] == {'blocked': 11, 'failing': 0, 'passing-tests': 0}
        if label == 'verifier_inherited_pipe_timeout':
            passed = passed and 9.5 <= elapsed < 11.5
        result['probes'][label] = {'exit_code': p.returncode, 'elapsed_seconds': elapsed,
                                  'summary': evidence['summary'],
                                  'details': sorted({r['details'] for r in evidence['records']}),
                                  'passed': passed}
    for label, stream, stage in [('tool_version_stderr', 'stderr', '--version'),
                                 ('tool_plan_stdout', 'stdout', 'plan')]:
        wrapper = tmp / label
        wrapper.write_text('#!' + sys.executable + '\nimport subprocess,sys\n'
            'p=subprocess.run([' + repr(str(allium)) + ',*sys.argv[1:]],capture_output=True)\n'
            'out,err=p.stdout,p.stderr\n'
            'if sys.argv[1]==' + repr(stage) + ':\n'
            + (' err+=bytes([255])\n' if stream == 'stderr' else
               ' out=out.rstrip()[:-1]+b",\\\"invalid_utf8_probe\\\":\\\""+bytes([255])+b"\\\"}"\n')
            + 'sys.stdout.buffer.write(out);sys.stderr.buffer.write(err);sys.exit(p.returncode)\n')
        wrapper.chmod(0o755)
        p = subprocess.run([str(binary), 'lower', '--project', str(config), '--allium', str(wrapper)],
                           env=env, capture_output=True, text=True, timeout=20)
        result['probes'][label] = {'exit_code': p.returncode, 'stderr': p.stderr,
                                  'passed': p.returncode == 2 and 'not valid UTF-8' in p.stderr}

sys.path.insert(0, str(root / 'tests'))
os.environ.update({'INTENT_ALLIUM': str(allium), 'INTENT_HOME': str(root)})
from rust_facade import NativeFacade
facade = NativeFacade(binary, root).install()
from test_workflow import Workflow
from intent import workflow
Workflow.setUpClass()
fixture = Workflow()
fixture.setUp()
try:
    fixture.edit('implementations/python/python_app.py', 'str(sum(decimals, Decimal(0)))', "'1'")
    receipt = fixture.receipt(focus=['billing.issue'])
    status = workflow.assess(fixture.project, receipt, fixture.binary)
    result['probes']['narrow_receipt_positive'] = {
        'scope': 'Synthetic phase/witness inputs, real target subprocesses; arithmetic failures outside billing scope',
        'verification_summary': receipt['verification']['summary'], 'receipt_status': receipt['status'],
        'assessment': status, 'callbacks': facade.callback_events,
        'passed': receipt['verification']['summary']['failing'] > 0
                  and receipt['status'] == 'witness-pass' and status['freshness'] == 'current'}
finally:
    fixture.doCleanups()
result['all_passed'] = all(item['passed'] for item in result['probes'].values())
(root / 'reports/rust-migration/reviews/native-extended-probes.json').write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
