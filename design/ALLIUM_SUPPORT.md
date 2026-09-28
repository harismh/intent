# Allium support handoff

```mermaid
flowchart LR
    source["Allium source"] --> obligation["Allium obligation reference"]
    obligation --> mapping["Explicit native case mapping"]
    mapping --> review["Independent review"]
    mapping --> observed["Target observation"]
    review --> assessment["Current support assessment"]
    observed --> assessment
    assessment --> adopt["Explicit Git adoption"]
```

Allium owns elicitation, propagation, drift reasoning, loop routing and witness.
The harness preserves their scope and provenance. The pinned upstream skills and
schemas are unchanged. Prefer an upstream reconciliation export when one exists;
the current propagation schema contains aggregate counts and file hashes, but
not every covered obligation-to-case link. The sidecar below retains that
already-performed work. It is a tool/agent output, not another authored spec.

## References and explicit mappings

`intent advanced requirements --project project.json` emits `obligation_refs`.
Each reference carries subject ID, obligation ID, definition and closure hashes,
source anchor and origin. `allium-plan` identifies an upstream obligation.
`declaration-review` is the existing whole-declaration review boundary; it does
not enumerate prose claims or establish semantic completeness. References are
revision-specific: duplicate upstream IDs are disambiguated within that revision,
not guessed to retain identity across changed planner output.

`intent tests` accepts repeated `--covers OBLIGATION=CASE` for its selected
candidate. Without finer links, cases propose only `behavior` for that candidate.
Dependencies and machine obligations require explicit links. For cross-declaration
mapping, the host generates this sidecar and passes `--reconciliation FILE`:

```json
{
  "schema": "intent-reconciliation/1",
  "target": "TARGET_ID",
  "source": "Description of the propagation artifact or explicit mapping action",
  "mappings": [
    {
      "subject": "SUBJECT_ID",
      "against": "CURRENT_CLOSURE_SHA256",
      "obligation": "OBLIGATION_ID",
      "case": "NATIVE_CASE_ID"
    }
  ]
}
```

The example uses placeholders; the host copies IDs and hashes from requirements.
The declared `--case` identities bound admissible mappings. Targets, subjects,
obligations and revisions are validated before writing. Multiple links express
many-to-many support for every mapped adapter. A native case can support multiple
subjects and obligations. Generated mapping IDs identify subject/case links;
`cases` retain the real native identities. The intent JSON request dispatches each
real case once with its mapping context; observations count native executions,
while evidence records retain each mapping independently. Changing a subject or
its mapping invalidates that support without inventing another test case.
The source label is attribution, not authentication that a phase ran. Retain
native phase output separately through the existing `core phase` interface.
Aggregate counts never generate the missing semantic links.

Missing links are inspectable in `review` but cannot be approved. Missing
implementation is not missing coverage: a correctly mapped test may fail.
Unmappable constructs and infrastructure gaps remain Allium phase findings;
there is no harness exemption that silently declares an obligation inapplicable.

## Meaning and decisions

Native requirement records accept optional `relationships`, each containing
`behavior`, `outcome`, and `assumptions` (Allium subject IDs). Any number of
relationships can share a behavior or outcome; all endpoints become captured
canonical definition inputs. The record summary explains the judgment, and its
record revision supplies provenance. The existing daily selection command still
selects a candidate in one choice group; these wider relationships do not create
another choice or change adoption. Use the existing advanced `core record` API
for relationships outside the daily selection action.

Allium remains the place for observable numeric precision, rounding, Unicode,
time, ordering and errors. Preparation asks the host to clarify relevant boundaries
there. Rust, JavaScript and other targets implement and test their own semantics.
No semantic bridge or target implementation is embedded in the harness.

## Retention, assessment and recovery

New mapping plans are producer-owned immutable `support_plan` records in
`intent-records/`, with content-addressed bodies and compare-and-swap publication.
The local support file caches plans and reviewer inspections. Native plan heads
win over cache contents, and deleting the cache cannot erase retained plans.
Legacy caches remain readable until the next explicit mapping write migrates them.
Existing review compatibility projections remain imports/exports of native
judgments; this change does not create a second review authority.

Status and explorer consume `intent-support-assessment/1`: exact graph, target
and store pins; obligation links; review state; observed outcome/currentness;
and relationships. Its `coverage` summary separates Allium planner obligations
from whole-declaration semantic review, with distinct mapped, reviewed and passing
counts. These count obligation/target pairs, not native executions. Prose annotations
are not enumerated as individually covered invariants: `individual_prose_coverage`
remains `not-established`, including when every planner obligation is mapped.
Accepted history is reported separately by status and the
explorer; the assessment points to that accepted basis. Proposed, reviewed, passing and adopted are
separate dimensions. Acceptance checks this support view before the existing
Git, governance and loop-receipt gates. Graph exports also carry obligation and
support-mapping nodes. A source link remains navigation, not evidence of support.

Mapping publication spans a generated manifest, reconciliation, baseline and
native plan. A local journal fences other daily mutations after interruption.
Repeat the same `intent tests` arguments to finish; status remains readable and
cannot report partially published support as passing. This is recoverable
publication, not a filesystem-wide transaction. Do not remove the journal to
bypass the fence. Core record writes retain their existing revision preconditions.

Freshness retains the existing behavior/navigation/execution/publication split.
Dependency resolution stays conservative where upstream does not supply precise
semantic edges; this integration does not claim finer dependency precision.

## Verification scope

Rust integration tests exercise a shared finite integer-cents Allium contract
against independent Rust and JavaScript assertions, target-specific invalidation,
source changes, cache loss, invalid mapping rejection and source-pinned many-to-many
relationships. Reviews in these fixtures are synthetic protocol tests, not live
Allium semantic judgments or a general proof of conformance.
