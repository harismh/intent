# Prefer Allium Before Extending the Harness

This is the core design rule for Intent v2. Allium is the behavioral authority and owns its
semantic loop. The Rust harness connects that loop to a workspace graph, multiple
implementation targets, RFC 8785 JCS evidence, and explicit Git adoption.

## Decide Where a Proposed Feature Belongs

Before adding a command, record payload, adapter, or gate:

1. Check the pinned Allium parser/analyzer (`vendor/allium-tools`, exposed via `intent-allium`)
   and pinned Allium workflow (`vendor/allium/`).
2. If Allium already produces the semantic judgment or obligation, consume it in `intent-allium`
   or ingest its `.allium-loop/` artifact in `intent-runtime::ingest` without reinterpreting
   Allium business logic in a second language.
3. Add harness behavior only for harness responsibilities:
   - Cross-module / cross-target `SubjectId` identity and `intent.toml` aliases
   - Directional symbol/reverse-contribution closure hashing (`own_hash`, `closure_hash`)
   - Content-addressed atomic storage (`intent-records/`) with verified `EpistemicOrigin`
   - Three-boundary freshness (`Discovery`, `Implementation`, `Adoption`)
   - Bounded runner execution, pluggable `VerificationClaim` capture, and Git CAS adoption

## Keep Tests Portable Without Centralizing Their Implementation

One Allium declaration can govern multiple targets (`python`, `javascript`, Rust, etc.).
Each target runs its own native suite via one of the 6 adapters (`cargo_test`, `junit_xml`,
`vitest_json`, `unittest`, `intent_json`, `exit_status`).

Independent `intent review` evaluates the authored `.allium` declaration alongside the
actual test/helper files and obligation mappings (`ObligationMapping`). Editing
implementation code never invalidates a test review; changing spec closures, test files,
helper files, or runner config stales the review and observation together.

## Preserve Epistemic Separation

Never collapse `Authored`, `Derived`, `Observed`, and `Decided` records into a single
mutating flag, and never credit external verification claims (`VerificationClaim`) or
loop receipts (`LoopReceipt`) as a substitute for explicit selection, independent test
review, or explicit `intent accept` Git adoption.

See [WORKFLOW_SPEC.md](../WORKFLOW_SPEC.md) and
[VERIFICATION_EVIDENCE.md](VERIFICATION_EVIDENCE.md).
