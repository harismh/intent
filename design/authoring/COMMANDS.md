# Authoring path command contract

The behavioral authority for this bounded path is
[`EverydayAuthoring`](../../specs/harness/authoring.allium). This document fixes its
public transport so tests and implementations can be developed independently.
The original [experience proposal](authoring.allium) remains broader than this
slice. Specification and transport agreement does not itself establish runtime
support; retained tests and the trial establish what is implemented.

## Common boundary

```text
intent ACTION [--root DIR] [--json] [--output FILE] [--verbose] [--quiet] ...
```

This is the routine command surface. The lower-level graph, host, evidence and
Git operations are available as `intent advanced COMMAND` for explicit control
and automation. Routine actions use the same underlying authorities rather than
creating separate records or acceptance rules.

Without `--root`, use the nearest configured Intent workspace in the current
directory or its ancestors; with no configured ancestor, use the current
directory. An explicit `--root` takes precedence. Ordinary output is readable
text, including the source, meaning, result and next action. `--json` emits one
result object on stdout.
`--output FILE` writes that same object, independent of display mode. Existing
protected-output checks run before every possible effect. Paths supplied as
source, tests, helpers or artifacts are workspace relative; unsafe or escaping
paths and symlink traversal reject. Executable argv is passed directly, not
interpreted as shell text. Repeated `--arg` preserves order; `--arg=--flag` passes
a literal leading-dash value. Unknown actions or flags reject.

A source selector is `path.allium#Contract:Name`, `path.allium#Rule:Name`,
`path.allium#Surface:Name`, or an unambiguous declaration name. The routine
selection and candidate/test review path accepts these behavior declarations.
Named candidates need not share a file or imports. An ambiguous short name lists
full source selectors; it does not choose a declaration. Names and proximity
never infer a semantic relationship.

The stable JSON envelope is:

```json
{
  "schema": "intent-authoring-result/1",
  "action": "status",
  "state": "needs-choice",
  "summary": "Invoice total policy is awaiting a choice.",
  "next_action": "Choose one of the two invoice total policies.",
  "details": {}
}
```

`state` is `ready`, `needs-source`, `needs-behavior`, `needs-setup`, `needs-selection`, `needs-target`,
`needs-evidence`, `needs-choice`, `needs-review`, `blocked`, `recorded`, `passed`,
`failed` or `adopted`; `next_action` is a string or null. Extra diagnostic fields
are allowed. Status adds `details.next_command`, a shell-quoted runnable command
when the next operation can be determined without supplying a human judgment or
inventing required inputs; it is null otherwise. Each workflow entry carries its
own `next_command`, and the workflow-level command is set only when a single
distinct command applies. A selected candidate with current independent test
approval receives an implementation handoff command until a current implementation
phase is recorded; only then can status suggest running its target. A current
failure, passing observation awaiting adoption, unresolved choice, missing target
or test mapping, and decisions requiring contributor identity have no guessed
command. Text output prints available commands. Invalid
invocations use human errors by default and the established CLI error envelope
with `--json`. Progress uses stderr, suppressed by `--quiet`. Command-specific
help and the generated [option reference](../../docs/CLI_OPTIONS.md) share the
parser option definitions. Compact status shows source, evidence, blockers and
next action; `--verbose` preserves full source and provenance inspection.
Every `Source` below is `{selector,path,line,name,text}`: the canonical full
selector, relative path, positive declaration line, declaration name and exact
Allium declaration text. Do not strip `@guidance` into normative prose.

Exit 0 means a requested inspection or recording completed. Status inspection
can report unresolved or stale state with exit 0. A blocked mutation/execution
or observed failed run exits 1. Invalid arguments, unsafe paths, missing tools
and malformed setup exit 2. A recorded adverse review is still a completed
recording and exits 0. Foreground target interruption retains a cancelled
observation and cessation evidence, then exits 130 for SIGINT or 143 for
SIGTERM. No action silently makes a Git commit.

A stale selection blocks review before recording a verdict. Its diagnostic
names the changed source and gives an ordered repair sequence: deliberate
select/choose, repeat the test mapping, inspect/review. Repair placeholders
require actual contributor identity, kind and rationale; nothing autoapproves.

