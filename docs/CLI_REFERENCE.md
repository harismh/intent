# Advanced CLI and workflow reference

Use [the user guide](../USER_GUIDE.md) for daily Allium work. This page covers
the lower-level Rust interfaces. Every command below is invoked as
`bin/intent advanced COMMAND`. `bin/intent advanced --help` is the command inventory. The exact
argument and record contracts live in the linked interface documents.

| `intent advanced --help` group | Commands |
| --- | --- |
| Workspace and discovery | `workspace-init`, `discover`, `workspace-view`, `workspace-graph` |
| Evidence and governance | `init`, `status`, `run`, `query`, `complete`, `core`, `authority`, `review-init`, `review-record`, `review-baseline`, `review-check` |
| Allium and context | `allium-lower`, `lower`, `module-check`, `module-graph`, `requirements`, `verify`, `check`, `plan`, `graph`, `graph-check`, `trace`, `link`, `context`, `context-read`, `context-check` |
| Agent loop | `loop-prepare`, `loop-read`, `loop-checkpoint`, `loop-ingest`, `loop-check` |
| Git adoption | `git-init`, `git-show`, `git-propose`, `git-verify`, `git-review`, `git-adopt`, `git-graph` |
| Local work | `work-create`, `work-show`, `work-status`, `work-launch`, `work-resume`, `work-cancel`, `work-hold`, `work-release`, `work-recover`, `work-candidate`, `work-complete` |

## Output and scripting

`intent ACTION --help` and `intent help ACTION` show command-specific help.
The [daily option reference](CLI_OPTIONS.md) is generated from those definitions;
`intent advanced COMMAND --help` lists lower-level arguments.

| Channel or mode | Contract |
| --- | --- |
| Daily default | Organized human-readable result on stdout; human errors on stderr. |
| Daily `--json` | One complete JSON result on stdout, or a JSON error on stderr. |
| `--output FILE` | Save complete result JSON, regardless of display mode. |
| `--verbose` | Include detailed provenance and dependency paths. |
| Progress | Stderr only; daily `--quiet` suppresses progress, never errors. |
| Advanced record APIs | Results and errors remain JSON; progress goes to stderr. `advanced link` uses the daily display flags. |

Human wording is not a scripting API. Use `--json`, inspect result state and
outcome, and keep stdout and stderr separate. `status` exits 0 when the query
succeeds even if work is blocked. Daily failed or blocked actions exit 1;
invalid input or runtime failures exit 2. An advanced recording operation can
exit 0 while retaining a failed native outcome: inspect `record.data.outcome`.
Foreground runs handle SIGINT/SIGTERM by stopping their owned process group,
retaining output and cessation evidence, then exiting 130/143 respectively.
Unknown cessation still fences further execution. Existing work-host cancellation
uses its separate work lifecycle commands.

Stale selections include repair guidance: deliberately select/choose again,
repeat the original mapping command, then inspect/review. No command silently
approves changed behavior. Typo suggestions are guidance and never autoexecute.

## Workspace and discovery

`workspace-init` creates a new root README, starter Allium source, project file,
navigation guides, and ignore rules. Edit `specs/main.allium` before running
`setup`. `discover` inspects an existing layout without running targets or
making adoption decisions. `workspace-view` indexes the selected Allium project
by context, lifecycle, actor and other views. `workspace-graph` attaches those
workspace relationships to the graph. See [workspace conventions](../WORKSPACE_SPEC.md).

```sh
bin/intent advanced workspace-init --root /tmp/new-allium-project --namespace commerce
bin/intent advanced discover --root examples/billing
bin/intent advanced workspace-view --root examples/billing --by context
bin/intent advanced workspace-graph --root examples/billing --output /tmp/workspace.json
```

## Evidence and governance

`init` establishes `intent-records/`; `status` reads its current state. `run`
retains an actual command invocation, output and observed result. `query` reads
a bounded immutable snapshot, and `complete` checks a task's declared
deliverable. `core OP --store DIR --input JSON` exposes typed records, findings,
phase submissions, snapshots and task operations. `authority --root DIR --check`
checks the canonical Allium ownership map and generated service document. See
[the evidence contract](../REBUILD.md) and [authority map](../AUTHORITY.md).

```sh
bin/intent advanced init --root /path/to/project --project project.json
bin/intent advanced status --root /path/to/project
bin/intent advanced authority --root . --check
```

