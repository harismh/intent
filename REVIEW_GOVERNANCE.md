# Durable requirements and review enforcement

Status: implementation contract for the review governance profile. The behavioral
authority is [review-governance.allium](specs/harness/review-governance.allium).
This guide explains the service boundary, its local Git representation, and the
conformance exercises. It does not create a second behavioral language.

## 1. Purpose and scope

The profile makes a reviewed test design a condition of entering implementation
and adopting a candidate. It retains why selected Allium behavior exists, decisions
that affect it, the precise tests reviewed, and the reviewer's judgment. The gate
reports which requirement, decision, input, or review prevents progress.

The operating scope is one trusted local repository authority. Git retains
committed history and the existing accepted ref remains the adoption authority.
The profile does not schedule tasks, replace an Allium phase, authenticate
contributors, or prove that a review was correct. Source requirements remain
Allium definitions; metadata refers to them and records organizational context.

Existing repositories keep their previous behavior until they enable this
profile. This compatibility choice is an implementation policy, not a claim of
additional human approval. A repository that enables the profile cannot disable
the required adoption gate by deleting its candidate metadata.

Canonical anchors: `GovernanceManagement.CanonicalAlliumAuthority`,
`DurableGovernanceRecords.LocalAuthorityBoundary`,
`ReviewGovernanceInputs.ProtectedBoundaries`.

## 2. Domain model

| Record | Meaning and identity |
|---|---|
| Requirement revision | Stable requirement ID, originating need, desired outcome, assumptions, supplier, and current canonical Allium scope and definition pins. |
| Decision revision | Stable decision ID, question, considered options, scoped semantic basis, blocking/human flags, resolution or deferral, rationale, and supplier. |
| Test baseline | Immutable reviewed inputs: selected semantic closure and targets, current requirement/decision references, tests/helpers/reconciliation, mappings, runner configuration, and test author. |
| Test review | Independent review metadata bound to one baseline identity; four criterion judgments, findings, human-decision references, verdict, and explanation. |
| Boundary observation | Current permitted/blocked result, applicable record references, semantic pins, and actionable diagnostics. It is an observation, not adoption authority. |

Requirement, decision, and review IDs survive revisions. Their current heads are
derived from validated predecessor chains. Every prior revision remains
inspectable. A requirement or decision affects a selected operation when its
effective semantic scope intersects that operation's closure. Effective scope is
the union of its recorded definition-basis IDs and the currently resolvable
closure of its declared roots. For example, selecting `billing.issue` still
includes a governing decision rooted at `billing.refinement.issue` when that
refinement covers the rule. Recorded intersections remain relevant when meaning
changes; freshness is checked afterward, so a changed closure cannot hide an old
hold. Callers cannot hide a relevant record by excluding its root ID from a
command.

The service records reviewer independence by requiring the reviewer's ID to
differ from the test author's ID. Both kinds (`agent` or `human`) remain visible.
The local authority profile cannot establish that those asserted identities are
authentic. Human-required decisions need a resolution supplied as human input;
the service never converts an agent proposal into a human decision.

Canonical anchors: `RetainRequirementRevision`, `RetainDecisionRevision`,
`RetainReviewVerdict`, `HumanResolutionHasHumanSupplier`,
`ReviewGovernanceInputs.ScopedRequirementSelection`.

## 3. State and freshness

Requirement and decision revisions, baselines, and reviews are immutable records.
A change appends a successor; it does not edit old approval. Decision heads are
`open`, `resolved`, or `deferred`. Review verdicts are `approved`,
`changes-requested`, or `human-decision-required`.

The service evaluates all current review heads applying to a baseline. A newer
nonapproved review cannot be bypassed by selecting an older approved revision or
adding an unrelated approval. Every applicable current head must approve. Review
records with malformed criteria, unresolved findings, invalid references, or a
test-author/reviewer identity collision do not grant approval.

Independent approved baselines can jointly satisfy an operation: their coverage
must include every required behavioral subject × target pair. Each contributing
baseline must first be current across all of its own reviewed inputs and approved
under the current-review-head policy. A current broader baseline can serve a
narrower request, but an obsolete broader baseline cannot contribute seemingly
unchanged fragments. Independently reviewed current slices remain usable after
unrelated changes. Gate observations and retained adoption evidence name all
contributing baselines and exact review records.