## Setup

```text
intent setup [--spec PATH ...] [--project PATH] [--manifest PATH]
  [--namespace NAME]
  [--target NAME --command EXECUTABLE --arg ARG ... --artifact PATH ...
   --adapter unittest|intent_json --timeout-ms MILLISECONDS]
```

Discover an existing project and target manifest, honoring their configuration.
When no project exists, explicit files or unambiguous normal discovery can supply
it; the tool writes the project and workspace support without a handwritten JSON
step. An explicit file list defines the complete intended entry-file scope rather than
silently adding every discoverable Allium document. On a later setup, an explicit
list replaces that entry-file list while preserving catalogs and existing identity
records. For a move, supply the complete desired list with the new path. Reconcile
an old locator to a unique new declaration only when its existing definition basis
is unchanged; retain its stable identity and make source-dependent review stale.
Multiple matches block with full selectors, and a simultaneous meaning change is
not automatically treated as identity preservation. Without an explicit file list,
missing old entries prompt the concrete setup action rather than silent deletion. Allium syntax must validate before publication.
Removing a declaration from a still-present file retires its current locator
without deleting retained history. Indexed declarations such as open questions
are matched to a unique retained definition when their positions change;
ambiguous matches block rather than attaching history to a different question.
The defaults for newly generated files are `project.json` and `targets.json`;
new target manifests use `intent-targets/4` with empty navigation links.
An explicit existing project/manifest is preserved, including authored catalog
meaning and declaration identities. Repeated unchanged setup is idempotent.

A new target requires its explicit argv, artifacts and adapter; its default limit
is 10,000 ms. The bounded path runs in the target manifest's parent, which must be
the workspace root for newly generated manifests. It does not promise per-target
working directories. Existing target layouts remain usable through existing
configuration. Unsupported adapters reject rather than guessing a coverage model.
Only `unittest` and the existing `intent_json` target adapter are in this slice.
The target need not be supplied until execution configuration is needed. No setup
command executes the target or creates a successful observation. Existing target
configuration may be reused without repeating its command. A supplied command for
an existing target is an explicit reconfiguration and makes dependent support
stale; omitted options retain it.

Initialize or reuse canonical local records and independent review governance.
Do not initialize Git adoption merely to inspect an uncommitted workspace.
On ambiguity or validation failure, explain concrete options and publish no
configuration changes. An interruption after validated publication begins may
leave recoverable mechanical partials, but never an approving judgment or a success
claim. Retrying the same request reconciles completed records and continues or
reports the remaining action without control-file repair.

A concrete recoverable prefix is an absent generated target manifest after the
project, source identities and a canonical choice were retained, before test
mapping/review publication. With those retained inputs intact, repeating the same
explicit setup recipe reconstructs the missing target configuration while
preserving the exact prior choice and history. Until reconstruction, absent
configuration is not positive support for execution or adoption. Recovery creates
no approval, passing observation or adopted behavior. It must not substitute a new
authority or discard history merely because a generated support file is absent.

Details: `project` and `manifest` (relative paths or null), `targets` (names),
`choices` (objects with `kind` and string `options`), `executed_commands: 0`.

## Select one behavior or relate alternatives

```text
intent select --source SOURCE
  --by CONTRIBUTOR --kind human|agent --reason TEXT
intent alternatives --intent SOURCE --candidate SOURCE ...
  --by CONTRIBUTOR --kind human|agent --reason TEXT
intent choose --intent SOURCE --candidate SOURCE
  --by CONTRIBUTOR --kind human|agent --reason TEXT
```

`select` records one explicit authored contract, rule or surface as the selected
candidate. It creates the same source-backed goal, refinement and resolved
decision used by the test-review path. The contributor and rationale are retained.
Repeating an unchanged selection is idempotent. Selection is not test approval,
execution evidence or Git adoption. Use `alternatives` when there are genuinely
competing behaviors; a second candidate is not required for ordinary work.

