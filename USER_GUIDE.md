# Intent user guide

Use Intent to take an Allium specification through implementation, reviewed tests,
agent work, and explicit acceptance. The harness runs in Rust. Allium describes
the behavior; ordinary code and tests implement and check it.

This guide covers the current local prototype. Commands use `bin/intent` from the
Intent repository root. To work from another directory, use its absolute path or
put that directory's `bin` on your `PATH`.

## Install and check the tools

Install from source with Git, a Rust/Cargo toolchain, and ordinary POSIX shell
tools. Setup builds both Intent and the pinned Allium CLI without Python.

```sh
sh scripts/setup_native.sh
bin/intent --version
bin/intent --help
```

Setup installs local tools under `.tools/` and checks the vendored Allium source
against its pinned receipt. Cargo may download missing dependencies; use
`sh scripts/setup_native.sh --offline` when they are cached. To install only
Allium, use `sh scripts/setup_allium.sh` (also accepts `--offline` and
`--source /path/to/clean/pinned/checkout`). The installed tools work offline.

| Activity | Additional requirements |
| --- | --- |
| Inspect specifications, graphs and context; use Git review | None beyond the installed tools and Git. |
| Run your project's targets | The languages and tools declared by that project. |
| Run the optional billing verification or demo | Python 3.11+ and Node.js 18+. |
| Run the existing contributor conformance suite | Python 3.11+ and its fixture target tools; see the final section. |
| Run agent workflows | An installed, authenticated Codex CLI or another compatible agent host. |

Agent calls need their host's usual access. `intent author --help` lists the
routine actions; `intent advanced --help` groups the lower-level commands.
The direct lower-level spellings used by older scripts remain compatibility
aliases with the same arguments, output and exit codes. New usage should call
`intent advanced COMMAND`; the direct spellings are deprecated for a future
breaking release.

The supported executable is `bin/intent`, or the compiled Rust binary directly.
`python3 -m intent` and the former Python reference engine are retired. Python
test runners still invoke Rust, and example targets may use any language.

| Setting | Use |
| --- | --- |
| `INTENT_NATIVE_BINARY` | Select an explicit native executable instead of `.tools/intent/bin/intent`. |
| `INTENT_HOME` | Select a harness resource root; the launcher defaults it to this repository. |
| `INTENT_ALLIUM` or `--allium PATH` | Select a compatible official Allium CLI. |

A missing native executable produces a setup error. The launcher does not build,
download, or switch engines automatically.

## Work in Allium

Start with your project's Allium files. The ordinary authoring path maintains
project discovery, graph relationships, test mappings and evidence records for
you. Use the same path in an agent workflow: the engineer edits the specification,
reviews the meaning of actual tests and makes the policy or acceptance decisions
that remain open.

```mermaid
flowchart LR
    describe["Describe behavior"] --> context["Select context"]
    context -->|"review tests"| implement["Implement"]
    implement --> observe["Observe"]
    observe --> review["Review result"]
    review --> assess["Assess"]
    assess -->|"ready"| adopt["Adopt"]
    assess -->|"revise"| describe
```

Edit Allium to describe behavior; use `author select` for one behavior or
`author alternatives` and `author choose` for a real policy choice. Use
`author prepare` to select context. `author tests` and `author review` establish the test-design gate
before an agent implements. `author run` retains observations, Allium weed and
witness support result review, `author status` assesses current evidence, and
`author accept` explicitly adopts a committed candidate.

```sh
bin/intent author setup --root /path/to/project
bin/intent author status --root /path/to/project
bin/intent author prepare --root /path/to/project --goal "Implement invoice totals"
bin/intent author select --root /path/to/project \
  --source specs/invoice.allium#Contract:InvoiceTotals \
  --by engineer --kind human --reason "Use this authored behavior for test review"
```

Setup reuses existing configuration. For a new project it discovers the Allium
scope; use repeated `--spec path/to/file.allium` to choose an explicit initial
scope. An ambiguous project, source name or target produces concrete choices.
The first executable target needs an explicit command, artifacts and adapter;
setup does not guess or run a command. Once configured, reuse it on later changes.
If no Allium source exists yet, `author status` asks you to author one and name it
with `--spec PATH`; it does not print a setup command that would fail. A source-only
setup says that target evidence is still pending.
When reconfiguring an existing target, supply its complete `--artifact` list; omit
that option to retain the current declaration.

