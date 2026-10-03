# Rebuilt evidence core

The behavioral contract is [core.allium](specs/harness/rebuild/core.allium).
This guide fixes the public transport and explains how it joins the retained
Allium, review, work and Git boundaries. It is not a second requirements language.
The rebuild starts from Git commit
`ec6625e0894fa68d95a28b0a792014023d5b5922`; that commit is the historical prototype.

## Evidence interface and authority

Routine work begins with `intent` (see the [user guide](USER_GUIDE.md)).
The lower-level evidence commands are grouped under `intent advanced` as
`init`, `status`, `run`, `query` and `complete`. They project the same core operations
described below. Existing explicit `git-adopt` remains the publication boundary.
Existing diagnostic commands remain available. Allium chooses its phases using
the pinned upstream workflow; the harness records the facts and applies gates.

```text
intent advanced init --root DIR [--project FILE]
intent advanced status --root DIR [--input JSON_FILE]
intent advanced run --root DIR --input JSON_FILE
intent advanced query --root DIR --input JSON_FILE
intent advanced complete --root DIR --input JSON_FILE
```

These entry points derive `DIR/intent-records` and invoke the corresponding core
operation. `init` builds `{root,project?}` from its arguments. `status` without an
input requests discovery status for known scope; a supplied input selects the
boundary and scope. The other inputs are exactly their core request objects
below. A named project is resolved from the configured root; explicit command
input-file paths are resolved from the invocation directory. The aliases add no
alternative readiness, recording or adoption policy.

Canonical small records and their referenced evidence bodies live in tracked
`intent-records/` in the project authority. Snapshots and query pages may live in
`.intent/cache/` because they can be regenerated. Deleting or ignoring candidate
records cannot remove a hold already retained in accepted history. An explicit
`--store` chooses another store for isolated tests or diagnosis; it cannot bypass
the store required by registered project/Git authority.

The [declaration inventory](specs/harness/rebuild/authority.json) maps all eight
rebuild areas to canonical contract declarations and names the retained review
and work boundaries. Its anchors are checked when the spec evidence is recorded.
The service/runtime authority inventory remains the root integration's companion
to this bounded module inventory. Markdown wire examples are interface guidance;
retained historical reports do not override these behavioral sources.

After `intent advanced init`, `intent-records` is also the authority for the existing
review wire interface. Initialization imports an existing `review-governance.json`
as a producer-owned immutable `governance_projection` record. `review-init` can
create it afterward. `review-record` validates the existing wire and updates that
core head and its exact JSON projection through one recoverable compare-and-swap
publication. Reads reject changed or missing projection bytes; they never import
edits silently. Repositories without `intent-records` retain the legacy interface
until explicit initialization.

Core requirements, decisions and test reviews participate directly in those same
gates. One current core `test_review` with the exact canonical baseline, its real
test author and four passing criteria can approve its declared subject closure
and exact target; it needs no duplicate wire approval. Complete baseline inputs
must remain current before any narrower coverage is used. An imported and a
native head cannot independently own the same logical kind and ID. A collision
is rejected with instructions to append a successor through its current owning
interface. A negative native review successor revokes that head's approval.

`record` admits authored context and explicit judgments. Real runs, process
observations, snapshots and accepted decisions are produced or independently
read at their actual boundaries. A typed record describing an accepted result
is a reference to that authority, never a second way to adopt.

## Transport version 1

Low-level invocation:

```text
intent advanced core OP --store DIR --input JSON_FILE
```

Input and output use UTF-8 JSON and snake_case. Unknown operation, unknown schema,
malformed data, invalid transitions and missing required references fail with a
nonzero exit and a diagnostic. Successful command capture returns zero even when
the captured command failed; inspect the recorded outcome. This preserves failed
experiments as valid evidence. A rejected request never returns a valid-looking
record. Record-changing responses have this shape:

```json
{
  "schema": "intent-core-result/1",
  "store_revision": "<new store digest>",
  "record": {
    "schema": "intent-core-record/1",
    "id": "<stable id>",
    "revision": "<record digest>",
    "predecessor": null,
    "category": "authored",
    "kind": "requirement",
    "subject": "<canonical subject id>",
    "target": null,
    "inputs": [],
    "evidence": [],
    "limits": [],
    "data": {}
  }
}
```

