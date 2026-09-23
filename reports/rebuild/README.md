# Allium evidence-core rebuild

This branch implements the eight redesign areas in the retained [assessment](assessment/REVIEW.md). Its starting point is commit `ec6625e0894fa68d95a28b0a792014023d5b5922`. The supported product remains a Rust executable with the official Allium frontend. Python in this report runs contributor tests and the disposable application trial; it is not a product or installation dependency.

## What changed

| Assessment area | Implemented boundary | Evidence |
| --- | --- | --- |
| Durable findings and purpose-specific tasks | Findings retain their counterexample, explicit disposition, correcting inputs, and current scoped review. Delivery, review, elicitation, and experiment completion have distinct evidence requirements. | `rebuild_findings`, `rebuild_dispositions`, `rebuild_tasks`, `rebuild_delivery`, `rebuild_inherited` |
| Deterministic provenance | The core captures actual commands, process observations, output bodies, hashes, and phase results. Submitted judgments remain distinguishable from observed facts. | `rebuild_recording`, `rebuild_phases`, `rebuild_atomic` |
| Shared dependencies and freshness | Typed dependencies feed currentness, immutable blocker queries, ordinary review, work, and adoption gates. Native and legacy review interfaces share one judgment authority after initialization. | `rebuild_dependencies`, `rebuild_workflow`, `rebuild_admission`, `rebuild_final_boundaries`, `rebuild_imported_holds` |
| Question-oriented retrieval | Validated immutable snapshots and shared content bodies support scoped changes, evidence, blockers, and exact source reads. | `rebuild_cache`, `rebuild_queries` |
| Typed core and bounded process integration | Typed record admission and transitions use the retained local process/host boundary, preserving unknown-cessation refusal and attempt fencing. | New core tests plus the original 205 counterexamples |
| Ordinary authoring and commands | `init`, `status`, `run`, `query`, and `complete` expose the core; explicit identity relocation and configurable native test adapters preserve exact evidence. | `rebuild_identity`, `rebuild_targets`, `rebuild_recording` |
| Specification authority | Canonical Allium declarations own behavior; the checked inventory and generated service Markdown identify that authority. An annotation is not a mechanical proof. | `rebuild_authority`, official Allium check/analyse, `intent authority --check` |
| Application challenge | A disposable billing application exercises the real empty-currency disagreement, a recorded policy choice, correction, stale evidence, interruption, and explicit acceptance. | Independent application trial and `rebuild_currency` |

The [release notes](../../RELEASE_NOTES.md) explain adoption and compatibility. The [user guide](../../USER_GUIDE.md) describes everyday commands and agent workflows. [REBUILD.md](../../REBUILD.md) specifies the JSON wire interface. [AUTHORITY.md](../../AUTHORITY.md) explains canonical ownership. The behavioral contract is [core.allium](../../specs/harness/rebuild/core.allium).

## Evidence interpretation

The original 205 tests are recovered from the checkpoint's immutable Git source. Their case identities, assertions, fixtures, and helper bytes are checked before and after execution. The runner also observes runtime source, executable inputs, Git HEAD, refs, and index for preservation. This is a current regression run, not an inherited historical pass.

The independently authored native suite has 53 executable test groups across 19 test files, with one shared helper. [Source reconciliation](test-design/SOURCE_RECONCILIATION.json) relates assertions to the contract's annotated obligations and rules. The official planner's 171 occurrences and the lexical assertion inventory are different units; neither establishes completeness or formal correctness.

Intermediate failures are retained because they explain repairs. Missing interfaces and fixture mistakes are distinguished from meaningful behavioral reds. In particular, command lookup, snapshot correction provenance, baseline scope, blocker queries, stale-requirement continuation, and output protection received direct counterexamples. An interrupted run is not a pass. An unknown process-cessation result is not silently upgraded to proven cessation. Complete red-before-green execution was not retained for every new test group; the witness treats that universal history as an explicit limitation.

The application trial uses real application implementations, native tests, core recording, Git/work boundaries, and an explicitly synthetic protocol host. Its choices and interventions are scripted local fixtures. It does not measure independent live-model delivery, human productivity, customer outcomes, or authenticated reviewer identity.

## Deliberate limits