Use `author prepare --goal TEXT` to prepare a handoff to the pinned Allium skill.
Add repeated `--focus SOURCE` and `--target NAME` options to scope work in an
existing project; `--phase` can select elicitation, propagation, review or
implementation. Without a project or focus, the default is a targetless, focusless
elicit handoff. The
command prepares the request and points the host to the pinned skill; the host and
skill perform the work. Preparation does not run an agent or target, record phase
evidence or claim completion. The skill routes
elicitation, distillation, tending, propagation, weeding and witnessing; these
remain skill phases rather than separate author commands.

Use `--output FILE` to save the handoff. The result names the pinned skill, saved
request path and host action; pass that file to the agent host. For elicitation,
ground the Allium behavior in a source boundary, one input and expected result,
the native test that observes it, and any unresolved meaning. These are prompts
for the Allium skill and independent reviewer, not a second specification format.

`author status` includes a derived workflow view for each candidate and target.
It reports the current phase and run, whether current test review and phase
evidence permit implementation, adoption state, retained evidence, blockers and
next action from existing authorities. When the next operation can be determined
without guessing a human decision or missing input, status also prints a copyable
command and returns it as `details.next_command`; otherwise that field is null.
It shows retained Allium phase summaries and exact result references separately
for each target. A submitted phase record remains an observation, not proof that
an agent ran the skill or that an implementation was adopted.

Commands captured through `advanced core run` with the generic `exit_status`
adapter appear separately as raw observations when tied to an authored behavior.
They can help diagnose a target whose test framework has no mapped adapter, but
their process success supplies no native case coverage and cannot satisfy the
routine reviewed-test gate. Supply `advanced core run` with explicit `argv`,
`cwd`, `timeout_ms`, `adapter: "exit_status"`, the candidate ID from status,
and the source/test files to pin as inputs. Status shows the resulting target and
record under `workflow.raw_observations` without inventing a coverage mapping.

“Evidence ready” also requires a current
passing test observation; review approval alone is not enough. An unconfigured
workspace has no entries and points to setup. A recorded unsuccessful phase is
shown as evidence, while malformed or invalid requests remain invocation errors.
The headline distinguishes `needs-source`, `needs-setup`, `needs-selection`,
`needs-target`, and `needs-evidence` from current evidence ready for assessment.
Read the per-target blockers for the missing review, phase, or observation; none
of these states implies adoption.

A useful agent request is:

> Update the Allium specification for this feature. Use the pinned Allium loop
> and `intent author` to maintain supporting records. Keep unresolved policy
> choices visible. Prepare the actual tests for independent review before
> implementing. Show me their counterexamples, assumptions and uncovered behavior.
> After implementation, explain the observed evidence and any remaining judgment
> before explicit acceptance.

The available actions correspond to that work:

| Action | When to use it |
| --- | --- |
| `author setup` | Discover or explicitly configure source and target scope. |
| `author prepare --goal TEXT` | Prepare a request for the pinned Allium skill, with optional focus, phase and targets. |
| `author select --source SOURCE` | Select one authored contract, rule or surface for test review, without creating a false alternative. |
| `author alternatives` | Record competing authored behaviors and keep the interpretation choice open. |
| `author choose` | Select a candidate for work and see the consequences for existing support. |
| `author tests` | Prepare real test files, helpers and case mappings for review. |
| `author review` | Inspect exact source, assertions, helpers and runner; then record a separate reviewer's judgment. |
| `author run` | Execute the configured target and retain observed results. |
| `author status --history` | Explain current choices, stale support and earlier observations or accepted revisions. |
| `author accept --commit GIT_REF --reason TEXT` | Request acceptance of an exact committed candidate through the existing Git gates. |

All actions accept `--root DIR`. Human-readable output is the default; `--json`
and `--output FILE` expose the same result for tools. The
[authoring command reference](design/authoring/COMMANDS.md) gives complete flags,
review evidence fields and configuration boundaries.