`data` is a discriminated typed payload selected by `kind`, not an unvalidated
extension object. `category` is assigned by the service. Lists have deterministic
ordering where the domain does not assign order. Record references in input may
use an ID to select its current head; retained evidence pins the exact revision.
Mutations may include `expected_store_revision`; a mismatch rejects atomically.
A missing expected store revision means the service captures the head at the
start of the operation and compares that exact head at publication. An intervening
writer causes a conflict; omission never requests last-write-wins behavior.
A successor additionally supplies `expected_revision` for the record being changed.

### Store and inputs

`init` input is `{"root":"/absolute/project/root"}`; an optional `project`
names the existing project configuration. It returns the common result envelope
with `record:null` and `root`. Repeating identical initialization is harmless;
changing an initialized store's authority is rejected.

An input selection is `{"kind":"test","key":"currency-tests","path":"tests/test_currency.py"}`.
`path` resolves within the configured project context, never the caller's current
directory by accident. The service captures a retained input:

```json
{
  "kind": "test",
  "key": "currency-tests",
  "path": "tests/test_currency.py",
  "digest": "<sha256 of exact bytes>",
  "resolver": "<canonical working-context identity>"
}
```

Kinds are `definition`, `test`, `helper`, `implementation`, `target`, `runner`,
`configuration`, `tool`, `requirement`, `decision`, `source`, `navigation`,
`candidate`, `accepted_basis`, `unknown`. Non-file kinds resolve from the canonical
Allium/Git/record authority by key; callers do not supply their current digest.
For definition inputs the digest is the existing official-Allium definition
identity, while source and navigation inputs retain provenance independently.
A supplied digest is rejected rather than treated as current observation.

Mandatory dependencies are selected by the producing method. A target run adds
its complete bound definitions, mappings, test/helper/implementation artifacts,
runner argv and working directory, timeout/adapter/configuration and tool identity.
Review capture uses the complete existing reviewed baseline and exact
subject-target coverage. A caller's optional `inputs` can add dependencies; it
cannot subtract mandatory ones. An ad hoc review over files is retained as a
judgment with its limits, but cannot satisfy project governance without the
complete current canonical baseline. Standalone command experiments retain
declared inputs and explicit limits for undeclared dependencies.

### Authored and decided records

`record` accepts:

```json
{
  "id": "requirement-currency",
  "kind": "requirement",
  "subject": "Money",
  "target": null,
  "inputs": [],
  "evidence": [],
  "limits": [],
  "data": {"summary":"Currency policy needs a decision","references":[]}
}
```

Admitted `kind` values and typed `data` fields:

| Kind | Category | Required data |
| --- | --- | --- |
| `requirement` | authored | `summary`, `references` |
| `question` | authored | `question`, `blocking` |
| `decision` | decided | `status` (`open`, `resolved`, `deferred`), `question`, `rationale`, `supplier:{id,kind}`; resolved additionally `choice` |
| `test_review` | decided | `verdict` (`approved`, `changes_requested`, `human_decision_required`), `author:{id,kind}`, `reviewer:{id,kind}`, `criteria`, `baseline`, `summary` |
| `implementation_review` | decided | `verdict`, `reviewer:{id,kind}`, `summary`; a finding-resolution review additionally names `resolved_findings` and its exact evidence |

`criteria` uses the existing expectations/coverage/observation/judgment review
shape. `baseline` refers to the exact existing canonical test baseline. Human
required decisions retain that requirement; a human supplier is required to
resolve one. Review independence remains the existing locally asserted identity
check. Submitted `test_observation`, `phase_result`, `adoption`, caller-selected
category, exit codes and other observed facts are rejected by `record`.

### Captured commands

`run` input:

```json
{
  "id": "currency-run-1",
  "subject": "Money",
  "target": "python",
  "argv": ["python3", "-m", "unittest", "discover", "-s", "tests", "-v"],
  "cwd": ".",
  "timeout_ms": 60000,
  "adapter": "unittest",
  "inputs": [{"kind":"test","key":"currency-tests","path":"tests/test_currency.py"}]
}
```

