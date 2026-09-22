# Readiness and test-design review trial

The independent review caught two test gaps before implementation: the deliberately
omitted exact-deadline case, and an additional gap that allowed a surface to ignore
the configured deadline. After correcting the tests against unchanged Allium, the
reviewer approved the baseline. The real target then went from four failing groups
against explicit stubs to four passing groups without changing the reviewed tests.

The harness changes also pass all 80 conformance tests, including nine new checks.
The requirement matrix has no unmapped requirements. These are finite checks, not
a proof of exhaustive conformance.

## What changed in the harness

- `loop-prepare` rejects an incomplete selected context before dispatch. The final
  `loop-checkpoint` recomputes readiness against the current candidate. An unrelated
  unresolved domain does not block a ready slice.
- `requirements` reports subject kinds and binding/catalog eligibility. Actor
  declarations stay in context; their predicates are tested through the governing
  rules and surfaces. Invalid bindings identify the target, subject and kind.
- `check` returns nonzero for unresolved diagnostics even when target tests pass.
- The host contract points to [test-design review](../../TEST_REVIEW.md) after
  propagation and before implementation: review actual assertions and source
  reconciliation, resolve judgments, freeze the approved baseline, then run red.

Readiness is enforced by the CLI. Semantic test-design review is an explicit host
protocol in this iteration; the harness does not launch or authenticate reviewers
or add a new native phase/adoption gate. A native receipt alone does not establish
that this additional review occurred. Upstream tools, schemas and locks are unchanged.
Compact graph retrieval remains separate future work.

## Review before implementing the harness changes

A separate agent reviewed the specification and proposed regression tests before
the implementation changed. Three review rounds resolved missing positive cases,
source-level readiness coverage and fixture assumptions. The final approved
[baseline](harness/harness-baseline.json) pins 18 specification, test, helper and
fixture files, plus the [review decision](harness/harness-tests-review-3.json).
Those bytes stayed unchanged through implementation and the passing suite.

The initial red run executed nine new checks plus twelve existing workflow checks
discovered through a module import: 21 total, five failures and one error. The error
was the missing new `subjects` output, and the failures exposed absent readiness,
diagnostic and exit-status behavior. The conformance runner selects classes
explicitly and does not duplicate those twelve tests. See the retained
[red output](harness/harness-red.stderr), [green record](harness/harness-green.json)
and [80-test conformance matrix](../conformance.md).

## Isolated Allium trial

[Hold](trial/specs/hold.allium) has two states, `open` and `expired`. An open hold
may expire at or after its integer deadline. The same condition governs surface
availability. Rejections preserve input, and identifiers are opaque strings.

The author deliberately left equality out of the draft tests. The separate reviewer
received source, tests, target mappings and reconciliation, with instructions not to
read implementation bodies or the seed diagnosis. The implementation was still a
stub. These were separate resumed agent sessions, not a controlled experiment with
context-naive or statistically independent reviewers.

| Finding | Origin | Draft tests | Reviewed tests |
| --- | --- | --- | --- |
| Strict `>` instead of `>=` | Deliberately seeded equality omission | Wrong interpretation passes 4/4 groups | Wrong interpretation fails 3/4 groups |
| Surface compares against zero instead of the record deadline | Additional gap found by reviewer | Wrong interpretation passes 4/4 groups | Wrong interpretation fails 1/4 groups |
| “Clear and reassuring” customer outcome | Separate hypothetical guarantee | Backend observations cannot establish it | Human acceptance criteria required; variant excluded |

The [first review](trial-results/test-design-review-1.json) requested changes.
The author added equality and varied deadlines to the relevant test cases and
updated reconciliation. Allium and the stubs remained unchanged. The
[second review](trial-results/test-design-review-2.json) approved the revised bytes.

The four groups cover 13 planner instances, four generic declaration items and four
manual source-review items. Those are overlapping mapping/review units, not 21
independent assertions. The native assertion count was not measured. The manual
rows explicitly reconcile preserved fields, opaque IDs, rejection preservation and
deadline-relative availability against the source.

The [reviewed baseline](trial-results/reviewed-baseline.json) records a Git commit
while the implementation was still stubbed. [Red](trial-results/red.json) observed
four `NotImplementedError` failures from the actual target functions, not import
failures. After implementing only `app.py`, [green](trial-results/green.json)
observed four passing groups. Baseline hashes matched before red and after green.
The local [Git bundle](trial-results/trial.bundle) retains the draft, reviewed tests
with stubs, and implementation commits. Git and hashes identify retained bytes and
history; they do not authenticate reviewers or independently prove chronology.

The [judgment review](trial-results/judgment-review.json) keeps the hypothetical
customer-experience guarantee unresolved. No human approval was supplied or invented.
That guarantee is outside the selected main project and does not block the precise
mechanical contract.

## Retained evidence and replay

Original review/run records retain their original paths and hashes. The
[path map](artifact-paths.json) locates their copied files in this repository;
historical draft test/reconciliation bytes are retained separately. The Allium
module snapshot records the interpreted source. The bundle's example Git identity
is a trial identity, not a human sign-off.

From the repository root, replay the two counterexamples:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 reports/test-review/trial-results/replay_counterexamples.py
```

This checks the draft and reviewed test hashes and executes their unchanged groups
against explicit hypothetical implementations. Its retained
[results](trial-results/counterexamples.json) are supplementary test-design evidence;
they do not stand in for the real target red/green records. A source-derived positive
control passes all four groups under both test baselines.

To run the implemented example again, with the pinned Allium CLI installed:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 -m intent verify \
  --project reports/test-review/trial/project.json \
  --manifest reports/test-review/trial/targets.json \
  --output /tmp/hold-review-evidence.json
```

This trial exercised preimplementation review, baseline retention, real red/green,
and two counterexamples. It did not run the complete upstream loop, weed, final
native witness or adoption. It makes no convergence or adoption claim. Review time
and token usage were not independently measured; later misses beyond these probes
remain unknown. [Measurements](measurements.json) keep those limits explicit.
