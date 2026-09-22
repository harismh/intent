# Rust-only promotion test design

This is a prospective design, not an executed conformance claim. `design-validation.json`
records syntax, actual unittest discovery of 205 identities, and static input/lineage
checks. No test method, native harness operation or archive code ran during propagation.
Independent review must approve the exact `test-coverage-v1.json` before the runner
executes. Retirement and bridge implementation follow an observed semantic red.

```sh
python3 tests/run_rust_only_promotion.py --binary .tools/intent/bin/intent \
  --scope full --output /tmp/intent-rust-only-conformance.json
```

`--scope prior` runs the exact 196 existing cases; `--scope promotion` runs nine new
cases. Neither is full conformance. `--list` prints configured identities without
execution. The full gate rejects changed inputs, missing/extra/duplicate/unexecuted
identities, skips, failures and errors, or changes during execution to implementation
inputs, the binary, controlling review/profile, or the real repository's HEAD/refs/index.
Existing runners, test bodies, fixtures and `NativeFacade` remain unchanged.

The nine new cases exercise physical Python retirement, recovery from the production
archive, actual native entry from another directory with Python/build/download sentinels,
explicit missing-native failure, exact launcher transport, complete/limited native
context projection, native graph rejection, and unavailable-native rejection. The shell
transport probe supplies no harness answer. Bridge tests execute the real Python trial
bridge as a new process and audit its forwarding to the real Rust executable; their
expected projection uses separately obtained native full context and an independent
transport digest. Existing tests remain the authority for native selection semantics.

`archive-expectations.json` is the exact intended production manifest shape. Its 34
original paths cover 20 retired runtime/runner files, 13 historical guides and the old
bridge. The test-only `preservation-seed.zip` comes from the independently captured
pre-change snapshot and preserves bytes/modes. It is never imported or executed. It
allows prior input guards to run before retirement, but cannot satisfy the separate
assertion requiring `archive/python-harness-pre-rust-only.zip` and its manifest.

Historical matching uses original path plus expected digest. Only those explicit 34
paths can resolve through the seed. Five earlier documentation hashes follow only the
already reviewed old/new endpoints in the pinned governance/work manifests. Current
test bodies and helper hashes cannot use that fallback. Old manifests and raw historical
reports are not rewritten; preservation of the complete pre-change report inventory is
also checked separately by the parent phase/witness against its captured baseline.

`reconciliation.json` maps five generated planner obligations and nine prose obligations.
Process completion is an observation of stdout/stderr/exit, not a new wire object. The
empty caller type adds no authentication policy. Semantic documentation adequacy and
the absence of hidden Python service delegation remain bounded independent review
obligations; finite tests and hashes are not a general proof of either.
