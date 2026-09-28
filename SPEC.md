<!-- Generated from specs/harness/service.allium; edit the Allium source. -->

# Allium-driven Intent Service Specification

Status: preserved service semantics, with current extensions in the rebuild contracts.
Current entry-point contract: [Rust-only promotion](specs/harness/rust-only-promotion.allium).
The earlier Python implementation is a historical reference, outside the active runtime.

## 1. Purpose and scope

This service connects authored Allium behavior to organizational goals, independent
implementations, observed tests, and explicit accepted revisions. It answers what is
specified, what is bound to code, what has been tested against which revision, and what
has been adopted. A candidate may remain useful while incomplete.

Allium is the sole behavioral authoring language. The service does not define another
expression language or compile Allium into an executable runtime. Target implementations
and their ordinary tests may use any language that implements the runner protocol below.

This document is generated from `specs/harness/service.allium`. Its contract annotations
retain the service requirements and their established conformance identifiers. Allium
modules listed by `authority.json` own behavior; Markdown describes interfaces and usage.
The rebuild modules explicitly extend task completion, recording, freshness and delivery.
Annotations require source review: a parsed invariant is not an executed proof.

## 2. System model

The pipeline is:

```text
Allium source + organizational catalog
    -> official Allium Tools -> versioned AST and dependency graph
    -> reviewed target bindings/tests -> observed evidence and coverage
    -> proposal + current Git basis -> review -> explicit adoption commit
```

The graph combines four distinct provenance categories:

- Authored: Allium definitions, organizational goals, bindings, and proposals.
- Derived: dependency closures, generated obligations, assessments, and work.
- Observed: target test results against pinned inputs.
- Decided: adopted selections and their Git history.

None of these categories can stand in for another. A clean specification is not a passing
implementation, and passing tests do not select an organizational policy.

**[ONLY-01]** Active behavioral input MUST be Allium. The service MUST reject legacy native
semantic profiles, expression-bearing target manifests, and old evidence/registry schemas.
Historical source may be kept in an archive, outside the active authoring and execution path.

## 3. Allium frontend

### 3.1 Tool ownership and payload

**[ALLIUM-01]** The adapter MUST use the pinned official Allium parser, through its CLI or
the official Rust parser crates at the same locked revision plus the same reviewed,
checksum-pinned upstream patch series, and preserve
each complete upstream declaration AST. The Rust adapter MUST identify in-process parsing
and the exact pinned crate-source fingerprint separately from retained CLI provenance.
Parser byte spans MUST remain recoverable as source
provenance. Nested conditions, invariants, questions, and expressions MUST NOT be flattened
into a second behavioral language.

**[ALLIUM-06]** The adapter MUST validate project fields, identity mappings, CLI version, and
upstream JSON. Unsupported versions and invalid configuration MUST fail explicitly. Output
paths MUST NOT overwrite captured sources, project/catalog inputs, or the tool binary.

The project schema is `intent-allium-project/1` with exactly `schema`, `namespace`, `files`,
`identities`, and `catalogs`. Paths are relative to its directory. The pinned semantic profile
is `allium-ast-3.6.1/1`; the historical Python producer is `intent-allium-adapter/0.6`
and the native Rust producer is `intent-allium-adapter/0.8`. Official CLI commands remain
the boundary for checks, analysis and plans whose stable crate APIs are unavailable.
The producer change MUST NOT relabel old evidence or change semantic AST hashes.
See [ALLIUM_SPEC.md](ALLIUM_SPEC.md) for selectors and tool provenance.

### 3.2 Identity, sources, dependencies

**[ALLIUM-03]** Explicit selector mappings MUST preserve logical IDs across declaration or
file renames. Unmapped declarations receive namespace/path/selector IDs. Catalog goals and
refinements MUST refer to these identities without redeclaring behavior. Similar names MUST
NOT be treated as proof of semantic equivalence.

**[ALLIUM-04]** Semantic hashes MUST exclude parser spans and source formatting. Source
fingerprints MUST retain captured bytes. Behavior changes MUST affect the relevant dependency
closure; independent modules MUST retain their semantic hashes. Identity continuity does not
imply that two changed ASTs have the same meaning.

