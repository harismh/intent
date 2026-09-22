"""Project native context into the portable trial's transport format."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def _select_from_path(host, graph_path, focus, purpose, max_definitions):
    command = [str(Path(host).resolve() / 'bin/intent'), 'context',
               '--graph', str(graph_path), '--purpose', purpose, '--format', 'full']
    for identifier in focus:
        command.extend(['--focus', identifier])
    if max_definitions is not None:
        command.extend(['--max-definitions', str(max_definitions)])
    completed = subprocess.run(command, stdout=subprocess.PIPE, check=True)
    packet = json.loads(completed.stdout)
    value = {
        'schema': 'intent-selected-context/1',
        **{key: packet[key] for key in ('graph_fingerprint', 'basis_id', 'purpose',
                                       'focus', 'max_definitions', 'scope')},
        **{key: packet['graph'][key] for key in ('nodes', 'edges', 'complete', 'frontier')},
    }
    value['id'] = hashlib.sha256(json.dumps(
        value, sort_keys=True, separators=(',', ':'), ensure_ascii=True).encode()).hexdigest()
    return value


def select_for_delivery(host, graph, focus, purpose='design', max_definitions=None):
    """Keep the trial's in-memory entry point; native code owns graph semantics."""
    with tempfile.TemporaryDirectory(prefix='intent-trial-bridge-') as directory:
        graph_path = Path(directory) / 'graph.json'
        graph_path.write_text(json.dumps(graph, ensure_ascii=True), encoding='utf-8')
        return _select_from_path(host, graph_path, focus, purpose, max_definitions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--host', required=True)
    parser.add_argument('--graph', required=True)
    parser.add_argument('--focus', required=True, action='append')
    parser.add_argument('--purpose', default='design')
    parser.add_argument('--max-definitions', type=int)
    parser.add_argument('--output', required=True)
    args = parser.parse_args()
    try:
        value = _select_from_path(args.host, args.graph, args.focus,
                                  args.purpose, args.max_definitions)
        Path(args.output).write_text(json.dumps(value, ensure_ascii=True, indent=2) + '\n',
                                    encoding='utf-8')
    except subprocess.CalledProcessError as error:
        return error.returncode if error.returncode > 0 else 128 - error.returncode
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f'Native context bridge failed: {error}', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