A review is an inspection followed by a verdict on those same inputs. Editing a
test, helper, runner or governing choice between those actions requires fresh
review. An implementation edit requires fresh execution evidence without
invalidating an otherwise current test-design review. The harness retains the
bookkeeping; the reviewer supplies the assessment. Record the actual test author
and reviewer, including whether each is a human or agent.

Choosing an interpretation and passing tests do not adopt it. Commit source and
tool-maintained records with Git, complete any configured loop/review gates, and
use explicit acceptance. An earlier accepted revision remains historical when
a policy changes. `author status` explains the next action without asking you to
repair records by hand. Advanced workflow and host operations remain available
below.

Target execution needs permission to observe its child processes. In an agent
sandbox that denies process inspection, the tests may run while the harness
cannot confirm cessation. That uncertainty blocks another run. The current
`author` path has no recovery command for this condition; preserve its records
and inspect the process evidence. Run supervised targets in a local execution
environment with process visibility. This limitation is separate from the
recoverable managed-host attempts described below.

## Advanced evidence commands

Use `workspace-init` for new Allium folders, then `init` once to add a tracked
local evidence store. Existing projects keep their native folder layout.

```sh
bin/intent advanced init --root /path/to/project --project project.json
bin/intent advanced status --root /path/to/project
```

Commit `intent-records/` with the source it describes. Its records, captured command
output and history are immutable; an explicit successor changes the current state.
`.intent/cache/` is disposable derived reading data. Recreate a stale context with
`loop-prepare`; do not edit cached bodies. See [the transport guide](REBUILD.md) for
complete request shapes and [authority ownership](AUTHORITY.md) for source owners.

| Everyday command | Purpose |
| --- | --- |
| `init --root DIR [--project FILE]` | Establish the local record authority, including before targets exist. |
| `status --root DIR [--input JSON]` | Inspect current records or explain a selected implementation gate. |
| `run --root DIR --input JSON` | Retain a real command invocation, output, exit, timing and supported native counts. |
| `query --root DIR --input JSON` | Read a bounded question against an immutable retained snapshot. |
| `complete --root DIR --input JSON` | Validate the deliverable required by the task's declared purpose. |

For example, save a run request inside your project:

```json
{
  "id": "money-tests-1",
  "subject": "money.value",
  "target": "python",
  "argv": ["python3", "-B", "-m", "unittest", "-v"],
  "cwd": ".",
  "timeout_ms": 30000,
  "adapter": "unittest",
  "inputs": [{"kind": "test", "key": "money-tests", "path": "test_money.py"}]
}
```

Run it with `bin/intent advanced run --root /path/to/project --input /path/to/run.json`.
Choose IDs, paths and the adapter for your actual project. A retained failed run
is a successful recording operation, so inspect `record.data.outcome`; the core
command's exit status alone does not mean the tests passed. Unknown counts remain
unknown. `exit_status` captures arbitrary commands but cannot supply mapped test
coverage. The native Cargo count/case adapter is deferred; capture Cargo commands
with `exit_status`. Core `run` supports only `unittest` and `exit_status`; use
`verify` with a target manifest for the `intent_json` request/response protocol.

For mapped application verification, use `intent-targets/3` with
`runner: {"adapter":"unittest","timeout_ms":30000}` and explicit native `cases`
on each reviewed check. `verify` matches the actual verbose unittest identities
to those cases. Missing, duplicate or skipped required cases block coverage even
when aggregate counts or process exit appear successful. `intent_json` retains
the established request/response adapter; version-two manifests retain their
original ten-second limit. Execution configuration is part of evidence freshness.

Record requirements, questions, decisions and reviews with `core record`; open
or dispose of findings with `core finding`. These use `--store
/path/to/project/intent-records --input JSON`. A green rerun never closes a finding.
Resolution needs a correcting change, current scoped command evidence and an
implementation review naming that finding. An intentional behavior change also
needs an explicit intent decision. Normal loop entry, managed continuation and
Git adoption consume the same durable findings. Deleting their store cannot clear
a hold already retained by the Git authority.