`alternatives` explicitly registers at least two candidates against the authored
intent. Repeat registration may add candidates; omission never removes an
existing candidate. Preserve exact source bases and the contributor's rationale
in canonical records. Maintain generated catalog/source mappings as projections.
Do not overwrite an authored catalog entry or its meaning on a collision; explain
the conflict. Retain an open decision for a newly registered group and select
nothing. Existing resolved choices remain resolved when new alternatives appear,
but changed governing inputs may make their support stale.

`choose` requires membership in that group. It resolves the same canonical
intent decision, pins the selected candidate's exact definition, and reports
actual affected support. Its scope is the workspace's existing policy authority,
not an implicit target-specific policy override. Other alternatives remain
visible. An identical choice with unchanged source basis is idempotent; a changed
candidate basis requires a new recorded judgment even if its name is unchanged.
No accepted Git ref changes. Actual Allium `open question` declarations remain
open unless edited; the organizational choice does not rewrite source.

Alternative details: `intent` (Source), `candidates` (Source list), `selected`
(Source or null), `decision_status` (`open` or `resolved`).
Choice details: `intent`, `selected`, `previous` (Source or null), `adopted: false`,
`impact` (list of `{kind,subject,state,reason}`). Impact kind is `tests`, `review`,
`target` or `work`; its subject is a readable target, source selector or work
name. It explains known changes; an empty set is valid when no support exists.
Neither `stale` nor `unselected` means an earlier observed test failed.

## Prepare and review actual tests

```text
intent tests --candidate SOURCE --target NAME
  --test FILE ... [--helper FILE ...] --case NATIVE_CASE_ID ...
  [--covers OBLIGATION=CASE ... | --reconciliation FILE]
  --by AUTHOR --kind human|agent --reason TEXT
intent review --candidate SOURCE --target NAME
  --by REVIEWER --kind human|agent
intent review --candidate SOURCE --target NAME
  --by REVIEWER --kind human|agent
  --verdict approved|changes-requested|human-decision-required --summary TEXT
  --expectations TEXT --coverage TEXT --observation TEXT --judgment TEXT
```

`tests` prepares a proposed baseline and binding using the actual named files and
case identifiers. Supplied test/helper paths must be declared target artifacts;
otherwise explain the missing setup declaration. Without explicit finer links,
cases propose only the selected declaration's `behavior` review. They do not
cover machine-planned or dependency obligations automatically. `--covers` names
individual obligations and cases; `--reconciliation` imports the mapping already
performed by propagation across the selected scope. Incomplete mappings remain
inspectable, but approval requires the missing links. An independent reviewer
must assess the actual assertions. No successful execution,
approval, complete formal proof or semantic equivalence follows from preparation.
The tool records current source/requirements/decisions, mapping, runner and file
bytes through existing baseline mechanisms. Existing configured mappings outside
this candidate scope are preserved. Changing tests or selection does not update
a previously approved baseline in place.

The optional `intent advanced link` command adds or removes an exact navigation
location for an already mapped behavior and target:

```text
intent advanced link --target NAME --intent INTENT_ID
  --role implementation|test [--check CHECK_ID]
  --path FILE --line NUMBER [--remove]
```

Test locations require a matching mapping ID from `review --json` (`mapping[].id`),
not the native case ID in `cases`. This keeps links to different subjects distinct
when they share an execution. Paths
are workspace-relative, must name declared target artifacts, and added links
must point to existing files and one-based lines. The command validates and
updates the generated target manifest without inferring coverage or test
adequacy. Changing a link stales the prior review baseline; repeat `tests` to
capture the new declaration before an independent `review`.

A `review` with no verdict shows the retained baseline's actual Allium, tests,
helpers, runner, proposed mapping, expected scope and currentness. It remembers
that exact inspection for this reviewer, candidate and target. This inspection
handle is supporting state, not an independent authority to approve. An approval
must be independent of the test author by contributor identity and includes
all four substantive explanations; blanket count-based or automatically generated
approval evidence is not supplied by the harness. The supplied kind is explicit:
agent actions cannot satisfy a decision requiring a human.

A verdict uses the previously inspected baseline, without recapturing new inputs.
If input bytes, governing judgment or baseline changed, it blocks before recording
approval and explains whether to prepare tests or inspect again. Missing inspection
also blocks. Review can request changes or retain a need for human judgment with
its summary and four explanations. Those outcomes never become positive support.
A retry after partial publication reconciles existing canonical records; it does
not ask the engineer to edit a ledger or substitute a newly captured approval.

