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

Agent calls need their host's usual access. `--help` currently lists commands globally, including
when placed after a command; use the linked reference documents for arguments.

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

## First run: inspect the billing specification

Run these from the repository root. Keep the same shell so `RUN_DIR` is available
to later examples; every run gets its own output directory.

```sh
RUN_DIR="$(mktemp -d)"

bin/intent discover --root examples/billing
bin/intent workspace-view --root examples/billing --by context

bin/intent lower --project examples/billing/project.json \
  --output "$RUN_DIR/module.json"
bin/intent module-check --module "$RUN_DIR/module.json"
bin/intent requirements --project examples/billing/project.json \
  --output "$RUN_DIR/requirements.json"
```

These commands inspect the specification without running an application target.
They need neither Python nor Node.js.

### Optional: verify the billing implementations

This example has Python and JavaScript targets. Install Python 3.11+ and Node.js
18+ to run their checks or the demo below. Keep the same `RUN_DIR` from inspection.

```sh
bin/intent verify --project examples/billing/project.json \
  --manifest examples/billing/targets.json --output "$RUN_DIR/evidence.json"
bin/intent check --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json"
bin/intent plan --project examples/billing/project.json \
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
bin/intent demo --output "$RUN_DIR/demo"
```

Read the generated `REPORT.md`. The demo exercises a defect, a correction, stale
tests after a specification change, and explicit Git review/adoption. It does
not adopt anything in your current checkout. Choose a fresh output directory.

## Know which files to edit

| File or directory | What belongs there |
| --- | --- |
| `specs/<context>/*.allium` | Canonical entities, behavior, rules, invariants and open questions. |
| `specs/README.md` | A human-readable map of contexts and reading order. |
| `project.json` | Entry files, stable declaration IDs and catalog locations. |
| `catalog.json` | Goals, alternative refinements and references to Allium behavior. |
| `implementations/` or your existing source layout | Target code and ordinary tests in their own languages. |
| `targets.json` | Runner commands, declared artifacts, bindings and reviewed test mappings. |
| `decisions/` | Explanations and decisions useful to people finding their way around. |
| `review-governance.json` | Durable requirements, decisions, baselines and reviews when enabled. |
| `.allium-loop/` | The agent loop's local ledger, trace and witness artifacts. |

Generated modules, graphs, context packets and evidence are outputs. Change the
source that generated them. Catalogs organize meaning without duplicating the
behavioral specification. Existing project layouts can use optional
`allium-workspace.json` overrides; moving your source is not required.

To start a workspace at a new path:

```sh
bin/intent workspace-init --root "$RUN_DIR/new-project" --namespace commerce
bin/intent discover --root "$RUN_DIR/new-project"
```

This creates a starter spec, project/workspace files, navigation guides and an
ignore file. Add your behavior, implementation, tests and target manifest. It does
not invent a working implementation or a reviewed target configuration.

## A normal working day

1. **Orient.** Read the spec map and relevant Allium files. Use `discover` and
   `workspace-view` to locate their implementation and lifecycle context.
2. **Describe the change.** Tend existing Allium, or elicit new behavior. Keep
   unresolved decisions visible. Update durable requirement/decision records
   when the governance profile is enabled.
3. **Design and review tests.** Use `requirements` and Allium propagation. An
   independent reviewer checks actual assertions, fixtures and source mappings.
   Resolve blocking judgments and freeze the approved test baseline.
4. **Implement.** Observe a meaningful failure for new behavior, change the
   target, then run `verify`, `check` and `plan`. Preserve red/green observations.
5. **Close the loop.** Run Allium weed and its independent witness with a harness
   checkpoint and receipt. Review the committed candidate and explicitly adopt
   it when ready.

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
bin/intent graph --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json" \
  --output "$RUN_DIR/graph.json"
bin/intent graph-check --graph "$RUN_DIR/graph.json"
bin/intent trace --graph "$RUN_DIR/graph.json" --intent billing.issue

bin/intent context --graph "$RUN_DIR/graph.json" \
  --focus billing.issue --purpose implementation --output "$RUN_DIR/context.json"
