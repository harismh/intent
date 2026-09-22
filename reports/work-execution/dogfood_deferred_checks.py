"""Procedural controller checks; no native work, model, review or adoption run."""
import argparse
import ast
import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
from unittest.mock import patch

import dogfood_deferred_control as subject


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        parser.error('Retained check output exists')
    ast.parse(subject.HERE.read_text(), filename=str(subject.HERE))
    birth = {'source': 'macOS PROC_PIDTBSDINFO', 'pid': 100, 'start_seconds': 1000, 'start_microseconds': 1234}
    row = dict(pid=100, ppid=90, pgid=100, sid=100, stat='S', started='display', comm='fixture', argv_text='fixture --owned', birth=birth)
    checks = []
    for label, after, expected, error in [
        ('missing known identity is ceased', [], [], False),
        ('same live identity blocks', [row], [row], False),
        ('reparented identity remains live', [{**row, 'ppid': 1}], [{**row, 'ppid': 1}], False),
        ('same-birth zombie has ceased', [{**row, 'stat': 'Z', 'comm': '<defunct>', 'argv_text': '<defunct>'}], [], False),
        ('microsecond birth change is ambiguous', [{**row, 'birth': {**birth, 'start_microseconds': 1235}}], None, True),
        ('live group change is ambiguous', [{**row, 'pgid': 200}], None, True),
        ('live argv change is ambiguous', [{**row, 'argv_text': 'changed'}], None, True)]:
        try:
            actual = subject.Controller.remaining([row], after)
            assert not error and actual == expected, label
        except ValueError:
            assert error, label
        checks.append({'check': label, 'result': 'pass', 'kind': 'synthetic pure classifier'})
    controller = object.__new__(subject.Controller)
    present = subprocess.CompletedProcess([], 0, '100 90 100 S Mon Sep 21 12:00:00 2026 fixture fixture --owned\n', '')
    absent = subprocess.CompletedProcess([], 1, '', '')
    for label, births, outputs, known, expect_error in [
        ('disappearance recheck accepts explicit absence plus ESRCH', [birth, None, None], [present, absent], [row], False),
        ('changed non-null birth is not disappearance', [birth, {**birth, 'start_microseconds': 1235}], [present], [row], True),
        ('absence recheck permission error fails', [birth, None], [present, subprocess.CompletedProcess([], 1, '', 'permission denied')], [row], True),
        ('exit0 empty scoped output is not absence', [birth, None], [subprocess.CompletedProcess([], 0, '', '')], [row], True),
        ('empty global parent census fails', [], [subprocess.CompletedProcess([], 0, '', '')], [], True),
        ('malformed global parent census fails', [], [subprocess.CompletedProcess([], 0, '100 90 extra\n', '')], [], True)]:
        with patch.object(subject, 'process_birth', side_effect=births), patch.object(subject.subprocess, 'run', side_effect=outputs):
            try:
                actual = controller.process_snapshot(SimpleNamespace(pid=100), known)
                assert not expect_error and actual == [], label
            except ValueError:
                assert expect_error, label
        checks.append({'check': label, 'result': 'pass', 'kind': 'mocked read-only OS response boundary'})
    try:
        controller.process_snapshot(SimpleNamespace(pid=100), [row], budget=0)
        raise AssertionError('Expired shared budget must fail')
    except TimeoutError:
        checks.append({'check': 'expired shared snapshot budget fails closed', 'result': 'pass', 'kind': 'bounded observation guard'})
    try:
        controller.process_snapshot(SimpleNamespace(pid=100), [{**row, 'pid': number} for number in range(1, 130)])
        raise AssertionError('Oversized known tree must fail')
    except ValueError:
        checks.append({'check': 'more than 128 selected identities fails closed', 'result': 'pass', 'kind': 'bounded observation guard'})
    observed_self = subject.process_birth(os.getpid())
    assert observed_self['pid'] == os.getpid() and ctypes.sizeof(subject.ProcBsdInfo) == 136
    assert subject.process_birth(999999999) is None
    child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(2)'])
    before = controller.process_snapshot(SimpleNamespace(pid=os.getpid()))
    owned = next(row for row in before if row['pid'] == child.pid)
    assert owned['ppid'] == os.getpid() and not owned['stat'].startswith('Z')
    assert child.wait(timeout=5) == 0
    after = controller.process_snapshot(SimpleNamespace(pid=child.pid), [owned])
    assert subject.Controller.remaining([owned], after) == []
    report = {'schema': 'intent-dogfood-controller-static-checks/1',
        'helper_sha256': subject.original.sha(subject.HERE), 'checker_sha256': subject.original.sha(Path(__file__)),
        'ast_parse': True, 'classification_checks': checks, 'actual_own_python_birth': observed_self,
        'actual_owned_short_child_before': owned, 'actual_owned_short_child_after': after,
        'saved_pid_signals': 0, 'limits': ['Only this Python process and its naturally exiting child were observed.',
            'No actual controller stage, native work command, model, Git mutation, review, witness or adoption occurred.',
            'These procedural checks add no behavioral conformance test identities.']}
    subject.original.write(args.output, report)
    print(json.dumps({'output': str(args.output), 'sha256': subject.original.sha(args.output), 'helper_sha256': report['helper_sha256']}))


if __name__ == '__main__':
    main()