The observed record kind is `test_observation`, category `observed`. Its `data`
contains `argv`, canonical `cwd`, `timeout_ms`, `adapter`, `started_at`, `ended_at`,
`outcome`, `exit_code`, `tests`, `stdout`, `stderr`, `cessation`. Outcomes are
`succeeded`, `failed`, `timed_out`, `spawn_failed`, `cancelled`, `malformed`, `no_tests`.
`tests` is `{passed,failed,skipped,total}` for a structured adapter and `null` when
counts are not known. `stdout` and `stderr` are body references
`{digest:"<sha256>",byte_length:123,media_type:"application/octet-stream"}`. Cessation is
`proven` or `unknown`. The inputs and observed outcome cannot be supplied by the
caller. Zero observed tests and skipped required tests cannot produce a passing
test-coverage claim. Failed-but-valid observations may complete experiments.

`core recover` accepts an exact uncertain observation reference, contributor and
reason, and appends producer-owned `process_recovery` evidence. It reuses the host
process census and birth-identity checks; Allium semantic skills do not own OS
process lifecycle. Only a complete, same-boot inventory observed quiescent with
its controller ceased clears that observation's execution fence. Missing or
incomplete inventory cannot be reconstructed from current PID absence. Past
test evidence remains unchanged. See the CLI reference for the request contract.

Each check accumulates identities and uncertainty from previous recovery checks
of the exact observation and retains their references. Previously observed escaped
descendants cannot disappear from the next check's basis. A known process omitted
by the census receives an independent identity/existence check; limited visibility
remains uncertainty. Missing legacy inventory is normalized as incomplete only in
the working check, never in the original retained body.

For a legacy incomplete inventory, the same operation accepts an optional human
`restart_attestation` confirming `same_host` and `full_os_restart`. The producer
observes the current OS boot identity/time and compares it to the retained command
end time. A later boot, with no retained current-boot process identity, may clear
the exact fence. This is observed boot evidence plus supplied human judgment,
assuming truthful local clocks and an unauthenticated contributor; it is not an
automatic same-host proof. The old inventory and test outcome remain intact.

Core `run` supports `unittest` and `exit_status`; the latter captures bounded
general commands with unknown counts. Use ordinary `verify` with a target manifest
for the compatible `intent_json` request/response protocol. Core `run` rejects
`intent_json` before launch because it does not generate that protocol request.
The native Cargo count/case adapter is deferred; use `exit_status` to retain a
Cargo command without a mapped-coverage claim. Unsupported adapters fail
explicitly. Target schema version 3 adds runner adapter and `timeout_ms`; version
2 keeps its legacy behavior. Ordinary `verify` uses this recording boundary and
the same dependencies.

### Phase results and generated projections

`phase` input is:

```json
{
  "id": "currency-tend-1",
  "run_id": "currency-change",
  "goal": "task-currency",
  "mode": "spec-first",
  "tick": 1,
  "phase": "tend",
  "reason": "Clarify the currency policy before test propagation.",
  "subject": "Money",
  "target": "python",
  "result_path": ".allium-loop/currency-tend-result.json",
  "evidence": []
}
```

Supported phases are the pinned `distill`, `tend`, `propagate`, `weed`, `witness`
result schemas. Mode is `spec-first` or `code-first`; one run's goal and mode
cannot silently change. Elicitation may supply a tend result after capturing its
decisions. The service validates the exact upstream result schema and referenced
paths at admission, captures the result bytes and relevant input/schema hashes,
and resolves evidence references to exact revisions. No supplied input digest or
model prose substitutes for captured evidence.

The common response contains an observed `phase_result` record whose `data`
includes `run_id`, `goal`, `mode`, `tick`, `phase`, `reason`, `result` (body
reference), `result_schema`, and `provenance:"submitted_result"`. This observes a
validated submission. Actual agent execution is only asserted when the evidence
includes an independently captured matching host invocation. A submitted result
alone cannot certify that execution or satisfy a witness/adoption gate.

`projection` input is `{"run_id":"currency-change"}`. Its response is
`{schema,run_id,ledger,trace,report,complete,diagnostics}`, with body references for
the exact generated JSON ledger, JSONL trace and Markdown report. The projector
uses the pinned ledger/trace schemas, ordered phase records, exact current run
evidence and propagated file hashes. It does not ask a model to rename fields or
materialize paths. Missing required trace facts are explicit diagnostics and
`complete:false`; the projector does not invent zero counts or a clean verdict.
It may provide the valid partial ledger/report while the trace is incomplete.
This is a deterministic view of recorded facts, not another Allium phase router.

### Ordinary target profile

