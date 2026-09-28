# Intent user guide

```mermaid
flowchart TD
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

Allium owns behavior and the semantic loop. Intent is a Rust harness that selects
context, retains actual test and review evidence, and records explicit Git
acceptance. A passing test, semantic review, witness, and adopted commit
answer different questions. One Allium spec can drive independent implementations
in different languages.

## Start

From this repository root, install the Rust harness and pinned Allium tools:

```sh
sh scripts/setup_native.sh
bin/intent --help
bin/intent advanced --help
bin/intent help prepare
```

Setup needs Git and a Rust/Cargo toolchain, with dependencies available locally
or for download. Use `sh scripts/setup_native.sh --offline` if they are cached.
Normal harness use needs no Python. Application targets need their own runtimes;
the billing example uses Python 3.11+ and Node.js 18+. An agent workflow also
needs an agent host with access to the pinned Allium skill. The supported CLI is
`bin/intent` or its compiled Rust binary; the Python launcher is retired.

To create a project, choose a new or empty directory:

```sh
bin/intent advanced workspace-init --root /path/to/project --namespace commerce
```

Open its generated `README.md`, then replace the starter question in
`specs/main.allium` with one concrete behavior. Until then, `status`
reports `needs-behavior`. Existing projects can keep their native file layout;
`setup` discovers Allium sources or accepts explicit `--spec` paths.

## Read command results

Daily results group the outcome, behavior and target, evidence, blockers, and
next action. `review` also displays the actual source, tests and helpers with
line numbers, followed by coverage mappings. Use `--verbose` for provenance and
dependency paths, or `--json` for the complete machine-readable result.

`intent ACTION --help` (also `intent help ACTION`) lists that command's options,
examples and required inputs. See the [generated options](docs/CLI_OPTIONS.md)
and [scripting contract](docs/CLI_REFERENCE.md#output-and-scripting).

A stale selection blocks review before a verdict is recorded. Follow the repair
sequence: reselect or choose deliberately, repeat the original test mapping,
then inspect and review again. The harness never refreshes a decision silently.

Runs print progress to stderr; `--quiet` suppresses progress. Ctrl-C stops the
owned target and retains its interrupted observation before exiting.

Coverage distinguishes planner obligations from whole-declaration prose review.
A fully mapped planner result does not establish coverage of each prose invariant.
One actual native test can support several subjects without running or counting
that test more than once; retain explicit links through the propagation handoff.

## Work in Allium

Write intended behavior in Allium from a new goal or existing code. Check which
observed behavior is actually intended before treating it as a requirement.
Keep unresolved questions visible. Use `intent select` for one authored
behavior, or `intent alternatives` and `intent choose` for a real choice.

For an existing authored behavior, use the same commands regardless of domain
or target language. Replace the uppercase values with a source selector
reported by `status`, and the actor and goal for this change:

```text
bin/intent setup
bin/intent status
bin/intent select --source SOURCE \
  --by ACTOR --kind KIND --reason REASON
bin/intent prepare --goal GOAL \
  --phase propagate --focus SOURCE
