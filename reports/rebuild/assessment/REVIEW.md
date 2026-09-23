**Rebuild assessment, 22 September 2026**

I would rebuild around the same behavioral and evidence principles, with a smaller core and substantially less manual coordination. The strongest result is a system that preserves the distinction between intended behavior, an implementation, observations about it, and a decision to accept it. The least convincing result is the amount of machinery and bookkeeping required to move through that system.

This assessment uses the retained design conversation, the original intent proposal, current service contracts and selected native implementation paths, early invoice/graph exercises, Allium application trials, test-review counterexamples, retrieval/portability results, migration reports, governance reviews, the real host trial, and installation evidence. Historical test totals below describe those recorded runs. I did not rerun the complete 205-case suite for this review.

One fresh check matters: the maintained billing example still has the empty-currency disagreement found in the earlier application trial. Its Allium Money type permits a String with no nonempty constraint; both current Python and JavaScript implementations reject an empty string. I directly exercised both implementations with USD and empty-string controls, then ran the installed harness's verifier: all 22 mapped checks passed. The exact fresh verifier output is retained in [billing-evidence.json](billing-evidence.json). This is a test-coverage/specification-alignment gap, not evidence that those 22 observations are false or that the current registry adopted this behavior.

Sources: [Money contract](/Users/hareisu/Developer/intent-prototype/examples/billing/specs/shared/money.allium), [Python implementation](/Users/hareisu/Developer/intent-prototype/examples/billing/implementations/python/python_app.py:7), [JavaScript implementation](/Users/hareisu/Developer/intent-prototype/examples/billing/implementations/javascript/javascript_app.mjs:11), [earlier trial finding](/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/allium-trials-v0.7/results/REPORT.md).

The original promise needs a precise description. We have useful traceability, structural dependency tracking, freshness checking, and guarded acceptance. We have not established a general semantic reasoner that recognizes equivalent intent across arbitrary documents, proves that a behavioral refinement achieves an organizational goal, or proves that a sufficient specification can regenerate any application. Those remain separate hypotheses.

I would keep these designs.

| Design | Evidence that it earned its place | Rebuild treatment |
|---|---|---|
| Allium as the behavioral source, using official tools | Lifecycle, ownership, time boundaries, alternative implementations, and a changed retrieval contract were expressed without our old evaluator. | Keep one behavioral authoring language. Preserve the complete upstream AST and source anchors behind an adapter. |
| Goals and alternatives above behavioral detail | The early invoice exercises showed that two passing models could satisfy different interpretations; passing examples could not choose the policy. | Keep desired outcomes, assumptions, alternatives, and decisions addressable. Their records reference behavior without copying it. |
| Stable identity separate from definition revision and dependency closure | Rounding changes invalidated dependent work; the layout trial preserved 20 IDs and definition hashes after relocation. | Keep identity, meaning revision, source snapshot, and accepted basis distinct. |
| Authored, derived, observed, and decided information remain distinct | The disputed-intent exercise made tests green by weakening behavior; later adoption gates blocked such changes from being treated as implementation-only work. | Make this the core type model. Do not collapse it into one implemented/complete flag. |
| Git-backed acceptance and isolated attempts | Stale attempts and missing/failed receipts were rejected; later live work reached an exact accepted decision without changing the main checkout. | Keep Git snapshots, worktrees, explicit adoption, and compare-and-swap publication for the supported local authority. |
| Review actual tests before implementation | Two wrong deadline implementations passed the draft suite and failed the independently reviewed suite. Later review also found real runner, scope, and process defects after green tests. | Keep independent test review and code/spec alignment review. Automate the mechanical recording around them. |
| Multiple implementations as a contract experiment | Go and Rust agreed over 296 nodes and 412 page positions; a reviewed change made both old implementations fail and required both to adapt. | Keep bounded portability experiments. Do not maintain every language as a production engine. |
| Compact, exact retrieval with an explicit frontier | Initial packets fell from roughly 0.52–0.64 MB to about 16 KB while preserving the same selected scope. | Keep lossless access and distinguish semantic completeness from delivery progress. |
| Human-oriented layout with explicit overrides | The unconventional-layout trial preserved identities and behavior without imposing the default folder tree. | Keep bounded-context/lifecycle conventions as defaults, not semantics derived from paths. |
| Rust as the single supported runtime | Direct official-parser integration and one runtime simplify the product. The retained small-fixture benchmark measured about 2–2.5× gains for lowering/graph/context operations. | Keep Rust. Speed alone is not the argument: target verification improved only about 1.15× in that benchmark. |

