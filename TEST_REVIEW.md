# Reviewing a test baseline

This is a lightweight agent-host protocol at the end of Allium propagation. It adds
an explicit review of test meaning before implementation. It does not replace an
Allium phase, create a test-specification language, or make the native witness a
second semantic reviewer. Allium remains the behavioral authority.

The daily path is `intent tests` → `intent review` → `intent run`. It retains
actual mappings and an independent review of their exact basis. Missing links are
inspectable but cannot be approved. Semantic adequacy remains the reviewer's work.
The lower-level host also enforces graph readiness at `advanced loop-prepare`
and `advanced loop-checkpoint`; its optional
[governance profile](REVIEW_GOVERNANCE.md) adds retained review/currentness gates
at implementation entry, witness checkpointing and Git review/adoption. A passing
native receipt alone
does not establish semantic test adequacy. The harness does not launch or
authenticate reviewers.

## Sequence

1. Resolve the selected context and inspect `requirements` subject eligibility.
   Review actors through their rules/surfaces while keeping actors in scope.
2. Run upstream `propagate`. Read the canonical source as well as its plan;
   reconcile source constructs omitted or coarsened by the planner. Include
   existing tests when they cover the selected behavior.
3. Have a reviewer other than the test author inspect the actual tests, fixtures,
   target boundary and source-to-test mappings before implementation. Give the
   reviewer the spec and tests; expected results must not be inferred from the
   implementation being built. Record whether the reviewer is an agent or human.
4. Resolve review findings. Classify unresolved domain judgments explicitly.
   Stop dependent work for a blocking human decision; continue unrelated work.
5. Freeze the reviewed baseline: source, project/catalog, target mappings and
   runner configuration, test files/helpers, reconciliation and review decision.
   Capture content hashes and a Git commit when available. Implementation code is
   expected to change, so it is not frozen by this *test-design* baseline. Final
   witness checkpoints still capture implementation bytes as usual.
6. For new behavior, observe meaningful red, implement, and run green, weed and
   the native witness. Confirm tests fail for an appropriate reason; an import
   crash is not evidence that each expected behavior is discriminating. Existing
   valid tests need not be forced to fail. Preserve both old and new baselines.

A test-generation mistake can be corrected against an unchanged Allium spec.
Change Allium only when the intended behavior changes. Regenerate/reconcile and
review the affected tests again; record the reason and replace the baseline.
Never quietly weaken expectations to make implementation pass. A new baseline
invalidates old test-design approval and requires relevant evidence to be rerun.

## Review questions

- **Expectations:** Is each assertion justified by a source construct? Does it
  add a policy absent from Allium, or compute its answer using the subject under
  test? Do fixtures respect the intended valid input domain?
- **Coverage:** Are permitted and forbidden actions, exact boundaries, lifecycle
  paths, field preservation, actors, context filters and prose guarantees checked?
  Read outside the plan inventory. Distinguish planner occurrences, generic
  declaration items, manual source items, executable groups and assertions.
- **Observation:** Do tests invoke the actual target boundary and inspect its
  outputs/effects? Can mocks, a restore-on-error adapter, skipped assertions or
  broad exception handling hide incorrect behavior? Are timing seams controllable?
- **Judgment:** What cannot be decided or measured from this spec? Which quality
  statements need domain examples, thresholds or human acceptance? Record those
  limits rather than inventing an automated pass.

For important rules, ask which plausible wrong implementation would still pass.
A small deliberate counterexample can expose a weak assertion. Mutation checks
are supplementary finite evidence; a mutation score is not a completeness proof.

## Retaining the review

Use `intent tests --covers OBLIGATION=CASE` for precise links on the selected
behavior, or let the host export cross-declaration mappings and import them with
`--reconciliation FILE`. The default whole-declaration `behavior` link does not
claim machine or dependency coverage. Review actual assertions beyond the planner
inventory, including language-sensitive boundaries expressed in Allium.

`intent review` inspects and records the decision; native records retain the plan
and judgment. Status distinguishes proposed, reviewed and currently observed
support. Changing relevant inputs makes earlier support stale without erasing it.
[The command contract](design/authoring/COMMANDS.md) defines review inputs;
[the support handoff](design/ALLIUM_SUPPORT.md) defines mapping and recovery.

## Historical review envelope

The following documents the original trial format, not a daily file to author.
Lower-level integrations use the current governance profile and native records.
The original trial kept a JSON review record and its cited source/test evidence
in Git or with retained trial artifacts. This is review metadata, not another behavioral
source. The initial trial convention is `intent-test-design-review/1`. The enforced
profile uses the stricter `intent-test-design-review/2` envelope defined in
[REVIEW_GOVERNANCE.md](REVIEW_GOVERNANCE.md); historical records are not silently
upgraded. The original trial shape remains:

```json
{
  "schema": "intent-test-design-review/1",
  "baseline": {
    "source_commit": null,
    "files": {"specs/example.allium": "<sha256>", "tests/example.py": "<sha256>"},
    "scope": ["example.rule"],
    "targets": ["python"]
  },
  "reviewer": {"kind": "agent", "id": "<reviewer>", "test_author": "<different author>"},
  "verdict": "changes-requested",
  "checks": [
    {"name": "expectations", "result": "pass", "evidence": "<source and assertion references>"},
    {"name": "coverage", "result": "fail", "evidence": "<missing equality case>"},
    {"name": "observation", "result": "pass", "evidence": "<real boundary and error handling>"},
    {"name": "judgment", "result": "pass", "evidence": "<assumptions and limitations>"}
  ],
  "findings": [{"source": "example.rule", "test": "tests/example.py", "reason": "<specific issue>"}],
  "human_judgments": [],
  "summary": "<review decision and scope>"
}
```

Verdicts are `approved`, `changes-requested` or `human-decision-required`.
Approval requires all four criteria to pass, no unresolved findings, and no
unresolved blocking judgment. A human judgment identifies the source, question,
why the spec is insufficient, whether dependent work is blocked, and its status.
When resolved, retain the decision and who supplied it; when nonblocking and
deferred, retain the reason and scope limitation. Do not record an agent's choice
as human approval. Technical uncertainty resolvable from the source is reviewer
work, not an automatic request for permission.

The baseline must cover all reviewed tests and helpers, not only newly generated
files. Recheck its hashes before red and after implementation. Native generated
test hashes continue to provide Allium's existing anti-tamper baseline. A file
hash identifies bytes; it does not prove semantic adequacy, reviewer independence,
or chronological order. Trusted local records and Git history retain observations.

## Trial measurements

Record concrete defects found before implementation, later misses, meaningful
human escalations, revisions and observed review effort. Keep intentional defect
injection distinct from naturally occurring findings. Report unobserved timing
or token usage as unknown. Evaluate the protocol before adding a permanent new
phase, scheduler or global adoption policy.