```

`prepare` writes a scoped handoff; the agent host follows the pinned
Allium skill. Preparation does not run the agent or tests. Before implementation,
register actual cases with `intent tests` and have a distinct reviewer inspect
their assertions, helpers, coverage and counterexamples with `intent review`.
Then implement in the target's normal language and test layout, and use
`intent run` to retain current observations.

Use `status` after each pass to see current evidence and blockers. A
meaning or test gap sends you back to the spec and test review; a code defect
calls for a fix and another run. The host completes the skill's convergence and
witness checks when required. `intent accept` requests adoption of an exact
reviewed Git commit. Passing tests or a witness alone do not adopt a candidate.

Test mappings distinguish proposed links, independent review and observed results.
`tests --covers OBLIGATION=CASE` records a precise link; agent hosts can import
propagation mappings with `tests --reconciliation FILE`. Without finer links,
cases propose only the selected declaration’s behavior review. See the
[support handoff](design/ALLIUM_SUPPORT.md) for advanced details.

`status` distinguishes missing mappings, pending or stale review, and current
passing or failing observations for each obligation and target. Missing machine
or dependency mappings block approval; a green suite cannot fill them in. After
an interrupted mapping publication, repeat the same `tests` command to recover.
Do not remove its journal to bypass the blocker.

Status, implementation preparation and execution consult the same implementation
gate. A blocker names the source question and the existing dependency path that
brings it into scope. Review and prepared handoffs show exclusions explicitly;
keep unrelated uncertainty in a separate Allium context only when that reflects
the real boundary. Exclusion does not resolve a question.

The routine commands match `bin/intent --help`:

| Action | Use |
| --- | --- |
| `setup` | Discover or explicitly configure Allium source and target scope. |
| `select` | Select one authored contract, rule or surface. |
| `alternatives` | Relate competing authored behaviors to one intent. |
| `choose` | Record the selected interpretation. |
| `tests` | Map real test files and case identities to behavior and target. |
| `review` | Record an independent judgment on exact test inputs. |
| `prepare` | Prepare a scoped handoff to the pinned Allium skill. |
| `run` | Execute the configured target and retain its observation. |
| `status` | Show choices, currentness, evidence and the next action. |
| `accept` | Request explicit acceptance of a reviewed Git commit. |
| `explore` | Browse spec relationships and open declared source or target files. |

Run these commands from the project directory. After setup, an omitted `--root`
finds the nearest configured Intent workspace in the current directory or its
ancestors. With no configured ancestor, it uses the current directory. Pass
`--root DIR` to select another workspace explicitly. Readable output is the
default; use `--json` or `--output FILE` for tooling. `explore` uses the same
workspace default and starts a local browser view; see `intent explore --help`
for its options. [The command
contract](design/authoring/COMMANDS.md) documents authoring flags, target
setup, review inputs and acceptance gates. When `status` cannot choose an
action without a human judgment, it explains the blocker instead of inventing
a command.

## Project shape and authority

Use `bin/intent explore --root DIR` to view the current graph in a local browser.
Select a spec to follow related behavior, target bindings, mapped checks and
clickable source, code, and runner files. The [explorer guide](docs/GRAPH_EXPLORER.md)
explains how to choose an IDE and how to interpret shared target files.

```text
README.md                 First edit and project reading path
specs/README.md           Context map
specs/**/*.allium         Authored behavior, rules, invariants and questions
implementations/          Native code and ordinary tests for each target
decisions/                Human explanations and decision history
project.json              Tool-maintained Allium entry points and identities
targets.json              Tool-maintained target commands and proposed mappings
intent-records/           Retained mapping plans, evidence and judgments
.allium-loop/             Local Allium ledger, trace and witness artifacts
.intent/                  Local handoffs, exports and recovery journals
.intent/cache/            Disposable derived context
```

Commands generate configuration and records from explicit actions; they cannot
recreate decisions or execution history from Allium alone. Keep configuration and
`intent-records/` with source. Native support-plan records survive local cache loss.

This is a convention, not a mandatory migration. Existing source layouts work.
Edit Allium, implementation code and tests; let the CLI maintain catalogs,
bindings and evidence. The graph relates source, targets and observations but
does not replace Allium's behavior or a reviewer's judgment. See
[workspace conventions](WORKSPACE_SPEC.md) and [the billing example](examples/billing/README.md).

## Other workflows

`bin/intent advanced --help` groups the lower-level CLI into **Workspace and
discovery**, **Evidence and governance**, **Allium and context**, **Agent loop**,
**Git adoption**, and **Local work**. Use the [advanced CLI reference](docs/CLI_REFERENCE.md)
for every command, billing inspection, host checkpoints, Git gates, recovery and
contributor checks. The [documentation map](docs/README.md) links the detailed
interface specs and retained reports.

When authored sources have unresolved diagnostics, `intent status` shows the
upstream code, source location and repair guidance. When valid behavior exists
but none is selected, it lists source selectors and directs you to `intent select`.
