# Requirements and review governance

Status: implemented and installed. The exact Rust release
`8b18a652d85e27dfc32de4bbc611ca5fe0376723ed37e43156ef11bbd7e4b31a`
passes all 146 cases, independent implementation review is clean, and the
independent witness passes. The installed bytes match that witnessed release;
installed-command smoke checks also pass.

The [canonical Allium contract](../../specs/harness/review-governance.allium) owns
the behavior. The [service guide](../../REVIEW_GOVERNANCE.md) describes its bounded
wire format, public commands, diagnostics, and conformance exercises. The retained
[intent origin](intent-origin.md) distinguishes the user's authorization for this
work from future requirement decisions and review approvals.

The implementation scope is an opt-in, trusted local repository profile for
durable requirement context, scoped decisions, reviewed test baselines, and
implementation/adoption guards. Task scheduling, a Symphony Git task adapter,
reviewer authentication, and an alternative Allium phase router are outside it.

## Evidence and reproduction

The [coverage record](test-coverage.json) maps 94 planner occurrences and manually
reconciled contract items to 44 public-command scenarios. Its finite wire-profile
coverage is not a completeness proof. The aggregate runner also executes the
unchanged 102 migration conformance tests through the existing native facade.

```sh
python3 tests/run_review_governance.py --binary .tools/intent/bin/intent \
  --output /tmp/intent-review-governance-conformance.json
```

`--scope governance` and `--scope legacy` select diagnostic subsets. A selected
run is never reported as full conformance. The runner checks exact reviewed input
hashes before and after execution and rejects skipped, missing, duplicate, or
unexpected test identities.

| Evidence | Observation |
|---|---|
| [Original regression](legacy-before.json) | All 102 existing cases passed before this change. |
| [Structural check](allium-check.json) and [analysis](allium-analyse.json) | Pinned Allium tools reported no diagnostics or findings. |
| [Current propagation](propagate-result-v3.json) | 44 scenarios, including nine corrective cases, with explicit obligation reconciliation. |
| [Initial independent review](reviews/test-design-review-v1.json) and [freeze](reviews/frozen-baseline-v1.json) | All four review criteria passed; 69 exact input files frozen before native edits. |
| [Documentation-only amendment](reviews/documentation-amendment.json) and [second freeze](reviews/frozen-baseline-v2.json) | Preserves a concurrent Racket exploration link in README. The 74-file freeze retains original records and unchanged tests, helpers, runner, and canonical contract. This amendment occurred after implementation began. |
| [Old-binary failures](red-before.json) | One existing Git boundary demonstrates a semantic failure; 34 other cases depend on unavailable new interfaces. |
| [Source preservation](preimplementation-preservation.json) | Native sources, existing tests, installed binary, HEAD, refs, and index were unchanged before implementation. |
| [Exploratory aggregate regression](legacy-new-runner-before.json) | All 102 existing tests passed; the acceptance flag correctly remained false because a new test changed during this pre-freeze run. |
| [First release verification](green-implementation.json) | All 137 cases passed with unchanged reviewed inputs. Subsequent independent review found four further gaps, so this finite suite result did not authorize installation or convergence. |
| [Independent implementation review](weed-result.json) | Found broad-baseline reuse, adopted-policy persistence, reviewed-input protection, and runner working-directory freshness faults. |
| [Corrective red](red-corrective-v1.json) and [independent reproduction](reviews/independent-corrective-red-v1.json) | Eight new cases reproduce the four faults against the retained first release: 23 assertion/subcase failures, zero errors or skips. |
| [Corrective test-design approval](reviews/test-design-review-v3.json) and [first corrective freeze](reviews/frozen-baseline-v3.json) | Approved before native corrections, after initial implementation. The 104 frozen files retain original evidence, unchanged earlier test bodies, and the explicit runner working-directory contract. |
| [Second release verification](green-implementation-v3.json) and [independent review](weed-result-v2.json) | Exact candidate passes145; original four findings resolved. One remaining legacy-registry policy bypass blocks convergence. |
| [Final corrective review](reviews/test-design-review-v4.json) and [current freeze](reviews/frozen-baseline-v4.json) | One further bounded case independently demonstrates both local boundary failures. The 121-file baseline preserves prior evidence and all earlier test bodies; native correction follows approval. |
| [Final release verification](green-implementation-v4.json) and [independent implementation review](weed-result-v3.json) | All 146 cases pass on the final release; all five review findings are resolved and the scoped review is clean. |
| [Independent witness](witness-result.json) and [its test rerun](witness/tests.json) | PASS: 146 cases rerun successfully; 121 frozen files, 20 native source hashes, pinned tools, typed records, preservation and chronology verified. Nine checks pass; best-effort semantic red remains inconclusive for 34 initial missing-interface cases. |
| [Verified installation](installation.json) and [installed smoke](installed-smoke.json) | Atomic installation of the exact witnessed binary. Help, profile initialization, and rejection of unreviewed implementation work succeed in a disposable fixture. |
| [Final preservation audit](final-preservation.json) | Original tests and historical reports, reviewed inputs, real HEAD, refs, and index remain intact. |

The semantic red executes ordinary target verification successfully, then observes
`git-review` report `ready-for-decision` with no blockers despite committed,
enabled governance having no approved baseline. Unknown commands in the other
34 cases are recorded as missing interfaces, not as independently demonstrated
semantic failures.

Historical migration manifests and reports retain their original hashes. The new
coverage record explicitly lists the reviewed documentation evolution; it does
not rewrite the earlier acceptance baseline or alter the original test sources.

## Interpretation limits

The local metadata records declared suppliers and reviewers; it does not
authenticate them. Semantic test adequacy remains a review judgment. File
inventories cannot establish the absence of undeclared test dependencies, and
the conformance suite does not inject machine power loss. Synthetic native-loop
fixtures exercise checkpoint and receipt validation; they do not stand in for
an observed external agent loop. The retained phase review and final witness
describe their actual observations separately. Ten new cases have semantic-red
evidence. The other 34 initially depended on unavailable interfaces; their
pre-implementation failures are not claimed as semantic falsification.
