# Executed Allium-only workflow

All behavioral inputs are `.allium` documents. The pinned official Allium parser crate
supplies the AST in process; the official Allium Tools CLI supplies diagnostics and test
obligations. The Rust harness connects them to reviewed target tests and Git decisions.
Python and JavaScript implement the same obligations and supply test observations.

| Check | Result |
| --- | --- |
| accepted graph retains test evidence | PASS |
| all required coverage observed | PASS |
| allium policy adopted | PASS |
| changed spec stales context | PASS |
| checkout and index preserved | PASS |
| explicit policy revision adopted | PASS |
| green policy change needs policy decision | PASS |
| javascript defect detected | PASS |
| no active custom behavioral language | PASS |
| old tests cannot certify changed spec | PASS |
| passing tests do not select policy | PASS |
| replayed attempt blocked | PASS |
| review does not advance accepted ref | PASS |
| scoped context excludes independent modules | PASS |
| two targets pass allium tests | PASS |

The controlled JavaScript empty-total defect causes three failures. After removing the
fault flag, **22 mapped target checks pass**, including exact decimal totals beyond
JavaScript's safe-integer range and invoice lifecycle rules. The 154-node graph
produces a 72-node invoice context containing imported Money semantics and
excluding independent totals and telemetry modules.

Changing an Allium precondition blocks tests pinned to its old meaning. Updating a goal
and explicitly reviewing test mappings still requires a policy proposal. Verification
never refreshes those mappings or adopts a decision implicitly.

Inspect [passing evidence](03-passing-evidence.json), [coverage/status](04-status.json),
[the graph](05-graph.json), [agent context](06-implementation-context.json),
[changed-spec blockers](08-changed-spec-blocked-tests.json), [Git review](13-review.json),
[adoption](14-adoption.json), [policy-change blockers](17-policy-change-blocked.json),
and [accepted history](20-history.json).

The [Git bundle](fixture.bundle) preserves the fictional source and implementation commits
and accepted revisions. The [registry configuration](fixture-registry-config.json) is
exported separately. These decisions belong to a temporary fixture. Local repository
access is the authority boundary. Evidence is unsigned output from trusted local test
processes; declared coverage is not proof of exhaustive conformance.

```sh
intent demo --output reports/new-demo
```
