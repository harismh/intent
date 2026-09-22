# Compact context retrieval

This supplements GRAPH_SPEC.md. Allium remains the behavioral source. Compact retrieval
changes delivery, not traversal, dependency closure, source interpretation or evidence.

## Interface

`intent context --graph GRAPH --focus ID [--purpose PURPOSE]` defaults to a compact
`intent-agent-context/3` packet. `--format full` retains the existing /2 packet.
`--max-definitions` keeps its existing traversal meaning. `--max-bytes` defaults to 16384;
it bounds the compact packet, including its initial index page, not the selected closure.

`intent context-read --graph GRAPH --packet PACKET --resource RESOURCE` fetches a page.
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

`intent loop-prepare` defaults to compact context; `--context-format full` opts out.
`intent loop-read --root ROOT --request REQUEST --resource RESOURCE` reconstructs the
workspace graph with the request's exact target selection before reading. It uses the same
cursor/budget flags. Changed source, target artifacts or workspace metadata make the request
stale; prepare a fresh request before continuing retrieval. Preparation remains read-only.
Python callers retain the existing full `workflow.prepare` default and can select
`context_format='compact'`; `intent.retrieval.compact` and `read` are the compact API.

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
budget uses the service's pretty JSON representation (`json.dumps(value, indent=2)` plus
one newline, encoded as UTF-8). Bounds apply to successful responses; errors are explicit.
Budgets must be integers from 2048 through 1048576 bytes. If even the packet header or one
list entry cannot fit, increase the budget or narrow the query. Node chunks adapt to the
actual encoded wire size. Nonterminal pages always advance their offset.

Cursors carry query, resource and next offset, plus an integrity digest, encoded as URL-safe
base64 JSON. They are opaque continuation tokens, not credentials or signatures. Replaying
the same cursor is read-only and deterministic; a different budget may change page length
while preserving the continuation position. Malformed, foreign, negative, boolean and
out-of-range positions are rejected. Every read validates the graph and packet, recomputes
the selected query, and restricts node retrieval to its selected node set.

`context-check` accepts /2 and /3. Compact checks regenerate the expected packet against
the supplied graph, so a self-rehashed omission or authority change is rejected. Changed
graph/basis pins report staleness; a nonempty semantic frontier reports incomplete context.
Reads allow an incomplete but otherwise current query so callers can inspect its frontier.
An old graph file is a pinned snapshot, not evidence that the workspace is still current;
live loop reads rebuild the current graph.

`closure.complete` describes semantic traversal. `next_cursor` describes delivery. Neither
an index nor an exhausted page sequence proves that an agent read and understood the source.
The host must fetch relevant definitions, source locations, work and evidence before acting,
and reconcile tests against canonical Allium under TEST_REVIEW.md.

This MVP bounds bytes sent to agents. It still validates and selects from an in-memory graph
on each read; it does not promise bounded backend memory, a persistent index, a server,
provenance authentication or independent-declaration dependency precision.