**[ALLIUM-02]** Local imports MUST be discovered within the project root. The prototype MUST
retain the complete connected module/import component as conservative dependency context.
Cycles MUST terminate. Unavailable, remote, or outside-root imports MUST remain explicit
unresolved references; the adapter MUST NOT fetch them implicitly.

**[ALLIUM-05]** Parse/check/analysis failures, open questions, deferred behavior, and incomplete
translation MUST remain inspectable and MUST prevent affected meaning from appearing resolved.
A partial parse MUST NOT become an empty successful specification. The current frontend
conservatively marks all definitions unresolved when reference extraction is incomplete.

**[ALLIUM-07]** Structural checks, analysis findings, and generated test plans MUST remain
derived information. They MUST NOT create passing implementation evidence.

**[ALLIUM-08]** Committed imports MUST read exact Git blobs, pin full commit identities, and
preserve the user's working tree and index.

## 4. Organizational catalog and graph meaning

`intent-catalog/1` contains `goals` and `refinements`. A goal has `id`, positive `revision`,
and prose `meaning`. A refinement adds `goal` and a nonempty `obligations` array referencing
Allium behavioral declarations. `name` and `questions` are optional. Catalogs express purpose
and alternatives; they MUST NOT define executable conditions or expected return values.

A refinement `refines` its goal and `specifies` its obligations. Obligations are `motivated-by`
the goal. These relationships participate in closure hashes, so changing governing purpose
can invalidate a reviewed test interpretation. The reverse `alternative` edge is navigational.

A stable logical concept can have multiple content-addressed definitions. A definition's own
hash covers its versioned semantic body and canonical relationships. A resolution's closure
hash covers its dependency closure in one candidate or accepted context. A graph fingerprint
identifies a specific export, including its provenance. These hashes serve different purposes.

## 5. Target implementation and verification

### 5.1 Target manifest

**[TEST-01]** Implementations MUST declare their bindings and ordinary test commands in
a versioned `intent-targets` manifest. Test mappings MUST reference Allium obligation
identities and generated coverage IDs. They MUST contain no executable assertions or
behavioral expressions.

The top-level object contains exactly `schema` and a nonempty `targets` array. Each target
contains exactly `id`, `command`, `artifacts`, `bindings`, and `checks`:

```json
{
  "schema": "intent-targets/2",
  "targets": [{
    "id": "python",
    "command": ["python3", "implementations/python/python_tests.py"],
    "artifacts": ["implementations/python/python_app.py", "implementations/python/python_tests.py"],
    "bindings": {"billing.issue": "python_app.issue_invoice"},
    "checks": [{
      "id": "billing.issue",
      "intent_id": "billing.issue",
      "covers": ["behavior"],
      "against": "<reviewed 64-character Allium closure hash>"
    }]
  }]
}
```

This is a shape example; actual mappings must include the current generated coverage IDs.
`command` is an argument array, executed without a shell in the manifest directory.
`artifacts` MUST name the implementation and test inputs needed to reproduce results, all
within that directory. Bindings are declared code references, not inspected conformance.
Target fingerprints cover manifest configuration and the bytes of declared artifacts.
The service cannot discover undeclared runtime dependencies; authors must include them or
accept that limitation when reviewing evidence.
`intent-targets/4` adds a required `artifact_links` array to each target. A link
declares `role: "implementation"` with `intent_id`, `path`, and one-based `line`,
or `role: "test"` with those fields plus `check_id`. The path MUST be a declared
target artifact, and the referenced binding or check MUST exist in that target.
Version 4 may also include the version 3 native `runner`. Links are explicit
navigation declarations included in the target fingerprint and in a captured
test baseline; they do not assert conformance or test adequacy. Allium propagation
supplies generated test paths and hashes, but not a per-obligation location. A reviewer
must explicitly map exact code and test locations when they are known; the
harness MUST NOT infer them from filenames or symbol spelling.

**[TEST-03]** Each check MUST pin the Allium closure reviewed by its author in `against`.
Verification MUST block mismatched pins and MUST NOT refresh them automatically. A generated
review template is not reviewed tests or evidence. A behavior change requires review of test
adequacy and explicit mapping updates; comment-only edits do not change this semantic pin.