`intent-targets/3` retains the version 2 `targets` list, bindings, artifacts and
reviewed `checks`. Each target additionally has
`runner:{adapter,timeout_ms}`. A positive timeout is measured in milliseconds;
version 2 retains the compatibility adapter and its 10-second default.

`intent-targets/4` adds explicit per-binding and per-check `artifact_links` for
navigation to reviewed code and test locations. It retains the earlier runner
profiles and may omit `runner` for the version 2 protocol. Links must point to
declared artifacts; they do not change Allium obligations or runner results.

For `unittest`, every check additionally names a nonempty unique `cases` array
of exact native IDs printed by the configured verbose runner, for example
`__main__.CurrencyTests.test_empty_currency`. A case may explicitly support more
than one check. The adapter reads each native result; an aggregate successful
exit or test count cannot certify the mapped checks. Missing or duplicate native
IDs, skipped required cases, malformed summaries and incompatible exit/results
block the affected suite. A failed required case reports failing evidence.
All required cases passed, a consistent successful exit and unchanged captured
inputs are necessary for passing evidence. An unmapped successful case does not
fill a missing mapped case.

`intent_json` retains the existing request nonce and exact check-result protocol;
it does not add `cases` mappings. Standalone `exit_status` experiments remain
valid observations with unknown test coverage and cannot be a target verification
adapter. Unsupported target adapters reject explicitly. A future ordinary
adapter must define and review its native identity normalization before supplying
mapped coverage; recording a Cargo process by itself is not that mapping.

### Durable findings

Open a finding with:

```json
{
  "action": "open",
  "id": "empty-currency",
  "subject": "Money",
  "target": "python",
  "observed_revision": "<exact relevant observed input revision; source/definition when present>",
  "evidence": ["currency-run-1"],
  "counterexample": "The contract permits an empty currency but the target rejects it.",
  "blocking": true
}
```

Operation is `finding`. Its record kind is `finding`; `data` retains `status`,
`observed_revision`, `counterexample`, `blocking`, and the disposition when present.
The exact evidence records and original observed input pins remain inspectable.
Updates use the same operation:

```json
{
  "action": "resolve",
  "id": "empty-currency",
  "expected_revision": "<current finding revision>",
  "resolution_kind": "implementation_correction",
  "reason": "Corrected the behavior and exercised the original case.",
  "correcting_change": "<exact Git commit or retained change input>",
  "evidence": ["currency-run-2"],
  "decision": "currency-policy"
}
```

`resolve` requires the correcting change and current evidence addressing the
counterexample. `resolution_kind` is `implementation_correction` or `intent_change`.
Intentional behavior uses `intent_change` and additionally requires `decision`
and its revised canonical Allium basis. `defer`
requires `reason`; a request for `blocking:false` additionally requires a current
scoped policy/intent decision. `supersede` requires `successor`; it does not lose
the obligation. `reopen` requires fresh evidence and `counterexample`. Green runs
never update finding state. Status distinguishes all four states. Existing loop
implementation gates, work continuation and Git review/adopt inspect relevant
blocking findings in candidate plus accepted record history.
`blocking` defaults to true. Opening a finding with `blocking:false` requires the
same current scoped decision as a nonblocking deferral.
Evidence addresses the textual counterexample through an explicit current review
whose `data.resolved_findings` names the finding and whose `evidence` pins the new
run, or through an existing independently reviewed native case binding. The core
validates this relationship; it does not infer semantic coverage from prose.

### Tasks and completion

`task` input is `{id,purpose,subject,target?,requirements:[],findings:[],dependencies:[],work_id?}`.
Purpose is `delivery`, `review`, `elicitation`, or `experiment`. A delivery task
references the retained immutable work definition using `work_id`; that definition
fixes exact acceptance requirements. A preparatory task may omit `target`.

`complete` input is `{id,expected_revision,deliverable,limits:[]}`. For delivery,
`deliverable` is `"accepted:<basis_id>"`: the resolver reads the actual accepted Git
record and reuses the immutable task's `work_id` and existing exact completion
checks. No submitted record or source-ancestry shortcut can stand in for that
accepted result. Other purposes use an exact retained record ID. The service
resolves the exact deliverable kind: accepted Git result for delivery, review
verdict for review, decision/question for elicitation, observation for experiment.
It retains a task successor with `data.status:"completed"` and exact completion
reference. A rejected review or failed experiment may complete its own purpose.
They cannot complete a delivery task or discharge unrelated gates.

