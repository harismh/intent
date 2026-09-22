# Python-free installation

Normal installation now uses Git, Rust/Cargo and POSIX tools:

```sh
sh scripts/setup_native.sh
```

This builds both the harness and the official pinned Allium CLI. Add `--offline`
when dependencies are cached. `sh scripts/setup_allium.sh` installs only Allium;
it also accepts `--source PATH` for a clean checkout at the locked revision.

The [Rust bootstrap](../../tools/bootstrap/src/main.rs) validates the vendored
source inventory, uses locked dependencies and the selected compiler's host
target, checks the built version, and writes a receipt for the actual installed
bytes. Source, build and version refusals preserve an existing Allium installation.
The previous Python installer is preserved in [an archive](../../archive/python-bootstrap.zip)
with a [byte/mode manifest](../../archive/python-bootstrap.manifest.json).

The [user guide](../../USER_GUIDE.md) separates installation and specification
inspection from contributor tests and optional billing verification. Its initial
inspection commands need neither Python nor Node.js. The existing Python-based
conformance suite and independent application targets remain supported tooling.

## Evidence

The [Allium installation contract](../../specs/harness/bootstrap.allium) supplements
the earlier runtime contract without changing native service meaning. An
[independent design review](test-design-v1.json) and [253-input freeze](freeze-v1.json)
preceded implementation. The frozen Rust tests were never changed to pass.

| Check | Observed result |
| --- | --- |
| [Preimplementation process tests](red-v1/command.json) | 0/10 passed against the explicit nonimplemented stub; all ten failed valid-install controls after successful compilation. |
| [First implementation](implementation-attempt-v1.json) | 9/10 passed; output canonicalized the caller's path. Corrected source, preserving test bytes. |
| [Rust installation tests](green-v1/command.json) | 10/10 passed, no ignored cases. |
| [Preserved native boundary tests](runtime-v2/results.json) | 9/9 passed through the unchanged runner and reviewed current profile. |
| [Initial alignment check](weed-v1/weed-result.json) | Found that `cargo run` overwrote the selected `CARGO`. The wrapper now builds and directly executes the helper. |
| [Real final setup](smoke-v3/result.json) | Fresh offline builds in a path containing spaces, from another working directory. Both setup wrappers ran with explicit Cargo/Rust compiler selection, five logged locked/offline builds targeting the observed host, and Python blocked. Native inspection and receipt checks passed. |
| [Final alignment check](weed-v2/weed-result.json) | Clean. |
| [Independent witness](witness-v1/witness-result.json) | PASS; reviewed execution and preservation checks passed. |

The [current contributor profile](profile-v1/conformance.json) retains all 205
case identities and bodies. Its [review](profile-v1/review.json) approves five
explicit guide-evolution edges while preserving prior manifests and assertions.
Use the unchanged runner's `--manifest` option as shown in the user guide.
This cleanup ran the focused nine-case scope, not a new full 205-case run. The
ten Rust installer cases are a separate gate.

[Preservation checks](preservation-v1.json) confirm the original 1,000 preserved
paths, all frozen inputs, earlier reports and loop records, native service
sources, installed harness binary, and real Git HEAD/index/refs are unchanged.
The disposable rebuilt binaries are new observed artifacts; no cross-path
binary reproducibility is claimed.

The loop converged over two verification ticks: passing focused tests plus a
wrapper divergence, followed by the corrected wrapper and clean alignment.
Earlier attempts remain retained. No blocking or parked questions remain.
Prose coverage and structural planner suggestions are reconciled explicitly in
[the coverage record](spec-v1/reconciliation.json); they are not a formal proof.

The exact [ledger](pre-witness-ledger.json) and [trace](pre-witness-trace.jsonl)
read by the witness remain retained. The local ledger was marked complete
afterward; [completion metadata](completion-v1.json) distinguishes that
bookkeeping from the witnessed inputs.
