# Intent v2: Allium-Core Behavioral Verification Harness

```mermaid
flowchart LR
    init["intent init"] --> status["intent status"]
    status --> select["intent select / decision"]
    select --> tests["intent tests"]
    tests --> review["intent review"]
    review --> run["intent run"]
    run --> status
    status -->|"finding / revise"| tests
    status -->|"adoption_ready"| accept["intent accept"]
```

**Describe behavior in Allium. Bind independent implementations and tests to revision-pinned
closures. Independently review test adequacy, retain canonical observations, and explicitly
adopt a committed Git revision.**

Intent v2 is a clean-sheet Rust harness (`intent-jcs`, `intent-model`, `intent-allium`,
`intent-store`, `intent-runtime`, `intent-cli`) built directly around the pinned Allium
toolchain (`vendor/allium-tools` at Tools 3.6.1) and the pinned JUXT Allium workflow
(`vendor/allium/` at `4870af97e4d742c66158e82a44fabec00d7a120a`).

## Quick Start

```sh
cargo build --locked -p intent-cli
bin/intent --help
bin/intent init --root /path/to/project --namespace my-domain
bin/intent status --root /path/to/project
```

An omitted `--root` discovers the nearest ancestor containing `intent.toml` or
`intent-records/HEAD`, falling back to the current directory. Pass `--json` on any
command for canonical RFC 8785 JSON (`intent-jcs`) on stdout.

The first build needs access to the Cargo registry for dependencies outside the
vendored Allium toolchain. Once Cargo has cached them, add `--offline` to build
without network access.

## Core Architecture

- **Single declarative config (`intent.toml`)**: declares `namespace`, Allium entry `specs`,
  durable `aliases` (`path.allium#Kind:Name -> SubjectId`), workspace `policy`, and
  executable `targets` (`cargo_test`, `junit_xml`, `vitest_json`, `unittest`,
  `intent_json`, `exit_status`).
- **In-process Allium engine (`intent-allium`)**: parses `.allium` modules in-process,
  resolves local `use` imports inside workspace root, builds the directional symbol &
  reverse-contribution DAG, derives `test_plan` obligations, and computes span-stripped
  `own_hash` and transitive `closure_hash` digests.
- **Atomic RFC 8785 JCS store (`intent-records/`)**: `flock`-serialized operation log
  (`HEAD`, `ops/`, `records/`, `blobs/`) separating `Authored`, `Derived`, `Observed`,
  and `Decided` epistemic origins.
- **Three-boundary freshness (`intent-runtime`)**:
  1. **Discovery**: selected behavioral declarations, zero errors/open questions/open decisions in `active_closure`.
  2. **Implementation**: proposed obligation-to-case baseline + independent `TestReview` pinned to `closure_hash`, test/helper file digests, and runner config (implementation edits do **not** stale test review!).
  3. **Adoption**: current `TestObservation` pinned to implementation/test/helper/spec/runner digests, zero open blocking findings, optional `.allium-loop/` `LoopReceipt`, and non-mutating Git tree materialization onto `refs/heads/intent-accepted`.
- **Local graph explorer (`intent explore`)**: zero-dependency local HTTP server (`intent-explorer/1`) with CSRF-protected `/open` file navigation.

## 12-Command CLI

| Command | Role |
| --- | --- |
| `intent init` | Initialize `intent.toml`, `intent-records/`, and optional target config |
| `intent status` | Assess three-boundary readiness, coverage, blockers, and `--history` |
| `intent select` | Select a behavioral declaration or register/choose competing candidates |
| `intent decision` | Record or update design/policy decisions (enforcing `--human-required`) |
| `intent tests` | Pin a `TestBaseline` mapping obligations (`--covers` / `--reconciliation`) to cases |
| `intent review` | `--inspect` source/tests/mappings or record independent `TestReview` |
| `intent run` | Execute configured targets in bounded process groups and record `TestObservation` |
| `intent finding` | `open`, `defer`, `resolve`, `supersede`, or `reopen` counterexample findings |
| `intent claim` | Run external verification checkers (`intent-claim-result/1`) into `VerificationClaim` |
| `intent ingest` | Verify `allium-workflow.lock.json` and ingest `.allium-loop/<slug>.*` into `LoopReceipt` |
| `intent accept` | Materialize committed Git tree in isolation and CAS-publish `AcceptedBasis` |
| `intent explore` | Serve the local specification graph explorer |

## Example & Verification

[The billing example](examples/billing/README.md) (`examples/billing/intent.toml`) binds
Allium invoice, money, exact-total, and telemetry specs to independent Python and
JavaScript implementations via the `intent_json` adapter.

```sh
cargo test --workspace --locked
bin/intent status --root examples/billing
```

See [USER_GUIDE.md](USER_GUIDE.md), [WORKFLOW_SPEC.md](WORKFLOW_SPEC.md),
[design/ALLIUM_FIRST.md](design/ALLIUM_FIRST.md),
[design/VERIFICATION_EVIDENCE.md](design/VERIFICATION_EVIDENCE.md), and
[integrations/agent-hooks/README.md](integrations/agent-hooks/README.md).

The `v0.8-prototype` Git tag preserves the legacy harness, reports, and trials.
