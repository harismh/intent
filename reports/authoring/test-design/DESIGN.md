# Independent authoring-path test design

Status: independent tests authored and compiled before runtime implementation.
The final command boundary is `design/authoring/COMMANDS.md`; baseline-v2.json
retains all test/fixture/source hashes pending independent review. The thirteen
CLI groups and ten native fixture cases are reconciled in RECONCILIATION.md.

The active primary source is `specs/harness/authoring.allium`; the earlier
`design/authoring/authoring.allium` remains a broader experience proposal. The official Allium
planner and model commands currently report no diagnostics and no extracted
obligations/model for its prose contract invariants. That is a tool limit, not
proof of completeness. This design manually reconciles observable obligations.

## Test boundary

New Cargo integration tests invoke the real `intent` executable through the
public authoring commands. Fixture I/O creates only ordinary Allium, native target
tests/implementation and optionally a human guide. The ordinary-path fixture has
no helper for constructing JSON requests, catalog entries, bindings, hashes or
review records. JSON output may be read as a diagnostic observation; generating
it is the harness's responsibility. Boundary fixtures may deliberately create an
existing catalog or malformed supporting record, and are labelled separately.

A synthetic local contributor identity proves role-distinction enforcement, not
human authentication or reviewer competence. An actual independent reviewer must
inspect these tests before runtime implementation begins. CLI output assertions
check concrete meaning and actionable state, not exact editorial wording.

## Discriminating policy fixture

The shared intent is that invoice totals reflect the billable lines. Candidate
contracts retain distinct behavior under decimal half-up rounding to two places:

| Inputs | Round each line, then sum | Sum exact lines, then round |
| --- | --- | --- |
| `0.005, 0.005` | `0.02` | `0.01` |
| `1.004, 2.004` | `3.00` | `3.01` |
| empty | `0.00` | `0.00` |
| 100 × `999999.999` | `100000000.00` | `99999999.90` |

Actual native unittest assertions use Python's standard-library Decimal and fixed
expected amounts, import separate implementation functions, and also exercise
empty and ordinary values. Results must retain decimal exponent -2. The fixture
domain has at most100lines, each≤1000000 with≤3fractional places; out-of-domain
validation is unspecified. A wrong-policy mutation must fail at least one actual
assertion. Python is a configured target dependency for this finite trial, not a
new harness runtime dependency. Product tests inspect recorded native results;
a shell-success echo or planner obligation count is insufficient.

## Coverage goals for the bounded slice

1. Unambiguous Allium discovery and bounded explicit target setup require no manual
   machinery files and execute no guessed command. Existing catalogs survive.
2. A shared source intent retains two reviewed candidate source anchors and their
   distinguishing behavior. Before choice, ordinary output has a policy question
   and source context; preparatory discovery/review remains available.
3. Explicit implementation choice preserves its unselected alternative and never
   implies implementation adoption. Unknown or noncandidate selections reject
   without silently changing the choice.
4. The actual assertion, helper, runner, mapping and uncovered claims are reviewable
   before approval. Approval requires a distinct reviewer and current captured
   inputs. Leaving the question open or requesting changes does not create approval.
5. Relevant source, test, helper or runner edits require scoped re-review. Ordinary
   implementation edits do not invalidate the meaning of a test design; they do
   invalidate final implementation evidence.
6. Actual verification executes the configured target and records a discriminating
   failure when implementation uses the wrong policy. Successful verification alone
   leaves adoption untouched.
7. Explicit acceptance goes through the existing Git authority, requires its review
   and evidence gates, and remains distinguishable from candidate selection.
8. Switching selection explains affected support and required action. Prior choice,
   acceptance and observed runs remain inspectable with their original basis.
9. Ambiguous setup and moved declarations produce concrete source choices or
   actionable reasons. Stable identity is preserved only when justified. No
   automatic equivalence or direct control-file repair is required.
10. Stale review/recovery remains actionable and does not bypass the existing
    revision/currentness/process fences.

This is not a claim that every general authoring invariant is fully automatable.
Human judgment of meaning, universal layout migration, interrupted live-host
recovery, and live-agent usability need separate scoped evidence. Final
reconciliation will distinguish the committed bounded contract from explicitly
future requirements and existing retained boundary tests.

## Live-agent trial design

After the public path and tests are frozen and implemented, a separate live agent
receives only the task, ordinary guide, Allium source and configured target context
in a disposable Git repository. It first leaves the rounding choice open, shows
both candidate outcomes, prepares actual test design for review, explicitly
chooses one trial policy, verifies and follows the existing acceptance gate. A
second trial action switches choice and explains consequences without editing
machinery. Actual commands and authored files are retained, with a separate
counter for human judgments, mechanical calls and recovery interventions.

The deterministic integration suite demonstrates command behavior. Only retained
live-session actions demonstrate that an agent could discover and use the path.
Time measurements come from captured process clocks; no estimated latency or
retrospective phase history will be presented as observed evidence.
