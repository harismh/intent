# Go and Rust Allium portability trial

Both native compact-delivery implementations passed the reviewed contract and an
independent native witness. The existing Python harness drove dispatch, evidence,
checkpointing and receipt ingestion. The original and changed revisions each have
current local receipts for Go and Rust in the retained independent worktrees.

| Observation | Go | Rust |
| --- | --- | --- |
| Original contract groups | 20 passed | 20 passed |
| Harness subject records | 6 passed | 6 passed |
| Original independent witness | PASS | PASS |
| Reviewed label change, before adaptation | 19 passed, 1 failed | 19 passed, 1 failed |
| Reviewed label change, after adaptation | 20 passed | 20 passed |
| Changed revision independent witness | PASS | PASS |
| Reviewed inputs unchanged per baseline | 27 | 27 |

The first native stubs failed all 20 groups because behavior was absent. This does
not demonstrate every assertion discriminates an incorrect implementation. The
change drill supplies a specific counterexample: a completed 160-scalar engine
fails the independently reviewed 96-scalar label expectation. Old test mappings
were blocked before execution, and both old receipts are stale against the changed
revision. Each revision preserves its own reviewed baseline and evidence.

For each revision, Go and Rust agreed on 412 page positions across all 296 nodes
from three retained graph selections. Either engine can continue the other's
packet/cursor sequence. Every node's full JSON text reconstructed exactly; the
equipment selection retained its unresolved frontier. These real fixtures happen
to produce unchanged initial packets under the shorter cap. A separate long-label
interop probe confirms equal 160/96-scalar results within each revision and different
packet identities across revisions. A supplementary v1 differential run also
matched Python's packets and five resource pages per fixture on the supported
profile; Python was not used as the primary semantic oracle.

The unchanged host passed all 93 conformance tests. No full graph traversal,
Allium parser, registry, scheduler, or complete harness was ported. The native
boundary consumes a fresh selected closure from the trusted Python host and owns
compact packets, descriptors, paging, cursor validation and supplied-pin freshness.

## What the exercise found

- Serialization needed an explicit portable contract: integer lexemes and range,
  negative zero, duplicate keys, Unicode escaping/order/offsets, JSON nesting,
  complete envelope byte size, and canonical cursor spelling.
- The official plan omitted ten prose contract invariants and the surface
  guarantee. Manual source reconciliation remained necessary. The final counts
  are 13 native plan occurrences, 19 harness requirement units, 24 reconciled
  source items and 20 executable groups; these are different counting units.
- Independent preimplementation review caught nine initial defects plus later
  runner and typed-exposure gaps. Examples include partial-line test hangs,
  invalid-stale validation, the terminal-page packing boundary, label prefix
  counting, unusably long cursor resources, missing fixture inventories, and a
  teardown error that could otherwise be reported as passing evidence.
- The harness rejected opaque external type placeholders as unresolved context.
  Explicit value shapes and exposed results made the self-spec usable by the
  actual Allium tools and dispatch gate.
- Both ports then passed the same frozen suite and the same separately reviewed
  change. This is useful evidence that the delivery contract is portable; it is
  not evidence that the entire harness has a sufficient specification.

## Locations and reproduction

The main retained implementation is `../../trials/portable-retrieval` from this
report directory. The isolated 96-scalar revision is `change-trial` here. Each is a
standalone Allium project with its own canonical spec, tests, manifests, native
sources and `.build` binaries for the tested macOS arm64 host. `README.md` in each
project describes building and running tests; set GO/CARGO/CARGO_HOME/RUSTC to the
pinned tools recorded under `toolchains` when those tools are not on PATH.

From the prototype repository root, after building (or with the retained binaries):

```
PYTHONDONTWRITEBYTECODE=1 INTENT_ALLIUM="$PWD/.tools/allium/bin/allium" \
  python3 -m intent verify --project trials/portable-retrieval/project.json \
  --manifest trials/portable-retrieval/targets.json --output /tmp/retrieval-evidence.json
python3 trials/portable-retrieval/tests/interop.py \
  --go trials/portable-retrieval/.build/go/retrieval \
  --rust trials/portable-retrieval/.build/rust/retrieval --output /tmp/retrieval-interop.json
```

`reviews` preserves the rejected and approved designs and frozen hashes. `results`
contains actual red/green logs, host evidence, checkpoints, receipts, compatibility
results and freshness observations. `runs` preserves native ledgers, traces and
witness records. Historical authoring reports are stage snapshots, not assertions
that every inventory still describes the final tree. Summary details and original
worktree locations are in `summary.json`; those Git worktrees preserve the commits
and the original receipt environments. Transferred copies are smoke-verified
separately; the original native witnesses are not silently reissued for a new path.

Receipts are unsigned local observations and grant no adoption authority. The
integer-only/depth-64 wire profile is intentionally narrower than arbitrary Python
JSON; canonical cursor spelling is stricter too. The host still owns live graph
reconstruction. These trials do not establish bounded backend memory, complete
prose understanding, universal correctness, or a Go-versus-Rust performance winner.
