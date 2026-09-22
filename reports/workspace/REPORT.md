# Executed workspace projection

The canonical billing example contains four Allium files organized under Billing, Arithmetic,
Telemetry and Shared. Two target implementations retain their reviewed Allium identities.
The discovery and graph commands ran against the official pinned Allium CLI.

- [Discovery](discovery.json): advisory locations, content hashes and runner hints.
- [Alternate views](views.json): context, lifecycle, actor, surface, contract, quality,
  process, questions, target and decision indexes.
- [Graph](graph.json): 170 nodes including linked navigation files.
- [Invoice context](invoice-context.json): 78 nodes; excludes
  independent arithmetic and telemetry definitions while retaining imported Money.
- [Totals context](totals-context.json): includes the linked exact-total ADR.

There are no discovery warnings in this example. Navigation adds no new behavioral definition
or accepted decision. Spec files and target mappings remain the behavioral and verification
inputs; guides and decisions supply references and rationale.

The [conformance suite](../conformance.md) contains 71 passing checks with all
39 service requirements mapped. Workflow integration tests use explicitly
synthetic phase/witness fixtures and real target execution; this report makes no claim that an
upstream agent loop was executed. [Host integration](../../WORKFLOW_SPEC.md) explains that boundary.
