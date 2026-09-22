# Elicitation decisions

The authorized scope is a minimal trusted-local work/attempt store plus one Codex
host adapter. Canonical behavior is specs/harness/work-execution.allium. The
service/interface mapping is WORK_EXECUTION.md; it contains the bounded WE-01
through WE-14 conformance catalog. No unresolved product decision is parked.

Decisions inherited from user authorization and existing service contracts:

- Work metadata retains canonical requirement/spec references, base, scope,
  targets, dependencies and required acceptance; it contains no alternative
  behavioral prose. The preparation goal is derived from those references.
- The local work Git ref is distinct from the accepted ref; no real checkout,
  index, HEAD or accepted state was moved during this specification phase.
- One attempt per host invocation, monotonically increasing fence, no leases or
  automatic retry. Continuation keeps the exact session and managed workspace.
- A hold requires an explicit recorded human resolution. A blocked preflight
  creates no attempt; policy is checked again before the owned host receives a goal.
- Recovery reconciles observations and never infers that loss of the controller
  means the child stopped. Unknown process identity blocks another invocation.
- Candidate handoff remains separate from explicit adoption. Completion reads a
  real decision-bearing accepted record from the accepted predecessor chain and
  exactly matches the current candidate and declared outcome. Host exit is not completion.
- A previously accepted exact candidate can satisfy declared acceptance; no new
  novelty requirement was invented. Completed dependencies remain historical.
- The reference is local macOS/Linux POSIX and the installed Codex exec JSON /
  explicit-ID resume interface. It inherits model/auth configuration, requests
  workspace-write, and does not widen sandbox or approval permissions.

Independent architecture review resolved concrete ambiguities before the test
freeze: startup revocation race, deterministic preparation goal, global immutable
record-prefix history, protected output preflight, historical accepted proof, and
read-only preflight ordering. Its test-review judgment remains independent.

All pinned CLI check/analyse/model/plan invocations exited 0, without diagnostics
or findings. Raw outputs and hashes are in validation.json and referenced files.
The tiny dogfood-template separately specifies native --help command discovery;
it does not attest the full review-governance contract. Its target invokes the
exact committed artifacts/dogfood/intent binary and never builds inside the
10-second target runner. The independent propagation phase owns its test.

Changed existing document: README.md (discovery link only). HOST_CONTRACT.md does
not exist in this repository, so no duplicate host guide was created. No native
implementation, test source, prior specification or historical report was edited.
