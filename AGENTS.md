# Repository guidance

Follow the rebuilt Allium-core Intent v2 design. Before adding harness behavior, read
[the Allium-first design rule](design/ALLIUM_FIRST.md) and the
[workflow ownership contract](WORKFLOW_SPEC.md).

## Workspace Crates

- `crates/intent-jcs`: RFC 8785 JSON canonicalization and SHA-256 `Digest`
- `crates/intent-model`: Strongly typed v2 domain model, epistemic origins, and error codes
- `crates/intent-allium`: In-process Allium parser, cross-module analyzer, symbol DAG, and closure hashing
- `crates/intent-store`: `intent.toml` loader and `flock`-serialized `intent-records/` op-log store
- `crates/intent-runtime`: Three-boundary readiness gate, 6 test adapters, `.allium-loop/` ingestion, and Git CAS adoption
- `crates/intent-cli`: 12-command CLI (`intent`) and local graph explorer (`intent-explorer/1`)

Reuse existing crate capabilities and pinned Allium tools (`vendor/allium-tools`,
`vendor/allium/`) rather than duplicating semantic analysis or inventing parallel formats.