bin/intent context-check --graph "$RUN_DIR/graph.json" --packet "$RUN_DIR/context.json"
bin/intent context-read --graph "$RUN_DIR/graph.json" \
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

## Agent workflows

### Prepare work for an agent host

Select existing Allium IDs and targets. Preparation is a CLI action; elicitation,
propagation, tending, weed and witness are agent skills.

```sh
bin/intent loop-prepare --root examples/billing \
  --goal "Implement the reviewed billing and exact-total behavior" \
  --slug billing-totals --phase propagate \
  --focus billing.refinement.issue --focus arithmetic.refinement.sum \
  --target python --target javascript --output "$RUN_DIR/request.json"
bin/intent loop-read --root examples/billing \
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
bin/intent loop-checkpoint --root examples/billing \
  --request "$RUN_DIR/request.json" --output "$RUN_DIR/checkpoint.json"
```

The independent agent now runs the pinned witness. Freeze source, tests, target
code, ledger and trace during that pass; its only write is the new witness file.
In particular, do not add the verdict to the ledger before ingestion.

```sh
bin/intent loop-ingest --root examples/billing \
  --checkpoint "$RUN_DIR/checkpoint.json" --output "$RUN_DIR/receipt.json"
bin/intent loop-check --root examples/billing --receipt "$RUN_DIR/receipt.json"
```

Ingestion checks the frozen inputs and native artifacts and reruns declared
target suites. These commands need real completed loop artifacts; running them
immediately after preparation is not a shortcut to a PASS. See
[the host contract](WORKFLOW_SPEC.md) for the complete sequence.

### Enforce requirements and test review

Opt in with `review-init --root WORKSPACE`. This creates the governance store;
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
bin/intent work-create --repository REPO --definition work.json --expected-revision REV
bin/intent work-show --repository REPO --work WORK_ID
bin/intent work-launch --repository REPO --work WORK_ID --attempt ATTEMPT_ID --expected-revision REV
bin/intent work-status --repository REPO --work WORK_ID
bin/intent work-recover --repository REPO --work WORK_ID --fence FENCE --expected-revision REV
bin/intent work-resume --repository REPO --work WORK_ID --from-attempt STOPPED_ID --attempt NEW_ID --expected-revision REV
```

`work-launch` supervises in the foreground. Inspect from another terminal.
`work-resume` reuses the exact saved session and worktree after the predecessor
is proven stopped. `work-recover` reconciles observations without launching.
Live or uncertain attempts block another invocation.

Use `work-hold` for work awaiting an explicit human resolution; `work-release`
records that resolution without launching. `work-cancel` is terminal for the
work. These commands require the current fence and store revision. Read
[local work execution](WORK_EXECUTION.md) for hold/resolution files, interruption
behavior, retained logs and recovery details.

After a quiescent agent produces a committed candidate, `work-candidate` records
it. Perform the ordinary witness/review/adoption flow separately. `work-complete`
checks the exact accepted outcome; a successful host exit never completes work
by itself.

## Review and adopt a committed candidate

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

## Command reference by job

| Job | Commands |
| --- | --- |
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
| Stale expected revision or fence | Read current state before deciding whether the operation still applies. |
| Host status uncertain | Inspect retained logs and use recovery; establish cessation before attempting resume. |
| Tests pass but choices remain unselected | Review alternatives and make an explicit adoption decision. |

Exit **0** means the requested operation completed; inspection may still show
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
python3 tests/run_rust_only_promotion.py \
  --manifest reports/bootstrap-cleanup/profile-v1/conformance.json \
  --binary .tools/intent/bin/intent --scope full \
  --output "$RUN_DIR/harness-conformance.json"
```

Python orchestrates these tests; the harness operations execute in Rust. The
reviewed current profile preserves all 205 native cases and records the setup
and guide evolution. Use `--scope prior` or `--scope promotion` to run a focused subset, and
`--list` to inspect the inventory without claiming a test pass. Earlier frozen
runners remain historical profiles, with their original paths and assumptions;
use the current runner for this distribution.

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
