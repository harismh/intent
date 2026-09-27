# Generated graph and retrieval interfaces

Graph interface profile 0.7 within the Rust harness 0.8. This document supplements
[SPEC.md](SPEC.md); it is not a behavioral DSL.

## 1. Layered representations

| Schema | Use |
| --- | --- |
| `intent-module/1` | Validated Allium adapter export: snapshot, definitions, references, diagnostics, producer |
| `intent-graph/1` | Linked candidate with own/closure hashes, resolved meanings, and dependency edges |
| `intent-context-graph/2` | Candidate, accepted history, target bindings, obligations, support, relationships and work |
| `intent-support-assessment/1` | Revision-pinned per-obligation/target mapping, review and observation state |
| `intent-context-slice/1` | Purpose-specific subset with provenance and explicit traversal frontier |
| `intent-agent-context/2` | Read-only work packet pinned to a graph export and accepted basis |
| `intent-agent-context/3` | Compact index and references with separate closure/delivery state |
| `intent-context-page/1` | Bounded list page or exact node JSON-text chunk |
| `intent-context-check/1` | Packet integrity and freshness result against a current graph |

The module validator accepts Allium adapter production with `allium-ast-3.6.1/1` behavioral
bodies and `intent-catalog/1` organizational bodies. There is no generic executable expression
profile. The generated representation is never a second source to author behavior in.

## 2. Node and edge identity

The context graph has exactly `schema`, `roots`, `nodes`, `edges`, and `fingerprint`.
Node IDs combine kind with a canonical content hash. Logical `concept` nodes keep stable
intent IDs; content-addressed `definition` nodes can coexist for different revisions of
that intent. `source` nodes preserve source locations separately from semantic identity.

`candidate` and `accepted_basis` nodes establish contexts. Edges include `from`, `to`,
`relation`, and `context`. A definition can occur in multiple contexts. A `resolution`
connects a definition to the exact definition closure used in one context.

Core relationships include:

| Relationship | Meaning |
| --- | --- |
| `version-of`, `authored-at` | Definition identity and source provenance |
| `contains`, `resolves`, `of-definition`, `closure-member` | Context-specific definitions and closure |
| `depends-on` | Conservative Allium module/import context |
| `refines`, `specifies`, `motivated-by`, `alternative` | Organizational interpretation and alternatives |
| `implements`, `on-target` | Declared implementation binding or target-specific assessment |
| `has-observation`, `about-intent`, `matches-resolution` | Observed target test and its subject/closure |
| `selects`, `authorized-by`, `supersedes` | Accepted selection, decision, and revision history |
| `based-on`, `proposes`, `reviews` | Attempt, accepted basis, and read-only review |

Endpoint types are validated. A `matches-resolution` edge requires the same Allium subject
and closure as the observation; it does not alone assert freshness of target/tool artifacts.
Assessments check all evidence pins before reporting `passing-tests`.

## 3. Evidence and provenance

Authored nodes include definitions, sources, bindings, and attempts. Derived nodes include
concepts, resolutions, targets, assessments, choices, and work. Evidence runs and observations
are observed; accepted bases and adoption decisions are decided.

Observations carry `subject_id` and `check_id` from `intent-evidence/2`. A test can attest only
to its mapped Allium subject, coverage, and reviewed closure. The service does not create
scenario definitions in a separate language. Observations are retained even when stale;
old passing results do not match a changed closure.

`graph-check` verifies schemas, content hashes, endpoint types, context membership, resolution
closures, and attached observation consistency. An attacker can recompute an unsigned export;
these checks establish internal integrity, not provenance authentication. Adoption rebuilds
the candidate from Git and checks the live accepted basis.

## 4. Retrieval and termination

Traversal visits `(context, definition)` pairs once. This terminates even with import or
organizational cycles. The current Allium adapter conservatively links the whole connected
module/import component. A large component can produce a large slice despite finite traversal.

| Purpose | Additional behavior |
| --- | --- |
| `design` | Includes alternative refinements |
| `implementation` | Follows selected alternatives and dependency context |
| `policy` | Includes alternatives and decision context |
| `impact` | Also follows reverse semantic dependencies |
| `history` | Includes older accepted contexts |

