# Harness contracts

## Current behavioral authority

[service.allium](service.allium) owns the service requirements;
[SPEC.md](../../SPEC.md) is its generated reading view. The root
[authority inventory](../../AUTHORITY.md) maps every active behavioral owner and
its wire guides. [rebuild/core.allium](rebuild/core.allium) owns the shared evidence
authority, findings, purpose-specific completion, recording, cached question
queries and integration gates. [REBUILD.md](../../REBUILD.md) documents those
interfaces and the checked legacy-governance projection.

[authoring.allium](authoring.allium) owns the bounded `intent` path; its
[command contract](../../design/authoring/COMMANDS.md) defines source-first setup,
choices, actual-test review and retained Git acceptance. The broader
[experience proposal](../../design/authoring/authoring.allium) remains separate;
structural validation and authority ownership do not certify runtime completion.

Current regression checks live in `native/tests/`; run the Rust suite and the
CLI authority check against the revision under review. The
[rebuild report](../../reports/rebuild/README.md), migration freezes and case
totals below retain historical evidence. Frozen Python runners are not the
maintained conformance suite. The [support handoff](../../design/ALLIUM_SUPPORT.md)
describes the current obligation mapping and assessment boundary.

## Current Rust-only runtime

[rust-only-promotion.allium](rust-only-promotion.allium) is the current runtime and
distribution contract. It makes `bin/intent` and its selected native executable the
supported harness entry points, retires the active Python launcher/reference engine,
and preserves historical source bytes and modes in the [retirement archive](../../archive/README.md).
Historical native test transport retains Python sources; the maintained harness
suite uses Rust controllers and fixtures. Independent targets use their own runtimes. The portable-retrieval bridge projects native full context; it
does not implement harness parsing, validation or selection.

[bootstrap.allium](bootstrap.allium) adds the current installation boundary: setup
builds both tools using Rust/Cargo and POSIX tools, validates pinned Allium sources,
preserves an installed CLI on validation/build failure and writes an honest receipt.
Python is a contributor/example dependency, not a setup or runtime requirement.
The [cleanup record](../../reports/bootstrap-cleanup/) retains its focused tests and
the explicit current profile for the unchanged 205 native conformance cases.

This contract changes the runtime boundary of the earlier native-default migration.
It does not replace service behavior, the review/work execution contracts, or Allium's
own loop. Current conformance must use a newly reviewed profile that accounts for
retired and evolved paths; [earlier reports](../../reports/rust-migration/README.md)
and frozen baseline bytes remain historical. Promotion records belong under
`reports/rust-only-promotion/`.

| Group | Boundary to verify | Canonical anchors |
| --- | --- | --- |
| RP-01 | Native invocation, selected executable, resource root, argument/stream/exit preservation and explicit missing-native failure | `NativeRuntimeOnly`, `LauncherPreservesInvocation`, `MissingNativeIsExplicit` |
| RP-02 | Active Python runtime retirement and exact archival path/byte/mode recovery | `PythonRuntimeRetired`, `ExactHistoricalRecovery` |
| RP-03 | Native service meaning and unchanged prior case identities/assertions through test-only transport | `ExistingServiceMeaning`, `PythonToolingIsNotAnEngine` |
| RP-04 | Complete and limited portable trial selections projected from actual native full context, with exact pins/frontier and propagated native errors | `TrialSelectionUsesNativeContext` |
| RP-05 | Current native usage guidance, explicit historical scope, preserved prior evidence and real Git authority | `CurrentGuidanceAndHistoricalEvidence` |

The catalog bounds the promotion checks; it is not an executable expectation DSL.
The command completion type represents process streams and exit status, not a new
CLI JSON envelope. Structural Allium checks cannot prove the prose guarantees or
replace independent test-design review, execution, weed and witness.

## Historical native-default migration

The subsequent [review governance contract](review-governance.allium) is canonical
Allium for durable requirement context and enforced test-design review. Its
[service guide](../../REVIEW_GOVERNANCE.md) defines the bounded metadata and command
interface. The migration contract and retained reports below describe the earlier
migration scope and remain historical acceptance evidence.

`rust-migration.allium` records the user-authorized migration order and acceptance gates.
It is a process contract, not a second expression language or replacement service spec.
It has no executable migration controller in the service; its gates are host review duties.

At that migration, normative service requirements were in [SPEC.md](../../SPEC.md), with detail
in [ALLIUM_SPEC.md](../../ALLIUM_SPEC.md), [GRAPH_SPEC.md](../../GRAPH_SPEC.md),
[RETRIEVAL_SPEC.md](../../RETRIEVAL_SPEC.md), [WORKSPACE_SPEC.md](../../WORKSPACE_SPEC.md)
and [WORKFLOW_SPEC.md](../../WORKFLOW_SPEC.md). That migration's authorized source change permitted
official pinned parser crates in process, producer 0.8 and truthful parser/native verifier
provenance. Semantic profile, hashes and service behavior remain preserved. Prior Python
evidence remains a historical observation; it is not relabeled as native evidence.

The acceptance order is adapter, graph/retrieval, workflow/evidence/Git adoption, and only
then the native default. Each implementation stage follows an independently reviewed
test baseline under [TEST_REVIEW.md](../../TEST_REVIEW.md). A stage selection is never a
full-conformance claim. Existing tests and fixture files remain byte-for-byte unchanged.

[The RPC contract](../../reports/rust-migration/rpc-contract.md) defines a test-only bridge
from the existing Python assertions to the real native engine. The facade serializes
values, restores Python object interfaces and forwards explicit fault-injection callbacks.
It contains no service calculations, parser, validator, successful-output substitution,
retry-to-green logic, or Python production fallback. CLI cases execute the binary itself.
Native operation may run declared Python target test commands; it may not delegate the
harness engine to Python. Expected semantic hashes are retained from the preserved
pre-migration reference, never regenerated from the candidate during acceptance.

The coverage manifest identifies all 93 original cases, supplemental cases, exact reviewed
source/helper/fixture hashes, stage-one selection, and limits. Reports reject a missing,
skipped, unexecuted or additional unexpected identity. Hash equality establishes byte
identity, not semantic adequacy or reviewer independence. Synthetic workflow receipts
remain synthetic; passing cases establish finite regression parity, not complete formal
correctness, successful upstream agent execution, or deployment/adoption authority.