Test details: `candidate` (Source), `target`, `review_state: "pending"`, `tests`
(relative file list), `cases` (native ID list), and `coverage` with
separate `machine` and `declaration_review` totals and mapped counts, plus
`claim: "proposed"`. Declaration review covers a whole declaration; individual
prose invariant coverage is not established. These counts describe obligations,
not native test executions. A native case may support several declarations through
separately reviewed mappings and still executes once. Status adds reviewed and
passing counts for each category.

Inspection details: `candidate`, `target`, `review_state`, `author` and `reviewer`
(`{id,kind}`), `sources`, `tests`, `helpers` (each `{path,content}` lists), `cases`,
`runner` (`argv`, `cwd`, `adapter`, `timeout_ms`), `mapping`, `assumptions` and
`uncovered`. A verdict result retains these or references the inspected basis
and includes `review_state` equal to its verdict. Diagnostic hashes are optional.

## Execute, inspect and accept

```text
intent prepare --goal TEXT [--slug SLUG]
  [--phase elicit|propagate|review|implementation]
  [--focus SOURCE ...] [--target NAME ...]
intent run [--candidate SOURCE] [--target NAME]
intent status [--intent SOURCE] [--candidate SOURCE] [--target NAME]
  [--history]
intent accept --commit GIT_REF --reason TEXT [--loop-receipt PATH]
```

`prepare` creates a handoff request for the pinned upstream Allium skill. Each
`--focus` names a source in the current workspace; each `--target` names a
configured target. When the project or focus is absent, preparation defaults to a
pinned `elicit` handoff, which may be targetless and focusless. With an existing
project and nonempty focus, the default is `implementation`; other phases require
the scope they need. An explicit non-`elicit` phase without a configured project
and focus returns a blocked result. Unknown or ambiguous focus selectors are
invalid invocations; target selectors must resolve in the current workspace.
An omitted slug is derived from the goal; a supplied slug must be lowercase
letters/digits separated by single hyphens. A blank goal is invalid input; an
invalid slug returns a blocked result. The result identifies the pinned skill
entry point and scope, and
may include the sealed native loop request when a project scope is available.
With `--output FILE`, it also gives the agent host that request path and a concrete
host action. An `elicit` handoff asks for a source behavior, observable example,
native test and unresolved meaning using Allium's existing skill.
This command does not invoke the skill or an agent, execute a target, record phase
evidence, or claim that work is done. A host follows the request using the pinned
Allium skill, which owns elicitation, distillation, tending, propagation, weeding
and witnessing. These are skill phases, not additional CLI actions. Preparation
does not resolve open decisions or grant review, acceptance or adoption authority.

`status` also exposes a derived `details.workflow` view:

```json
{
  "activity": "in_progress",
  "evidence": [],
  "raw_observations": [],
  "blockers": [],
  "next_action": "...",
  "next_command": null,
  "entries": [{
    "activity": "in_progress",
    "candidate": {"id": "...", "selector": "path.allium#Contract:Name", "name": "Name"},
    "target": "unit-tests",
    "selected": true,
    "phase": {"name": "weed", "mode": "spec-first", "run_id": "...", "current": true, "tick": 1},
    "phases": [{"phase": "propagate", "target": "unit-tests", "record": {"id": "...", "revision": "..."}, "result": {"digest": "..."}, "current": true}],
    "gates": {"implementation": "blocked", "adoption": "not_accepted"},
    "evidence": [{"kind": "phase", "phase": "propagate", "record": "...", "current": true}],
    "blockers": [],
    "next_action": "...",
    "next_command": null
  }]
}
```

