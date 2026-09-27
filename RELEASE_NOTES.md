# Changelog

```mermaid
flowchart LR
    setup["intent setup"] --> prepare["intent prepare"]
    prepare --> review["intent tests / review"]
    review --> run["intent run"]
    run --> status["intent status"]
    status -->|"revise"| prepare
    status -->|"ready"| accept["intent accept"]
```

Allium is the behavioral authority. The harness connects its loop to independent
implementations, retained observations and an accepted Git revision. These
entries describe changes to that boundary; [the user guide](USER_GUIDE.md)
describes the current daily workflow.

## 28 September 2026 — Follow-up trial guidance

- Prepared handoffs explain iteration numbering and link Allium's question
  classification guidance and trace schema; unknown classification stays blocked.
- Native transport review requires a real failing-case stdout/stderr smoke test.
  The Rust example and subprocess regression exercise green, red and restored green.
- Documented the upstream classification reuse boundary: aggregate trace counts
  alone do not establish scoped question dispositions.

## 27 September 2026 — Live-trial workflow corrections

- Daily status, implementation preparation and run share the effective gate;
  readable blockers include Allium question locations and dependency paths.
- Review and prepared handoffs expose scope exclusions without resolving questions.
  Handoffs include templates for existing phase-submission/projection APIs.
- A host-side Rust example and conformance checks document the existing JSON test
  protocol. No new daily command or language-specific semantic adapter was added.
- Process cessation/recovery behavior is unchanged.

## 27 September 2026 — Traceable support across implementations

- Allium requirements expose revision-pinned obligation references. `tests`
  retains explicit case links through `--covers` or a host-generated
  `--reconciliation` sidecar; absent links remain visible blockers.
- Native records retain mapping plans and many-to-many behavior, outcome and
  assumption relationships. Local cache loss does not erase those plans;
  interrupted mapping publication can be resumed with the same command.
- Status, workspace graph, explorer and daily acceptance share the support
  assessment. Proposed mappings, review, observations and adoption remain distinct.
- Root selection defaults to the nearest configured workspace. The maintained
  harness suite uses Rust, including independent Rust/JavaScript target checks.
  These fixtures test the protocol; their synthetic reviews do not prove live
  semantic convergence. See the [support contract](design/ALLIUM_SUPPORT.md).

## 25 September 2026 — Local graph explorer

- `intent explore` shows current spec relationships, target bindings, check
  mappings and clickable declared files in a loopback browser view. File clicks
  open in the default app or an explicitly selected editor. The view preserves
  the distinction between target-wide artifacts and per-check coverage. The
  responsive map groups shared endpoints, exposes observation freshness, and
  supports browser history and keyboard navigation.

## 23 September 2026 — Allium-first authoring and a smaller CLI

- `intent` is the routine interface for setup, behavior selection,
  alternatives, test review, agent handoff, execution, status and exact-commit
  acceptance. It uses existing graph, evidence and Git authorities.
- Lower-level commands are grouped under `intent advanced`. The redundant `demo` command is
  retired. `workspace-init` now writes a root README pointing to the first
  Allium edit, and status names that missing behavior before setup.
- The README and user guide show the harness command loop. Allium's semantic
  phases remain inside agent handoffs. The separate [advanced CLI reference](docs/CLI_REFERENCE.md)
  covers every lower-level command and lesser workflow.

The earlier [authoring checkpoint](reports/authoring/checkpoint/README.md)
records its contemporary trial, failures and unfinished witness. It is retained
as history, not a statement of current readiness.

## Earlier 0.8 milestones — Rust runtime and evidence core

- The supported product and installer moved to Rust with the pinned official
  Allium parser and CLI. The Python launcher and reference engine were archived;
  Python remains optional target and contributor tooling. See the
  [Rust-only promotion report](reports/rust-only-promotion/README.md).
- The evidence core added durable requirements, decisions, findings, scoped
  reviews, actual command observations and task history. A green rerun cannot
  erase a finding or an adverse review. Context reads became compact and
  retrievable; review and implementation gates use current source and test
  inputs. See the [rebuild report](reports/rebuild/README.md).
- Local work gained isolated Git worktrees, resumable Codex sessions, process
  fences, holds and recovery. Host completion remains separate from reviewed
  evidence and explicit adoption. See [local work execution](WORK_EXECUTION.md).
- Billing examples corrected the full Allium `String` currency domain in both
  Python and JavaScript targets. The [Allium-first two-target exercise](reports/allium-first-two-target/README.md)
  checks one behavior across both implementations.

The historical rebuild passed 53 independent Rust tests and 205 preserved
regression cases; its six-checkpoint scripted application trial retained 93
command invocations. Those are observations for that source revision, not a
live-agent benchmark. Exact receipts and adverse runs remain in the linked
reports. Current code should be assessed with current tests, Allium checking
and `intent advanced authority --root . --check`.

## Scope

The supported runtime is local Rust with Allium-first semantic ownership.
Test mappings and actor identities are reviewed local claims; the harness does
not supply formal proof, remote identity attestation, a scheduler or automatic
requirements completeness. Adoption does not merge or deploy application code.
