#!/usr/bin/env python3
"""Deterministic Codex protocol fixture with one separate-session descendant.

This creates real local processes, not a model. The escaped child exits through
a release file or bounded deadline. No process is signalled from saved metadata.
"""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time


def write(path, value):
    temporary = path.with_name(path.name + '.writing')
    temporary.write_text(json.dumps(value, sort_keys=True) + '\n')
    temporary.replace(path)


def emit(value):
    print(json.dumps(value), flush=True)


def escaped(config, token):
    out = Path(config['directory'])
    write(out / 'escaped-tool.ready.json', {'pid': os.getpid(), 'ppid': os.getppid(),
        'pgid': os.getpgrp(), 'sid': os.getsid(0), 'token': token})
    deadline = time.monotonic() + 30
    release = Path(config['release'])
    while not release.exists() and time.monotonic() < deadline:
        time.sleep(0.025)
    write(out / 'escaped-tool.done.json', {'pid': os.getpid(), 'token': token,
        'reason': 'release-file' if release.exists() else 'deadline'})
    return 0


def main():
    config_path = Path(os.environ['INTENT_WORK_FIXTURE_CONFIG'])
    config = json.loads(config_path.read_text())
    out = Path(config['directory'])
    label = config['label']
    if len(sys.argv) == 3 and sys.argv[1] == '--escaped-tool':
        return escaped(config, sys.argv[2])
    if sys.argv[1:] == ['--version']:
        write(out / (label + '-version.json'), {'pid': os.getpid(), 'argv': sys.argv})
        print('codex-cli 0.155.1')
        return 0
    write(out / (label + '-exec-start-' + str(os.getpid()) + '.json'),
          {'pid': os.getpid(), 'argv': sys.argv, 'fixture': 'deterministic goal-bearing process'})
    write(out / (label + '-captured.json'), {'pid': os.getpid(), 'parent_pid': os.getppid(),
        'argv': sys.argv, 'cwd': str(Path.cwd().resolve()), 'stdin': sys.stdin.read()})

    def interrupted(number, _frame):
        write(out / (label + '-signals.json'), {'signals': [number], 'pid': os.getpid()})
        raise SystemExit(128 + number)

    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    child = None
    if config['mode'] == 'escaped':
        child = subprocess.Popen([sys.executable, str(Path(__file__).resolve()), '--escaped-tool', config['token']],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        deadline = time.monotonic() + 8
        while not (out / 'escaped-tool.ready.json').is_file():
            if child.poll() is not None or time.monotonic() >= deadline:
                return 91
            time.sleep(0.01)
    emit({'type': 'thread.started', 'thread_id': config['session']})
    emit({'type': 'turn.started'})
    write(out / (label + '-ready.json'), {'pid': os.getpid(), 'session': config['session']})
    if child is not None:
        if child.wait(timeout=35) != 0:
            return 92
    emit({'type': 'turn.completed', 'usage': {'input_tokens': 1, 'cached_input_tokens': 0, 'output_tokens': 1}})
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
