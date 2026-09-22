# Compact retrieval results

Initial context packets are about 97% smaller on the three retained lifecycle trial
graphs. They now carry a small index and references; exact declarations, source locations,
bindings, work, evidence, receipts and contextual edges are fetched on demand. The selected
semantic scope and readiness policy are unchanged.

| Retained graph | Full context bytes | Initial compact bytes | Reduction | Semantic closure |
| --- | ---: | ---: | ---: | --- |
| Documents | 639,075 | 16,146 | 97.47% | Complete |
| Subscriptions | 524,464 | 16,141 | 96.92% | Complete |
| Equipment | 586,988 | 16,176 | 97.24% | Incomplete, as before |

Each comparison uses the same graph, focus and purpose for both formats, serialized as
pretty JSON plus a trailing newline. These are context payload sizes, not complete loop
request sizes. All three initial index pages have continuations. Their full index, scope
and frontier were fetched and compared with the existing full slice; the focus declaration
was reconstructed exactly. Equipment retains its original unresolved catalog frontier;
fetching every page does not make it ready.

The subscription graph retained for this comparison differs from the one used by its
original request. The table therefore compares freshly generated full and compact contexts
from that same retained graph, rather than attributing the difference to historical request
bytes. [Inputs](inputs.json) retain exact source fingerprints and hashes.

## Interfaces

The CLI now defaults `context` and `loop-prepare` to compact packets. An initial packet has
a 16 KiB default byte budget. `context-read` fetches from a pinned graph file; `loop-read`
rebuilds the current workspace graph with the request's selected targets and rejects drift.
All pages have explicit byte limits. Large individual nodes arrive as lossless JSON text
chunks. A single header/list entry that cannot fit fails explicitly.

```sh
python3 -m intent loop-prepare --root examples/billing \
  --goal "Implement billing" --slug billing --focus billing.issue --target python \
  --output /tmp/billing-request.json
python3 -m intent loop-read --root examples/billing \
  --request /tmp/billing-request.json --resource index
python3 -m intent loop-read --root examples/billing \
  --request /tmp/billing-request.json --resource scope
# Continue a page with --cursor TOKEN; fetch a listed ref with --resource 'node:<node ID>'.
```

`closure.complete` describes semantic traversal, while `next_cursor` describes delivery.
Agents must fetch and inspect relevant definitions, source locations, work and evidence
before acting. Index labels are explicitly shortened navigation hints. Canonical source
files remain on disk; retrieval exposes their graph anchors and exact AST definitions and
does not silently open paths found in an imported graph.

The full packet remains available through `context --format full` and
`loop-prepare --context-format full`. Existing Python `workflow.prepare` callers retain
the full default. Both /2 and /3 packets work with `context-check`. See the
[retrieval contract](../../RETRIEVAL_SPEC.md) for formats, limits and cursor behavior.

## Review and validation

The new specification and actual test design underwent independent agent review before
implementation. Three review rounds corrected coverage gaps and one invalid pagination
expectation. The [approval](review/test-design-review-3.json) and
[baseline](review/reviewed-baseline.json) pin 35 specification, test, helper, fixture and
lock files. Their bytes stayed unchanged through implementation and validation.

The initial [red run](review/red-run.json) has 13 failures because the new public retrieval
API did not exist. This establishes interface absence; it does not demonstrate that every
individual semantic assertion independently failed against a wrong implementation.

All 13 new regressions then passed. The complete [conformance suite](../conformance.md)
passed **93 tests, zero failures, zero errors, zero skips**, with no unmapped requirements.
The [green record](review/green-run.json) retains the command and unchanged-baseline check.
Coverage includes:

- Exact reconstruction of every selected node, including observations, source anchors,
  work, synthetic receipt fixtures and multiple accepted-history revisions.
- Actual serialized byte caps, Unicode/escaping, oversized nodes and explicit failures for
  oversized headers/list entries; complete cursor replay and changed-budget continuation.
- Foreign/altered cursors, self-rehashed packet omissions, authority edits, stale graph/basis
  pins, selected-target isolation and source/target/workspace drift.
- Preserved canonical readiness, unrelated ready scopes, unresolved and definition-budget
  frontiers, full-mode compatibility and protected outputs.

Receipt fixtures are synthetic integration records and are labelled as such. This work did
not run a new Allium convergence witness or adopt any policy. Prior frozen trial inputs,
behavioral implementations, vendored Allium resources and tool/workflow locks were preserved.
The prior approval records remain historical records; their baselines are not silently
rewritten to match this change.

## Reproduce and limits

From the repository root:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 reports/compact-retrieval/reproduce.py
```

The script uses three retained compressed graph snapshots, verifies their original byte
hashes, reruns the size and retrieval checks, and writes [measurements](measurements.json).
No Allium binary or target execution is needed for this graph-only replay. The full
conformance suite still uses the pinned Allium CLI and native target runtimes.

This bounds what is sent to agents. It still materializes and validates the graph in memory
on each read, with conservative module/import dependencies. It is not a backend-memory,
token-use, latency or comprehension benchmark. Fetching everything can cost more total bytes
than a single full packet; the benefit is choosing which detail to load and when. Hashes and
cursor integrity are not provenance authentication or adoption authority. Original record
paths can be resolved using [the relocation note](artifact-paths.json).