**[TEST-06]** Requirements output MUST distinguish declarations eligible for target bindings
and catalog obligations from declarations retained only as context. Unsupported target
bindings MUST identify the target, offending ID and declaration kind. Actor predicates remain
in Allium and MUST be reviewed through their governing rules/surfaces; discovery is not
permission to bind every graph node.

### 5.2 Coverage

The service derives a `behavior` obligation for each behavioral declaration, plus upstream
`allium plan` obligations attached by source span to their smallest enclosing behavioral
declaration. Duplicate upstream IDs in a module receive occurrence suffixes so none is lost.

**[TEST-04]** A declaration MUST receive `passing-tests` only when it is bound, has nonempty
mapped tests, every mapped test has current passing evidence, and their union covers every
required coverage ID. Empty suites and partial coverage MUST NOT pass vacuously.

Coverage is an author's claim that a test addresses an obligation. The service validates the
mapping and observed result, not whether the test is logically sufficient. Assertions live
in target tests and derive their expected behavior from Allium. The service reports this
limited scope explicitly.

### 5.3 Runner protocol

**[TEST-02]** Verification MUST execute independent target test programs and record their
actual outcomes. A target defect MUST produce failing evidence for that target. The reference
fixture MUST exercise Python and JavaScript implementations, including exact decimal totals.

The service sends one JSON request on stdin:

```json
{
  "schema": "intent-test-request/1",
  "request_id": "<fresh nonce>",
  "checks": ["<manifest check objects>"],
  "definitions": {
    "billing.issue": {
      "body": "<canonical Allium semantic body>",
      "closure_hash": "<hash>",
      "requirements": ["<derived obligation objects>"]
    }
  }
}
```

The runner writes exactly one JSON result on stdout:

```json
{
  "schema": "intent-test-results/1",
  "request_id": "<the supplied nonce>",
  "results": [{"check_id": "billing.issue", "outcome": "passed", "details": "Assertions passed"}]
}
```

Runner outcomes are `passed`, `failed`, and `skipped`. The service maps them to
`passing-tests`, `failing`, and `blocked`. Diagnostic output can use stderr. The request's
AST is context for a target harness; the fixture dispatches ordinary assertions and does
not evaluate Allium expressions.

**[TEST-05]** Invalid manifests, missing artifacts/bindings, unresolved mapped subjects,
malformed output, mismatched nonces, missing/extra/duplicate results, timeouts, unexpected
exit status, or artifact mutation during execution MUST NOT produce passing evidence.
Skipped tests MUST be blocked. The compatibility runner defaults to 10 seconds per target; the current runner profile
allows an explicitly configured timeout. Exit 0 or 1
is accepted only with valid results; a nonzero exit with all passing results is blocked.
A suite-level preflight failure blocks all mapped checks in that target.

## 6. Evidence, assessments, and work

Evidence uses `intent-evidence/2`, method `target-tests`. Each record identifies a target,
check, Allium subject, reviewed closure, check mapping, required coverage set, reported
coverage, outcome, and details. The envelope records target, frontend, and verifier
fingerprints and a summary consistent with its records. Git evidence additionally pins its
source commit and registry configuration.

**[EVID-01]** Evidence MUST be current only when the subject closure, reviewed check mapping,
required coverage set, target configuration/artifact bytes, upstream tooling, and verifier
source all match the current inputs. Implementation/test/tool edits MUST stale prior evidence.

**[EVID-02]** Evidence validation MUST reject duplicate observations and inconsistent records.
An observation for one subject, check, or closure MUST NOT certify another. Stale observations
may remain in history but MUST NOT establish current satisfaction.

`intent-status/2` separates specified meaning, declared binding, evidence, freshness, and
adoption. It lists missing coverage and stale checks. `intent-work/2` derives clarification,
binding, repair, coverage, verification, refinement-selection, and policy-review work.
A binding is an implementation claim. A passing result is a scoped observation. Neither
proves a prose goal, completeness, production persistence, or target-app authorization.

## 7. Generated graph and agent retrieval

**[GRAPH-01]** `intent-context-graph/2` MUST preserve typed identities, contextual edges,
source provenance, authored/derived/observed/decided distinctions, and deterministic content
identities for unchanged inputs.

