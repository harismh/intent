# Intent: Allium-driven specification graph

**Author behavior once in Allium. Connect it to goals, implementation tests, and explicit adoption.**

Version 0.8 runs the harness in Rust and consumes the pinned official `allium-parser`
crate directly. The official Allium Tools CLI supplies checking, analysis and test planning.
The service preserves its AST in a generated graph, tracks multiple implementations,
and records accepted revisions in Git. There is no second behavioral DSL or expression runtime.

[The user's guide](USER_GUIDE.md) covers common commands and day-to-day agentic workflows.
[The documentation map](docs/README.md) separates daily use, interface references and retained history.
[The changelog](RELEASE_NOTES.md) records the current CLI and earlier Rust milestones.
[The Allium-first design rule](design/ALLIUM_FIRST.md) guides future harness changes and keeps semantic loop ownership with Allium.
The [Allium-first authoring path](design/authoring/README.md) makes specification editing and test-design review the primary engineer experience. `intent` maintains supporting configuration and records through the existing evidence and Git interfaces, prepares scoped handoffs to the pinned Allium skill, and derives workflow status from existing authorities.

Routine actions are top-level commands. Lower-level host, graph, evidence and Git
operations live under `intent advanced COMMAND`; run `intent advanced --help` to
see those groups.

The CLI's starting sequence is:

```sh
bin/intent setup
bin/intent status
bin/intent prepare --goal GOAL
```

Run `setup` from the intended project directory. Later commands find its
configuration from subdirectories; `--root DIR` explicitly selects another workspace.

Run `bin/intent --help` for routine actions and
`bin/intent advanced --help` for the grouped lower-level interfaces. For a new
workspace, run `bin/intent advanced workspace-init --root DIR --namespace NAME`,
then edit its `specs/main.allium` before `setup`.

The `advanced --help` groups are **Workspace and discovery**, **Evidence and
governance**, **Allium and context**, **Agent loop**, **Git adoption**, and
**Local work**. The [advanced CLI reference](docs/CLI_REFERENCE.md)
uses those same groups and lists their commands.

[The specification](SPEC.md) is a generated view of the [canonical Allium service](specs/harness/service.allium). The [authority inventory](AUTHORITY.md) identifies behavioral owners and interfaces. The [rebuilt evidence core](REBUILD.md) adds durable findings, purpose-specific tasks, deterministic recording and shared currentness; its behavior is in [core.allium](specs/harness/rebuild/core.allium). [Allium integration](ALLIUM_SPEC.md)
and [graph interfaces](GRAPH_SPEC.md) describe its implementation boundaries.
The [Racket DSL exploration](DSL_EXPLORATION.md) compares optional organizational
authoring, graph queries, and implementation generation against this design.
Its language examples and integration routes are proposals.

[Workspace conventions](WORKSPACE_SPEC.md) and [hosting the Allium loop](WORKFLOW_SPEC.md)
describe discovery, agent handoffs and retained workflow observations.
[Test-design review](TEST_REVIEW.md) describes the reviewed baseline before implementation.
The [readiness and review trial](reports/test-review/README.md) retains independent reviews,
counterexamples and red/green evidence.
[The Allium-first two-target exercise](reports/allium-first-two-target/README.md) checks one
behavior across Python and JavaScript and records the remaining semantic review boundary.

The optional [requirements and review governance profile](REVIEW_GOVERNANCE.md) retains
requirement revisions, scoped decisions, test baselines and review records. After
`intent advanced init`, `intent-records` owns these judgments and `review-governance.json`
is its checked compatibility projection; core reviews need no duplicate approval. Its canonical behavior is specified in
[review-governance.allium](specs/harness/review-governance.allium). Enabling the profile adds
implementation-entry, witness-checkpoint and committed-adoption checks; preparatory
elicitation, propagation and review remain available. Existing projects without the profile
retain the earlier host review procedure.

The [local work execution profile](WORK_EXECUTION.md) adds Git-backed work items
and one Codex CLI adapter for local macOS/Linux execution, explicit session
continuation, recovery and human holds. It uses the configured model and saved
authentication with workspace-write sandboxing. Review, witness and explicit Git
adoption remain separate gates; host success alone does not complete work.

## What engineers author

Engineers and agents edit Allium, implementation code and actual tests. Reviewers
assess the test design; policy owners resolve open choices and explicitly accept
a committed result. Commands generate and maintain the supporting JSON,
including exact source and test links recorded with `intent advanced link`.

| Artifact | Responsibility |
| --- | --- |
| `.allium` files | Authored entities, behavior, rules, invariants, and unresolved questions |
| Target source and ordinary tests | Independent implementations and checks of the Allium specification |
| `project.json` and `catalog.json` | Tool-maintained source identities, entry files and explicitly recorded relationships |
| `targets.json` | Tool-maintained execution configuration and proposed test mappings, based on supplied commands and actual files |
| `intent-records/` | Retained requirements, judgments, findings, observations and task history |
| `.intent/cache/` | Disposable context manifests and shared bodies for bounded reads |
| Git adoption decisions | Explicit acceptance of a candidate interpretation and implementation revision |

Catalogs and manifests contain no executable expectations. The graph, test plans, evidence,
and agent contexts are derived artifacts. Tests are implementations of verification; Allium
remains their behavioral authority.

For example, [totals.allium](examples/billing/specs/arithmetic/totals.allium) declares:

```allium
entity Total {
    values: List<Decimal>
    amount: Decimal
    invariant ExactTotal { this.amount = this.values.sum }
    invariant EmptyIsZero { this.values.count != 0 or this.amount = 0 }
}
rule TotalValues {
    when: TotalValues(values)
    ensures: Total.created(values: values, amount: values.sum)
}
```

The fixture independently implements this behavior in Python and JavaScript. The JavaScript
implementation uses scaled BigInt arithmetic; Python uses Decimal. Their tests cover empty
collections, duplicates, signed values, and amounts beyond JavaScript's safe integer range.
Other Allium files describe invoice creation/issuance and an independent telemetry module.

## Explore or start a workspace

Start from a goal or existing code and describe intended behavior in Allium.
Intent selects scope, prepares the pinned skill handoff, retains observations
and reviews, and makes adoption explicit.

```mermaid
flowchart LR
    setup["intent setup"] --> status["intent status"]
    status --> select["intent select / alternatives / choose"]
    select --> prepare["intent prepare"]
    prepare --> review["intent tests / review"]
    review --> run["intent run"]
    run --> status
    status -->|"revise scope"| select
    status -->|"revise tests"| review
    status -->|"ready"| accept["intent accept"]
```

The pinned Allium skill checks semantic convergence inside the handoff. Test
design is reviewed before implementation, and Git adoption remains a separate
decision.

For ordinary work, begin with existing Allium files:

```sh
bin/intent setup
bin/intent status
bin/intent prepare --goal GOAL
```

Setup asks for concrete scope or execution configuration when it is needed. The
[authoring guide](USER_GUIDE.md#work-in-allium) covers alternatives, choices,
independent test review, execution and explicit acceptance.

The [billing example](examples/billing/README.md) organizes canonical specs by context and
keeps implementations in their native language folders. Linked guides, runtime reading paths
and decisions provide human discovery. Tools infer locations and offer alternate graph views.

```sh
bin/intent advanced discover --root examples/billing
bin/intent advanced workspace-view --root examples/billing --by lifecycle
bin/intent advanced workspace-graph --root examples/billing --output /tmp/workspace-graph.json
bin/intent advanced workspace-init --root /tmp/new-allium-project --namespace commerce
```

Existing layouts work through optional `allium-workspace.json` overrides. Discovery does not
execute guessed commands or decide whether a specification has been adopted.

The upstream Allium skills and phase schemas are pinned separately from the CLI and vendored
unchanged. For exact host control, `advanced loop-prepare` emits a scoped request;
`advanced loop-checkpoint`, `advanced loop-ingest` and `advanced loop-check`
bind its native ledger, trace and witness to current source and target revisions.
[Follow the host contract](WORKFLOW_SPEC.md) to run this flow. `prepare`
prepares the routine handoff; `advanced work-launch` provides the optional local
Codex execution path.
An optional `advanced git-init --require-loop` policy makes retained current
loop evidence an additional adoption gate. Tests passing, witness PASS and adoption remain
separate states.

## Run the prototype

The harness requires its Rust executable, Git and the pinned Allium Tools 3.6.1 CLI.
Building requires a current Rust/Cargo toolchain and cached dependencies or download access.
Installation and normal harness use need no Python. The optional billing target checks
require Python 3.11+ and Node.js 18+; contributor conformance tests also use Python.
Discovery, graph, test and Git commands need no model or API key.
Running upstream semantic phases requires an agent host.

```sh
sh scripts/setup_native.sh
bin/intent advanced lower --project examples/billing/project.json --output /tmp/billing-module.json
bin/intent advanced requirements --project examples/billing/project.json --output /tmp/billing-requirements.json
```

To exercise the optional Python and JavaScript billing implementations, install their
runtimes and then run:

```sh
bin/intent advanced verify --project examples/billing/project.json --manifest examples/billing/targets.json --output /tmp/billing-evidence.json
bin/intent advanced check --project examples/billing/project.json --manifest examples/billing/targets.json --evidence /tmp/billing-evidence.json
bin/intent advanced plan --project examples/billing/project.json --manifest examples/billing/targets.json --evidence /tmp/billing-evidence.json
```

Setup builds both tools from source and keeps them in the ignored `.tools` directory.
Allium's vendored source is checked against its pinned inventory. Add `--offline` when
Cargo dependencies are cached. `sh scripts/setup_allium.sh` installs only Allium and
also accepts `--source PATH` for a clean checkout at the locked commit. Set `INTENT_ALLIUM` or use
`--allium PATH` for an existing compatible installation. After setup, these operations work
offline. [The tool lock](allium-tools.lock.json) records the upstream commit, and the native
build verifies the captured official parser sources. `bin/intent` and its selected Rust
executable are the supported harness entry points. The [Rust-only contract](specs/harness/rust-only-promotion.allium)
retires the Python launcher and reference engine from the active distribution; historical
sources remain recoverable in the [archive](archive/README.md). Missing native installations
fail with setup guidance instead of selecting another engine.

`requirements` exposes Allium's generated obligations, subject eligibility and a review
template. Actor declarations remain in context but are not standalone binding/catalog
obligation subjects. `loop-prepare` and `loop-checkpoint` reject incomplete selected contexts;
`check` returns nonzero for unresolved diagnostics even when target tests pass. A reviewer
maps real tests to those obligations and records the reviewed semantic closure in each
mapping's `against` field. Verification does not update those pins. Changing Allium behavior
blocks the old mappings until their tests have been reviewed against the new specification.
Comments and whitespace do not require semantic reapproval.

A passing suite reports `passing-tests`, with its declared coverage and revision. It does
not prove that the tests are exhaustive or that a prose goal has been achieved.

## Inspect the graph and scoped agent context

Explore spec relationships and their declared Python/JavaScript target files in a
local browser. Source, implementation and test paths open in the default app:

```sh
bin/intent explore --root examples/billing
```

The [graph explorer guide](docs/GRAPH_EXPLORER.md) explains editor selection,
the candidate snapshot, and what target check mappings do and do not claim.

```sh
bin/intent advanced graph --project examples/billing/project.json --manifest examples/billing/targets.json --evidence /tmp/billing-evidence.json --output /tmp/billing-graph.json
bin/intent advanced graph-check --graph /tmp/billing-graph.json
bin/intent advanced trace --graph /tmp/billing-graph.json --intent billing.issue
bin/intent advanced context --graph /tmp/billing-graph.json --focus billing.issue --purpose implementation --output /tmp/billing-context.json
bin/intent advanced context-check --graph /tmp/billing-graph.json --packet /tmp/billing-context.json
bin/intent advanced context-read --graph /tmp/billing-graph.json --packet /tmp/billing-context.json --resource index --max-bytes 8192
bin/intent advanced context-read --graph /tmp/billing-graph.json --packet /tmp/billing-context.json --resource scope
```

Contexts retain the relevant import component, source anchors, observations, and outstanding
work. Independent modules stay outside that slice. Traversal terminates through visited
context/definition pairs; an optional definition budget exposes its remaining frontier.
The `context` command produces packets for agents; it does not launch agents or grant adoption authority.

The default packet is a compact index with references, capped at 16 KiB. Follow its
`next_cursor` using `--cursor TOKEN`, or fetch a listed reference with
`--resource 'node:<node ID>'`. Definition bodies, source anchors, bindings, evidence and
work remain available exactly; large nodes arrive as JSON-text chunks. Read the relevant
source before acting. `closure.complete` describes traversal, while `next_cursor` describes
delivery. Use `--format full` for the earlier embedded packet. See
[the retrieval contract](RETRIEVAL_SPEC.md) for wire limits and freshness rules.
The [retained retrieval comparison](reports/compact-retrieval/README.md) measures initial
packets and verifies exact retrieval against the earlier lifecycle trial graphs.

## Review and adopt through Git

All Git operations read committed blobs. A dedicated accepted ref records decisions without
checking out another branch or changing the user's index. Local repository access is the
authority boundary. The full command sequence is in [SPEC §8](SPEC.md#8-git-review-and-adoption).

Passing tests leave candidate alternatives unselected. Adoption requires a prepared attempt,
current evidence, full declared coverage of selected obligations, and an explicit decision.
Changes to selected Allium behavior or organizational intent require a policy attempt even
when every implementation test passes. Implementation-only changes can retain the policy.

## Reproduce the checks

```sh
bin/intent advanced verify --project examples/billing/project.json --manifest examples/billing/targets.json --output /tmp/billing-evidence.json
bin/intent advanced check --project examples/billing/project.json --manifest examples/billing/targets.json --evidence /tmp/billing-evidence.json
```

The native rebuild tests run with `cargo test --locked --manifest-path native/Cargo.toml`.
The independently reviewed [regression runner](reports/rebuild/test-design/run_legacy.py)
preserves 205 original counterexamples against a narrow Git-pinned input inventory.
Its frozen CLI expectations predate the current command split, so use the native
suite for current conformance. Python remains contributor tooling; the installed
product and setup are Rust-only.
Older conformance manifests retain their original scope and document hashes as historical evidence.

The [migration report](reports/rust-migration/README.md) retains the reviewed baseline,
staged native conformance and independent review. Its 102 cases include all 93 original
service cases unchanged. The [conformance matrix](reports/conformance.md) maps the original
service requirements to executable checks. The [historical Rust trial](reports/rust-migration/demo-native-final/REPORT.md) detects an injected JavaScript defect,
passes 22 target checks after removing it, blocks old tests after a spec change, and completes
review/adoption and policy revision in a fictional temporary Git repository. Its exported
Git bundle retains accepted history. It does not initialize an accepted ref in this repository.

## Migration and limits

The previous prototype is preserved in [archive/prototype-0.5.zip](archive/prototype-0.5.zip).
Its custom parser, evaluator, native examples, and credential registry are retired from the
active code. Old evidence and accepted-state schemas are rejected; see [MIGRATION.md](MIGRATION.md).

Dependencies currently use conservative module/import components. Coverage mappings are
reviewer claims, and target results are unsigned local process observations. This prototype
does not implement formal proofs, authenticate an untrusted runner, configure remote Git
permissions, deploy applications, or maintain a durable simulation/event store.