The four required criteria are `expectations`, `coverage`, `observation`, and
`judgment`, exactly once each, each with a passing result and nonempty evidence
for an approval. Their adequacy is reviewer judgment. The service enforces the
record and freshness conditions, not the truth of the prose.

The test-design identity includes relevant Allium semantics, requirement and
decision revisions, selected target mappings and runner configuration, exact test
and helper bytes, reconciliation, and the declared test author. It excludes
implementation artifact bytes and the containing Git commit. An implementation
change is expected after approval. An unrelated definition or Git commit does
not invalidate the baseline. A change within a shared reviewed test/helper file
conservatively requires review because that entire file was frozen.

A corrected test translation may retain unchanged Allium. It creates a new
baseline, records the correction reason, and requires another review. Relevant
verification evidence must be produced again. A changed requirement or decision
also invalidates old dependent review; a stale decision resolution cannot remove
a human hold against changed meaning.

Canonical anchors: `RetainReviewedInputs`,
`ReviewGovernanceInputs.SelectiveFreshness`,
`ReviewGovernanceInputs.ReviewApproval`,
`ReviewGovernanceInputs.ComposableApprovalCoverage`,
`ReviewGovernanceInputs.DurableScopedHolds`,
`DurableGovernanceRecords.AppendOnlyRevisionHistory`.

## 4. Boundaries and gates

| Boundary | Profile behavior |
|---|---|
| Elicit, propagate, review | Preparation remains available before approval so missing requirements, tests, and judgments can be resolved. |
| Enter implementation | Recompute the current selected closure, requirement/decision heads, baseline inputs, and applicable reviews. Permit only when every applicable gate condition is satisfied. |
| Git review and adoption | Apply the same review conditions to the exact committed candidate and every target included in its adoption attempt, together with all configured required scope/targets; retain history relative to the accepted basis, then apply all existing adoption gates. |
| Restart | Reload durable records, validate chains and identities, and recompute holds and freshness. Runtime loss does not grant approval. |

An active profile makes the default `loop-prepare` phase `implementation`.
`--phase elicit`, `--phase propagate`, and `--phase review` select preparatory
work. This boundary label does not choose the next internal Allium phase.
Without the profile, the existing loop request behavior is preserved.

The implementation guard controls the supported harness entry point; it cannot
prevent a local user from editing files outside the harness. `git-review` and
`git-adopt` recheck independently. Passing tests, a prepared request, or a passing
review observation never advances the accepted ref.

Review coverage follows the full adoption attempt. For example, a Python-only
reviewed baseline cannot authorize an attempt including Python and JavaScript,
even if `git-init` lists only Python as required. JavaScript can be left without
review only when it is genuinely excluded from that attempt and no configured
constraint requires it. Configured requirements are a floor, not permission to
skip review of additional candidate targets.

Preparatory work can inspect unresolved semantic questions. In particular,
elicitation must remain available to resolve a question that blocks implementation.
Malformed input still yields a diagnostic rather than a fabricated valid context.

The final witness checkpoint has a separate, exact freshness boundary: it retains
the complete governance metadata alongside its existing full source, configuration,
target, and tool pins. Any metadata edit while the witness runs invalidates that
checkpoint. This does not broaden test-design freshness to unrelated requirements.

At `git-init`, a committed enabled profile is detected and pinned into registry
configuration; `--require-review` can explicitly require it. Required policy is
part of the existing authority/configuration identity. A later missing, disabled,
or malformed candidate store blocks the gate rather than restoring legacy mode.

Canonical anchors: `PermitPreparatoryWork`, `CheckImplementationEntry`,
`RecheckCandidateAtAdoption`, `ReviewGovernanceInputs.CandidateAdoption`,
`RecoverDurableGovernance`.

## 5. Local Git representation and interfaces

The fixed file `review-governance.json` at the selected workspace root is an
`intent-review-governance/1` envelope:

```json
{
  "schema": "intent-review-governance/1",
  "profile": "review-enforced",
  "records": [],
  "fingerprint": "<sha256 of the canonical envelope without fingerprint>"
}
```

Canonical JSON uses the existing harness digest convention: sorted object keys,
compact separators, and escaped non-ASCII characters (equivalent to Python
`json.dumps(..., sort_keys=True, separators=(",", ":"), ensure_ascii=True)`),
then UTF-8 encoding with no trailing newline. Set-like lists are serialized in
their canonical order.
Every retained record also has a fingerprint of its complete canonical record
without that fingerprint. Unknown schemas, invalid field types, duplicate record
identities, inconsistent hashes, broken predecessor chains, and unknown fields
are rejected instead of ignored.