Each entry is derived per candidate and configured target (or `target: null` if
none is configured) from current choices, review/test evidence, workflow records
and Git acceptance state. Entry activity is `alternative`, `needs_target`,
`evidence_ready`, `awaiting_observation` or `in_progress`; top-level activity is
`not_configured`, `no_candidates`, `source_blocked`, `needs_choice`, `evidence_ready`,
`awaiting_observation`, `needs_target` or `in_progress`. `evidence_ready` requires a selected
candidate, configured target, approved current review, current passing test
observation and no stale applicable phase evidence. `awaiting_observation` means
the implementation gate permits work but current passing test evidence is missing,
stale or unsuccessful. The top-level state summarizes selected entries, so review
approval alone never produces `evidence_ready`. With no
configured project, entries are empty and the object explains setup through its
blockers and next action. This is not a mutable current-stage field or an
independent source of approval. The implementation gate reports whether the
selected candidate/target has a current approved test review and non-stale phase
evidence that permit implementation; it does not claim passing execution. Gate values are
`blocked`/`permitted` for implementation and `not_accepted`/`accepted` for
adoption. Missing phase details
are null; `phases` lists the latest retained typed result reference for each
Allium phase in the target's active recorded run, including its summary, counts
or verdict. Older runs remain in the canonical record history. This is
provenance, not a second semantic decision. Phase/evidence currentness is derived
from the retained inputs. `raw_observations` lists explicit `exit_status` core runs tied to a visible
candidate, including their target, outcome and captured-input currentness. They
have `coverage: "unverified"` and never fill a mapped case, review or adoption
gate. A configured `intent run` continues to use its native mapped adapter. A
recorded unsuccessful phase or test outcome appears as evidence of that outcome
and remains distinct from an invocation error such as invalid arguments or an
invalid request. Status remains a successful read-only inspection when unresolved
work or blockers exist.

`run` resolves an omitted candidate from the current explicit selection and an
omitted target from an unambiguous configured target. It applies existing scoped
review/decision gates, executes the configured target and retains native evidence.
It never adopts. An explicitly supplied registered but unselected candidate may
be verified when its applicable current review and decision gates pass; that
observation does not change the current choice. A target may run cases for both
candidates, but only actual
mapped case results support a candidate; aggregate process success is insufficient.
Run details: `candidate`, `target`, `adopted: false`, `observation` with `outcome`
(`passed`, `failed`, `timed-out` or `error`) and `tests` (null or an object with
`passed`, `failed`, `skipped`, `total`). Exact execution records stay inspectable.

`status` can be used before setup and before selection. It describes alternatives,
current choice, support, observed outcomes, accepted state and next actions. It
preserves distinctions between absent, stale, failed, unselected and unresolved.
Normal output includes enough source meaning to distinguish the rounding policies.
`--history` includes earlier canonical choices/reviews/observations and accepted
revisions. It does not relabel an earlier observation with today's selection.

Status details are always lists/objects, including when empty:

- `choices`: `{intent: Source,candidates: [Source],selected: Source|null}` entries.
- `reviews`: `{candidate: Source,target,state}` entries; state is `missing`,
  `pending`, `approved`, `changes-requested`, `human-decision-required`,
  `incomplete-mapping` or `stale`.
- `observations`: `{candidate: Source,target,outcome,currentness}` entries;
  currentness is `current`, `stale` or `historical`, separate from the original
  observed outcome. An unselected candidate can retain a passing observation.
- Each workflow entry has an `implementation_check` from the same effective gate
  used by daily `run` and implementation `prepare`. Its diagnostics include source
  locations, retained questions and existing dependency paths where applicable.
  A blocked entry emits no executable implementation next command.
- `assessment`: `intent-support-assessment/1`, with exact store/graph/target pins,
  obligation/target rows, publication state and retained relationships. Rows keep
  mapping, review, observation and current passing support separate. A publication
  interruption prevents passing support and fences further daily mutations until
  the same `tests` action recovers. See [support details](../ALLIUM_SUPPORT.md).
- `accepted`: `{state,source_commit,selections}`; state is `none` or `accepted`,
  commit is a Git commit or null, and selections is a list of
  `{intent: Source,candidate: Source}`.
- `next_actions`: readable strings; `history`: retained events when requested,
  each with `kind`, `summary` and diagnostic `record` provenance. Otherwise `[]`.

