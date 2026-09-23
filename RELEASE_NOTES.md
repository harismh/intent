# Allium evidence-core rebuild

## Authoring CLI migration — 23 September 2026

`intent author` is the documented routine path. Lower-level workspace, graph,
host, evidence, work and Git commands are grouped under `intent advanced`.
Their former direct spellings remain quiet compatibility aliases with the same
arguments, output, exit codes and effects. They are deprecated for a future
breaking release; no command behavior or authority was moved in this step.

## In-progress Allium authoring checkpoint — 23 September 2026

Adds `intent author` setup, alternatives, choice, test preparation, independent
review, execution, status and exact-commit acceptance over the existing authority.
The user guide now leads with this Allium-first workflow.

Candidate01 passed 74 Rust tests and all 205 preserved regression cases. A live
agent exercised both invoice-rounding policies through independent review, real
failures, corrections and separate explicit acceptances. Historical failures,
choices and accepted revisions remain retained.

This checkpoint is incomplete: a newly frozen regression exposes status asking
for a rerun despite current passing support; final live status also asks to review
an unselected stale candidate. Corrections, final validation and the independent
witness remain outstanding. The new regression is intentionally committed red.
See the [checkpoint handoff](reports/authoring/checkpoint/README.md).

The release notes below describe the earlier completed rebuild, not a claim that
this authoring follow-up has converged.


These release notes describe the rebuild candidate on `rebuild/allium-core`.

The harness now records requirements, decisions, findings, reviews, and observed execution in a typed local evidence store. Allium remains the behavioral source. Ordinary review, workflow, work continuation, and Git acceptance consume the same current evidence and explicit holds.

## Everyday work

- `intent init` establishes the local record authority. `status`, `run`, `query`, and `complete` expose the common workflow; the explicit diagnostic and Git commands remain available.
- Findings retain their original counterexample through later green runs. Resolution needs a correcting change, current scoped evidence, and an implementation review. Changes to intent also need a recorded decision.
- Tasks complete according to purpose. A review can finish with an adverse verdict, elicitation with a decision or retained question, and an experiment with a failed observation. Delivery still requires the exact accepted Git result.
- Discovery and elicitation can start before target mappings exist. Entering implementation requires the current reviewed scope and target configuration.
- Identity relocation validates unchanged meaning and repairs explicit mappings. It does not infer equivalence from similar names.

## Evidence and review

- The core captures actual command arguments, working directory, selected executable, timeout, output, exit status, timing, and process observations. It distinguishes observed facts from submitted judgments.
- Native command adapters support exit status and verbose unittest results. Target manifest version 3 adds explicit adapter configuration, configurable timeouts, and native case mappings. Existing version 2 manifests retain their ten-second behavior and JSON protocol.
- Test-design approval, implementation evidence, reading context, and publication have distinct dependency requirements. A broad approval must be current in full before supplying narrower coverage.
- Initialized projects have one canonical review authority. Native records and the retained review interface cannot independently own competing heads for one logical judgment.
- An applicable adverse review or blocking decision in the owning authority also reaches isolated work continuation when recorded through the legacy interface. Applicability is checked against the worktree's own inputs; unrelated judgments and owning-checkout-only test edits do not become blanket holds.
- Implementation launch and continuation recheck the work definition's requirement revisions against both the owning authority and the actual workspace. A successor requirement requires a new reviewed work basis; historical completed work remains historical.
- Unknown process cessation continues to prevent unsafe reuse. The existing local host fences, isolated worktrees, explicit adoption, and Git compare-and-swap publication remain in force.

## Retrieval and specification ownership

Validated immutable contexts and shared content bodies support compact reads. Scoped queries explain findings, blockers, changes, and current evidence; old snapshots remain repeatable historical records.

The harness's service and rebuilt-core behavior now have explicit Allium owners. `intent authority --check` checks the navigation inventory and generated service Markdown. Markdown explains the interface; it is not a second editable behavioral source. Structural checks and annotations do not establish completeness or formal proof.

## Correctness fixes

- Python and JavaScript billing examples now preserve the Allium Money type's full String currency domain, including the empty string and Unicode, while still rejecting non-string currency values.
- Command launch uses the same executable selection as provenance and output protection, including relative `PATH` entries interpreted from the declared command directory.
- Correcting-commit evidence remains resolvable through a trusted Git snapshot's owning authority, while file and definition checks still inspect the selected candidate.
- Output destinations cannot overwrite the selected authority's source, configuration, evidence inputs, or executable through alternate stores or aliases.
- Preparatory requests can reach a checkpoint once their concrete target scope and current implementation gates are satisfied.

## Adopting the rebuild

Build with the existing native setup:

```sh
sh scripts/setup_native.sh
bin/intent authority --root . --check
```

The product and installer use Git and Rust/Cargo, with the pinned official Allium tools. Python and Node are optional application runtimes and contributor-test dependencies.

For an existing Allium project, opt into durable records explicitly:

```sh
bin/intent init --root /path/to/project --project project.json
bin/intent status --root /path/to/project
```

Commit `intent-records/` with the project. Its record and evidence files are immutable; change current state through explicit successors. `.intent/cache/` is disposable derived data.

Initialization imports an existing `review-governance.json` into canonical authority. Afterward, use `review-record` or the owning native record interface for updates. Editing or deleting the compatibility projection is rejected. Projects that have not initialized the core retain the legacy interface.

Refresh context packets and execution evidence after upgrading the tool. Re-review test designs when their actual dependencies change. A successfully recorded failed command returns a successful recording operation: inspect `record.data.outcome` to determine the command result.

See the [user guide](USER_GUIDE.md), [JSON interface](REBUILD.md), and [rebuild evidence report](reports/rebuild/README.md) for complete commands and retained validation.

## Validation

The final candidate passed all 53 independently authored Rust test groups and all 205 preserved regression cases. The regression runner verified unchanged original test and helper bytes, runtime inputs, selected executable, and Git authority state. Official Allium checking and analysis passed for all seven harness modules; the authority inventory and generated service documentation are current.

The final application challenge passed all six checkpoints with 93 recorded command invocations. It exercised a real currency defect and correction, an explicit policy decision, process interruption and resume, rejection after a requirement change, current review, and exact Git acceptance. Its 87.3-second recorded interval excludes final archive creation and cleanup. The host and judgments were scripted; this is a finite integration result, not a live-agent benchmark.

Independent test-design reviews, final source review, witness, raw outputs, prior failures, and the final disposable Git workspace are retained in the [rebuild evidence report](reports/rebuild/README.md).

## Limits

The supported runtime is Rust with one local host profile. There is no new scheduler, remote identity attestation, formal-proof backend, graph service, or automatic requirements-completeness claim. Cargo commands can be captured by exit status; native Cargo case/count parsing is deferred. The application challenge uses a deterministic host and scripted local judgments, so it does not demonstrate unattended live-model delivery or organizational outcomes.
