"""Measure equivalent full/compact delivery on retained, unsigned trial graphs."""
import gzip
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from intent.context_graph import context, check_context
from intent.retrieval import compact, read
from intent.service import write_json


def wire_bytes(value):
    return len((json.dumps(value, indent=2) + '\n').encode('utf-8'))


def all_items(graph, packet, resource):
    cursor, rows = None, []
    while True:
        page = read(graph, packet, resource, cursor=cursor, max_bytes=8192)
        assert wire_bytes(page) <= 8192 and page['offset'] == len(rows)
        rows.extend(page['items'])
        cursor = page['next_cursor']
        if cursor is None:
            assert len(rows) == page['total']
            return rows
        assert page['items']


def main():
    here = Path(__file__).resolve().parent
    inputs = json.loads((here / 'inputs.json').read_text())
    results = []
    for name, config in inputs.items():
        raw = gzip.decompress((here / config['file']).read_bytes())
        assert hashlib.sha256(raw).hexdigest() == config['source_sha256']
        graph = json.loads(raw)
        full = context(graph, config['focus'], config['purpose'])
        packet = compact(graph, config['focus'], config['purpose'])
        assert wire_bytes(packet) <= 16384
        assert packet['closure']['complete'] == full['graph']['complete']
        assert all_items(graph, packet, 'scope') == full['scope']
        index = all_items(graph, packet, 'index')
        assert {item['ref'] for item in index} == {node['id'] for node in full['graph']['nodes']}
        assert len(index) == len(full['graph']['nodes'])
        assert all_items(graph, packet, 'frontier') == full['graph']['frontier']
        node = next(node for node in full['graph']['nodes'] if node['kind'] == 'definition'
                    and node['data']['intent_id'] == config['focus'][0])
        cursor, chunks, pages = None, [], 0
        while True:
            page = read(graph, packet, 'node:' + node['id'], cursor=cursor, max_bytes=8192)
            assert wire_bytes(page) <= 8192
            chunks.append(page['text']); pages += 1; cursor = page['next_cursor']
            if cursor is None:
                break
            assert page['text']
        assert json.loads(''.join(chunks)) == node
        full_bytes, compact_bytes = wire_bytes(full), wire_bytes(packet)
        results.append({'trial': name, 'graph_fingerprint': graph['fingerprint'],
                        'full_context_bytes': full_bytes, 'compact_context_bytes': compact_bytes,
                        'reduction_percent': round(100 * (1 - compact_bytes / full_bytes), 2),
                        'scope_count': len(full['scope']), 'indexed_nodes': len(index),
                        'closure_complete': packet['closure']['complete'],
                        'context_check': check_context(packet, graph),
                        'scope_index_frontier_match': True, 'focus_node_roundtrip': True,
                        'focus_node_pages': pages, 'initial_index_has_more': packet['index']['next_cursor'] is not None})
        write_json(here / (name + '-compact.json'), packet)
    report = {'comparison': 'Same retained graph, focus and purpose; full /2 versus compact /3 context. '
                            'Not a token-use, backend-memory or agent-comprehension benchmark.',
              'wire_encoding': 'json.dumps(value, indent=2) plus newline, UTF-8', 'results': results}
    write_json(here / 'measurements.json', report)
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
