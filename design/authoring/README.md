# Allium-first authoring trial

This records the requested engineering experience for the next design exercise.
The proposed behavioral contract is [authoring.allium](authoring.allium). It uses
the official language; implementation and independent test-design review are
pending. Structural validation of this proposal does not establish runtime support.
This directory is a stable design area outside the released harness's active
behavior inventory.

The engineer's routine work is to edit Allium and review what the tests mean.
Policy choices and explicit acceptance remain visible when needed. The harness
maintains their serialized records, mappings, context, execution and history.

## Experience to exercise

| Engineer experience | Harness responsibility |
| --- | --- |
| Edit a specification using normal Allium constructs. | Locate the project, preserve stable identity, and derive the affected scope. |
| See an unresolved question with candidate behaviors and a distinguishing example. | Retain alternatives and source references; propose relationships for review. |
| Review actual tests against the specification and state assumptions or required changes. | Record the precise reviewed basis and test mappings. |
| Let an agent implement the reviewed behavior. | Prepare context, use the existing Allium loop, record execution, and surface findings. |
| Review the result and explicitly accept it when appropriate. | Check current evidence and publish through the existing Git authority. |
| Change the selected policy and inspect the consequences. | Explain affected support and work while preserving the earlier choice and observations. |

Choosing a target command or resolving an ambiguous project is setup or an
exception. It should be presented as that concrete choice and retained for reuse.
Reviewers must still be able to inspect real assertions, helpers and execution
configuration. Simplifying the interface must preserve the quality of review.

## Discriminating trial

Use one intent: invoice totals reflect the billable lines. Retain two candidate
Allium contracts: round each line then sum, and sum then round. With half-up
rounding to two decimal places, two lines of 0.005 distinguish them: 0.02 versus
0.01. Both candidates can have correct implementations and passing tests.

These are proposed trial cases to review before implementing the authoring flow:

| Case | Observable success criterion |
| --- | --- |
| Ordinary first change | After choosing an existing target configuration or completing bounded setup, the engineer edits Allium and performs semantic review actions without hand-authoring a JSON request, catalog, binding or evidence record. |
| Ambiguous rounding policy | The interface shows both outcomes and the unresolved question at the relevant spec location. It can retain the question without silently choosing a policy. |
| Test-design review | The reviewer can distinguish the policies from actual assertions and counterexamples; the tool retains mappings and approved inputs without another manual checklist. |
| Selection and acceptance | Selecting one candidate for implementation preserves the alternative. Successful tests alone do not adopt the implementation. |
| Change the selection | The interface explains the changed obligations, affected approvals and pending work. Earlier evidence stays available with its original meaning. |
| Ambiguous target or moved declaration | The tool offers a concrete choice or explanation at the point of ambiguity, preserves existing identity where justified, and requires no direct control-file repair. |
| Interruption or stale review | The engineer gets a meaningful recovery or re-review action while the existing authority and process fences remain enforced. |

Record manual artifact edits, mechanical actions, semantic judgments, recovery
interventions and time to a comprehensible next action separately. The target for
manual machinery edits in the ordinary path is zero. A human policy decision is
useful work, not an ergonomic failure. An agent using low-level tools behind the
interface does not count as human bookkeeping. A scripted walkthrough alone does
not demonstrate live-agent usability.

## Existing foundations and current gap

The current catalog and graph already retain goals, refinements, alternatives and
selected interpretations. The rebuilt core retains judgments and observed evidence.
See [graph interfaces](../../GRAPH_SPEC.md), [the rebuilt core](../../REBUILD.md),
and [workspace discovery](../../WORKSPACE_SPEC.md).

The current user guide still exposes request JSON and separate configuration and
review steps. Its everyday command aliases are useful lower-level operations;
they do not yet meet this proposed experience. The next trial should connect those
existing operations through an Allium-centered interaction before introducing
additional public concepts or a new command vocabulary.
