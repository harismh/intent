# Documentation map

The supported harness is Rust. Allium owns behavior and its semantic loop;
Intent records context, implementation evidence and explicit Git adoption.
The CLI help is the command inventory: `bin/intent --help` and
`bin/intent advanced --help`.

| Need | Start here |
| --- | --- |
| Install, edit Allium, review tests and adopt work | [User guide](../USER_GUIDE.md) |
| Browse spec-to-target relationships and open files | [Graph explorer](GRAPH_EXPLORER.md) |
| Find every lower-level command and lesser workflow | [Advanced CLI reference](CLI_REFERENCE.md) |
| Start a new workspace and organize its files | [Workspace conventions](../WORKSPACE_SPEC.md) |
| Configure routine actions and flags | [Routine command contract](../design/authoring/COMMANDS.md) |
| Understand Allium skill handoffs and retained phase evidence | [Workflow host contract](../WORKFLOW_SPEC.md) |
| Understand obligation mappings, shared assessment and recovery | [Allium support handoff](../design/ALLIUM_SUPPORT.md) |
| Connect a native test framework without a semantic bridge | [Native test transport](NATIVE_TEST_TRANSPORT.md) |
| Understand future checker integrations and proof authority | [Verification evidence design](../design/VERIFICATION_EVIDENCE.md) |
| Work with the Rust runtime | [Native README](../native/README.md) |
| See what changed | [Changelog](../RELEASE_NOTES.md) |

`intent` follows the same actions as its help: `setup`, `select`,
`alternatives`, `choose`, `tests`, `review`, `prepare`, `run`, `status`,
`accept`, and `explore`. The [user guide](../USER_GUIDE.md#work-in-allium) develops the
authoring actions in workflow order: `setup` → `select` → `prepare` →
`tests` / `review` → `run` → `status` → `accept`. Revisit preparation or review
when status exposes a gap. The [graph explorer](GRAPH_EXPLORER.md) provides
optional navigation; Allium skills operate inside the prepared handoff.

For lower-level control, `intent advanced --help` groups commands as
**Workspace and discovery**, **Evidence and governance**, **Allium and context**,
**Agent loop**, **Git adoption**, and **Local work**. The
[advanced reference](CLI_REFERENCE.md) follows
those same groups. These interfaces support the daily Allium path; their records
do not replace Allium behavior or the skill's semantic assessments.

The [canonical service specification](../specs/harness/service.allium) and its
[generated view](../SPEC.md) define harness behavior. [Allium integration](../ALLIUM_SPEC.md),
[graph interfaces](../GRAPH_SPEC.md), [evidence core](../REBUILD.md),
[retrieval](../RETRIEVAL_SPEC.md), [test review](../TEST_REVIEW.md),
[governance](../REVIEW_GOVERNANCE.md), and [local work](../WORK_EXECUTION.md)
are interface or profile references. [Design notes](../design/),
[migration notes](../MIGRATION.md), and [retained reports](../reports/README.md)
explain decisions and historical evidence; use current CLI help and the user
guide for commands to run now.

- [Question classification](QUESTION_CLASSIFICATION.md): upstream ownership, trace counts, and projection limits.