Supporting records: [early graph exercises](/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/intent-graph/reports/design-review/REPORT.md), [test-review trial](/Users/hareisu/Developer/intent-prototype/reports/test-review/README.md), [portability trial](/Users/hareisu/Developer/intent-prototype/reports/portable-retrieval/README.md), [retrieval measurements](/Users/hareisu/Developer/intent-prototype/reports/compact-retrieval/README.md), [performance measurements](/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/performance-2026-09-20/README.md).

The graph remains valuable, but I would treat it as a queryable view of authoritative records. A graph export is useful interchange and audit material; it should not require authors or agents to maintain another source of behavioral meaning.

The following parts deserve redesign.

1. **Make durable findings part of ordinary work.**

   Detection is stronger than follow-through. The currency mismatch was correctly retained in failed trial witnesses, but it is still present in the maintained example and absent from its mapped checks. Earlier trials deliberately preserved their candidates, which was appropriate. The missing product capability is a straightforward path from such a discovery to a durable, queryable finding with an explicit disposition.

   A finding needs the affected requirement/definition and target, the observed revision, a counterexample or other evidence, and a status such as open, resolved, superseded, or explicitly deferred. Resolving it should reference the correcting change and evidence. If the behavior is intentional, resolving it requires the corresponding intent decision. A later green run must not silently erase the finding.

   These records can use the same local persistence model; they do not need a new tracker platform. Task tracking becomes useful when it exposes this work and its dependencies. A task should reference existing requirements and findings, not restate acceptance behavior in another document.

   I would also generalize completion by task purpose. The present local work profile intentionally completes only from an exact accepted result. That is strong for delivery work. A review task should be able to finish with a review verdict; an elicitation task with a decision or an unresolved question; an experiment with evidence. Their completion must not imply that a product change was adopted. [Current work lifecycle](/Users/hareisu/Developer/intent-prototype/WORK_EXECUTION.md).

2. **Make provenance recording deterministic.**

   Agents should interpret specifications, design tests, explain findings, and propose decisions. Software should capture commands, exits, files, source identities, hashes, timestamps, record schemas, and relationships.

   The real host trial succeeded, but needed a reviewed projection of the model's ledger into the expected schema and materialized paths. A completion helper also expected a different field name from the public registry result. Those are avoidable integration costs. The intended remedy is a narrow recording API that validates entries at creation and generates ledger/report projections. Allium can still own semantic routing and convergence; the harness need not create another loop engine.

   The latest installer cleanup provides another scale indicator: ten focused installer cases were surrounded by a 253-input freeze and checks over 1,000 preserved paths. Those controls served a particular migration and preservation obligation. They should not become the routine authoring experience for every small change. [Real host trial](/Users/hareisu/Developer/intent-prototype/reports/work-execution/RESULT.md), [installer evidence](/Users/hareisu/Developer/intent-prototype/reports/bootstrap-cleanup/README.md).

3. **Unify how claims declare dependencies and become stale.**

   Test observations, test-design approvals, context packets, loop receipts, and adoption records legitimately depend on different inputs. The current design recognizes many of these differences, but implements them through several envelopes and special cases.

   I would use a shared dependency model: each claim declares its subject, applicable target, verification/review method, result, exact supporting inputs, and limits. A gate selects the claims it requires and explains missing, stale, contradicted, or unresolved support. Gate policies remain specific; sharing dependency machinery does not make a test result equivalent to an approval.

   Keep three boundaries explicit:

   - Behavioral freshness follows relevant meaning, tests, target inputs, and verification configuration.
   - Reading-context freshness includes relevant navigation and source provenance.
   - Publication uses an exact candidate and accepted basis, with a concurrency check.

   Historical observations remain valid records of their original inputs. An unrelated guide change should not require the behavioral test design to be approved again. A changed assertion or runner directory should. Unknown dependencies stay conservative.

   Independent governance review found faults in broad-baseline reuse, policy persistence, protected inputs, and runner-directory freshness. They were repaired; they demonstrate that these interactions deserve one carefully designed core instead of repeated boundary-specific assembly. [Review findings and corrections](/Users/hareisu/Developer/intent-prototype/reports/review-governance/README.md).

