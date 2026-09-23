# Fixture coverage amendment 1

An independent live-agent comprehension pass found two finite gaps before the
live execution trial. The previously approved after-sum suite passed a target
using half-even despite the authored half-up rule. Neither policy exercised the
inclusive single-line maximum of 1000000.

The amendment adds four assertions without removing any prior assertion or
changing case names: after-sum now tests a single 0.005 and an exact aggregate
0.002 + 0.003, both yielding 0.01; both policies test a single 1000000 yielding
1000000.00. The existing helper still checks the exact two-place exponent.
Allium, the public command contract, runtime implementation and test helper are
unchanged. There remain thirteen CLI groups and ten native fixture cases.

| Disposable control | Prior assertions | Amended assertions |
| --- | --- | --- |
| After-sum uses half-even | 5 pass despite the wrong rule | 1 failure: 0.00 versus required 0.01 |
| Both functions reject amounts equal to 1000000 | 10 pass despite rejecting valid input | 2 errors at the permitted inclusive boundary |
| Correct original fixture functions | Previously recorded passing control | 10 pass |

Exact prior files, minimal diffs, mutant target files, command argv, hashes,
stdout/stderr, exit status and observed timing are retained here. Mutants ran
only in disposable directories. `baseline-v3.json` is the pending replacement
baseline; the independent review must approve it before the parent updates the
loop's frozen hashes or copies these tests into the live trial repository.
These controls demonstrate two concrete blind spots, not exhaustive completeness.

Independent review approved the exact v3 inputs in
`reports/authoring/reviews/test-design-review-03.json`. Its separate replay
confirmed all five controls and preserved AST statement order. The half-even
mutant fails at the first new tie assertion, so the later aggregate tie is not
reached in that failing run; it remains source-reviewed and runs in the correct
control. The parent owns the subsequent ledger and live-repository update.
