# Go compact retrieval implementation

Completed the native NDJSON prepare/read/check engine in one source file and committed only that file on trial-go. All 20 frozen contract groups pass; source review has no unresolved divergence. This handoff makes no witness or convergence claim.

- Frozen source/test baseline: 2b694ababe4f01615f1d19b515153b2fdec86e96.
- Candidate commit: 0820e9727c145d0fdfb1b24dc6cccdf87f5f18ec.
- Implementation: /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/worktrees/go/implementations/go/main.go.
- Implementation SHA-256: 1326cdde6a54864d1b272ece4fdf94a195ce58390f45b57734f1e867f189e846.
- Executable: /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/worktrees/go/.build/go/retrieval.
- Executable SHA-256: 221675dd3daa397f3b90d0efd1400cecd517d6b565c724db07639e5d2bfa4fd7.
- Changed committed paths: implementations/go/main.go only.
- All 27 reviewed file hashes are unchanged: frozen-before.json and frozen-after.json.

The implementation is native Go standard library only. A custom strict JSON parser rejects duplicate keys, invalid UTF-8, unpaired surrogates, floats/exponents, unsafe integers and depth beyond 64. Explicit literal, ASCII and pretty encoders preserve the specified scalar ordering, escapes, hashes and byte accounting. Packet regeneration prevents resealed same-pin tampering. Paging tests the full terminal resource independently, then finds the longest progressing prefix; node offsets are Unicode scalars.

The host remains responsible for parsing Allium, validating full graphs, selecting closures and supplying a freshly reconstructed selection. The native program does not read paths in nodes, start another process, authenticate the host, grant authority, or implement the full Python harness. No Python retrieval body or Rust implementation was inspected.

## Retained observations

| Observation | Result | Evidence |
| --- | --- | --- |
| Actual baseline stub | 20 groups failed; exit 1 | red.json, red.stderr, red.stdout retained from parent |
| First implementation build | exit 0 | build-01.json / .stdout / .stderr |
| Frozen contract suite | 20 groups passed, 0 failures, 0 errors; 0.458 s suite time | green-01.json / .stdout / .stderr |
| Go static analysis | go vet ./... exit 0 | vet-01.json / .stdout / .stderr |
| Allium syntax/structure | check exit 0, no diagnostics/findings | observed check invocation against unchanged specs/retrieval/delivery.allium |
| Allium process analysis | analyse exit 0, no diagnostics/findings | allium-analyse-01.json / .stdout / .stderr |
| Weed source review | clean; 10 contract invariants and 1 surface guarantee reviewed | source-review.md, weed-result.json |
| Frozen input verification | 27 / 27 SHA-256 values unchanged | frozen-after.json |

The 20 values are black-box test groups, not planner obligation or assertion counts. The existing 13 official planner obligations and 11 manually reconciled annotations remain as documented in the frozen coverage/reconciliation files; those files were not regenerated or weakened.

## Reproduction

In /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/worktrees/go:

```sh
. /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/toolchains/go/go-env.sh
GO=/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/toolchains/go/go1.27.1.darwin-arm64/go/bin/go PYTHONDONTWRITEBYTECODE=1 python3 build.py go
RETRIEVAL_COMMAND='["/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/worktrees/go/.build/go/retrieval"]' PYTHONDONTWRITEBYTECODE=1 python3 tests/contract_suite.py
```

Toolchain: Go 1.27.1 darwin/arm64. The official archive and binary hashes are recorded in toolchains/go/REPORT.md. build-01.json captures exact argv, working directory and relevant environment. The optional Go telemetry setting limitation from setup remains documented there; it did not prevent build/test/vet.

No ledger, trace, checkpoint, witness, frozen helper or dependency manifest was modified. The root-owned untracked .allium-loop directory was left intact. Candidate implementation is ready for independent review and the later bounded spec-change drill.