Queries attach relevant sources, bindings, observations, assessments, and work without using
those attachments to expand into unrelated behavioral modules. Candidate and current accepted
contexts are considered; history adds older accepted revisions.

`--max-definitions N` limits visited definition/context pairs. A truncated traversal exposes
`definition-budget` entries in `frontier`; unresolved references expose their own frontier.
The packet's `coverage` reports completeness. No bounded packet claims an omitted dependency
chain was completely followed.

## 5. Packet freshness and authority

The packet pins its purpose, focus, scope, graph fingerprint, basis ID, definition budget,
derived work, embedded slice, and content ID. Authority is fixed:

```json
{"adopt": false, "merge": false, "deploy": false, "external_actions": false}
```

`context-check` validates the packet and compares it to the current graph, then recomputes
the expected slice. Changed graph or basis makes it stale. This is conservative: unrelated
source-provenance changes can stale an exported packet even when a subject's tests stay current.
A valid packet is read-only preflight context; it cannot authorize an adoption.

The CLI defaults to the compact /3 packet. Its index points to every node in the same
purpose-specific slice; bodies, edges, scope and frontier are read on demand. A complete
closure can have an unfinished index page. A finished page sequence cannot clear an
unresolved frontier. Both packet versions share graph/basis freshness and authority rules.
See [compact retrieval](RETRIEVAL_SPEC.md) for budgets, cursors, exact payload retrieval
and the explicit `--format full` compatibility mode.

The context commands create packets without launching agents. This graph boundary requires
no server or durable event store. The current implementation is in `native/src/context_graph.rs`,
`native/src/query.rs` and `native/src/retrieval.rs`; current regression checks live in
`native/tests/`. The original Python checks remain in `tests/` as historical
migration sources.


## 6. Workspace and loop attachments (0.7)

`workspace` is a derived navigation container; `workspace_file` records authored guides,
decisions and canonical Allium file bytes. `has-workspace` and `contains-file` establish the
navigation envelope. `documents` and `explains` attach files to definitions without entering
semantic closure. Context retrieval retains the relevant file envelopes.

`loop_run` is an observed receipt plus freshness (`current`, `stale`, `accepted-snapshot`).
`has-loop` associates it with a candidate or accepted context; `about-intent` preserves logical
subjects and `observes-definition` links only matching definition hashes. A stale receipt can
remain available without attesting to revised meaning. These node kinds extend profile 0.7's
`intent-context-graph/2`; older consumers that do not support them must reject them explicitly.

See [workspace discovery](WORKSPACE_SPEC.md) and [workflow provenance](WORKFLOW_SPEC.md).

## 7. Local visual explorer

`intent explore` projects the current candidate `intent-context-graph/2` into
an interactive, read-only view. It follows existing semantic edges, source
anchors, `implements` bindings and assessments. Version 4 target manifests
may add explicit `artifact_links` for code and check locations; these
are retained in binding nodes and projected as direct navigation links. Older
manifests still expose shared target artifacts without per-check provenance.
The browser may request that a source or declared target
file open in the user's default app. A loopback-only server validates the
session, origin and workspace-relative path before that request. The explorer
does not run tests, modify the graph or grant adoption authority. See the
[usage guide](docs/GRAPH_EXPLORER.md).

## 8. Allium support references

Current candidate graphs include `obligation` nodes from Allium requirements and
`support_mapping` nodes from explicit target mappings. `requires-check`,
`supports-obligation` and `mapped-on-target` connect the source, obligation and
native case. These links are proposals, not approval or execution evidence.

Workspace graphs with native records additionally retain the shared
`support_assessment` snapshot, connected by `retains-support`. Its exact store,
graph and target pins make status and explorer findings comparable.
`intent_relationship` nodes retain record-backed rationale, behavior/outcome
references and assumptions through `relates-behavior`, `toward-outcome` and
`under-assumption`. `explained-by` connects the assessment to those retained
relationships. Support is derived from native records and current inputs; neither
an edge nor a clickable code/test path asserts semantic adequacy. Adoption remains
a separate historical decision. See [the support handoff](design/ALLIUM_SUPPORT.md).