**[GRAPH-02]** Alternative refinements MUST remain open until explicitly selected. Accepted
and candidate definitions MUST coexist with their own contexts. Removing an accepted goal
from the candidate MUST leave policy-review work rather than erase the accepted obligation.

**[GRAPH-03]** Graph validation MUST check content identities, endpoint types, closure
consistency, and observation-to-subject/closure links. Altered or misattached observations
MUST fail validation or remain unmatched. Integrity validation MUST NOT claim authenticity
or adoption authority.

**[QUERY-01]** Context retrieval MUST traverse context/definition pairs until its semantic
closure terminates, with purposes `design`, `implementation`, `policy`, `impact`, or `history`.
Relevant conservative import context MUST be retained, and independent modules excluded.
Candidate and accepted histories MUST remain distinguishable.

**[QUERY-02]** A bounded or unresolved traversal MUST expose its frontier and coverage state.
An agent packet MUST pin the graph fingerprint and accepted basis, have no adoption/merge/
deployment/external-action authority, and become stale when those pins change.
The full wire details are in [GRAPH_SPEC.md](GRAPH_SPEC.md).

**[QUERY-03]** Compact retrieval MUST preserve the selected purpose, graph/basis pins,
read-only authority and semantic completeness while delivering an index and references
instead of embedded bodies and provenance payloads. Every selected node, contextual edge,
scope ID and frontier item MUST remain retrievable exactly from that graph. Index labels
are navigation hints, not behavioral summaries or a replacement for canonical Allium.

**[QUERY-04]** Compact packets and retrieval pages MUST respect their declared UTF-8 JSON
byte budget, including the envelope and trailing newline. Pagination MUST make progress
without omissions or duplicates, bind cursors to their graph/query/resource, and reject
stale pins, altered packets and invalid budgets/cursors. Large individual nodes MUST be
retrievable as lossless JSON-text chunks. A budget too small for an envelope or indivisible
list entry MUST fail explicitly. Delivery pagination MUST NOT imply an incomplete semantic
closure, and finishing delivery MUST NOT hide an unresolved or truncated closure.

## 8. Git review and adoption

Git is the sole accepted-state backend. `intent-git-registry/2` configures `scope`,
`accepted_ref`, `project`, `manifest`, `required_goals`, `required_targets`, and
`authority: local-repository-access`. Configuration lives in the repository's Git metadata.
Accepted commits include `.intent/accepted.json` with `intent-basis/2`; this is service
metadata, not a behavioral language. The dedicated ref defaults to `refs/heads/intent-accepted`.
Initialization records an empty selection at revision zero; it does not adopt behavior.

**[GIT-01]** Candidate evaluation MUST use exact committed tree/blob bytes, including Allium
imports, catalogs, manifests, and artifacts. Git export-subst/export-ignore attributes MUST
NOT alter inputs. Both SHA-1 and SHA-256 repositories MUST be supported. Snapshot materialization
rejects symlinks and submodules in this prototype.

**[GIT-02]** Review/adoption MUST preserve the user's checkout, current branch, and index.
Adoption MUST advance the accepted ref using compare-and-swap against the reviewed basis.
Concurrent accepted updates and replayed attempts MUST be rejected. Initialization MUST NOT
replace existing accepted state.

**[GIT-03]** `intent-attempt/3` MUST pin the current basis, exact source commit, graph,
configuration, target fingerprints, and proposed selections. Evidence MUST match the same
source/configuration snapshot. Review MUST rebuild the candidate from committed Allium.

**[ADOPT-01]** Passing tests and reviews MUST NOT advance accepted state. Only explicit
`git-adopt`, after repeated review, may write the adoption decision and accepted revision.
Adoption records the reason and local Git identity; it does not deploy or merge application code.

**[ADOPT-02]** A change to selected behavioral or organizational meaning, or selected
refinements, MUST require a `policy` attempt. An `implementation` attempt may update target
artifacts while retaining the selected policy. Green tests MUST NOT bypass this distinction.