Tasks refer to requirements, findings and dependencies without copying their prose.
Elicitation completes with its decision or retained question, review with its review, and experiment
with its observed run. Delivery binds an immutable work definition and completes
only against the matching `accepted:<basis-id>` after explicit Git adoption.
`core task-cancel` records cancellation without certifying completion or stopping
an agent process; use `work-cancel` for host cancellation.

To query, first retain a snapshot with `core snapshot --input JSON` (an empty
object selects the initialized authority). Use the returned snapshot ID in
`query` with a question kind (`findings`, `blockers`, `evidence` or `changes`),
scope and byte budget. Follow its cursor until complete. An old snapshot remains
historically repeatable; inspect the separately reported currentness before acting.

## Agent sequence with the rebuilt core

1. Discover the relevant Allium closure. Before targets exist, use
   `loop-prepare --phase elicit` with a goal, slug and focus; omit `--target`.
2. Run the pinned Allium skill's routing and phases. Retain questions and decisions
   when requirements need judgment. The harness does not add a second phase router.
3. Propagate tests and have a distinct reviewer inspect expected values, coverage,
   observations and unresolved judgment. Capture the complete canonical baseline.
4. Implement the reviewed slice. Capture actual runs and open durable findings for
   counterexamples. Test-design freshness excludes implementation bodies; final
   behavioral evidence includes them. A broad review must be wholly current before
   any narrower part is reused.
5. Submit validated phase artifacts with `core phase`, linked to their actual run.
   `core projection` generates retained ledger, trace and report bodies. The records
   distinguish submitted results from evidence that a particular agent ran.
6. Complete weed and independent witness, then use the existing exact Git
   review/adoption commands. Continue an interrupted host only after process
   cessation is established; an uncertain observation keeps the fence closed.

When relocating source, move it and update imports/project entries first. Then
`core identity` validates the retained definition basis and repairs the explicit
identity mapping. Changed meaning, collisions and stale old locators are rejected.
It does not infer equivalence from similar names. Reading contexts become stale
when source navigation changes even when the behavioral identity is preserved.
For declaration removal or reordering within an existing Allium file, rerun
`author setup`: it retires removed locators, keeps their historical identity
bases, and preserves a shifted positional declaration only when its retained
definition matches uniquely.


## First run: inspect the billing specification

Run these from the repository root. Keep the same shell so `RUN_DIR` is available
to later examples; every run gets its own output directory.

```sh
RUN_DIR="$(mktemp -d)"

bin/intent advanced discover --root examples/billing
bin/intent advanced workspace-view --root examples/billing --by context

bin/intent advanced lower --project examples/billing/project.json \
  --output "$RUN_DIR/module.json"
bin/intent advanced module-check --module "$RUN_DIR/module.json"
bin/intent advanced requirements --project examples/billing/project.json \
  --output "$RUN_DIR/requirements.json"
```

These commands inspect the specification without running an application target.
They need neither Python nor Node.js.

### Optional: verify the billing implementations

This example has Python and JavaScript targets. Install Python 3.11+ and Node.js
18+ to run their checks or the demo below. Keep the same `RUN_DIR` from inspection.

```sh
bin/intent advanced verify --project examples/billing/project.json \
  --manifest examples/billing/targets.json --output "$RUN_DIR/evidence.json"
bin/intent advanced check --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json"
bin/intent advanced plan --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json"
```

`verify` executes the target commands declared in `targets.json` and records their
actual results. `check` combines those results with current meaning, coverage and
revision checks. `plan` lists remaining work; it does not schedule agents.

The billing example passes its target checks while its organizational choices
remain unselected. Seeing `passing-tests` alongside `choose-refinement` work is
expected: successful tests do not choose or adopt a policy.

For an end-to-end demonstration in a separate fictional Git repository:

```sh
bin/intent advanced demo --output "$RUN_DIR/demo"
```

Read the generated `REPORT.md`. The demo exercises a defect, a correction, stale
tests after a specification change, and explicit Git review/adoption. It does
not adopt anything in your current checkout. Choose a fresh output directory.

