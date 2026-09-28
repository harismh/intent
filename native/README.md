# Rust harness

The native executable implements the same Allium graph, retrieval, target-test,
workflow and Git interfaces described by the root specifications. `bin/intent` and the
selected native executable are the sole supported harness entry points under the
[current runtime contract](../specs/harness/rust-only-promotion.allium). The earlier
native-default migration observations remain historical in `reports/rust-migration`.
`intent` is the routine Allium-first workflow; `intent advanced` groups
workspace/discovery, evidence/governance, Allium/context, agent-loop, Git-adoption
and local-work interfaces. The [user guide](../USER_GUIDE.md) starts from the
daily workflow, while this file covers the Rust runtime.

The parser dependency is the upstream `allium-parser` crate with the reviewed
[patch series](../patches/allium-tools/README.md). Its source
is captured at the revision in `../allium-tools.lock.json`; `build.rs` checks the
source inventory, patch checksums and exact upstream reconstruction. The same
patched Allium CLI supplies
check, analyse and plan reports. There is no separate Allium grammar here.

From the repository root:

```sh
sh scripts/setup_native.sh
bin/intent --version
bin/intent --help
bin/intent advanced --help
```

The setup script installs the harness and patched Allium CLI for the Rust host target,
without Python. Its only optional argument is `--offline`, for when the locked Cargo
dependencies are already cached. Allium setup uses the separate Rust bootstrap under
`tools/bootstrap`, which validates the captured source inventory. Use
`sh scripts/setup_allium.sh [--offline] [--source PATH]` to install only Allium.
`INTENT_ALLIUM` selects a CLI with matching patch and source provenance. `INTENT_NATIVE_BINARY`
selects the executable used by the launcher, and `INTENT_HOME` selects the harness
resource root. The selected root cannot change the compiled parser's provenance.

The `__rpc` command is a test transport for executing the frozen service tests
against Rust. Its fault-injection callbacks are active only when requested by that
transport. Normal commands perform the operations in Rust and invoke declared
target test programs through the documented process protocol.

The maintained integration suite uses Rust controllers and fixtures under
`native/tests/`. Run `cargo test --locked --manifest-path native/Cargo.toml` from
the repository root. Target examples retain their own language dependencies;
historical Python conformance sources remain available for comparison. There is
no active Python launcher, product API or fallback engine.
The [retirement archive](../archive/README.md) retains historical source for recovery.
Historical promotion records live in `reports/rust-only-promotion`. The earlier Python-to-Rust
migration changed verifier/parser provenance and required fresh evidence against reviewed
mappings. This runtime retirement preserves the native build inputs and installed binary;
it does not relabel historical evidence or require a gratuitous rebuild.

The main data path is `allium.rs` → `linked.rs` → `context_graph.rs`:
the official AST is preserved, definitions receive identities and closure hashes,
and the context graph attaches source and evidence. `traceability.rs` validates
obligation/case links and derives the shared support assessment consumed by
`authoring.rs` and `explorer.rs`. `core/` retains immutable records and bodies.
[The support handoff](../design/ALLIUM_SUPPORT.md) documents these boundaries;
[graph interfaces](../GRAPH_SPEC.md) document the derived representations.

The Go and Rust retrieval trials remain independent portability experiments under
`trials/portable-retrieval`. They are not dependencies of this executable.