**[ADOPT-03]** Review MUST require one refinement per current catalog goal, retained required
goals and targets, resolved selected meaning, and current passing evidence with full declared
coverage for every selected Allium obligation on every candidate target. A candidate MUST NOT
shrink configured review scope to obtain adoption.

Run the workflow in a repository with the project and target files committed:

```sh
bin/intent advanced git-init --repository . --project examples/billing/project.json --manifest examples/billing/targets.json --scope billing --required-goal billing.goal.issue --required-goal arithmetic.goal.exact --required-target python --required-target javascript
bin/intent advanced git-propose --repository . --candidate HEAD --kind policy --select billing.goal.issue=billing.refinement.issue --select arithmetic.goal.exact=arithmetic.refinement.sum --output /tmp/attempt.json
bin/intent advanced git-verify --repository . --candidate HEAD --output /tmp/evidence.json
bin/intent advanced git-review --repository . --attempt /tmp/attempt.json --evidence /tmp/evidence.json
bin/intent advanced git-adopt --repository . --attempt /tmp/attempt.json --evidence /tmp/evidence.json --reason "Accept reviewed Allium behavior"
bin/intent advanced git-graph --repository . --candidate HEAD --evidence /tmp/evidence.json --output /tmp/accepted-graph.json
bin/intent advanced git-show --repository .
```

Git provides immutable object identity and version history. Repository access provides local
authority. This service does not verify signatures, authenticate author strings, configure
remote protection, or trust exported JSON as an authorization capability.

## 9. CLI and failure handling

**[CLI-01]** Active behavioral commands MUST accept Allium projects. Source, catalog,
manifest, declared artifact, and tool inputs MUST be protected from output overwrites.
Verification MUST return failure for uncovered or untested declarations.

The `check` command MUST return a nonzero status when its structured diagnostics contain
unresolved meaning, including unsupported catalog obligations, even when mapped target tests
pass. Warning-only diagnostics MUST NOT be treated as unresolved by this exit policy.

**[CLI-02]** Git commands MUST protect committed source inputs and Git metadata before any
mutation, and expose the full Allium proposal/verification/review/adoption workflow.

Commands: `lower` (`allium-lower` alias), `requirements`, `verify`, `check`, `plan`, `graph`,
`module-check`, `module-graph`, `graph-check`, `trace`, `context`, `context-read`, `context-check`, `git-init`,
`git-propose`, `git-verify`, `git-review`, `git-adopt`, `git-graph`, and `git-show`.

The optional [review governance profile](REVIEW_GOVERNANCE.md) adds `review-init`,
`review-record`, `review-baseline` and `review-check`, an implementation-entry phase guard,
and the `git-init --require-review` policy. Its canonical behavioral contract is
[review-governance.allium](specs/harness/review-governance.allium). The guide defines the
wire representation and links the conformance cases to those Allium rules. Enabling this
profile adds review prerequisites to the existing verification and adoption gates.

Exit 0 means the requested operation completed. Exit 1 means an incomplete frontend export,
insufficient verification, stale context, or blocked review/adoption. Exit 2
means invalid input/configuration, tooling/I/O failure, or an unsafe output path. Inspection
commands can return 0 while reporting unresolved work. `module-check` and `graph-check`
validate wire integrity, not behavioral adequacy.

## 10. Validation and migration

Current conformance uses the reviewed [Rust-only promotion profile](reports/rust-only-promotion/)
for native real-tool integration, target verification, Git adoption, graph, retrieval and
the later review/work interfaces. The old direct Python-engine runner is archived.
The Rust test suite and ordinary target verification exercise selected requirements
and failure modes. They are not formal proof of this specification or arbitrary
target correctness. The pinned Allium skills drive semantic convergence; the
harness retains their evidence and keeps Git adoption explicit.

The pre-0.6 parser, evaluator, examples, tests, and historical reports are archived together.
Old evidence, contexts, and accepted registries MUST NOT be relabeled as Allium evidence or
silently adopted. Migrate behavior to Allium, review real target tests, and explicitly establish
new accepted state. See [MIGRATION.md](MIGRATION.md).

Out of scope: automatic code generation, formal proof checking, fine-grained upstream symbol
resolution, durable simulation/event storage, distributed runner attestation, and application
deployment. These can be separate consumers or extensions of the generated graph.