4. **Build retrieval around the question being answered.**

   Pagination was a real improvement, but the current reader still validates the complete graph, selects the slice again, and regenerates packet structure on each call. Live reads rebuild the workspace graph. Conservative bidirectional import components can also make the selected scope large.

   In a rebuild I would cache validated immutable snapshots, store large ASTs/logs/receipts once by content identity, and query thin relationships around them. Agent-facing operations should answer questions such as “what changed for this rule?”, “why is this blocked?”, and “which evidence is current for this target?” Exact source and evidence remain available on demand.

   Finer dependency slicing should use a sound resolved-reference interface when available. Dropping conservative edges merely to make the graph smaller could miss behavior contributed through imports. Report the dependency precision and remaining frontier instead.

   The measured 97% reduction concerns initial bytes, not agent comprehension, backend memory, or end-to-end latency. We should measure actual reads and task outcomes before choosing more elaborate retrieval infrastructure. [Current retrieval contract](/Users/hareisu/Developer/intent-prototype/RETRIEVAL_SPEC.md), [reader implementation](/Users/hareisu/Developer/intent-prototype/native/src/retrieval.rs:345).

5. **Use typed Rust records and isolate the host adapter.**

   The native engine was a disciplined compatibility migration, but much of its internal interface still passes generic JSON values. That was useful for preserving Python-era behavior; it is not the internal structure I would choose for a fresh implementation.

   A retained review found that an admitted process-identity string could decode into a scalar or array and reach object mutation, causing a panic. It was fixed. Strong types for validated records, process observations, lifecycle transitions, and gate results would remove part of this class of error before execution. Raw upstream AST payloads can remain lossless, versioned data; they need not become our own language model. [Recorded recovery-shape finding](/Users/hareisu/Developer/intent-prototype/reports/work-execution/weed-v6/review.json).

   Process supervision should live behind a narrow host boundary. The local implementation correctly treats unknown cessation as uncertainty and refuses unsafe reuse. Preserve that behavior. The descendant and supervisor findings show that launch/resume/recovery is a substantial subsystem, not a small wrapper around a CLI.

   I would support one well-tested host adapter initially and let an external scheduler call the harness when scheduling becomes useful. Replacing the adapter with another runtime would still require demonstrating the same cessation and fencing guarantees. No existing scheduler should be assumed to satisfy them automatically.

6. **Simplify authoring, commands, and the ordinary test boundary.**

   The current guide indexes 46 commands and asks users to understand several project, catalog, target, governance, workflow, and Git artifacts. Those primitives are useful for composition. The ordinary workflow should expose a smaller set of actions and a single status explanation, with low-level commands available for diagnosis.

   Keep Allium behavior, linked intent/decisions, and target configuration as distinct responsibilities, but provide one authoring experience. Generate or maintain identity mappings with tooling. A rename should not require someone to reconstruct all the links manually. Do not infer behavioral equivalence merely from similar names.

   Greenfield work must be representable before its target mapping exists. Discovery and elicitation should remain possible with incomplete meaning; entering implementation needs the reviewed scope. Final adoption needs the relevant evidence. A single global “ready” flag cannot express all three.

   Ordinary project test frameworks should be easy to adapt. The current verifier uses a bespoke JSON runner protocol and a fixed ten-second execution limit. A rebuild should have configurable execution limits and small adapters that normalize native runner observations without becoming the behavioral oracle. [Verifier boundary](/Users/hareisu/Developer/intent-prototype/native/src/verification.rs:409), [user guide](/Users/hareisu/Developer/intent-prototype/USER_GUIDE.md).

7. **Clarify the harness's own specification authority.**

   Using Allium as the input language is not the same as having specified the entire harness in Allium. The core normative requirements still live in SPEC.md and its appendices. New governance/work features have canonical Allium contracts; the Rust migration Allium file governs a host process rather than defining the whole service.

   That was a reasonable evolutionary path. For a rebuild, choose and document a canonical home for each behavioral obligation, with Markdown explaining interfaces and rationale. Generate inventories and links where practical. Do not claim that putting prose inside an Allium annotation made it mechanically checked.

   There is already a small sign of documentation divergence: the current retrieval appendix still describes retired Python product APIs, while the current workflow guide correctly identifies the remaining transport as test-only. Historical reports should remain historical; active guides should be generated or checked against the current interface. [Contract ownership](/Users/hareisu/Developer/intent-prototype/specs/harness/README.md), [retrieval appendix](/Users/hareisu/Developer/intent-prototype/RETRIEVAL_SPEC.md:36).

