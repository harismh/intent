# Authoring checkpoint — 23 September 2026

This is the user-requested commit of work in progress, not a converged release.
Runtime source still matches [release candidate01](../implementation/release-candidate-01.json).
No status-guidance repair has been applied and no final witness has run.

## Completed

- Eight public `intent author` actions maintain supporting project, graph, review,
  execution and acceptance records while engineers work in Allium and real tests.
- Candidate01 passed all 74 existing Rust tests and all 205 preserved regression
  cases, with the recorded inputs unchanged. Official Allium checking and analysis
  passed for all eight harness modules.
- The second live trial accepted RoundEachLine, then explicitly selected and
  accepted RoundAfterSum. Both policies had real failing and passing executions,
  three actual independent test-design review checkpoints, and retained history.
  Its 81-file working tree, Git bundle and 37 observed commands are
  [retained](../live-trial-02/retained/retention.json).
- The first attempt remains separately retained with its unknown-cessation fence;
  it is not presented as recovered.

## Outstanding

1. Status invents a rerun when historical stale failure coexists with current
   passing support. [Approval06](../reviews/test-design-review-06.json) freezes an
   independently authored regression that genuinely fails candidate01. It is
   deliberately committed in that failing state; the full current suite therefore
   must not be described as green.
2. Final live status also requests review of the stale, unselected RoundEachLine
   candidate after the selected RoundAfterSum has current support and is accepted.
   The independently reported counterexample is retained as raw observation row38,
   SHA `59266c60281633316ded1e438133c7fe07a5aea887f37a457f3e8c4354debb4a`.
   Preserve that history while correcting default next-action scope. This finding
   still needs its completed review/test handoff.
3. Finish those bounded corrections, their current-candidate verification, final
   independent source review, live-trial audit and fresh witness before claiming
   convergence. Original205 evidence belongs specifically to candidate01.

The live observer has two entries numbered27. Original bytes and per-line hashes
are preserved; this checkpoint does not claim a fully serialized observer chain
or a completed independent audit of all manual support-file changes.

[Ledger](ledger.json) and [trace](trace.jsonl) capture the continuation state.
The broad authoring proposal remains aspirational beyond the bounded implemented
contract. Varar was compared as a possible executable-example design influence;
no integration or second canonical behavioral format was added.
