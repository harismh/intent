#!/usr/bin/env python3
"""External finite-trial observer. Does not implement or repair harness behavior.

Usage: observe_cli.py --binary /path/to/intent --root /path/to/trial
       --records /path/outside/trial -- <ordinary intent arguments>
Final independent audit: same arguments with --snapshot and no command.
"""
import argparse
import base64
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def digest(data):
    return hashlib.sha256(data).hexdigest()


def snapshot(root):
    files = {}
    for directory, children, names in os.walk(root, followlinks=False):
        rel_dir = Path(directory).relative_to(root)
        for name in children:
            path = Path(directory) / name
            if path.is_symlink():
                files[path.relative_to(root).as_posix()] = {'kind': 'symlink', 'target': os.readlink(path)}
        children[:] = sorted(name for name in children if name not in {
            '.git', '__pycache__', '.venv', 'node_modules', 'target'
        } and not (Path(directory) / name).is_symlink()
        and (rel_dir / name).as_posix() != '.intent/cache')
        for name in sorted(names):
            path = Path(directory) / name
            rel = path.relative_to(root).as_posix()
            if path.is_symlink():
                files[rel] = {'kind': 'symlink', 'target': os.readlink(path)}
            elif path.is_file():
                data = path.read_bytes()
                files[rel] = {'kind': 'file', 'sha256': digest(data), 'bytes': len(data)}
    return files


def changes(before, after):
    result = []
    for path in sorted(set(before) | set(after)):
        if before.get(path) == after.get(path):
            continue
        allowed = path.endswith('.allium') or path.startswith('implementations/') and path.endswith('.py') or path.endswith('.md') or path == '.gitignore'
        result.append({'path': path, 'before': before.get(path), 'after': after.get(path),
                       'ordinary_authored_file': allowed})
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--records', type=Path, required=True)
    parser.add_argument('--snapshot', action='store_true')
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    root, records, binary = args.root.resolve(), args.records.resolve(), args.binary.resolve()
    if records == root or root in records.parents:
        parser.error('--records must be outside the observed repository')
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if not args.snapshot and not command:
        parser.error('provide the ordinary intent arguments after --')
    if args.snapshot and command:
        parser.error('--snapshot cannot execute a command')
    if command:
        roots = []
        for index, argument in enumerate(command):
            if argument == '--root':
                if index + 1 == len(command):
                    parser.error('--root needs its observed repository path')
                roots.append(command[index + 1])
            elif argument.startswith('--root='):
                roots.append(argument.split('=', 1)[1])
        if any((root / candidate).resolve() != root for candidate in roots):
            parser.error('command --root must equal the observed repository')
        if not roots:
            command.extend(['--root', str(root)])
    records.mkdir(parents=True, exist_ok=True)
    journal = records / 'commands.jsonl'
    existing = journal.read_bytes().splitlines() if journal.exists() else []
    previous = json.loads(existing[-1]) if existing else None
    before = snapshot(root)
    entry = {'schema': 'intent-authoring-trial-observation/1', 'sequence': len(existing) + 1,
             'kind': 'final_snapshot' if args.snapshot else 'command',
             'root': str(root), 'binary': str(binary),
             'binary_sha256': digest(binary.read_bytes()),
             'argv': [str(binary), *command], 'before': before,
             'out_of_command_changes': changes(previous['after'], before) if previous else [],
             'previous_entry_sha256': digest(existing[-1]) if previous else None,
             'started_at': datetime.datetime.now(datetime.timezone.utc).isoformat()}
    start = time.monotonic_ns()
    if args.snapshot:
        status, stdout, stderr = 0, b'', b''
    else:
        completed = subprocess.run([str(binary), *command], cwd=root, capture_output=True,
                                   env=dict(os.environ, PYTHONDONTWRITEBYTECODE='1'), check=False)
        status, stdout, stderr = completed.returncode, completed.stdout, completed.stderr
    entry.update({'duration_ns': time.monotonic_ns() - start, 'exit_code': status,
                  'stdout_base64': base64.b64encode(stdout).decode('ascii'),
                  'stderr_base64': base64.b64encode(stderr).decode('ascii'),
                  'after': snapshot(root)})
    entry['command_changes'] = changes(before, entry['after'])
    entry_bytes = json.dumps(entry, sort_keys=True, separators=(',', ':')).encode()
    # A crash or forced interruption can prevent a final entry. This is a finite
    # external observation, not a tamperproof audit. Git checkout/index/ref changes
    # require a separate acceptance audit; .git internals are intentionally absent.
    # A single writer is required for this finite observer. The harness owns its
    # own concurrency and authority; this file must never be passed as authority.
    with journal.open('ab') as stream:
        stream.write(entry_bytes + b'\n')
    sys.stdout.buffer.write(stdout)
    sys.stderr.buffer.write(stderr)
    return status if status >= 0 else 128 - status


if __name__ == '__main__':
    raise SystemExit(main())