8. **Exercise intent quality and real application change earlier.**

   The most informative experiments introduced a plausible wrong interpretation, a different implementation, or a changed requirement. Repeated conformance passes were useful regression evidence, but the surprising discoveries came from those challenges and independent inspection.

   We now have a real interrupted/resumed host run through witness and adoption. It is important evidence. Its bounded dogfood goal was help-command discovery, and the report records controller interventions. It does not establish unattended delivery of arbitrary product changes.

   A rebuild should reach one ordinary application much earlier: an existing codebase, native tests, an ambiguous requirement, an independent decision, a mid-run policy change, interruption, and acceptance. Repeat without the original author coordinating it. Measure manual interventions, review defects, unnecessary invalidations, retrieval volume, and the time to explain a blocker.

   Then close the outer loop: did the accepted behavior improve the outcome that motivated it? A hypothesis about customer understanding needs user or operational evidence. A reviewed Allium lifecycle cannot by itself establish that outcome.

These changes preserve the useful organizational lesson from Simmis—work starts from a basis and adoption is distinct from an attempt—and the linked decisions, criteria, tasks, issues, and observations emphasized by Memex. Neither requires importing an entire organizational platform into the harness. [Simmis architecture](https://simm.is/architecture/), [Memex specification model](https://www.memex.ai/writing/extreme-ai-programming/08-spec-driven-development).

I would abandon the following as product directions, while retaining the experiments as historical evidence.

| Direction | Reason |
|---|---|
| Our own behavioral grammar/evaluator alongside Allium | It duplicates semantics and creates a translation burden. The retirement already made was correct. |
| Automatic synonym merging as semantic identity | SUM, TOTAL_OF, and Invoice.Total can have different roles and contracts. Suggested equivalence is useful; accepted equivalence needs an explicit, revisioned decision. |
| A second editable behavioral graph/IR | Generated representations should retain and index authored meaning, not compete with it. |
| Whole graph dumps as the normal agent context | The trials established the payload problem even for small, terminating closures. |
| Planner-row counts as completeness or proof | Plans missed prose obligations and value invariants; counting units also differed across trials. Review needs source-to-assertion reasoning and counterexamples. |
| Forced red for every change | Missing commands and import/setup failures often demonstrated interface absence, not a discriminating behavioral oracle. Classify those honestly; preserve working regressions without manufacturing failures. |
| Permanent parity among production Python, Go, and Rust engines | Portability trials earned their keep. Multiple supported runtimes would multiply ordinary maintenance. Keep independent contract probes where they add evidence. |
| Hand-maintained historical freeze chains as the default development process | Retain immutable source/evidence snapshots and explicit amendments, but derive current manifests and reports mechanically. Preserve test meaning rather than making every historical path a permanent current gate. |
| One completion definition for every kind of work | Reviewed analysis, resolved questions, verified candidates, and adopted behavior are different deliverables. |
| Expanding into a general scheduler, identity system, or organizational simulator now | These would move effort away from the demonstrated value and introduce new operational obligations. |

I would defer formal-proof backends, remote attestation, distributed coordination, registry distribution, a permanent graph server, and simulation. They may be valuable later; the trials do not establish that they are necessary for the core product. Python contributor tests are also not a problem merely because the product runtime is Rust.

A rebuild could have this small conceptual shape:

~~~mermaid
flowchart TD
    A[Allium behavior and linked intent decisions] --> B[Validated revisioned records]
    C[Native tests and agent reviews] --> B
    D[Durable findings and execution observations] --> B
    B --> E[Graph queries and scoped context]
    B --> F[Current evidence and readiness gates]
    E --> G[Allium loop through a host adapter]
    G --> C
    G --> D
    F --> H[Explicit Git adoption]
    H --> B
~~~

The first milestone should be one vertical change: understand a requirement, obtain a reviewed test design, implement it, identify stale evidence after a change, and explicitly accept the exact candidate. Add typed records and automated evidence capture from the outset. Build compact queries over that record model. Bring in the single host adapter once this path works. Run the same exercise in an independent application before broadening the task system.

The most valuable regression set to carry forward is the set of counterexamples: weakened invoice policy, changed rounding basis, empty currency, missed exact deadline, unresolved equipment catalog, stale receipts, broad-baseline reuse, policy downgrade, wrong runner directory, terminal-attempt revival, and uncertain process cessation. Those express why the design exists more clearly than an aggregate passing-test count.

My confidence is high in Allium plus revisioned evidence, independent review, and explicit adoption. It is moderate in the present general graph/workflow shape, which works but carries substantial incidental complexity. It remains low in claims about requirements completeness, organizational outcomes, large-scale operation, and hands-off usability. A rebuild should spend its next experiments on those last claims rather than adding more machinery around already well-tested local invariants.
