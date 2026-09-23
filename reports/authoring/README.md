# Allium-first authoring trial

**Checkpoint, not convergence.** See the [23 September handoff](checkpoint/README.md)
for completed evidence and outstanding status-guidance corrections.

This follow-up adds a public authoring path over the existing Allium, evidence,
review and Git interfaces. Engineers edit Allium and actual test designs;
commands maintain project discovery, explicit relationships, test mappings and
retained records. Choosing a candidate remains separate from accepting a
committed implementation.

The bounded behavior is [EverydayAuthoring](../../specs/harness/authoring.allium),
with its [public command contract](../../design/authoring/COMMANDS.md). The broader
[experience proposal](../../design/authoring/authoring.allium) is unchanged and is
not claimed fully implemented. See the [user guide](../../USER_GUIDE.md#work-in-allium).

## Independently reviewed design

[Test approval 06](reviews/test-design-review-06.json) freezes 22 CLI scenario
groups: the original 13, eight source-review/trial boundary regressions and one
live-feedback regression. The last group genuinely fails the current candidate.
The ten underlying rounding case identities remain fixed. Earlier approvals,
reviewed amendments, original failures and actual mutation controls are retained.

The initial old executable lacked the authoring interface; those failures are
classified as missing-interface observations. Later immutable executables expose
actual boundary defects: the pre-review snapshot failed all eight boundary groups,
and snapshot01 passed five and failed three. Early failures prevent claims about
assertions later in the same test group. [The amendment record](test-design/amendment-03/amendment.json)
explains that limit.

The tests reconcile ten prose obligations with representative assertions. The
official planner's zero extracted machine obligations is not a completeness
claim. Independent review found and corrected missing half-up and inclusive
boundary discriminators. A later review explicitly retained limits on the
cross-product of order, fractional inputs and maximum amounts.

## Validation

Before the last regression was added, the complete Rust suite passed **74 tests**,
with zero failures or ignored tests. The newly frozen regression remains red.
The [captured execution](validation/cargo-all-01.json) verifies unchanged source,
build and test inputs; [raw output](validation/cargo-all-01.log) is retained.
The independent [final source review](weed/final-review-05.json) found no remaining
divergence at the [pinned release candidate](implementation/release-candidate-01.json).

The official Allium CLI checked and analysed all eight harness modules with no
diagnostics or findings. [Results and exact input hashes](validation/allium-validation.json)
are retained. These are structural and process-model checks, not proofs of prose
completeness. All [205 preserved regression cases](validation/original205-01.json)
passed against candidate01 with exact source, executable and Git preservation.
The final witness remains pending.

A later live observation supersedes the clean source verdict: status incorrectly
requests a rerun for historical stale evidence despite a current passing result.
[Finding 06](weed/weed-result-06-dirty.json) retains the counterexample. Its
independently reviewed regression is frozen and red; the correction is pending.
Final live status also requests review of a stale, unselected candidate. Both
issues are documented in the checkpoint without claiming an acceptance-gate failure.

## Live attempts

The first fresh engineer reached actual independent review through ordinary
commands and made no manual support-file edits. Its native target then ran five
cases: two passed and three failed. The execution sandbox denied process census,
so the harness retained unknown cessation and blocked reuse. That fence was not
removed. [The diagnostic](implementation/live-trial-01-diagnostic/report.json)
and [complete retained attempt](live-trial-01/retained/retention.json) preserve
this failed prefix; it is not a recovery success.

A separate second workspace uses the same reviewed source/tests and deliberately
reversed implementation functions. Its controller requires process visibility
for actual target execution. [Preparation](live-trial-02/preparation.json) and
[fresh comprehension](live-trial-02/comprehension-observation.json) are retained;
both policies were explicitly accepted after real failures and repairs. The
[retained workspace, Git bundle and command history](live-trial-02/retained/retention.json)
include both accepted revisions. Final independent audit is still pending.

## Limits and ergonomics

The authoring path currently accepts contract declarations as intent/candidate
selectors. Existing lower-level interfaces remain available for other Allium
constructs and advanced workflows. Initial execution configuration requires real
argv, artifact paths and case identities; the tool does not guess them.

The trial is a finite local engineering exercise with explicitly simulated policy
choices and declared contributor identities. It does not authenticate agents,
prove arbitrary prose complete or demonstrate production monetary correctness.
An unknown cessation record has no public core recovery producer today; managed
work-host recovery is a separate interface. The failed attempt stays preserved.

Concrete expectations still appear in Allium prose and native assertions, and
review checks that translation. Varar provides a useful comparison: its source
values participate directly in comparisons and its diagnostics point to those
source cells. See [Varar’s overview](https://varar.dev/explanation/varar-overview/).
This trial does not add Varar or a second behavioral format.