## Know which files you author and which the tools maintain

Ordinary authoring changes Allium and target code/tests. The authoring commands
maintain the supporting files below; inspect them when diagnosing or reviewing a
mechanical change. Existing deliberately authored catalogs and native layouts are
preserved.

| File or directory | What belongs there |
| --- | --- |
| `specs/<context>/*.allium` | Canonical entities, behavior, rules, invariants and open questions. |
| `specs/README.md` | A human-readable map of contexts and reading order. |
| `project.json` | Tool-maintained entry files, stable declaration IDs and catalog locations. |
| `catalog.json` | Organizational relationships; the authoring path maintains its generated projection from reviewed source relationships. |
| `implementations/` or your existing source layout | Target code and ordinary tests in their own languages. |
| `targets.json` | Tool-maintained runner configuration, artifacts and reviewed test mappings. |
| `decisions/` | Explanations and decisions useful to people finding their way around. |
| `review-governance.json` | Checked compatibility projection after `intent advanced init`; use review commands rather than editing it. |
| `.allium-loop/` | The agent loop's local ledger, trace and witness artifacts. |

Generated modules, graphs, context packets and evidence are outputs. Change the
source that generated them. Catalogs organize meaning without duplicating the
behavioral specification. Existing project layouts can use optional
`allium-workspace.json` overrides; moving your source is not required.

To start a workspace at a new path:

```sh
bin/intent advanced workspace-init --root "$RUN_DIR/new-project" --namespace commerce
bin/intent advanced discover --root "$RUN_DIR/new-project"
```

This creates a starter spec, project/workspace files, navigation guides and an
ignore file. Add behavior, implementation and tests; use `author setup` to
configure a target. Scaffolding does not invent an implementation or a reviewed
target configuration.

## A normal working day

1. **Orient and describe.** Read the Allium files and run `author status`. Use
   `author setup` for new scope. Select one behavior with `author select`, or
   register competing interpretations with `author alternatives`.
2. **Choose context.** For alternatives, record a policy with `author choose`; then use
   `author prepare` to hand the goal and selected scope to the pinned Allium skill.
3. **Design and review tests.** Propagate real cases, register them with
   `author tests`, and have an independent reviewer inspect them with
   `author review` before implementation.
4. **Implement and observe.** Change the target through the agent host or normal
   development tools. Use `author run` to retain red and green observations;
   `author status` shows current evidence and blockers.
5. **Assess and accept.** Complete the Allium witness when policy requires it.
   Review the committed candidate and use `author accept` for explicit Git
   acceptance.

If code changes, regenerate evidence. If selected Allium meaning changes, review
the affected tests and their `against` mappings before verification can treat
them as current. `verify` never updates those approvals for you. Comment-only
edits need no semantic reapproval, although exact-source context and loop
receipts can still become stale and need regeneration.

The billing runners accept the harness's JSON input protocol. Invoke them through
`verify`; running a runner script with no input is not an equivalent test command.

## Trace behavior and fetch compact context

Using the evidence from the first run:

```sh
bin/intent advanced graph --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json" \
  --output "$RUN_DIR/graph.json"
bin/intent advanced graph-check --graph "$RUN_DIR/graph.json"
bin/intent advanced trace --graph "$RUN_DIR/graph.json" --intent billing.issue

bin/intent advanced context --graph "$RUN_DIR/graph.json" \
  --focus billing.issue --purpose implementation --output "$RUN_DIR/context.json"
bin/intent advanced context-check --graph "$RUN_DIR/graph.json" --packet "$RUN_DIR/context.json"
bin/intent advanced context-read --graph "$RUN_DIR/graph.json" \
  --packet "$RUN_DIR/context.json" --resource scope
```

The default packet is a compact index. Fetch `--resource index`, `--resource scope`,
or a listed `--resource 'node:<node ID>'`. Follow `next_cursor` with `--cursor` on
the same resource when a response is paged. `--max-bytes` controls page size.
Use `context --format full` when you need an embedded packet.

