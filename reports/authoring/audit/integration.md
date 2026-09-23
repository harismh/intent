# Authoring-path integration audit

Read-only source audit supporting the Allium authoring trial, 2026-09-23.
The audit changes no runtime, tests, target configuration or authority records.
Its only output is this report. Proposed interface details remain for the tend
and independent test-design phases to settle.

## Smallest useful connection

Add an engineer-facing adapter over the existing authorities. It should resolve
source names, maintain mechanical records, and render domain meaning before
identifiers. It should not introduce another scheduler, behavioral catalog,
review authority or adoption store.

| Need | Existing seam | Integration constraint |
| --- | --- | --- |
| Discover and initialize | `native/src/workspace.rs:131` (`discover`), `:373` (`load`); `native/src/core/mod.rs:25` (`execute`) | Discovery already preserves explicit roots and project/manifest choices. Saving an unambiguous draft closes a real gap; ambiguous choices need an ordinary action. Do not expand an existing project's scope silently. |
| Preserve identity | `native/src/core/identity.rs:69` (`execute`) | Existing relocation validates independently retained prior meaning, a unique official destination and equal definition hash, then atomically publishes the mapping and record. Similar names are not identity evidence. Capture a prior snapshot before source moves. |
| Retain intent and choice | `native/src/core/record.rs:35`, `native/src/core/types.rs:111` | Use canonical requirement/decision records. Keep selection as an explicit decision separate from acceptance. Requirement subjects must cover selected obligations; a goal alone does not cover a candidate's behavior. |
| Relate alternatives | `native/src/catalog.rs:52`, `native/src/registry.rs:56` | Preserve authored catalog meanings and IDs. Review source/rationale for proposed relationships. Registry selection currently requires one refinement for every catalog goal, not just the focused goal. |
| Review actual tests | `native/src/review.rs:739`, `:820`, `:911`; `native/src/core/record.rs:113` | Capture source closure, requirements, decisions, target mappings, actual tests/helpers, runner and reconciliation. Require a distinct asserted reviewer and concrete evidence for expectations, coverage, observation and judgment. |
| Explain stale support | `native/src/core/gate.rs:48`, `native/src/review.rs:844` | Reuse producer dependency comparisons. Render changed source/tests/choice/runner and the next scoped review action; preserve historical observations and decisions. |
| Prepare/execute work | `native/src/workflow.rs:674`, `native/src/work_execution.rs:768`, `native/src/codex_host.rs` | Reuse existing phases, compact context, implementation gates, immutable work basis, process fences and recovery. A successful host exit is an observation. |
| Accept a result | `native/src/git_registry.rs:602`, `:704`, `:731` | Prepare/review a policy attempt when interpretation changes. Adoption stays an explicit operation with exact committed candidate, evidence, actor/reason and accepted-ref compare-and-swap. |

## Interface hazards to cover before implementation

- **Displayed review versus approved review.** Approval must name the exact basis
  previously displayed. Automatically capturing a newer baseline and approving
  unseen assertions would defeat review. Opaque bookkeeping may be hidden from
  the engineer, but freshness and identity must remain enforced. Broad approvals
  are checked against their full original producer inputs before scoped use.
- **Choice revision and candidate meaning.** Change the same canonical decision
  head when switching candidates, so baseline decision dependencies become stale.
  A goal-scoped decision automatically pins only its goal. Explicitly retain the
  selected candidate's closure as a definition input. Using extra `own:` inputs
  as a shortcut changes native projected scope and can make the record fail the
  existing exact-scope freshness check (`review.rs:525`, `:1098`).
- **Existing authority ownership.** Imported logical judgments must continue
  through `review::append`; `native_id_available` deliberately forbids replacing
  them with same-ID native records (`review.rs:479`). Initialize idempotently and
  preserve catalog, identity, target and configuration records rather than
  regenerating them from guessed meaning.
- **Native target layout.** Target v2/v3 declarations have no explicit `cwd` field.
  Their working directory and artifact base are the manifest's parent
  (`verification.rs:250-277`). Support that existing model or deliberately version
  it; do not accept a setting that execution ignores. Discovery hints such as
  Cargo.toml are not authorization to run guessed commands.
- **Partial publication.** Existing record publication uses current-head checks
  and atomic journaling. Its coupled file update currently permits the project
  and governance projection only (`core/store.rs:707`). A wrapper writing catalog,
  target mappings and records in stages must detect/recover partial work and must
  not imply an atomic transaction that it has not implemented. Conflicts require
  fresh inspection, not silent replay of a judgment or child launch.
- **Unresolved policy.** Keep preparatory discovery/propagation/review possible
  while dependent implementation remains gated. A question retained as blocking
  cannot simply disappear when a selection is made; publish its explicit current
  disposition or use the canonical decision lifecycle consistently.
- **Output preflight.** Reuse the CLI's protected-output checks before mutation
  or execution (`cli.rs:715`, `:768`). A convenient wrapper cannot overwrite its
  own reviewed source, tests, executable, record authority or host evidence.

## Finite live-agent trial

Use a fresh isolated collaboration agent as the engineer after independent tests
and review are frozen. Give it the ordinary guide/help, the Allium source, actual
reviewed assertions and the domain task. It may edit implementation code and use
the author-facing actions. It must not manually edit project/catalog/target,
identity, review, evidence or loop machinery to achieve success.

Keep the trial command wrapper outside the disposable repository. Retain exact
argv, stdout, stderr, exit status, observed elapsed time and before/after hashes
of source and machinery for every invocation. Independently inspect final edits,
unchanged reviewed tests and authority history. This observes agent behavior;
the final report must not rely on the agent's claim that the workflow was easy.

Exercise both precise policies using actual implementations and assertions:
`[0.005, 0.005]` gives `0.02` when each line is rounded half-up to two decimals
before summing, and `0.01` when the sum is rounded once. Keep both alternatives,
leave the initial question unresolved, explicitly choose and accept the first,
then change the choice and inspect affected approvals/work/evidence before the
second acceptance. A test pass or selection alone must leave acceptance unchanged.
Show at least one stale-review or interrupted-action recovery through the ordinary
path. Record manual artifact edits, mechanical actions, semantic judgments and
recovery interventions separately; target zero manual machinery edits.

This is live-agent usability evidence, while deterministic seam tests exercise
adversarial concurrency and gate preservation. It avoids repeating the earlier
full work-host lifecycle setup. If this trial needs a managed host invocation,
reuse `work-create`/`work-launch`; do not launch a replacement scheduler. The
installed `/opt/homebrew/bin/codex` reported version 0.155.1 during this audit,
and the existing host already supports that interface with saved sessions,
managed worktrees and retained process evidence. Availability was checked; no
live host was launched or authentication inspected in this audit.