The wire schema names are `intent-requirement-revision/1`,
`intent-decision-revision/1`, `intent-test-baseline/1`, and
`intent-test-design-review/2`. Historical `/1` test-review records remain
inspectable and do not silently become `/2` approvals.

### Record fields

All revisioned records carry `schema`, stable `id`, positive integer `revision`,
`previous` (the prior record fingerprint, or `null` at revision one), and their
derived `fingerprint`. New revision numbers advance by one and cite the current
head of the same record kind and ID.
The Allium model's revision reference is the immutable content identity; the wire
counter is a sequence number and the record fingerprint supplies that identity.

| Kind | Additional wire fields |
|---|---|
| Requirement | `scope` (Allium IDs), `definitions` (scope-closure ID to semantic definition hash), `origin` (`kind`, `reference`, `summary`), `outcome`, `assumptions`, and `supplied_by` (`kind`, `id`). |
| Decision | `scope`, `definitions`, `question`, `options` (distinct strings), `requires_human`, `blocking`, `status`, `resolution` (null or `choice`, `rationale`, `supplied_by`), and `reason` (deferral/creation explanation). A resolved choice belongs to the recorded options. |
| Review | `baseline` (baseline content identity), `reviewer` (`kind`, `id`), `verdict`, `checks` (objects with `name`, `result`, `evidence`), `findings`, `human_judgments` (decision record fingerprints), and `summary`. Findings identify source/test references and the problem. |

The baseline is content addressed rather than a numbered revision chain:

```json
{
  "schema": "intent-test-baseline/1",
  "id": "<sha256 of inputs>",
  "inputs": {
    "focus": ["<selected Allium ID>"],
    "scope": {"<closure Allium ID>": "<semantic definition hash>"},
    "targets": {
      "<target ID>": {
        "cwd": "<normalized workspace-relative runner directory>",
        "command": ["<runner command>"],
        "artifacts": ["<declared artifact path>"],
        "bindings": {},
        "checks": []
      }
    },
    "requirements": {"<requirement ID>": "<current record fingerprint>"},
    "decisions": {"<decision ID>": "<current record fingerprint>"},
    "files": {"<test/helper/reconciliation path>": "<sha256>"},
    "test_files": ["<reviewed test path>"],
    "helper_files": ["<reviewed helper path>"],
    "test_author": {"kind": "agent", "id": "<test author>"},
    "reconciliation": "<workspace-relative reconciliation file>"
  },
  "source_commit": null,
  "correction_reason": null,
  "fingerprint": "<sha256 of the complete record without fingerprint>"
}
```

`targets` retains each selected target's runner declaration and bindings/checks
filtered to the selected semantic scope. Every target includes a mandatory `cwd`:
the runner's working directory normalized relative to the workspace root, with
`.` representing that root. It must remain inside the workspace and obey the
existing protected-path and symlink rules. Absolute paths, parent traversal, and
redundant `.` components are not accepted wire forms. Directly submitted baseline
records obey the same rule as CLI-captured baselines. A relocation that changes
this working directory changes baseline identity and currentness even if runner
arguments, artifact names, and file bytes are unchanged.

`artifacts` is an inventory declaration;
implementation artifact contents are not frozen here. The exact bytes of tests,
helpers, and reconciliation are included in `files`. Every selected behavioral
obligation needs requirement linkage and mapped tests; an empty scoped metadata
set cannot pass by vacuity. Supporting nonbehavioral context need not have its
own invented requirement.

`test_files` is nonempty. Test, helper, and reconciliation paths are disjoint and
`files` has exactly their union as its keys. These conditions apply equally to
directly submitted baseline records. Tests/helpers can belong to the target's
existing artifact inventory or be explicit additional dependencies declared by
`--test`/`--helper`; both are frozen. Roles are declared, not guessed from a file
name. The reviewer checks that the actual tests and helpers are covered; this
mechanical inventory cannot prove that no undeclared import influences execution.

The two baseline hashes have different purposes: `id` identifies reviewed inputs
and is what reviews cite; `fingerprint` identifies the retained record including
provenance. `source_commit` is an observed source commit when available. It is not
required to be the later commit containing the baseline, avoiding a commit/hash
self-reference. Final adoption still evaluates its exact candidate commit.

### Commands