`closure.complete` says whether the semantic traversal finished. A `next_cursor`
says more output remains to be delivered. Finishing pagination cannot resolve an
incomplete closure. A stale packet needs a fresh graph/context, not hand-edited
hashes. Read retrieved source before changing or reviewing behavior.

See [retrieval](RETRIEVAL_SPEC.md) and [graph interfaces](GRAPH_SPEC.md).

## Advanced agent workflows

Use `author prepare` for the ordinary skill handoff. The commands below expose
the exact host request, checkpoint and witness boundaries when an integration
needs direct control.

### Prepare work for an agent host

Select existing Allium IDs and targets. Preparation is a CLI action; elicitation,
propagation, tending, weed and witness are agent skills.

```sh
bin/intent advanced loop-prepare --root examples/billing \
  --goal "Implement the reviewed billing and exact-total behavior" \
  --slug billing-totals --phase propagate \
  --focus billing.refinement.issue --focus arithmetic.refinement.sum \
  --target python --target javascript --output "$RUN_DIR/request.json"
bin/intent advanced loop-read --root examples/billing \
  --request "$RUN_DIR/request.json" --resource scope
```

Give the host the absolute request path and tell it to follow the pinned skill
entry point named by that request. The request supplies scope, target commands
and native loop artifact locations; it does not itself start an agent. After
test review, prepare an implementation request with `--phase implementation`.
A changed source, target or workspace requires a fresh retrieval request.

Useful prompts, with paths and IDs substituted for your project:

> Read the prepared request at REQUEST_PATH and follow its pinned Allium entry
> point. Propagate tests for the selected behavior. Reconcile every source
> obligation, including prose contracts. Stop at the independent test-design
> review boundary and retain the review inputs and hashes.

> Independently review the canonical Allium and proposed tests in WORKSPACE.
> Check expectations, coverage, actual observations and unresolved judgments.
> Return an approved or changes-requested record tied to the exact baseline.
> Identify concrete behavior that a plausible wrong implementation could pass.

> Implement the approved baseline in WORKSPACE. For new behavior, retain a
> meaningful red result before changing code. Run the declared tests and Allium
> weed, then prepare the independent witness boundary. Preserve failures and
> decisions; do not weaken tests or manufacture phase results.

### Retain the final witness

At convergence, preserve typed phase records, ledger and trace. For committed
adoption, commit the candidate inputs before checkpointing. Archive any previous
witness, then run:

```sh
bin/intent advanced loop-checkpoint --root examples/billing \
  --request "$RUN_DIR/request.json" --output "$RUN_DIR/checkpoint.json"
```

The independent agent now runs the pinned witness. Freeze source, tests, target
code, ledger and trace during that pass; its only write is the new witness file.
In particular, do not add the verdict to the ledger before ingestion.

```sh
bin/intent advanced loop-ingest --root examples/billing \
  --checkpoint "$RUN_DIR/checkpoint.json" --output "$RUN_DIR/receipt.json"
bin/intent advanced loop-check --root examples/billing --receipt "$RUN_DIR/receipt.json"
```

Ingestion checks the frozen inputs and native artifacts and reruns declared
target suites. These commands need real completed loop artifacts; running them
immediately after preparation is not a shortcut to a PASS. See
[the host contract](WORKFLOW_SPEC.md) for the complete sequence.

### Enforce requirements and test review

Opt in with `intent advanced review-init --root WORKSPACE`. After
`intent advanced init`, these commands write through the canonical record
authority and maintain a checked compatibility
projection. One core test review can satisfy the same implementation gate;
it does not approve tests. Use `review-record` to append requirement, decision,
baseline and review records with the store's current `--expected` fingerprint.

`review-baseline` captures selected inputs for inspection. An independent review
must name that baseline. `review-check --phase implementation --focus ID --target ID`
checks the resulting gate. Preparatory `elicit`, `propagate` and `review` phases
remain available before approval. Commit the governance file for Git durability.

