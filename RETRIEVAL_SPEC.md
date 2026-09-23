# Compact context retrieval

Interface owner: `ImmutableQuestionFocusedQueries` in
[core.allium](specs/harness/rebuild/core.allium), retaining the service query contracts.
Allium remains the behavioral source. Compact retrieval
changes delivery, not traversal, dependency closure, source interpretation or evidence.

## Interface

`intent advanced context --graph GRAPH --focus ID [--purpose PURPOSE]` defaults to a compact
`intent-agent-context/3` packet. `--format full` retains the existing /2 packet.
`--max-definitions` keeps its existing traversal meaning. `--max-bytes` defaults to 16384;
it bounds the compact packet, including its initial index page, not the selected closure.

`intent advanced context-read --graph GRAPH --packet PACKET --resource RESOURCE` fetches a page.
`--cursor TOKEN` continues that resource; `--max-bytes N` bounds each response. Resources:

- `index`: navigation descriptors for selected nodes (reference, kind, provenance,
  shortened label, explicit label-truncation flag and full-node JSON byte size).
- `scope`: the selected logical intent IDs.
- `edges`: exact selected contextual edges.
- `frontier`: exact unresolved-reference, unresolved-meaning or definition-budget entries.
- `node:<node ID>`: the exact selected node, delivered as JSON text. Concatenate chunks
  in order and JSON-decode when `next_cursor` is null. No implementation or source text is
  replaced by a model summary. Node IDs are content-addressed by the existing graph rules.

The index prioritizes focus definitions, then other definitions, with remaining nodes
ordered deterministically by kind and ID. Contextual membership is in `edges`; a definition
shared by multiple contexts is indexed once, and revisions retain distinct references.
Source-location nodes, bindings, observations, work and full receipts are all retrievable.
No file path embedded in a node is automatically opened or executed.

`intent advanced loop-prepare` defaults to compact context; `--context-format full` opts out.
`intent advanced loop-read --root ROOT --request REQUEST --resource RESOURCE` reads the
request's pinned cache after checking captured inputs. It uses the same cursor/budget
flags. Changed source, target artifacts or workspace metadata make the request stale;
prepare a fresh request before continuing retrieval. Preparation can populate derived
cache files; it does not edit authored sources, run target tests, or grant authority.
The Rust library exposes `workflow::prepare` and `retrieval::{compact, read}`. The
portable `context-read --graph` path still validates its supplied complete snapshot.

## Packet and page contract

A /3 packet contains schema, purpose, focus, graph fingerprint, basis ID, definition budget,
byte budget, a query ID, closure metadata, an initial index page, fixed authority and a
content ID. It embeds no graph, AST bodies, full work items or receipt bodies. Closure
metadata contains `complete`, `scope_count`, `node_count`, `edge_count`, `frontier_count`
and counts by frontier reason. The initial index page has `items`, `offset`, `total` and
`next_cursor`. Further pages use `intent-context-page/1`, pin the packet/query/graph and
resource, declare their budget and encoding, and include a content ID.

List pages return `items`; node pages return `text` with `encoding: json-text`. Offsets for
node chunks count Unicode characters in the canonical JSON text, so chunks do not split
characters. Node serialization is sorted-key compact JSON with literal Unicode. The wire
budget uses the service's pretty JSON representation (two-space indentation plus
one newline, encoded as UTF-8). Bounds apply to successful responses; errors are explicit.
Budgets must be integers from 2048 through 1048576 bytes. If even the packet header or one
list entry cannot fit, increase the budget or narrow the query. Node chunks adapt to the
actual encoded wire size. Nonterminal pages always advance their offset.

Cursors carry query, resource and next offset, plus an integrity digest, encoded as URL-safe
base64 JSON. They are opaque continuation tokens, not credentials or signatures. Replaying
the same cursor is read-only and deterministic; a different budget may change page length
while preserving the continuation position. Malformed, foreign, negative, boolean and
out-of-range positions are rejected. Portable `context-read --graph` validates the
supplied graph and packet and recomputes the selection. Cached loop reads validate
the pinned manifest and current inputs. Both restrict nodes to the selected set.

`context-check` accepts /2 and /3. Compact checks regenerate the expected packet against
the supplied graph, so a self-rehashed omission or authority change is rejected. Changed
graph/basis pins report staleness; a nonempty semantic frontier reports incomplete context.
Reads allow an incomplete but otherwise current query so callers can inspect its frontier.
An old graph file is a pinned snapshot, not evidence that the workspace is still current;
cached loop reads check their captured workspace inputs before serving a page.
Legacy requests without a cache descriptor rebuild the current graph.

`closure.complete` describes semantic traversal. `next_cursor` describes delivery. Neither
an index nor an exhausted page sequence proves that an agent read and understood the source.
The host must fetch relevant definitions, source locations, work and evidence before acting,
and reconcile tests against canonical Allium under TEST_REVIEW.md.

Portable external-graph retrieval validates and selects from its supplied graph on
each read. The local cached path below reuses an immutable thin index. Neither path
promises a graph server, provenance authentication, or independently precise
declaration dependencies beyond the official frontend's conservative import context.


## Immutable local cache

A compact loop request may include `cache:{id,manifest}` under its existing sealed
request envelope. `manifest` must equal `contexts/ID.json`; callers cannot choose
an arbitrary path. The cache root is `.intent/cache/` beneath the workspace.
Requests without that field retain their explicit reconstruction behavior.

A manifest is `intent-context-cache/1`. It retains the exact packet, `resources`
(index, scope, edges, frontier) and `nodes` keyed by selected node ID, plus captured
input pins. Each resource or node refers to `{digest,byte_length}`. The file
`contexts/ID.json` is immutable and its exact SHA-256 is ID. Bodies are immutable
exact canonical JSON bytes at `bodies/DIGEST.json`, validated against both digest
and length on retrieval. The manifest is a thin index; it does not embed AST or
node bodies. Shared identical content is stored once.

Current reading inputs include all captured Allium/project/catalog bytes, selected
target artifacts and configuration, advisory discovery fingerprint, official tool
identity, and the native method. Reads check those inputs without lowering Allium
or rebuilding/traversing the graph. Source and navigation currentness is deliberately
stricter than semantic approval. A cache is delivery evidence, never Git authority.
The existing conservative import closure, frontier and packet byte budget remain
unchanged. Finishing all pages still does not turn an unresolved closure into a
complete one.

A missing or corrupt manifest/body fails explicitly; prepare a fresh request if
its cache was discarded. A node outside the selected manifest is rejected, even
when its body exists elsewhere in the trusted local cache. Cursors remain bound
to packet, query and resource, and every actual serialized page includes its
newline in the byte budget. The service never opens a filesystem path embedded
inside a node. Local cache integrity is not identity authentication.
