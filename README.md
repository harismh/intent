# Intent: Allium-driven specification graph

```mermaid
flowchart LR
    setup["intent setup"] --> status["intent status"]
    status --> select["intent select / alternatives / choose"]
    select --> prepare["intent prepare"]
    prepare --> review["intent tests / review"]
    review --> run["intent run"]
    run --> status
    status -->|"revise"| prepare
    status -->|"ready"| accept["intent accept"]
```

**Describe behavior in Allium. Trace independent implementations to it. Review
what the tests establish, then explicitly adopt a Git revision.**

Intent is a Rust harness around the pinned official Allium parser, CLI and agent
skills. Allium owns behavior, test derivation and semantic review. The harness
connects source identities, intent relationships, target tests, retained judgments
and observations. It does not interpret business logic in a second language.

## Start

Install from this repository, then use the launcher or installed binary in your
project:

```sh
sh scripts/setup_native.sh
bin/intent --help
bin/intent setup --root /path/to/project
bin/intent status --root /path/to/project
bin/intent prepare --root /path/to/project --goal GOAL
```

With `intent` on your PATH, daily work from the project directory is:

```sh
intent setup
intent status
intent prepare --goal GOAL
```

An omitted `--root` finds the nearest configured workspace, falling back to the
current directory. `setup` discovers Allium files and asks for concrete scope or
runner configuration when necessary. For a new project, use
`intent advanced workspace-init --root DIR --namespace NAME`, then edit the
starter `specs/main.allium`.

Installation requires Git and Rust/Cargo; add `--offline` when dependencies are
cached. Targets need their own runtimes. Semantic phases need an agent host:
`prepare` writes a scoped handoff and does not launch an agent. See the
[user guide](USER_GUIDE.md) for the daily workflow and
[native guide](native/README.md) for installation details.

## What the graph tells you

The graph preserves Allium definitions and source anchors, then connects explicit
behavior/outcome/assumption relationships and each target's mapped test cases.
`status`, the workspace graph and `explore` share an assessment of current support.

- **Mapped:** an actual case is linked to a revision-pinned obligation.
- **Reviewed:** an independent reviewer approved the exact test basis.
- **Observed:** the configured target produced a result against current inputs.
- **Adopted:** an explicit decision accepted an exact Git candidate.

These states are separate. A file link is navigation; a passing mapped case is
finite evidence. Neither establishes semantic completeness or adopts code.
`intent explore` opens the graph locally, with clickable declared spec, code and
test paths. See the [explorer guide](docs/GRAPH_EXPLORER.md).

## Authored meaning and retained evidence

Author business behavior in `.allium` files and implement it with ordinary source
and tests in each target language. Commands and agent actions maintain the JSON
configuration and evidence. No manual JSON authoring is needed for routine work.

| Artifact | Responsibility |
| --- | --- |
| `specs/**/*.allium` | Behavior, rules, invariants and open questions |
| Native source and tests | Independent implementations and checks |
| `project.json`, `catalog.json`, `targets.json` | Generated identities, relationships, runner configuration and proposed mappings |
| `intent-records/` | Durable mapping plans, requirements, judgments, findings and observations |
| `.allium-loop/` | Local native skill ledger, trace and witness artifacts |
| `.intent/` | Local handoffs, exports, caches and interrupted-publication state |
| Accepted Git ref | Explicit adoption history |

Generated does not mean disposable: decisions, runner configuration and observed
results cannot be reconstructed from Allium alone. Retain `intent-records/` and
configuration with source. `.intent/cache/` is disposable; an active publication
journal is not. [Workspace conventions](WORKSPACE_SPEC.md) explain the layout.

`tests` records explicit obligation-to-case links. Without finer links, it proposes
only the selected declaration's whole-behavior review; it does not invent coverage
for machine obligations or dependencies. The [support handoff](design/ALLIUM_SUPPORT.md)
defines cross-target mappings, currentness and recovery. Allium remains responsible
for deciding whether the assertions express the intended behavior.

## Reading and development

[The documentation map](docs/README.md) links daily commands, host APIs and design
references. `intent --help` lists routine actions; `intent advanced --help` groups
lower-level workspace, evidence, graph, agent-loop, Git and local-work interfaces.
The [Allium-first design rule](design/ALLIUM_FIRST.md) governs additions.
[The changelog](RELEASE_NOTES.md) records recent changes.

[The billing example](examples/billing/README.md) has independent Python and
JavaScript targets. The maintained harness tests are Rust:

```sh
cargo test --locked --manifest-path native/Cargo.toml
bin/intent advanced authority --root . --check
```

[Historical reports](reports/README.md) retain their original scope and commands;
they are not current readiness claims. Dependency closure remains conservative,
mappings require semantic review, and local observations are unsigned. The harness
does not provide formal proofs, a remote scheduler, automatic adoption or deployment.

The [verification evidence design](design/VERIFICATION_EVIDENCE.md) adopts future
external checker integration through reviewed formalizations and scoped results.
Allium remains the business authority; Lean, Bend and other tools may provide
evidence under explicit assumptions. These integrations are not implemented yet.
