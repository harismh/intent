# Verification evidence and behavioral authority

Status: adopted design direction. The current runtime supports native tests and
command observations; it does not yet admit external proofs, provide a checker
plugin API, or allow proofs to satisfy adoption gates. This note defines the
boundary for those extensions, not commands available today.

```mermaid
flowchart LR
    intent["Reviewed Allium intent"] --> mapping["Reviewed formalization and mapping"]
    mapping --> claim["Native proposition or check"]
    claim --> tool["External verification tool"]
    implementation["Exact implementation inputs"] --> tool
    tool --> evidence["Retained result and assumptions"]
    evidence --> assessment["Scoped harness assessment"]
    assessment --> adoption["Explicit Git adoption"]
```

## Authority

| Question | Authority |
| --- | --- |
| What behavior is intended? | Human-approved Allium source and explicit intent decisions |
| What precise proposition is being checked? | Reviewed native formalization linked to an Allium obligation revision |
| Was that proposition accepted under the stated assumptions? | Named external tool and its retained native result |
| Does the formalization express the intended obligation? | Independent semantic review within the Allium workflow |
| Is this candidate acceptable? | Explicit adoption decision against current evidence and policy |

A checker cannot revise intent, resolve a domain question, infer equivalence from
names, or adopt a candidate. A disagreement is a finding to resolve through the
existing workflow. Changes to business invariants require an explicit intent
decision and renewed review of affected formalizations and tests. An agent must
not weaken a law or its assumptions merely to obtain an accepted result.

Allium remains the authored business source. Lean, Bend and other native artifacts
express target-specific formalizations and proofs; they are reviewed derivatives,
not a second business authority. JSON envelopes are generated evidence metadata.
Formalization may require human editing without moving business ownership out of
Allium. The graph retains links and revisions rather than implementing another
business evaluator or proving that two statements mean the same thing.

## Small extension contract

Use pluggable **verification evidence**, not a universal notion of “passed.”
Proofs, example tests, bounded model checks and static analyses retain their
different strengths and limits. Reuse exact references, content-addressed bodies,
runner observations and review records from the evidence core.

| Retained information | Required meaning |
| --- | --- |
| Scope | Exact Allium obligation references, implementation target, mapping and review revisions |
| Inputs | Digests of claims, proofs, implementation, helpers, imported dependencies and configuration relevant to the check |
| Method | Tool/version and executable identity, adapter identity/version, invocation, working directory and relevant environment |
| Claim | Native symbol/source anchor and exact proposition artifact; a claim is not merely an obligation name |
| Assumptions | Axioms, admitted claims, unsafe or foreign dependencies, abstraction boundaries and bounded exploration limits |
| Execution | Actual command observation, completion/timeout/cancellation and cessation status |
| Result | Per-claim accepted, rejected, inconclusive or execution error, with native diagnostics |
| Artifacts | Original output, report, proof and any translated representation consumed by a checker |
| Review | Independent assessment of the formalization, assumptions and its relationship to the actual target boundary |

Execution success and claim acceptance are separate. A zero exit code is not
evidence that a named claim was checked. Missing claims, malformed output and
unsupported tool versions provide no accepted support. Timeout is inconclusive
unless the tool supplies a separately valid result; incomplete or uncertain
process cessation still obeys the existing execution fence. Imported reports
must identify themselves as supplied evidence, not observed local executions.

Accepted means accepted by this method under these assumptions. Retain known and
unknown trust boundaries, including unverified translation and compilation steps.
Never display an unqualified “intent proven” or convert a proof into native test
counts. A proof of a model needs reviewed correspondence to the implementation
before it can support that implementation; it does not transfer to another
language target automatically.

Adapters translate native results and identify their limits. They do not generate
business obligations, judge semantic adequacy, hide assumptions or execute a new
phase router. Prefer an existing native machine-readable report to a new report
format. Keep tool execution in the bounded generic runner rather than embedding
Lean, Bend or another checker inside the core.

## Business core and effects

Encourage isolated domain calculations and state transitions with explicit inputs
and outputs. Identify effects such as storage, clocks, randomness, network calls
and process lifecycle as implementation boundaries. Do not mandate a common
implementation language, architecture or intermediate executable model.

For invoice totals, a formal claim must cover every eligible line exactly once,
including the specified numeric and rounding semantics. A proof over an idealized
sum does not establish that persistence or an API preserves that value. Likewise,
a proof of entitlement transitions does not establish actual restart recovery or
provider-response handling. Retain appropriate execution evidence for those
boundaries. Each target may implement the same intent independently.

## Allium reuse and implementation sequence

The pinned `propagate` result describes test obligations and generated test hashes;
`weed` classifies semantic divergences; `witness` checks retained ground truth.
Their current schemas do not carry external proof claims and assumptions. Reuse
their obligations and reviews, preserve their native results, and consider an
upstream artifact extension before introducing a harness supplement. Do not
rewrite a native phase verdict or claim convergence from a proof alone.

1. Trial one native checker through the existing command runner. Review the
   proposition against Allium and retain raw output; label the result as
   supplementary evidence with no automatic gate credit.
2. Introduce a small typed evidence adapter backed by that trial. Verify rejection
   of missing claims, assumptions prohibited by policy, stale dependencies and
   model-to-code mapping gaps. Retain unsuccessful results as well as acceptance.
3. Exercise another tool and independently implemented target before claiming
   the contract is portable. Keep tool-specific information in native artifacts.
4. Extend graph assessment and policy to require particular evidence kinds for
   particular obligations. Explain each unmet requirement. Proof evidence cannot
   silently replace required integration tests, Allium review or witness checks.

No new daily command is needed for this design. Extend existing configuration,
review, run, status and acceptance only after trial evidence establishes the gap.
Current `Adapter`, `ObservationData` and test-support assessment remain unchanged
until that work is implemented. Authoring a generic schema alone is not an
integration.

See [Allium-first ownership](ALLIUM_FIRST.md), [workflow hosting](../WORKFLOW_SPEC.md),
[test-design review](../TEST_REVIEW.md) and [the evidence core](../REBUILD.md).
