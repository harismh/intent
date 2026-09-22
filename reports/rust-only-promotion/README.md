# Rust-only promotion

The supported harness entry points are `bin/intent` and the compiled Rust
executable. The active Python package, its compatibility launcher/reference
engine, and the old direct Python conformance runner have been retired.

The [user's guide](../../USER_GUIDE.md) covers setup, everyday commands, reviewed
test design, agent handoffs, local work execution, witness checkpoints and
explicit Git adoption. Its command table covers all 46 CLI commands. Twenty-three
introductory/example invocations were actually checked, including the isolated
native demo; the full conformance command was exercised separately.

## Implementation

- [Rust-only contract](../../specs/harness/rust-only-promotion.allium) defines the
  current boundary. The earlier migration contract remains historical.
- [Archive and manifest](../../archive/README.md) preserve 34 original paths with
  exact bytes and Unix modes: 19 Python modules, the retired direct runner,
  13 evolved guides and the prior trial bridge. The archive is outside the active
  import path. Source recovery belongs in a separate directory.
- [Portable retrieval bridge](../../trials/portable-retrieval/host_bridge.py)
  calls native `context --format full`, projects its wire fields and preserves
  complete/limited selection and failures. It performs no Python graph selection.
- Python remains available for bootstrap/test/process tooling and independent
  target implementations. There is no supported Python harness API or fallback.

No Rust source, build input or installed binary changed during promotion. The
installed native SHA-256 remains
`dfcaa8164e45923a6ff690ab4b8a7ddd2bf4db0827f4e2affe79286ab4f7addc`.

## Validation

The [reviewed current profile](propagate-v1/test-coverage-v1.json) runs the exact
196 prior case identities and bodies through native transport, plus nine new
promotion cases. It explicitly accounts for relocated historical bytes and five
previously approved document-evolution links; original frozen runners and
manifests were not weakened or rewritten.

| Evidence | Actual result |
| --- | --- |
| [Independent test-design review](propagate-v1/test-design-review-v1.json) and [freeze](propagate-v1/frozen-test-design-v1.json) | Approved before implementation. |
| [Focused pre-change run](red-v1/results.json) | 9 executed; 6 meaningful assertion failures, 3 already-covered launcher passes, 0 errors/skips. |
| [First full run](green-v1/results.json) | Failed: the sandbox denied `ps`, causing supervisor and fixture-cleanup failures. All 9 promotion cases passed. The failure remains retained. |
| [Unchanged full rerun with process access](green-v2/results.json) | 205/205 passed; 0 failures, errors, skips, missing or duplicate cases and no baseline drift. |
| [Independent alignment review](weed-v1/weed-result.json) | Clean. Official Allium check/analyse also passed with no diagnostics/findings. |
| [Independent witness](witness-v1/witness-result.json) | PASS; separate 205/205 rerun, no violations. |

[Root verification](root-verification-v1.json) independently matched the full
selected/started/passed identity sets and preserved all 790 older reports, the
previous loop records, all 54 native build inputs and the user's Git HEAD,
index and refs. The [retirement receipt](implementation-v1/retirement.json)
records the actual archive verification and removal. The
[guide validation record](guide-v1/user-guide-command-validation.json) distinguishes
executed examples from documented lifecycle templates.

The loop took two verification ticks: a retained environment failure, followed by
the unchanged suite passing with the necessary process permissions. Tests and
implementation were not edited to make that retry pass. Fourteen reconciled
contract obligations are covered, with no open blocking or parked questions.
Case counts are execution counts, not a claim of specification completeness or
formal proof. The Go/Rust trial targets and a live Codex session were not rerun
as part of this retirement.

## Reproduce

From the repository root, after setup, choose a fresh output filename:

```sh
python3 tests/run_rust_only_promotion.py \
  --binary .tools/intent/bin/intent --scope full \
  --output /tmp/intent-rust-only-conformance.json
```

The full suite needs an environment that permits inspecting and stopping its own
fixture processes. Use `--scope promotion` for the nine changed-boundary cases,
`--scope prior` for the 196 preserved cases, or `--list` for inventory only.
The Python runner orchestrates Rust; it cannot execute the archived engine.

The exact [ledger](pre-witness-ledger.json) and [trace](pre-witness-trace.jsonl)
read by the witness remain preserved. The current local ledger was marked
complete afterward; that final bookkeeping is recorded in
[completion metadata](completion-v1.json). No source or test changed.