```sh
intent advanced review-init --root <workspace>
intent advanced review-record --root <workspace> --record <record.json> --expected <store-fingerprint>
intent advanced review-baseline --root <workspace> --focus <Allium-ID> --target <target-ID> \
  --test <test-path> --helper <helper-path> --reconciliation <reconciliation-path> \
  --test-author <author-ID> --test-author-kind agent --output <baseline.json>
intent advanced review-check --root <workspace> --phase implementation --focus <Allium-ID> --target <target-ID>
intent advanced loop-prepare --root <workspace> --phase propagate <existing arguments>
intent advanced git-init --repository <repository> --require-review <existing arguments>
```

`--focus`, `--target`, `--test`, and `--helper` repeat. Paths in the retained record
are workspace relative. `review-init` explicitly opts in, creates an empty
fingerprinted store, returns it and its digest, and refuses to overwrite an
existing file. `review-record` validates the submitted record, computes a missing
fingerprint or checks a supplied one, checks the expected store digest, and
atomically appends to the fixed store. `review-baseline` captures current inputs
and emits a record for inspection; `review-record` publishes it. None of these
commands stages or commits changes.

The public `review-check --phase` values are `elicit`, `propagate`, `review`, and
`implementation`. The `adoption` boundary is internal to `git-review` and
`git-adopt`, which provide the exact committed candidate, every target included
in its adoption attempt, and all configured required scope/targets. A narrowed
local `review-check` cannot produce an adoption verdict.

`review-check` emits the following shape. Record maps refer to current heads;
`baselines` contains baseline content IDs and `reviews` contains exact review
record fingerprints.

```json
{
  "schema": "intent-review-check/1",
  "status": "blocked",
  "phase": "implementation",
  "focus": ["<selected Allium ID>"],
  "scope": {"<closure Allium ID>": "<semantic definition hash>"},
  "targets": ["<target ID>"],
  "requirements": {"<requirement ID>": "<current record fingerprint>"},
  "decisions": {"<decision ID>": "<current record fingerprint>"},
  "baselines": [],
  "reviews": [],
  "diagnostics": [
    {
      "code": "review_required",
      "subjects": ["<affected Allium ID>"],
      "targets": ["<affected target ID>"],
      "message": "<actionable explanation>"
    }
  ]
}
```

A permitted observation returns exit status 0. An ordinary blocked gate returns
1 and the observation on stdout. Unsupported or malformed inputs return 2 with
an error object whose `code` identifies the failure. Baseline and record creation
reject invalid inputs without a partial store mutation. Output paths may not
overwrite protected source, target, or governance inputs.

The store survives a process restart once atomically written locally. Git
durability begins when the caller commits it. Candidate adoption requires
committed metadata and retains the applicable pins and review references in the
accepted decision. Accepted historical records cannot be rewritten or removed by
the candidate. The user's index and checkout remain unchanged by adoption.

Canonical anchors: `DurableGovernanceRecords.AtomicDurablePublication`,
`DurableGovernanceRecords.GitRecovery`,
`ReviewGovernanceInputs.DeterministicDiagnosticOutcome`.

## 6. Failure handling and recovery

Failures distinguish missing context, malformed metadata, conflicting revision
heads, stale requirement/decision basis, missing baseline, changed reviewed
inputs, missing/nonapproved review, invalid independence metadata, and scoped
human holds. Diagnostics include affected subjects and targets so unrelated work
can continue.

| Diagnostic code | Meaning |
|---|---|
| `review_required` | Required baseline or review approval is absent. |
| `review_stale` | A previously reviewed baseline no longer matches reviewed inputs. |
| `review_not_approved` | A current applicable review does not approve. |
| `requirement_missing` | Selected behavioral scope lacks current requirement linkage. |
| `requirement_stale` | A relevant requirement's definition basis has changed. |
| `decision_stale` | A relevant decision's definition basis has changed. |
| `human_decision_required` | A relevant blocking decision remains open or deferred. |
| `invalid_review_governance` | Malformed record/store, invalid references, duplicate IDs, invalid review or identity metadata, or forbidden policy downgrade. |
| `review_conflict` | Expected metadata revision no longer matches the current store. |
| `review_history_changed` | Candidate history does not extend the accepted record history. |

An append conflict rereads the current store; it does not overwrite the winner.
Recovery validates the complete persisted store before deriving heads. Broken or
partial metadata cannot yield approval. No periodic heartbeat or generic event
stream is required. Gate observations may be retained as ordinary evidence
without adding an independent lifecycle engine.

## 7. Conformance exercises