See [test-design review](TEST_REVIEW.md) for reviewer questions and
[review governance](REVIEW_GOVERNANCE.md#commands) for exact record shapes and
commands. An agent records its own identity as an agent; decisions that require
human judgment stay blocked until a human supplies the resolution.

### Run durable local work through Codex

The optional work profile starts and supervises a real Codex CLI process in a
managed Git worktree. It needs canonical requirement references, a committed
base, registered acceptance policy and the preparation prerequisites. Create a
definition using [the work-definition schema](WORK_EXECUTION.md#cli-boundary).

The following are templates; replace uppercase values with current values from
your work records. The first work-store revision is `none`; subsequent mutations
must use the latest returned `revision`.

```text
bin/intent advanced work-create --repository REPO --definition work.json --expected-revision REV
bin/intent advanced work-show --repository REPO --work WORK_ID
bin/intent advanced work-launch --repository REPO --work WORK_ID --attempt ATTEMPT_ID --expected-revision REV
bin/intent advanced work-status --repository REPO --work WORK_ID
bin/intent advanced work-recover --repository REPO --work WORK_ID --fence FENCE --expected-revision REV
bin/intent advanced work-resume --repository REPO --work WORK_ID --from-attempt STOPPED_ID --attempt NEW_ID --expected-revision REV
```

`work-launch` supervises in the foreground. Inspect from another terminal.
`work-resume` reuses the exact saved session and worktree after the predecessor
is proven stopped. `work-recover` reconciles observations without launching.
Live or uncertain attempts block another invocation. Attempt IDs are unique across
the entire authority, including different work items. Implementation launch and
resume also compare the work's requirement revisions with the current heads in
both the owning repository and its worktree. If a requirement advances, create
a new work definition on the reviewed current basis; keep the old work as history.

Current applicable adverse reviews and blocking decisions in the owning authority
also stop implementation continuation. The diagnostic identifies the record that
needs resolution. Their applicability uses the worktree's own scope and inputs;
an unrelated judgment or a test edit confined to the owning checkout does not
replace the worktree's reviewed basis.

Use `work-hold` for work awaiting an explicit human resolution; `work-release`
records that resolution without launching. `work-cancel` is terminal for the
work. These commands require the current fence and store revision. Read
[local work execution](WORK_EXECUTION.md) for hold/resolution files, interruption
behavior, retained logs and recovery details.

After a quiescent agent produces a committed candidate, `work-candidate` records
it. Perform the ordinary witness/review/adoption flow separately. `work-complete`
checks the exact accepted outcome; a successful host exit never completes work
by itself.

## Advanced Git review and adoption

`author accept` is the ordinary acceptance request. The sequence below exposes
each Git authority step for integrations that need to inspect them separately.

Use your project's repository, with Allium, catalog, target and review inputs
committed. Git commands evaluate committed blobs, not uncommitted edits.

1. Run `git-init` once with the project/target paths, scope and required goals and
   targets. Add `--require-review` and `--require-loop` when those profiles are
   part of the project's acceptance policy. Initialization adopts no behavior.
2. Use `git-propose --candidate COMMIT --kind policy` with explicit
   `--select goal=refinement` choices for new or changed meaning. Use an
   `implementation` attempt only when selected policy stays the same.
3. Run `git-verify` against the same candidate, then `git-review` with the attempt
   and evidence. Supply the current `--loop-receipt` when required.
4. Once the decision is authorized, call `git-adopt` with the same inputs and a
   reason. Inspect the result with `git-show` or `git-graph`.

See [the copyable Git command sequence](SPEC.md#8-git-review-and-adoption).
The default accepted ref is `refs/heads/intent-accepted`. Adoption updates that
dedicated ref while preserving the user's checkout and index. It does not merge
or deploy the implementation. If the accepted basis changes, make and review a
new attempt; an old attempt cannot be replayed.

## Advanced command reference by job

Each command in this table is invoked as `bin/intent advanced COMMAND`. For
ordinary work, use the `author` actions above.

| Job | Commands |
| --- | --- |
| Operate evidence records directly | `init`, `status`, `run`, `query`, `complete`, `core` |
| Check canonical ownership | `authority --root DIR --check` |
| Set up and find a workspace | `workspace-init`, `discover`, `workspace-view` |
| Read Allium as structured data | `lower` / `allium-lower`, `module-check`, `module-graph`, `requirements` |
| Run checks and find remaining work | `verify`, `check`, `plan` |
| Inspect meaning and provenance | `graph`, `workspace-graph`, `graph-check`, `trace` |
| Retrieve bounded context | `context`, `context-read`, `context-check` |
| Prepare and retain an agent loop | `loop-prepare`, `loop-read`, `loop-checkpoint`, `loop-ingest`, `loop-check` |
| Retain requirements and reviews | `review-init`, `review-record`, `review-baseline`, `review-check` |
| Accept a committed candidate | `git-init`, `git-propose`, `git-verify`, `git-review`, `git-adopt`, `git-show`, `git-graph` |
| Track and supervise local work | `work-create`, `work-show`, `work-status`, `work-launch`, `work-resume`, `work-recover` |
| Hold, cancel or close work | `work-hold`, `work-release`, `work-cancel`, `work-candidate`, `work-complete` |
| Try the complete example | `demo` |

`--root` selects a workspace; `--project` and `--manifest` select authored files;
`--repository` selects Git authority. `--output` retains JSON. Use output paths
separate from canonical inputs: overwriting protected source, tests, manifests
or control artifacts is rejected.

## When a command blocks

| Observation | Next action |
| --- | --- |
| Missing native binary or Allium tool | Run setup, or select a compatible installed executable. |
| Unresolved meaning or incomplete closure | Inspect reported Allium IDs, imports and open questions; resolve the selected slice. |
| Uncovered obligations or stale test mappings | Review the source-to-test reconciliation and update the approved mappings. |
| Stale evidence, packet or receipt | Regenerate it against the current inputs; retain the old observation as history. |
| Implementation review gate blocked | Resolve scoped decisions and retain a current independent baseline approval. |
| Work requirement changed | Create a new work definition for the current reviewed requirement revisions. |
| Work authority judgment blocks continuation | Resolve the identified applicable review or decision through its owning record interface. |
| Stale expected revision or fence | Read current state before deciding whether the operation still applies. |
| Host status uncertain | Inspect retained logs and use recovery; establish cessation before attempting resume. |
| Tests pass but choices remain unselected | Review alternatives and make an explicit adoption decision. |

Core recording uses exit **0** for a retained observation even when its run failed; inspect the recorded outcome.
Exit **0** otherwise means the requested operation completed; inspection may still show
remaining work. Exit **1** means an observed incomplete, stale, failed or blocked
operation. Exit **2** means invalid input, setup/tooling failure or an unsafe
output path. Read the JSON diagnostic as well as the exit status.

Passing tests, an Allium witness, and accepted Git state answer different
questions. Keep all three records when your workflow requires them.

## Check changes to the harness itself

Target verification checks your application's declared targets. Contributors
need Python 3.11+ and Node.js 18+ for the existing harness suite and its fixtures.
These are development dependencies. Use a fresh output filename:

```sh
cargo test --locked --manifest-path native/Cargo.toml
python3 reports/rebuild/test-design/run_legacy.py \
  --binary native/target/debug/intent \
  --approval reports/rebuild/reviews/legacy-runner-review-02.json \
  --output "$RUN_DIR/original205.json"
```

The native tests cover the rebuilt core. Python is only a contributor runner for
the unchanged 205 historical counterexamples. The reviewed runner pins their
test inputs to the Git checkpoint and requires every selected test to execute;
old document freeze chains remain historical evidence. Use `--list` to inspect
the preserved inventory and `--test FULL_TEST_ID` for an explicit subset.

The bootstrap's separate Rust boundary tests need no Python:

```sh
cargo test --locked --manifest-path tools/bootstrap/Cargo.toml \
  --target-dir .tools/bootstrap/target
```

The work-execution cases inspect and stop their own child processes. Run the full
suite in an environment that permits those operations. A sandbox that denies
`ps` causes supervisor and cleanup failures; retain that failed run and correct
the execution permissions before rerunning the unchanged tests.

See [the setup cleanup evidence](reports/bootstrap-cleanup/),
[the promotion evidence](reports/rust-only-promotion/) and
[migration notes](MIGRATION.md) for preserved history and archive recovery.