`accept` resolves and pins the supplied Git ref before preparing any attempt. It
uses current explicit choices and configured required goals/targets, derives
policy versus implementation kind through existing rules, and rechecks actual
candidate evidence/review, current passing support for the scoped obligations and
targets, and any required Allium receipt. Existing adoption
policy and compare-and-swap publication remain authoritative. In a new workspace
with no Git registry, initialize from committed current supporting inputs with
independent review required; use its namespace as authority scope and preserve all
goals/targets. Unresolved extra authored goals are blockers, never silently omitted.
A missing required loop receipt yields a meaningful next action; supply one or
reuse an existing exact matching receipt through the retained workflow interface.
The helper never fabricates witness output or drops an enabled gate. Adoption
uses the existing configured Git committer identity and rejects when that identity
is unavailable. The independent reviewer remains the contributor recorded in the
prior test review; acceptance does not manufacture or replace that reviewer.

Acceptance details: `adoption` (`adopted` or `blocked`), `source_commit`,
`accepted_basis` (Git reference or null), `blockers` (existing diagnostic objects),
`selected` (intent/candidate source pairs). Blocked acceptance exits 1 and leaves
any previously accepted basis unchanged. If it initializes a previously absent
registry, that empty revision adopts no behavior and is reported as initialization,
not acceptance; no failed adoption can replace an existing accepted revision. Successful acceptance changes only the retained
accepted Git authority and its history, preserving checkout/index and alternatives.

## Bounded capability and trial

This slice does not automatically discover that two differently named contracts
mean the same thing, synthesize behavioral specs from arbitrary prose, schedule
agents, replace the host supervisor, or provide a general-purpose review editor.
A live agent may perform mechanical test and implementation work using this path
and existing Allium skills; those operations do not become engineer bookkeeping.
Core/work/loop diagnostic interfaces remain available for advanced host operations.

The test fixture must contain three separate official Allium contract declarations:
`InvoiceTotals` intent, `RoundEachLine` and `RoundAfterSum` candidates. They describe
at most 100 finite nonnegative decimal line values, each at most 1,000,000 with
at most three fractional digits. They require half-up rounding and a result with
two decimal places, including an empty collection, ordinary totals, the finite
maximum boundary and the distinguishing pair `0.005, 0.005`.
The two expected totals are `0.02` and `0.01`, respectively. These are intentionally
competing interpretations, not synonyms. The fixture may use a Python unittest
target; that is a target runtime dependency, not a Python dependency of the harness.

The trial must leave both candidates visible, display and defer the initial
choice and prepare actual discriminating assertions. After choosing, capture and
independently review the current test basis, establish passing evidence for that
candidate and explicitly accept it. Then change the choice and explain stale
support while the old accepted basis remains. Fresh review and acceptance can
then accept the other. Preserve both passing observations with their original
bases. Exercise source ambiguity, a changed test between inspection and verdict,
and an idempotent retry, without human edits to support JSON or copied hashes.
Record live-agent actions separately from scripted controls and preserve the
limits of each as evidence.

For deterministic recovery coverage, a test controller may remove the generated
target manifest from that known prefix, then exercise ordinary `setup` with the
same recipe. Label this an injected absent-publication state, retain the prior
canonical history, and verify preservation and absence of invented support before
and after reconstruction. This finite fixture does not claim an observed process
crash, torn write or concurrent publication race; those require separate evidence.
The user-visible retry and existing concurrency/fence guarantees still apply.

See [the Allium support handoff](../ALLIUM_SUPPORT.md) for the typed reconciliation contract, native retention and cross-target assessment.

Scoped handoffs include `scope_context`, discovered exclusions, and
`phase_admission`: request templates and argv for existing `core phase` and
`projection`, using actual goal/run/subject/target values and pinned result schemas.
The host supplies actual results and retained evidence. These templates grant no
execution or adoption claim. See [the host contract](../../WORKFLOW_SPEC.md).

Before a choice exists, `workflow.available_sources` lists authored selectors.
Valid unselected behavior yields `needs-choice` and selection guidance. Unresolved
source diagnostics yield `blocked` / `source_blocked`; `workflow.source_diagnostics`
preserves their codes, messages and source locations, also shown in human output.
An empty scaffold still asks for its first behavior. None of these read projections
selects a candidate or changes a review decision.
