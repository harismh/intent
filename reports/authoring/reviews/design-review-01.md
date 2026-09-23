# Independent authoring test-design review, preliminary

Reviewer: `/root/authoring_test_review`, separate from tend, propagate and
implementation. Status: **approval pending exact contract and actual CLI tests**.
This review has read the pinned Allium workflow/test-generation instructions,
proposed authoring contract, authoring README, test design, trial source contracts
and actual target assertion/helper fixtures. Runtime implementation was not used
to derive expectations. This document is not a convergence or runtime approval.

The design addresses the user-facing task: routine authoring through Allium and
semantic review, with mechanical records maintained by the harness. It preserves
the distinction between selecting a candidate and accepting an implementation.
The ordinary-path fixture must use public authoring actions rather than prepare
its own project/catalog/review JSON behind a helper.

The two fixed input counterexamples discriminate the candidate policies:
`0.005 + 0.005` returns `0.02` versus `0.01`; `1.004 + 2.004` returns `3.00`
versus `3.01`. The existing target assertions also exercise duplicates, order,
ordinary values and empty input. Their expected values are literals from the
candidate contracts, independently of target implementation internals.

Before final approval, inspect and bind the exact following material:

- Public CLI transport, source contract, test files, helper and fixture hashes.
- Actual assertions for setup ambiguity/no inferred command execution, invalid
  selection nonmutation, review inspection versus approved snapshot, distinct
  reviewer, leave-open/request-changes, and protected outputs.
- Source/test/helper/runner changes require review; implementation-only changes
  invalidate execution/adoption evidence without falsely changing test meaning.
- Wrong-policy execution yields a real assertion failure. Missing/zero test cases
  and a successful process exit alone cannot establish behavior or adoption.
- Selection switches preserve prior observations and accepted history while
  exposing changed obligations and necessary next actions.
- Setup/partial-action failure can be retried without manual control-file repair,
  and no wrapper weakens existing revision/process/accepted-ref fences.

Two initial fixture limits were sent to propagate: Decimal numeric equality does
not check the result's two-place representation, and finite Decimal test values
cannot prove unbounded exact arithmetic. Resolve with meaningful assertions and
bounded claims; do not infer prose completeness from planner counts.

Live-agent usability remains a separate observed trial. Deterministic integration
tests alone cannot establish zero human machinery edits in an actual live run,
reviewer competence, universal semantic equivalence or all possible layouts.
