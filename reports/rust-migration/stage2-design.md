# Stage two: native graph, query, retrieval and read-only status

This is an implementation plan, not a change to the frozen specification or tests.
Implementation starts only after an observed 16-case stage-one pass and independent
approval of `stage2-selection.json`. The original 131-file baseline stays immutable.

## Owned modules and direct interfaces

Each owned module will expose `pub fn rpc(function: &str, args: &[Value], kwargs: &Value)
-> util::Result<Value>` using the already-frozen Python call signatures and defaults.
The ordinary direct functions below share the same implementations with RPC, so RPC
does not become a separate behavioral target.

| Module | Direct functions | Dependencies |
| --- | --- | --- |
| `verification.rs` | `requirements`, `subjects`, `load_manifest`, `coverage_fingerprint`, `validate_record`, `validate_evidence`, `load_evidence`, `frontend_fingerprint`, `verifier_hash`, `fresh` | Official lowered/linked data, filesystem artifact bytes, native utility hashes/callbacks |
| `service.rs` | `analyze`, `plan`, `write_json` | Read-only requirements/evidence validation/freshness; utility atomic writer |
| `context_graph.rs` | `node_id`, `Builder`, `build`, `validate_data`, `validate_contexts`, `validate`, `trace`, `context`, `check_context` | Linked authored-body/semantic hashes, read-only status, typed graph metadata validation |
| `query.rs` | `select`, `validate_slice`, full `context`, shared `check_context` | Complete graph validation and relation tables |
| `retrieval.rs` | `compact`, `read`, compact packet validation/check, canonical node text, bounded pages/cursors | Query selection, complete graph validation, strict JSON, canonical hashes, URL-safe base64 |

Graph/target/status/evidence values remain JSON objects and arrays. Validations return
their original value where the Python API does, or null/unit where it does not. Array
ordering and duplicate detection remain contract behavior. Malformed input uses the
existing `invalid_verification`, `invalid_context_graph`, `invalid_retrieval` and
`invalid_attempt` error families, without treating missing data as empty success.

`verification.verify` is deliberately not implemented in stage two. Calls to an
unimplemented stage-three operation remain explicit errors; no synthetic success, Python
fallback or interpretation of Allium expressions is permitted.

## Shared utility use

Use root-owned `util::{canonical, literal_json, pretty, digest, sha256, parse_json,
read_json, write_json, resolve, root_path, files, integer, positive_integer, hash_string,
text, strings, exact_keys, argument, path_arg, optional_path, optional_usize, callback}`.
`pretty(value).len()` is the exact successful response byte measure: ASCII escaping,
indent two and trailing newline. Node text uses `literal_json` instead, with literal
Unicode and sorted keys. String chunks and 160-character labels count Unicode scalar
characters, not UTF-8 bytes. Budgets and cursor offsets reject booleans and float tokens.

The compact cursor decoder must retain strict base64/JSON validation, the graph/query/
resource binding, integer position checks and deterministic replay. The paging algorithm
first tries the final page, then binary-searches a progressing prefix, measuring the
complete sealed envelope each time. A zero-item result is valid only for an exhausted
empty resource with a fitting envelope. Delivery exhaustion never clears semantic frontier.

Native verifier identity hashes native Rust sources, `Cargo.toml`, `Cargo.lock`, `build.rs`,
the pinned vendor receipt and current executable bytes. The existing verification callback
may override the value for the frozen fault-injection tests. Root approved including each
module's native `parser` record in `frontend_fingerprint`, alongside producer and existing
CLI fields. This is truthful material provenance; semantic hashes and wire schemas remain
unchanged, and prior Python evidence stays stale.

## Builder boundary for later workflow/Git integration

`Builder` retains public maps for content-addressed `nodes`, contextual `definitions` and
`resolutions`, plus an ordered set of `(from, to, relation, context)` edges. Public operations:

```rust
Builder::new() -> Builder
builder.node(kind: &str, data: Value) -> Result<String>
builder.edge(from: &str, to: &str, relation: &str, context: &str)
builder.concept(intent_id: &str) -> Result<String>
builder.definitions_for(linked: &Value, context: &str) -> Result<()>
builder.target(target_id: &str, fingerprint: &str) -> Result<String>
builder.evidence(document: Option<&Value>, context: &str) -> Result<()>
builder.finish(roots: Value) -> Result<Value>
```

The builder must remain usable by root-owned native workspace/workflow decorators.
They will add native nodes/edges before `finish` performs complete graph validation.
Accepted history construction consumes exact native registry state/revision values;
it must not infer registry authority from a supplied graph. Root and the module owner
will coordinate the native registry lookup/decorator calls when stage three begins.
Stage-two RPC `build` supports its ordinary graph/targets/evidence inputs; unsupported
registry/workspace/loop construction requests fail explicitly until those native providers
exist. They are never silently ignored. Read-only validation/querying of already-retained
accepted graph values is independently possible without a Git provider.

Full graph validation preserves all current endpoint kinds and contextual membership
checks. Pure attempt/basis metadata checks are part of graph integrity, not adoption.
They can be shared with the future registry implementation. Loop-run receipt validation
must ultimately call the native workflow validator; stage two must not certify a receipt
using a weakened placeholder validator. Existing retained graph fixtures selected here
have no loop-run nodes.

## Reviewed executable scope

`stage2-selection.json` names 15 existing cases: six remaining Allium cases with no Git
or runner dependency, two requirements/manifest cases, and seven compact retrieval cases.
Combined with stage one, the cumulative early gate contains 31 cases. All original test
bodies and helpers stay unchanged; the existing runner's `--test` option selects them.

The seven original `Graph` class methods call `bundle(run=True)` or Git adoption, so
they are not prematurely claimed as stage-two coverage. Remaining retrieval tests that
produce live receipts, run targets or create accepted history stay in stage three.

Optional additional read-only tests can consume the retained actual exports:

- `reports/demo-v0.7/05-graph.json`: observations, evidence, bindings and assessments.
- `reports/demo-v0.7/16-accepted-graph.json`: accepted revisions zero/one and adoption provenance.
- `reports/workspace/graph.json`: navigation and canonical-source attachments.

Those inputs are hash-listed in the proposed selection. A new fixture test needs its own
independent review before implementation; no such test or passing result is asserted by
this plan. The accepted fixture has one behavioral definition revision and does not
replace the full two-revision history test after the native Git path exists.

## Porting order and checks

1. Port requirements/manifest and read-only validation/freshness/status functions.
2. Port content-addressed builder and complete graph validators, then trace.
3. Port contextual closure selection and full packets without changing attachment expansion.
4. Port compact descriptors, packet validation, byte budgets, cursors and exact node chunks.
5. Connect root-owned native CLI/RPC dispatch and run the reviewed 15-case selection plus
   the frozen 16-case adapter gate. Retain each result as a selected, finite observation.

The stage gate does not authorize changing the default. Full original-plus-supplement
conformance, real weed/witness, resolved blocking questions and final host acceptance
remain required by the frozen migration contract.
