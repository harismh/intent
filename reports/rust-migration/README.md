# Rust harness migration

The harness now has a complete Rust engine: official Allium parsing, graph and
compact retrieval, workspace discovery, target verification, retained loop evidence,
and Git review/adoption. The pinned official parser crate is consumed directly;
the official CLI continues to provide checking, analysis and test planning.

Rust is installed as the default in `/Users/hareisu/Developer/intent-prototype`.
Both `bin/intent` and `python3 -m intent` execute the reviewed native binary.
The installed engine passed all 102 frozen conformance cases and 14 public-interface
checks after relocation, following clean independent review and an engine witness.

## Reviewed evidence

| Gate | Actual observation | Record |
| --- | --- | --- |
| Python reference | 93 original cases passed | [Reference baseline](python-baseline.json) |
| Test design | Independent approval before native implementation; 131 files frozen | [Review](reviews/test-design-review-1.json), [freeze](reviews/frozen-baseline-1.json) |
| Official parser adapter | 16 selected cases passed before graph work | [Stage 1 gate](stage1-gate.json) |
| Graph and retrieval | 31 cumulative cases passed before workflow/Git work | [Stage 2 gate](stage2-gate.json) |
| Full engine after review fixes | 102/102 passed; zero failures, errors, skips or changed baseline files | [Current conformance](native-conformance.json) |
| Independent semantic review | Clean; eight implementation findings resolved | [Weed result](reviews/weed-result.json), [detailed review](reviews/native-weed-review.json) |
| Installer review | 13 shell and control-flow probes passed | [Installer addendum](reviews/installer-weed-addendum.json) |
| Independent engine witness | Actual rerun: 102/102 passed; eight deterministic checks passed | [Witness](reviews/engine-witness.json) |
| Manual default-switch gate | All ten authored guards satisfied; reviewed compatibility launcher activated | [Host gate](default-switch-gate.json), [launcher switch](launcher-switch.json) |
| Installed engine | 102/102 passed after relocation; zero failures, errors or skips | [Installed conformance](installed-conformance.json) |
| Installed entry points | 14/14 checks; default tool discovery, graph/retrieval, verification, explicit reference and missing-binary errors | [Installed checks](installed-smoke.json) |
| Native demonstration | 15/15 checks; 22 target checks; exported graphs, context and Git bundle validated | [Demo](demo-native-final/REPORT.md), [validation](demo-native-final/validation.json) |

[Installation](installation.json) applied a hash-checked allowlist and installed the exact
witnessed binary. [The final audit](post-installation.json) verifies the installed source,
frozen inputs and launchers. The 447 unrelated captured files, Git HEAD, all refs and index
remain unchanged. No commit, staging operation or accepted-ref update was performed.

The 102 cases retain all 93 original service cases unchanged and add nine reviewed
native integration cases. [The coverage manifest](test-coverage.json) maps 44 service
requirement IDs. [The transport contract](rpc-contract.md) explains how the original
tests execute the real Rust binary, including their existing fault-injection seams.
Production commands have no Python engine fallback.

The tested binary is identified by SHA-256
`d5902f7de0df602a709771d078eea81f1358f858571747f052f9bc4f8b5240bf`.
[The runtime freeze](runtime-freeze.json) also binds the native sources, dependencies,
parser receipt and packaging. Historical reports keep their original binary hashes.

## What independent review changed

The review found defects outside the original passing cases and retained failing
counterexamples before their fixes:

- Process deadlines now cover inherited pipes and stdin; temporary directories are private.
- Path resolution preserves missing-component parent traversal, follows long symlink chains,
  and rejects cycles explicitly.
- CLI outputs and workspace initialization cannot overwrite the runtime, pinned tools,
  or aliases of those files.
- Invalid UTF-8 from target runners or official tools is rejected before JSON parsing.
- A rehashed loop receipt cannot erase blockers implied by its own retained failed observations;
  unrelated failures outside the selected scope remain admissible.
- Literal backslashes in valid POSIX filenames remain literal.

The [supplemental review](reviews/supplemental-regression-review-2.json) and
[independent controls](reviews/native-extended-probes.json) retain those observations.
A supplemental filename probe initially expected exit zero for an upstream diagnostic.
Its [documented oracle correction](reviews/native-regression-probes-oracle-correction.json)
preserves the original probe and results. No frozen conformance assertion was weakened.

## Scope of the Allium loop evidence

[The migration specification](../../specs/harness/rust-migration.allium) governs the
host's staged acceptance decisions. It does not implement a migration controller.
[Propagation](propagate-result.json) therefore remains **74 total, 44 covered,
30 uncovered**: the 44 are mapped service requirement IDs; the 30 are manual migration
process occurrences, including a generic planner actor occurrence without an authored
actor restriction. These counts are a different unit from the 102 executable cases.

The final witness is scoped to the engine. The host separately records the staged
migration guards. This record does not claim a fully converged automated migration
loop, exhaustive behavior coverage, actor authentication or formal correctness.

The witness records historical red-before-green completeness as **inconclusive**.
The initial missing implementation produced setup errors, not red assertions. Native-only
reference discrimination, AST mutation and individual review counterexamples are retained,
but a complete pre-implementation red history for every new test is absent. The pinned
witness workflow labels this historical check best-effort. Its deterministic checks and
overall engine verdict pass; that does not repair the missing historical evidence.

## Use and reproduce

```sh
sh scripts/setup_native.sh
bin/intent --version
python3 -m intent --version
python3 tests/rust_conformance.py --binary .tools/intent/bin/intent --output /tmp/native-conformance.json
bin/intent demo --output /tmp/intent-native-demo
```

The setup script selects the Rust host target and accepts optional `--offline` when
dependencies are cached. `python3 -m intent` executes the same native binary as
`bin/intent`; a missing installation is an explicit error. The original Python CLI
remains at `python3 -m intent.reference_cli`. The Go/Rust retrieval experiments remain
independent comparison targets.

Allium behavior, reviewed mapping pins and Git authority keep their existing meanings.
The native parser and verifier fingerprints make old Python-era observations stale;
regenerate evidence and checkpoints against the reviewed mappings. See
[migration instructions](../../MIGRATION.md). The demonstration uses temporary Git
repositories and retains an inspectable bundle; it does not adopt policy in this repository.
