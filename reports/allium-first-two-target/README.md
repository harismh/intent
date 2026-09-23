# Allium-first two-target exercise

This exercise checks the rebuilt harness boundary against one unchanged Allium
source and two implementations. The initial smoke did not claim convergence;
subsequent isolated trials tested the native convergence gate.

At `rebuild/allium-core` (billing source and targets unchanged from `2354fe6`),
`examples/billing/specs/arithmetic/totals.allium` was the common behavior source.
The pinned `allium plan` emitted seven obligation IDs for `Total`, `TotalValues`
and `Calculation`. Both configured targets, Python and JavaScript, listed all
seven IDs in their existing `targets.json` mappings. This checks the mapping
inventory, not the semantic adequacy of each assertion.

The native `intent advanced verify` run against the shared project and manifest
returned 22 passing subject/target records, zero failing and zero blocked. The
native `loop-prepare` command produced one scoped `intent-loop-request/1` for
`arithmetic.refinement.sum` with targets `["javascript", "python"]` and the
pinned Allium skill entrypoint. These are actual commands and observations from
this checkout; their output files were kept under `/private/tmp` rather than
committed as portable evidence.

From the repository root, the commands were:

```sh
.tools/allium/bin/allium check examples/billing/specs/arithmetic/totals.allium
.tools/allium/bin/allium analyse examples/billing/specs/arithmetic/totals.allium
.tools/allium/bin/allium plan examples/billing/specs/arithmetic/totals.allium
bin/intent advanced verify --project examples/billing/project.json \
  --manifest examples/billing/targets.json \
  --output /private/tmp/intent-allium-first-billing-evidence.json
bin/intent advanced loop-prepare --root examples/billing \
  --goal 'Check exact total behavior across Python and JavaScript' \
  --slug exact-total-two-targets --focus arithmetic.refinement.sum \
  --target python --target javascript --phase propagate \
  --output /private/tmp/intent-allium-first-handoff.json
```

`check` and `analyse` returned no findings. `loop-prepare` required write access
to the billing fixture's ignored cache in this sandbox; it then succeeded.

The new `author status` projection presents each retained typed Allium phase
record in the active run separately per candidate and target. It exposes the native result body
reference, summary, counts or verdict, run identity and captured-input
currentness; it does not reinterpret the phase or promote a submitted PASS to
adoption. A focused public-CLI regression records synthetic `propagate` and
`weed` phase results and checks that both remain visible while adoption remains
`not_accepted`; another records separate weed results for two targets of the same
behavior. The generic `core run` `exit_status` adapter remains available
for raw command observation outside the mapped `author run` path; status labels
that observation `coverage: unverified`, even when the command succeeds, and
does not use it to satisfy the mapped test gate. No Clojure
coverage adapter or second test planner was added.

The current billing tests exercise empty, ordinary, signed and large exact
totals in both languages. The planner's `surface-actor.Calculation` obligation
is listed in the mappings, but this surface names no actor and the native tests
only check exposure. An independent reviewer or Allium elicitation must decide
whether that planner item is applicable and whether the test design is adequate;
the aggregate green run cannot settle it.

## Follow-up convergence trials (2026-09-23)

Luna ran the pinned `propagate` and `weed` workflow on a fresh isolated copy
of the original seven-obligation spec. Both target suites passed (22 mapped
records), but propagation found only six covered obligations. The missing
`surface-actor.Calculation` test cannot establish an access restriction:
`Calculation` has no `facing` actor. An independent witness returned FAIL, and
the receipt remained blocked. That code-first run also lacked a fresh `distill`
result. The trial is under `/private/tmp/luna-billing-convergence-20260923/`.

In a second isolated copy, Luna distilled a deliberately bounded exact-total
core spec containing `Total` and `TotalValues`, excluding the original
`Calculation` surface. It retained initial and fresh final code-first distill
results, reconciled five of five obligations, and recorded a clean weed result.
An independent witness reran the Python and JavaScript suites (four mapped
records, all passing), checked the frozen inputs and emitted PASS. Ingestion
returned `witness-pass` with no blockers. Allium also emitted an informational
`unreachableTrigger` diagnostic because this slice omits the surface that
would provide the rule's trigger. No red-before-green claim was made: code and
tests already existed. The local receipt has no source commit and grants no
adoption. The trial and receipt are under
`/private/tmp/luna-billing-convergence-retry-20260923/`.

The scoped PASS is evidence for exact-total arithmetic in two targets, not for
the original seven-obligation behavior. The pinned Allium language reference
says surface clauses are optional, while its planner emits an actor-restriction
obligation for an actorless surface. Keep that semantic question with Allium;
do not add a second actor rule to the harness.

## TODO

- Resolve `surface-actor.Calculation` at the Allium/spec boundary: determine
  whether the planner should omit actor restriction for an actorless surface,
  or whether the intended `Calculation` contract needs an explicit actor.
- Add a harness regression proving that a `witness-pass` receipt for the
  reduced exact-total core cannot satisfy review/adoption of the original
  full spec. The receipt's pinned source and logical scope must remain
  authoritative even when both targets' tests pass.