`review-init` opts into the governance profile. `review-record` appends a
requirement, decision or review at an expected store fingerprint;
`review-baseline` captures exact test inputs; `review-check` evaluates the
implementation gate. See [review governance](../REVIEW_GOVERNANCE.md#commands)
and [test-design review](../TEST_REVIEW.md). One canonical review authority owns
each judgment after `init`; its compatibility projection is checked, not a
second editable decision source.

A retained command can exit successfully as a *recording* even when its observed
process failed; inspect `record.data.outcome`. The generic `exit_status` adapter
captures a command but supplies no native case coverage. Supported mapped
adapters and request shapes are in [the evidence contract](../REBUILD.md).
Findings survive later green runs until a supported correction and review resolve
them. Keep `intent-records/` with the source it describes; `.intent/cache/` is
disposable derived context.

## Allium and context

`allium-lower` and `lower` produce structured modules from the official Allium
frontend. `module-check` validates their wire shape; `module-graph` builds the
module graph. `requirements` exposes obligations, revision-pinned `obligation_refs`, and a review template. `verify`
executes declared target tests; `check` combines those observations with meaning,
coverage and freshness diagnostics; `plan` reports remaining work without
scheduling an agent. See [Allium integration](../ALLIUM_SPEC.md) and the
[service spec](../SPEC.md).

`graph` builds a candidate/provenance graph; `graph-check` checks its integrity;
`trace` follows an intent through it. `context` exports a bounded agent slice,
`context-read` retrieves pages or nodes, and `context-check` validates a packet.
`link` records exact code or test locations for the optional graph explorer.
See [graph interfaces](../GRAPH_SPEC.md), [explorer navigation](GRAPH_EXPLORER.md)
and [retrieval](../RETRIEVAL_SPEC.md).

For the maintained billing example, keep outputs in a fresh directory:

```sh
RUN_DIR="$(mktemp -d)"
bin/intent advanced discover --root examples/billing
bin/intent advanced lower --project examples/billing/project.json --output "$RUN_DIR/module.json"
bin/intent advanced module-check --module "$RUN_DIR/module.json"
bin/intent advanced requirements --project examples/billing/project.json --output "$RUN_DIR/requirements.json"
bin/intent advanced verify --project examples/billing/project.json \
  --manifest examples/billing/targets.json --output "$RUN_DIR/evidence.json"
bin/intent advanced check --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json"
bin/intent advanced plan --project examples/billing/project.json \
  --manifest examples/billing/targets.json --evidence "$RUN_DIR/evidence.json"
```

The inspection commands need no application runtime. Billing verification needs
Python 3.11+ and Node.js 18+. Passing tests do not choose a refinement or adopt
a candidate. `check` reports unresolved meaning even if target tests pass.

## Agent loop

The daily handoff is `prepare`. For host integrations,
`loop-prepare` produces an exact scoped request; `loop-read` retrieves its
context. The agent host then follows the pinned Allium skill. At convergence,
`loop-checkpoint` freezes source, tests, implementation, native ledger and trace
for an independent witness. `loop-ingest` validates and retains the witness and
reruns declared target suites; `loop-check` validates the resulting receipt.
The scoped daily handoff supplies `phase_admission` templates for the existing
`core phase` and `core projection` APIs, plus pinned schemas and exact scope.
Templates are not evidence; only actual submissions carry result provenance.
Preparing a request does not run the skill or prove convergence. See the
[host contract](../WORKFLOW_SPEC.md) for commands, phase schemas and freshness.

Allium `/elicit` or `/distill` establishes the spec; `/propagate` derives tests;
implementation is ordinary target-language work; `/weed` may return to the spec,
tests or code; `/witness` independently assesses convergence. The harness retains
phase provenance without replacing Allium's semantic loop.

## Git adoption

`intent accept` is the routine interface. Lower-level `git-init` configures
scope and optional review/loop gates; `git-propose` records a policy or
implementation attempt against an exact commit. `git-verify` runs candidate
checks; `git-review` evaluates the attempt and evidence; `git-adopt` publishes
an explicit acceptance. `git-show` reads accepted state, and `git-graph`
exports its graph. See the [copyable sequence](../SPEC.md#8-git-review-and-adoption).

Git commands read committed blobs. Passing tests, reviewed test design and an
Allium witness are distinct from the final adoption decision. Adoption updates
the dedicated accepted ref; it does not merge or deploy application code.

## Local work

The optional foreground Codex host uses `work-create` for a durable definition,
`work-show` and `work-status` for inspection, and `work-launch` for a managed
worktree attempt. `work-resume` continues a proven-stopped session;
`work-recover` reconciles uncertain observations without launching. `work-hold`
and `work-release` retain human holds and resolutions; `work-cancel` closes work.
`work-candidate` records a quiescent committed candidate, and `work-complete`
checks its exact accepted outcome. See [local work execution](../WORK_EXECUTION.md)
for work-definition JSON, revisions, fences, logs and recovery commands.

An agent exit is an observation, not acceptance. A live or uncertain attempt
blocks another launch until cessation is established. Current requirements and
applicable adverse decisions are rechecked before continuation.

## Blockers and contributor checks

For uncertain native-command cessation, `intent status --json` exposes exact
`details.execution_fences` references. Use the advanced operation:

```sh
intent advanced core recover --store intent-records --input recovery.json
```

The host supplies `{"observation":{"id":"OBSERVATION_ID","revision":"REVISION"},
"contributor":{"id":"REVIEWER","kind":"agent"},"reason":"Check retained process cessation"}`.
An optional `expected_store_revision` guards publication. This command performs
read-only OS checks and appends a `process_recovery` observation, including the
contributor, reason and captured census. Inspect `recovered`; exit zero only means
the check was retained, not that the fence cleared. No PID is signalled.

Automatic recovery requires a ceased controller, complete retained identities,
the same host boot, and a quiescent process tree. Missing birth identities or an
incomplete descendant inventory remain fenced even if the old process group is
empty. There is no force flag. Original test outcomes and cessation are immutable;
successful recovery permits a new reviewed run, not adoption or a passing claim.
The native runner preflights census and controller identity before spawning, so
denied process-observation permissions fail before starting the target.

After a full OS restart on the original host, a human may supply the optional
`"restart_attestation":{"same_host":true,"full_os_restart":true}` with a
`"contributor":{"id":"OPERATOR","kind":"human"}`. Use the same exact
observation reference and explain the restart in `reason`. The producer observes
current boot identity/time; it requires that boot to be later than the retained
command end time and rejects any retained identity from the current boot.
Agents cannot supply the human attestation. This appends OS facts and the supplied
attestation with explicit local-clock and unauthenticated-contributor limits;
it never infers the original host from a copied store. Missing historical process
identities remain missing. Review `recovered` before a new run. Merely closing a
terminal, restarting the harness or creating another worktree does not qualify.

| Observation | Next action |
| --- | --- |
| Missing native binary or Allium tool | Run `sh scripts/setup_native.sh`, or select a compatible installed tool. |
| Open meaning or incomplete closure | Resolve the selected Allium questions and imports. |
| Missing obligation mapping | Inspect requirements and actual tests; retain explicit case links, then review. |
| Interrupted mapping publication | Repeat the same `intent tests` command; retain the recovery journal until it completes. |
| Stale mapping or test review | Inspect actual assertions and reconcile them against current Allium. |
| Stale context or loop receipt | Regenerate it against current inputs. |
| Changed work requirement or uncertain host status | Inspect retained records; create a reviewed work basis or establish process cessation before resuming. |
| Passing tests but no adoption | Review the candidate, configured gates and explicit decision. |

Exit 0 means the requested operation completed; an inspection can still report
work remaining. Exit 1 means an observed incomplete, failed, stale or blocked
operation. Exit 2 means invalid input, tooling/setup failure or an unsafe output
path. Read the structured result, especially for retained process observations.

For harness development, run the Rust suite:

```sh
cargo test --locked --manifest-path native/Cargo.toml
```

The pinned Python regression runner and its 205-case report are retained under
`reports/rebuild/` as historical evidence. Its frozen public CLI expectations
predate the top-level/`advanced` split, so it is not a current conformance check.
The work-execution suite needs permission to inspect and stop its own child
processes. The separate bootstrap boundary is checked
with:

```sh
cargo test --locked --manifest-path tools/bootstrap/Cargo.toml \
  --target-dir .tools/bootstrap/target
```

## Detailed test mappings

The daily command remains `intent tests`. Its optional `--covers OBLIGATION=CASE`
and `--reconciliation FILE` arguments retain explicit propagation links. See
[the support handoff](../design/ALLIUM_SUPPORT.md) for the artifact schema and
recovery behavior. Without finer links, cases propose only the selected
whole-declaration `behavior` review. Machine obligations and dependency subjects
need explicit mappings before approval. Native support plans survive cache loss;
`status` reports the shared current mapping/review/observation assessment.
`advanced link` only records clickable locations and cannot establish coverage.
No additional daily command or per-language semantic adapter is required.
[Native test transport](NATIVE_TEST_TRANSPORT.md) supplies an executable Rust
example of the existing JSON protocol and a conformance checklist for host runners.