`task-cancel` takes `{id,expected_revision,reason,expected_store_revision?}` and
retains an explicit cancelled task revision. Cancellation releases no completion
dependency and cannot be revived through complete. It does not signal a process;
existing `work-cancel` retains invocation-control authority.

### Gates and status

`gate` and `status` input is `{boundary,subject,target?,candidate?,accepted_basis?}`;
boundary is `discovery`, `implementation`, or `adoption`. Scope may alternatively
be supplied as explicit `pairs:[{subject,target}]`; do not form a cross product.
Response has the common schema/store revision plus `gate:{outcome,inputs,support,
diagnostics,limits}`. Each diagnostic has `code`, `subject`, `target`, `record`,
`input`, `expected_digest`, `current_digest`, `explanation`, `next_action`, with
unknown references represented by null. Codes are `missing`, `stale`,
`contradicted`, `unresolved`, `invalid`, `unknown`. Gates inspect current mandatory
support and inherited policy themselves. Reads have no adoption/task effects.

### Snapshots, questions and exact bodies

`snapshot` input is `{project?}` and returns `snapshot:{id,inputs,graph,precision,
frontier}`. Repeated identical inputs reuse one validated immutable snapshot.
`query` input is `{snapshot,kind,subject?,target?,compare_snapshot?,cursor?,max_bytes}`.
Kinds are `changes`, `blockers`, `evidence`, `findings`. Its response is
`{schema,snapshot,query_identity,items,next_cursor,remaining_items,complete,
dependency_precision,frontier}`. The byte limit includes the whole serialized
response. If even one envelope/item cannot fit, return an explicit error instead
of an over-budget successful page. Cursors bind the snapshot and full query.
Historical snapshot queries remain repeatable; currentness is separate.
Items for `findings` are exact current finding records in the snapshot. Items for
`evidence` are `{record,current,diagnostics}`. Items for `blockers` are diagnostic
objects. Items for `changes` are `{record_id,before_revision,after_revision}` with
null for an absent side. Ordering is stable by ID then revision; changes compare
the named immutable snapshots, never an unrecorded live mixture.
The existing loop/context compact routes use this same snapshot and selection
cache. They compare current captured pins without reparsing or rebuilding the
whole graph for every page.

`body` input is `{digest:"<sha256>"}` and returns `{schema,digest,byte_length,encoding:"base64",data:"..."}`.
It returns exact stored bytes and validates their digest/length. Local body access
is not an authorization system: all bodies in the selected trusted store are
addressable. Missing/corrupt bodies fail. The body call has no query-page byte
budget. Query items carry references rather than silently truncating large bodies.

`identity` input is `{id,old_locator,new_locator,expected_definition}`. The caller first relocates source and adjusts imports/project files. This operation repairs only the explicit project identity mapping after validating the previous mapping and current official lowering at the new locator; it never moves source files. It validates
a unique explicit move, preserves stable identity only for unchanged definition
meaning, and updates the mapping atomically. Context source provenance changes
even when behavioral identity does not. Changed definitions or ambiguous/colliding
IDs require a separate explicit revision/decision.

## Scope of validation

`allium check` and `allium analyse` validate syntax and structural/process aspects.
Contract annotations remain reviewed prose obligations. They are not executable
proof. Actual source-to-test reconciliation, reviewed native tests, independent
implementation review, witness evidence and exact Git adoption remain necessary.

The release trial records an ordinary application change, a durable counterexample,
an independent intent decision, reviewed native tests, stale support after a policy
change, interruption and continuation, and exact adoption. It also records manual
interventions, defects, invalidations, bytes read and blocker explanation time.
Missing measurements or user-outcome evidence remain explicit limits.

## Retained mapping plans and intent relationships

`intent tests` publishes producer-owned `support_plan` records and immutable plan
bodies. Callers cannot forge these through `core record`; local authoring JSON
is navigation once native plan heads exist. Missing or edited cache entries do
not replace canonical plans. The existing publication head provides revision
preconditions and repeated identical plans do not add history.

A native requirement may include `relationships`: a list of `{behavior, outcome,
assumptions}` references to Allium subject IDs. All endpoints are captured as
definition inputs. This supports many-to-many rationale without creating another
behavioral language. Existing requirement records omit this optional field.
[The support handoff](design/ALLIUM_SUPPORT.md) describes schema and recovery.