## 11. Workspace conventions and discovery

The service SHOULD recommend bounded-context folders, cohesive lifecycle modules, canonical
shared concepts, explicit imported contracts, runtime reading paths, scoped quality constraints,
and linked ADRs. These conventions do not add a behavioral language. Details and defaults are
in [WORKSPACE_SPEC.md](WORKSPACE_SPEC.md).

**[WORK-01]** Discovery MUST be read-only and advisory. It MUST report Allium locations,
project/target candidates and native implementation configuration hints without executing
inferred commands or assigning adoption status.

**[WORK-02]** Explicit workspace roots and project/manifest choices MUST override conventions.
Multiple candidates MUST remain explicit when no selection is available. Inputs MUST stay
inside the workspace; ignored trees and symlink traversal MUST NOT enter inferred scope.
Discovered-but-unlinked specs and loaded imports outside discovery roots MUST remain visible.

**[WORK-03]** Alternate views and linked Markdown decisions MUST refer to canonical Allium
identities and source anchors. Navigation MUST NOT change behavioral hashes, import semantics,
refinement selection or adoption. Scoped retrieval MUST NOT expand unrelated behavior merely
because one guide links multiple contexts.

**[WORK-04]** Scaffolding MUST require a new or empty directory, preserve existing files, and
represent incomplete behavior with an explicit Allium question. It MUST NOT invent passing
implementation evidence.

## 12. Upstream workflow host boundary

The harness hosts the native Allium workflow through a request/checkpoint/receipt contract.
Allium remains responsible for phase routing, semantic judgments, iteration state and witness.
See [WORKFLOW_SPEC.md](WORKFLOW_SPEC.md) for the pinned resource and native schema contract.

**[LOOP-01]** Workflow resources MUST be pinned independently of the CLI and checked against
their recorded hashes. Native handoffs MUST validate against the pinned upstream schemas;
unsupported fields, types and evaluated schema keywords MUST fail explicitly.

**[LOOP-02]** Prepared host requests MUST identify the goal, selected targets, project,
pinned upstream entry point and scoped read-only context. Preparation MUST NOT claim to have
launched an agent, run verification or performed the upstream semantic phases.

**[LOOP-06]** Loop preparation and the final checkpoint MUST run context preflight over the
current selected scope and reject incomplete/unresolved context. A changed candidate MUST
be checked again at checkpoint time; a previously valid request is not ongoing readiness.
Unresolved meaning outside the selected semantic closure MUST NOT block a ready slice.
This check does not run target tests or establish test adequacy.

**[LOOP-03]** A pre-witness checkpoint MUST bind source bytes, target artifacts, logical scope,
CLI, workflow and verifier versions, and native ledger/trace records. Input or artifact changes
during witnessing MUST prevent ingestion as current. Retained observations MUST become stale
when their captured inputs change. Stale loop results MUST NOT certify new definition versions.

**[LOOP-04]** Ingestion MUST retain native records, reject malformed records, block empty or
contradictory success claims, compare generated-test baselines and rerun actual target tests.
A receipt MUST distinguish its recorded verdict, currentness and limited local assurance.
It MUST NOT present model judgments as formal proof or authenticate an untrusted local actor.

**[LOOP-05]** A registry configured to require loop evidence MUST block adoption without a
current passing receipt for the exact committed candidate, selected meaning and target scope.
Explicitly supplied receipts MUST be checked even when that policy is optional. Successful
adoption MUST retain the receipt in Git while preserving every existing review/adoption gate.

**[CLI-03]** Workspace and workflow commands MUST expose inspectable discovery, views,
requests, native observations and graphs. Output writes MUST protect authored inputs, native
loop artifacts, captured checkpoints, tool binaries and the pinned workflow resources.

**[LOOP-07]** The CLI MUST default context and loop preparation to compact handoffs, retain
an explicit full-context mode, and provide on-demand reads from graph files or live loop
workspaces. Live reads MUST rebuild the same selected target scope and reject a request
whose graph pins changed. Compact preparation MUST retain the complete readiness preflight
and MUST NOT execute target tests or create native loop artifacts. Retrieval does not grant
adoption authority or replace test-design review, witness or checkpoint requirements.
