# Workflow Ownership Contract (Intent v2)

## Ownership Boundary

Allium owns behavioral semantics and the semantic loop (elicitation, distillation,
tending, propagation, drift checking/`weed`, routing, and independent `witness`).
The Rust harness (`intent-jcs`, `intent-model`, `intent-allium`, `intent-store`,
`intent-runtime`, `intent-cli`) owns:

- Declarative workspace configuration (`intent.toml`, `intent-config/2`)
- In-process Allium AST parsing, safe local `use` resolution, directional symbol DAG,
  obligation planning, and comment-insensitive closure digests (`own_hash`, `closure_hash`)
- Atomic RFC 8785 JCS evidence storage (`intent-records/`, `intent-op/2`, `intent-record/2`)
- Pure three-boundary freshness & readiness gating (`Discovery`, `Implementation`, `Adoption`)
- Bounded process-group execution with 6 native test adapters and input-file immutability checks
- Pluggable external verification claim capture (`VerificationClaimData`, `intent-claim-result/1`)
- Verified `.allium-loop/` artifact ingestion against `allium-workflow.lock.json`
- Non-mutating Git tree materialization and compare-and-swap adoption onto `refs/heads/intent-accepted`

## Pinned Upstream Artifacts

- **Allium parser & test_plan**: `vendor/allium-tools` (Tools `3.6.1`, revision
  `190ea5ce960785ba9a7caff58b673ce234ed41ca`), verified at compile time by
  `crates/intent-allium/build.rs` against `allium-tools.lock.json` and `patches/`.
- **Allium workflow skills & schemas**: `vendor/allium/` (revision
  `4870af97e4d742c66158e82a44fabec00d7a120a`), verified at ingestion time by
  `intent_runtime::ingest::verify_workflow_lock` against `allium-workflow.lock.json`.

## Epistemic Separation

Every record in `intent-records/` carries a verified `EpistemicOrigin` enforced by
`RecordEnvelope::verify` and `Store::publish_batch`:

| Origin | Record Payloads |
| --- | --- |
| `authored` | `TestBaseline`, unselected `Selection` |
| `decided` | Selected `Selection`, `Decision`, `TestReview`, `ImplementationReview`, `Finding` |
| `observed` | `TestObservation`, `VerificationClaim`, `LoopReceipt` |

## Three-Boundary Freshness & Readiness

1. **Discovery**: All selected behaviors exist and are behavioral; zero `SpecDiagnostic`
   errors, `OpenQuestion`s, or blocking `OpenDecision`s inside `active_closure`.
   Unselected alternatives outside `active_closure` never block readiness.
2. **Implementation**: Every `(subject, obligation, target)` row has a current
   `TestBaseline` (`SupportState::Proposed`) and, when `policy.require_review` is true,
   an independent `TestReview` (`ReviewState::Approved` with `reviewer.id != author.id`)
   whose closure, test, helper, and runner digests still match disk.
   Implementation-file edits never stale `TestReview`.
3. **Adoption**: Every row has a current passing `TestObservation` (`ObservationState::Passed`
   with `coverage_verified == true` and non-`ExitStatus` adapter) whose `InputPin`s match
   current closures, test/helper/implementation files, and runner config; zero open/deferred
   blocking `Finding`s; if `policy.require_witness` is true, a current `WitnessPass`
   `LoopReceipt` covering all evaluated subjects, applicable targets, and the exact passing
   `TestObservation` revisions used by the gate.

## `.allium-loop/` Ingestion Contract

Agent hosts execute the pinned Allium loop in the workspace and write:
- `.allium-loop/<slug>.json` (ledger)
- `.allium-loop/<slug>.witness.json` (witness verdict and checks)
- `.allium-loop/<slug>.trace.jsonl` (optional per-tick trace)

`intent ingest` (or `integrations/agent-hooks/post-allium-loop.sh`) verifies the
vendored workflow lock, requires all 6 substantive checks (`tests-pass`,
`no-test-weakened`, `coverage`, `weed-verdict`, `open-questions`, `convergence`),
rejects contradictions between witness, ledger, generated test hashes, trace, and
Allium open questions, stores raw blobs in `intent-records/blobs/`, and publishes
`LoopReceiptData` (`id = "loop:<slug>"`).

For adoption under `require_witness`, the witness checks the observation records
and their pinned inputs against the candidate. In the witness artifact's
`tests-pass` check, add one line `intent-observation: <revision>` to
`ground_truth` for each verified observation, using the SHA-256
`runs[].observation.revision` emitted by `intent run --json`. Ingestion keeps
the witness's own references. An unbound receipt remains readable as an
Allium verdict. A new observation revision requires a new witness attestation.

## Git Adoption Contract

`intent accept` resolves the requested commit (default `HEAD`), materializes its exact
Git tree into an isolated `TempDir` (rejecting symlinks and submodules), runs
`analyze_workspace` + `assess_workspace` strictly inside that materialized tree, and
only if `adoption_ready == true` atomically publishes `AcceptedBasis` (`intent-accepted/2`)
onto `config.policy.accepted_ref` via Git plumbing `update-ref` CAS without touching the
working tree, `.git/index`, or `HEAD`.