- Allium remains the sole behavioral authoring language. There is no second evaluator, synonym-based identity merger, or editable behavioral graph.
- Native test adapters normalize observations; they do not decide whether an assertion is the right interpretation of intent. Independent review and explicit policy choices still matter.
- Core command recording supports exit-status and unittest adapters. Ordinary target verification also supports the retained JSON protocol. Cargo can be captured as a real command without claiming parsed Cargo case coverage.
- The local review identity check records asserted independence; it is not remote attestation. Git object identity is not an authenticated human signature.
- Graph closure and conservative imported dependencies can still be broad. Compact retrieval does not establish agent comprehension or optimal dependency slicing.
- Formal proof backends, distributed scheduling, registry services, organizational simulation, and general requirements completeness remain outside this rebuild.

## Final validation

The [final receipt](validation/final.json) refers to the exact [source and executable manifest](validation/final-inputs.json).

| Check | Observed result | Retained evidence |
| --- | --- | --- |
| Independent Rust suite | 53 passed, zero failed or ignored; input hashes unchanged | [receipt](validation/native53.json), [raw output](validation/native53.log) |
| Preserved regression suite | 205 passed; original cases, assertions, helpers, runtime inputs, executable and Git state preserved | [receipt](validation/original205.json), [raw output](validation/original205.log) |
| Official Allium and source ownership | Seven modules check/analyse clean; authority inventory current; help command succeeds | [commands and output hashes](validation/final-structural/report.json) |
| Final application challenge | Six checkpoints passed; 93 invocations with 186 verified output-stream references | [report](application-trial-08/report.json), [invocations](application-trial-08/invocations.json) |
| Independent semantic review | Final source clean; completed-loop witness retained separately | [source review](reviews/weed-final-source-06.md), [witness](loop/witness.json), [ledger](loop/ledger.json), [trace](loop/trace.jsonl) |

The final trial recorded 1,024,834 bytes of command output and six scripted interventions. Its 87.3-second interval ends before archive creation and cleanup; the initial host became ready after 14.2 seconds. These are local observations, not a comparison or a performance guarantee. Model tokens, human reasoning time, and live-agent outcomes were not measured.

The [final disposable Git workspace](application-trial-08/disposable-workspace.tar.gz) is retained with SHA-256 `e9c6964e1f660c7338cacdb8c373928ae1e182d7d4b60a9925e523389f267266`. Earlier trials retain compact receipts and bodies; their disposable archives remain in the staging workspace, as described by [the failed-trial retention inventory](TRIAL_RETENTION.json) and [trial07 retention note](application-trial-07/RETENTION.md). Earlier successful receipts are kept with the source manifests they actually tested.

## Currency finding retained through resolution

The assessment found that both billing implementations rejected the empty currency string even though the canonical Money field accepts String. The permanent [currency regression](../../native/tests/rebuild_currency.rs) now covers ordinary, empty, and Unicode currency plus amount controls. The maintained Python implementation is pinned by SHA-256 `bf207a5b9d9295e14df64c458ee0fc0a9818e3ea7daf43aee434f6ab6f62a808`; JavaScript by `e6ae470552c4f16418bccd6144174bacf3f1cdf0053fc29e3bd1f2ef065f819a`.

Trial08 runs the actual historical implementations before correction. It retains the Python-scoped `trial-empty-currency` finding, explicit `trial-currency-policy` decision, actual correcting commit `8113d3a2f5401f0556245c886acb3a6629b14378`, current scoped implementation review and supported resolution `6eebcc43ec8d63c74c1bdc7dd3ca41e74f3ac874e88afa729eb6ae5127949d51`. Python and JavaScript before/after command observations remain separate; the one finding does not claim evidence for every target. The [currency trace](application-trial-08/CURRENCY_TRACE.json) links the exact retained records and outputs.

The final delivery accepts source `2ba30a5dee033b193e519439dc63f3f31445b24b` at Git basis `6355678c43f6fd8d99707e5c8bdb86aa2668759f`. Work completion and the typed delivery task reference that same acceptance. These commits belong to the disposable application's retained Git history, independently of the harness rebuild commit.

## Failures and fixture amendments

The retained intermediate runs include real defects in command selection, candidate correction provenance, checkpoint readiness, and current-authority continuation. The stale-requirement counterexample in trial05 and the two imported-judgment counterexamples were corrected and rerun; their original observations remain available.

The new imported-judgment test also exposed its own observation ordering: its unchanged helper hashed the Git index before `git status` refreshed a fixture-restored file's stat cache. Two consecutive observations without a product operation reproduced the difference. The [independently reviewed fixture amendment](reviews/imported-holds-fixture-amendment-02.json) settles that fixture precondition before observing rejection; every preservation assertion remains intact. The first execution remains failed, and the [fresh focused run](validation/imported-holds-green.log) and full final run supply the successful outcomes.