The following examples exercise canonical rules; they do not replace those rules
or claim completeness. Tests should use public commands and inspect retained
records and actual Git outcomes.

| Case | Stimulus and required observation | Canonical anchor |
|---|---|---|
| RG-01 | Enter implementation with enabled profile and no approved baseline; report the missing review and block. | `CheckImplementationEntry` |
| RG-02 | Request elicitation, propagation, or review before approval; retain access to preparation. | `PermitPreparatoryWork` |
| RG-03 | Current requirements, tests, mappings, independent approval, and no holds; permit implementation. | `ReviewApproval` |
| RG-04 | Edit implementation artifact bytes after approval; test-design approval stays applicable. | `SelectiveFreshness` |
| RG-05 | Edit an unrelated definition or make an unrelated commit; selected approval stays applicable. | `SelectiveFreshness` |
| RG-06 | Change a selected requirement, semantic dependency, or decision basis; old approval becomes stale. | `ScopedRequirementSelection` |
| RG-07 | Change a reviewed test, helper, reconciliation, mapping, or runner declaration; require a new review. | `BaselineCompleteness`, `SelectiveFreshness` |
| RG-08 | Correct a mistaken test without changing Allium; retain old records, new baseline, and new review. | `AppendOnlyRevisionHistory` |
| RG-09 | Self-authored, malformed, incomplete, or nonapproved review; never permit a protected boundary. | `ReviewApproval` |
| RG-10 | Newer review requests changes; an older approval or added approval cannot bypass it. | `ReviewApproval` |
| RG-11 | Open/deferred blocking human decision; hold intersecting work and permit independent work. | `DurableScopedHolds` |
| RG-12 | Attempt to resolve a human-required decision with an agent supplier; reject the record. | `RetainDecisionRevision` |
| RG-13 | Restart while a human hold exists; reload it and remain blocked. | `RecoverDurableGovernance` |
| RG-14 | Two appends use the same expected store revision; preserve one winner and reject the stale writer. | `AtomicDurablePublication` |
| RG-15 | Rewrite/delete an accepted requirement, baseline, or review; reject candidate adoption. | `CandidateAdoption` |
| RG-16 | Passing ordinary target tests but absent review approval; Git review/adoption remain blocked. | `RecheckCandidateAtAdoption` |
| RG-17 | Delete or disable a required profile, or supply only worktree metadata; adoption remains blocked. | `CandidateAdoption` |
| RG-18 | Full committed reviewed candidate with existing evidence/policy gates satisfied; explicit adoption succeeds and retains review pins. | `RecheckCandidateAtAdoption` |
| RG-19 | Run review/adoption and failure paths; preserve the original checkout/index and accepted state on failure. | `CandidateAdoption`, existing Git contract |
| RG-20 | Empty requirement linkage, omitted required target/check, or unresolved closure; block with the actual gap. | `BaselineCompleteness`, `CanonicalCurrentInputs` |
| RG-21 | Governance metadata changes during final witness execution; reject the exact checkpoint even if selected test-design approval remains current. | `WitnessCheckpointIsExact` |
| RG-22 | Submit a baseline directly with no declared tests or inconsistent file roles/pins; reject it even when its digest is internally consistent. | `BaselineCompleteness` |
| RG-23 | Review only Python, then propose a candidate attempt including Python and JavaScript while only Python is configured required; block for JavaScript's missing review. A genuinely excluded, nonrequired target needs no review for that attempt. | `CandidateAdoption` |
| RG-24 | Combine independent current approved baselines to cover all required subject × target pairs; permit and retain every contributing reference. A current broader baseline may serve a narrow request, while a stale broader baseline contributes no partial coverage. | `ComposableApprovalCoverage` |
| RG-25 | Focus directly on a rule governed by a requirement/decision rooted at its refinement; retain requirement linkage and the scoped hold through semantic closure intersection. Changed closure still considers the recorded basis before reporting staleness. | `ScopedRequirementSelection` |
| RG-26 | Relocate an unchanged manifest and target implementation so the runner uses another workspace directory; retain the normalized runner directory in captured and direct-record baselines, and require fresh review after it changes. | `BaselineCompleteness`, `SelectiveFreshness` |

Retain actual structural checks, propagation, independent test-design review,
meaningful red where applicable, green, weed, and witness outputs using the
existing Allium loop. Structural checks and synthetic fixtures do not constitute
a semantic approval or a live-loop witness by themselves.
