# Requirements and review governance: authorized scope

The user approved the proposed contract and implementation with “ok do so” on 2026-09-20. This record retains the design decisions established in the conversation; it does not invent a human approval for a future test baseline or implementation.

## Intended outcome

Make requirements, scoped decisions and test-design review durable and inspectable, and enforce the review prerequisites before entering implementation and again at adoption. Canonical behavior is authored in Allium. A Symphony-style guide describes the service and its interface profile. Ordinary Git history preserves records.

## Accepted boundaries

- Tasks, scheduling and a Git tracker adapter for Symphony are a separate increment.
- The development workflow remains the pinned upstream Allium loop.
- Elicitation, test generation and test review remain available before implementation approval.
- Review covers the relevant requirement semantics, tests, helpers, mappings and runner configuration. Implementation bytes are not a test-design baseline input.
- Unrelated Git changes do not invalidate every approval. Changed relevant review inputs require a fresh review; previous records remain inspectable.
- Correcting mistaken tests does not necessarily require changing intended behavior.
- Blocking human questions survive restarts and stop only dependent work. An agent proposal is distinct from a human resolution.
- Adoption rechecks the current applicable approvals, evidence and existing Git guards.
- Records operate within a trusted local repository. Metadata and hashes do not authenticate actors or prove semantic adequacy.
- Preserve existing 0.8 users through an explicit review-enforced profile, with no silent policy downgrade and no automatic adoption.

## Execution and evidence plan

Use the pinned Allium skills to author/check the contract, propagate public-boundary conformance cases, independently review/freeze their meaning, observe actual pre-implementation failure, implement, run regression and integration checks, independently weed and witness. Missing new commands count as missing capability, not meaningful red assertions. Original migration evidence remains historical and unchanged.
