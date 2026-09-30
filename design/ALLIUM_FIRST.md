# Prefer Allium before extending the harness

This is a design rule for the rebuilt Allium harness. Allium is the behavioral authority and owns its semantic loop. The harness connects that loop to an intent graph, multiple implementation targets, retained evidence, and explicit adoption. A new harness feature must strengthen that connection rather than recreate an Allium capability.

## Decide where a proposed feature belongs

Before adding a command, record type, phase, or target adapter:

1. Identify the result the user needs and inspect the pinned Allium Tools CLI, workflow skills, schemas, and native artifacts for an existing way to produce it.
2. If Allium already produces it, invoke that capability or consume its native artifact. Preserve its subject, target, revision, and provenance in the harness without restating its semantic judgment.
3. If Allium lacks it, first consider whether an Allium skill, CLI, or artifact contract could be reused or extended. Prefer a small host handoff or upstream contribution where the behavior is part of the Allium loop.
4. Add harness behavior only for a distinct responsibility: cross-specification and cross-target identity, graph relationships, scoped retrieval, currentness, independent review decisions, retained observations, policy, or Git adoption. Ground the gap in an actual trial and state the boundary in the design and tests.

Allium already supplies elicitation, distillation, tending, propagation, test obligations, drift checks, routing, its native ledger and trace, and an independent witness. These are not blank spaces for a parallel harness implementation. Existing compatibility commands and records should be evaluated against this rule as they evolve; their existence alone is not a reason to expand them.

## Keep tests portable without centralizing their implementation

One Allium behavior can govern several targets. Allium's `propagate` phase derives obligations and native tests for each target; each target runs its ordinary test suite. The harness records which behavior and target revisions were checked, the resulting observations, and whether that evidence is current. It can present a cross-target view, but a runner exit code alone does not prove that tests express the intended behavior.

Independent test-design review examines the produced tests and their mapping to Allium before implementation. The harness retains that decision and its file revisions; it does not introduce a second test language or a competing test planner. If finer coverage links are needed, first seek them from Allium's output or an explicit mapping artifact, rather than inferring semantics from test names or reimplementing propagation.

Allium files are the authored behavioral source. The harness generates its JSON
catalogs, target manifests, graph and evidence from those files plus explicit
workspace, mapping and review actions. Do not require a user to hand-edit JSON
to add an implementation target or a source/test link. When Allium does not
provide an exact location or a human decision, collect it through a command or
UI action and retain its provenance; do not guess it from names or copy target
details into Allium syntax.

## Review a proposed addition

Before extending verification, apply the
[verification evidence design](VERIFICATION_EVIDENCE.md). Allium remains the
authored business authority; native propositions and proofs are reviewed
formalizations. The tool owns its check result under explicit assumptions, and
the harness retains provenance, currentness and the adoption decision. An accepted
proof does not establish that its proposition captures the intent.

Prefer isolated business calculations and transitions with explicit effect
boundaries. Preserve independent implementation targets rather than requiring
all targets to share one executable model. Protect changes to critical invariants
through explicit intent decisions and renewed review. Reuse Allium obligations,
semantic review and witness artifacts, and the existing runner with small
native-result adapters. The runtime does not yet admit proofs or credit them
toward adoption.

A proposal should name the Allium capability examined, the observed gap, the smallest new harness contract, and the authority for every resulting judgment. Demonstrate the gap with a real spec and at least two implementation targets when the feature claims portability. A successful addition leaves behavior in Allium, implementation and tests in their native targets, and adoption as an explicit decision tied to current evidence.

See [the workflow ownership contract](../WORKFLOW_SPEC.md), [Allium integration](../ALLIUM_SPEC.md), and [test-design review](../TEST_REVIEW.md) for the existing boundaries.
