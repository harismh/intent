# Source-to-test reconciliation

The design uses the checked canonical source `specs/harness/rebuild/core.allium`,
SHA-256 `55d941ecb504639fbf52c44642066db1b926b53f6ee27aaaeae5ba09f46e25d6`.
The exact snapshot and official `plan`, `model`, and `analyse` results are retained
beside this document. `SOURCE_RECONCILIATION.json` maps every planner occurrence,
31 contract annotations, and 17 rules to the related public tests and their limits.
`MATRIX.md` records the assessment-derived positive and negative controls.

The current design has 53 executable Rust test groups in 19 files, with one shared
fixture helper. A lexical count finds 443 Rust assertion macros, including helper
and loop bodies. It excludes embedded Python assertions and is not an executed
assertion count. The official planner reports 171 occurrences with 171 distinct
IDs. Its declaration, field, equality, and predicate rows are different units from
native tests, manual behavioral controls, and assertions. A related-test mapping
does not prove an internal declaration or every branch exhaustively covered.

| Assessment concern | Public controls |
| --- | --- |
| Findings and purpose | Findings persist through restart and green verification; explicit implementation/intent-change resolution, deferral, supersession, and fresh adverse evidence; typed task completion and actual accepted work |
| Recorded observations | Real native unittest execution, exact retained output, unknown versus zero counts, timeout and cessation, forged observations rejected, exact phase bodies and submitted-result provenance |
| Shared dependencies | Mandatory inputs, whole broad-review freshness, exact subject–target pairs, current contradictory heads, one native approval at ordinary gates, checked compatibility projection, native-only Git enforcement |
| Retrieval | Immutable query snapshots, current evidence and actionable blockers, exact scoped findings, byte limits, bound cursors, complete cache delivery, source and body tampering |
| Native and host boundary | Typed admission, immutable concurrent publication, exact references, protected raw and resolved paths, external-store outputs, actual executable selection; unchanged process-control regression cases |
| Ordinary work | Targetless elicitation, actual mapped native case identities, configurable execution, stable identity through an explicit move, actual host launch/resume and Git task completion |
| Canonical ownership | Exact source projection, safe explicit authority inventory, generated-text drift, unknown/duplicate ownership rejection; source reconciliation separate from planner totals |
| Application exercise | Maintained Python and JavaScript currency regression; separately reviewed disposable application trial with ambiguity, correction, requirement change, interruption and exact acceptance |

The original 205 case identities and their imported test/fixture bytes come from
Git commit `ec6625e0894fa68d95a28b0a792014023d5b5922`. The new preservation
runner uses the existing thin native facade. It does not normalize changed
behavior or expand historical document freeze chains. Eighteen concrete original
case references in the JSON reconciliation were checked against that exact
205-case inventory. They include policy weakening, stale receipts, unresolved
catalogs, broad reviews, pair coverage, runner directories, terminal revival,
escaped descendants, and uncertain process identity.

Exact-deadline counterexamples belong to the earlier application trial, outside
that 205-case harness inventory. The unchanged historical replay was run again
after checking its inputs against the immutable commit. The source control
passes; the reviewed tests reject strict-greater and hardcoded-zero interpretations
as expected. `deadline-replay/run.json` retains the actual invocation and byte
pins. This is supplementary test-design evidence from explicitly hypothetical
implementations, not a native target implementation result. Maintained arithmetic
tests preserve exact decimal examples; this report does not claim to replay every
earlier rounding-policy experiment.

Independent review records pin the test files and each narrow amendment. Syntax
compilation succeeds for all groups. Approval, compilation, semantic failure,
passing execution, and application-trial completion remain separate facts; the
final execution reports must supply the latter observations against a stable
binary. No implementation pass is inferred from a test's existence.

The finite design has these explicit limits:

- Related public behavior does not establish every internal value's equality,
  enum, field, or grammar property. There is no parallel test state machine or
  private implementation oracle.
- Cached reads are checked for no repeated official CLI work. Absence of an
  in-process graph reconstruction requires independent implementation review.
- Reviewers and decisions in fixtures are locally asserted identities. Pinned
  schemas and phase results do not authenticate agents or establish semantic
  adequacy by themselves.
- The application trial uses a deterministic real process host fixture. Live
  model ability, human latency, actual model tokens, and organizational outcomes
  remain unmeasured.
