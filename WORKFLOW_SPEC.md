# Hosting the upstream Allium loop

Loop-host interface profile 0.7 within the Rust harness 0.8. Normative requirements
are in [SPEC.md](SPEC.md).

## Ownership and pins

Allium owns elicitation, distillation, tending, propagation, drift checking, routing,
decomposition, caps, its native ledger/trace and the independent witness. The harness supplies
workspace discovery, scoped context, revision provenance, retained observations and Git adoption.
[The Allium-first design rule](design/ALLIUM_FIRST.md) applies this ownership boundary to future
commands, records, and integrations.

For external verification tools, the [verification evidence design](design/VERIFICATION_EVIDENCE.md)
preserves this boundary: Allium owns intended behavior, an independent review owns
the mapping to a native formal proposition, the checker owns its scoped result,
and the harness owns evidence currentness and explicit adoption. Native proofs
are planned supplementary evidence, not currently supported adoption gates.

The official CLI remains pinned to Tools 3.6.1. Separately, [allium-workflow.lock.json](allium-workflow.lock.json)
pins the [JUXT Allium workflow](https://github.com/juxt/allium/tree/4870af97e4d742c66158e82a44fabec00d7a120a)
at revision `4870af97e4d742c66158e82a44fabec00d7a120a` (plugin metadata version 3.15.0).
Its unmodified skills, agents, hooks and MIT license are vendored under `vendor/allium/`.
Every file hash is checked before preparing or ingesting work. Vendoring does not install a
plugin, register hooks, choose an agent model, or start an agent process.

The loop operators are agent skills, not terminal CLI subcommands. An agent host executes the
pinned entry point in the selected workspace or worktree. This prototype emits the host
request and ingests its artifacts; it does not implement an autonomous agent scheduler.

## Routine handoff

Use `intent prepare --goal GOAL` for daily work. The handoff includes scoped
`obligation_refs` and the `intent-reconciliation/1` schema. The host runs the
pinned Allium skills and exports actual obligation-to-case links after propagation;
`intent tests --reconciliation FILE` retains those links and their provenance.
The sidecar supplements the upstream phase artifact because aggregate coverage
counts cannot reconstruct individual links. It does not replace the native ledger,
phase submission or witness. See [the support handoff](design/ALLIUM_SUPPORT.md).

An independent `intent review` approves the exact test basis before `intent run`.
Status and workspace graph assess each obligation/target against current mapping,
review and observation pins. Daily `intent accept` checks that support before the
existing exact-commit Git and enabled loop gates. The lower-level APIs below
remain available for host integrations; preparation itself runs no skill or test.

## Retain phase results from a daily handoff

A scoped `intent prepare --output FILE` includes `handoff.phase_admission`.
For each selected subject and target it supplies a request template, exact result
path, pinned phase schema and argv for the existing `advanced core phase` API.
It also supplies per-scope `projections` requests and argv for the same run.

The host runs the pinned skill, writes its actual typed result, fills the actual
phase, tick, mode and evidence references, writes the request to `request_file`,
and invokes its argv from the supplied `cwd`. Templates start at tick 1 in
`spec-first` mode; use `code-first` for extraction and preserve the chosen run's
goal/mode. Later submissions need their actual phase/tick and unique record IDs.
Elicitation decisions can use the pinned `tend` result. Preparation and review are
not extra phase-result schemas.

A tick is a loop iteration, not a phase counter. For example, one code-first
iteration can submit the following requests, keeping the same run, goal, mode,
subject and target:

| Record ID | Phase | Tick | Result path |
| --- | --- | --- | --- |
| `trial-distill-1` | `distill` | 1 | `.allium-loop/trial-distill-1.json` |
| `trial-propagate-1` | `propagate` | 1 | `.allium-loop/trial-propagate-1.json` |
| `trial-weed-1` | `weed` | 1 | `.allium-loop/trial-weed-1.json` |
| `trial-propagate-2` | `propagate` | 2 | `.allium-loop/trial-propagate-2.json` |
| `trial-weed-2` | `weed` | 2 | `.allium-loop/trial-weed-2.json` |

The last two rows apply only if the host actually starts another iteration to
address a test gap. This illustrates numbering, not a required phase sequence;
Allium chooses the routing. Keep distinct IDs and result files so later work does
not overwrite earlier evidence. Project the run after recording an iteration.

An empty `evidence` list records only `submitted_result` provenance. Attach exact
retained host/test record references when available; a model's narrative cannot
substitute for observed host execution. Projection reports missing evidence and
may remain incomplete. It does not create a witness or adopt a candidate. See
[the existing phase contract](REBUILD.md) and
[native test transport](docs/NATIVE_TEST_TRANSPORT.md).

The handoff and review inspection also show selected closure, dependency paths to
unresolved questions, loaded declarations outside the closure, and discovered
Allium files outside the configured project. These are scope explanations, not
new semantic relationships. Excluding a module neither resolves its questions nor
approves them. In-scope questions remain blocking for implementation. The prepared handoff links
the pinned loop classification guidance and native trace schema. See
[question classification and projection](docs/QUESTION_CLASSIFICATION.md) for the
available upstream information and the remaining admission boundary.

## Host request

```sh
bin/intent advanced loop-prepare --root examples/billing \
  --goal "Implement the reviewed billing and exact-total behavior" --slug billing-totals \
  --focus billing.refinement.issue --focus arithmetic.refinement.sum \
  --target python --target javascript --output /tmp/allium-request.json
```

`intent-loop-request/1` contains the goal, selected project and targets, current scoped graph
context, pinned skill entry point, native artifact locations and declared runner commands.
Preparation rejects incomplete context in the selected semantic closure, with the affected
IDs and diagnostic detail. An unrelated unresolved domain does not block a ready slice.
The final checkpoint recomputes that preflight; an earlier valid request is not continuing
readiness for a changed candidate.
It grants no adoption, merge or deployment authority. Source bodies remain on disk. The host
follows Allium's own loop; there is no alternate phase router in the harness.

Commands in this fixture use the service's JSON stdin runner protocol. Run them through
`intent advanced verify --project ... --manifest ... --output ...`, not as bare scripts without input.
The upstream host can use native test commands in other target adapters.

The CLI now supplies a compact context index by default. Fetch detail from the current
workspace using the saved request:

```sh
bin/intent advanced loop-read --root examples/billing --request /tmp/allium-request.json --resource index
bin/intent advanced loop-read --root examples/billing --request /tmp/allium-request.json --resource scope
# Use a listed node reference for a definition, source anchor, work item or evidence:
# bin/intent advanced loop-read --root examples/billing --request /tmp/allium-request.json --resource 'node:<node ID>'
```

Read relevant source and evidence before test review or implementation. Continue paged
results with `--cursor`; all reads have a byte budget and retain exact graph pins. A source,
target or workspace change requires a fresh request for retrieval. Final checkpointing
continues to check the current candidate independently. `--context-format full` preserves
the previous CLI envelope. The test-only RPC compatibility transport retains that full
default for preserved service tests; it is not a supported Python product API.
Neither mode runs agents or writes native loop artifacts. See [RETRIEVAL_SPEC.md](RETRIEVAL_SPEC.md).

## Test-design review before implementation

Follow [the reviewed-baseline protocol](TEST_REVIEW.md) after propagation and before
implementing new behavior. An independent reviewer reads the actual source, assertions,
fixtures and reconciliation, records unresolved judgments, and binds the decision to the
reviewed files. Freeze the approved source/test/mapping baseline, then observe red and
implement. Correct a mistaken test translation against unchanged Allium; change Allium only
when the intended behavior changes. Either case needs a new reviewed baseline.

Projects without the optional [review governance profile](REVIEW_GOVERNANCE.md) retain
the explicit agent-host protocol and trial evidence. Under that profile, preparation for
implementation checks the current approved baseline and scoped decisions. Explicit
`elicit`, `propagate` and `review` preparation remains available before approval. The final
witness checkpoint repeats the gate and pins the governance file alongside its other
exact inputs. These checks add no Allium phase or alternative router. Hashes and review
records remain insufficient to establish semantic test adequacy or historical execution
order on their own.

For a greenfield target, use discovery and `requirements` first, author its intended native
interface/tests, then register its command and artifacts with `intent setup` and map actual
tests with `intent tests`. The harness generates the target manifest. Select it with
`loop-prepare`, which uses existing target IDs rather than inventing commands or
bindings. `requirements` lists eligibility
for every graph subject. Actors stay in the source/context but their predicates are reviewed
through governing rules/surfaces, rather than listed as standalone behavioral obligations.

A supplied trusted principal can be a local immutable value. Use an external entity when
another specification governs it, and identify that import. Being supplied by the caller
does not alone establish external specification ownership. Authentication infrastructure
is a separate behavior when the scope calls for it.

## Final witness boundary

The native witness schema does not bind its result to a source commit or toolchain. The host
therefore creates a harness checkpoint immediately before invoking the upstream witness:

1. Drive the native Allium loop to its convergence gate. Preserve the native ledger, phase
   records and per-tick trace. Native phase outputs live in `ledger.last_results`.
2. For Git adoption, commit the candidate source, catalog, manifest and declared target
   artifacts before the checkpoint. The harness does not commit them automatically.
3. Remove or archive any earlier witness file, then run `loop-checkpoint` with the request.
4. Freeze source, tests, implementation, ledger and trace while the upstream witness runs.
   Its only write is the new native witness record. Do not update the ledger with the witness
   result until after ingestion; the receipt retains the pre-witness ledger and witness together.
5. Run `loop-ingest`. It validates and retains the native records, checks the frozen inputs,
   checks generated-test hashes and reruns the declared target suites.

```sh
bin/intent advanced loop-checkpoint --root examples/billing \
  --request /tmp/allium-request.json --output /tmp/allium-checkpoint.json
# The agent host now runs the pinned upstream witness against the frozen workspace.
bin/intent advanced loop-ingest --root examples/billing \
  --checkpoint /tmp/allium-checkpoint.json --output /tmp/allium-receipt.json
bin/intent advanced loop-check --root examples/billing --receipt /tmp/allium-receipt.json
bin/intent advanced workspace-graph --root examples/billing \
  --receipt /tmp/allium-receipt.json --output /tmp/loop-graph.json
```

The checkpoint contains exact source/configuration and declared target artifact hashes,
Allium logical scope and definition hashes, target fingerprints, CLI binary hashes, the
workflow revision/resource fingerprint, verifier fingerprint, native records and their hashes.
It records a Git commit only when all captured inputs match that commit's blobs. A dirty or
non-Git workspace may produce a local receipt, but cannot satisfy committed adoption evidence.

Receipt freshness is deliberately conservative: the full selected project snapshot is pinned,
including comments, even though its agent context can be a smaller semantic closure. Target
inputs cover the declared artifact inventory; undeclared runtime dependencies remain outside
this prototype's assurance.

## Native validation and observed status

The pinned upstream JSON schemas validate ledger, trace and phase records without translation
to a competing workflow format. The generic validator supports exactly their small current
vocabulary; unsupported schema keywords/types fail when evaluated. This is not a general JSON
Schema engine. No Allium parsing occurs in that validator.

The receipt is a provenance envelope (`intent-loop-receipt/1`) around those native records
and actual target-test observations. It reports `witness-pass` or `blocked`. To use a PASS
for adoption, this adapter requires substantive passing checks named `tests-pass`,
`no-test-weakened`, `coverage`, `weed-verdict`, `open-questions`, and `convergence`, with no
violations. These names are the host integration convention; the upstream schema itself
allows arbitrary check names. Red-before-green remains upstream's best-effort observation.

Contradictory records remain blocked: dirty weed, uncovered obligations, blocking questions,
failing/vacuous trace, changed generated tests, or failed/stale current target observations.
Code-first runs must retain their distill result; semantic freshness of that distillation
remains part of the upstream witness's judgment because its result schema has no dedicated
"nothing new" boolean. The harness does not infer such a claim from prose.

Weed and other semantic phases contain model judgments. The witness consumes those judgments
and rechecks deterministic observations. A receipt is an unsigned local observation, not a
formal proof, authenticated signature, or proof that a particular agent process executed.
The host and local test runner remain trusted. Structural consistency and hashes cannot
authenticate an actor who can rewrite every local input and receipt.

The graph retains `loop_run` as observed provenance. It links to the exact definition hashes
observed and to logical subjects; stale receipts do not certify changed definitions. Current
or stale input status remains separate from the recorded verdict and accepted history.

## Git review and retention

New registries can require loop receipts by adding `--require-loop` to `git-init`. This policy
participates in the authority/configuration fingerprint. Existing registries retain their
current target-test policy. A caller can also explicitly supply a receipt to a normal review;
then it is checked and retained if adopted.

```sh
bin/intent advanced git-review --repository . --attempt /tmp/attempt.json \
  --evidence /tmp/evidence.json --loop-receipt /tmp/allium-receipt.json
bin/intent advanced git-adopt --repository . --attempt /tmp/attempt.json \
  --evidence /tmp/evidence.json --loop-receipt /tmp/allium-receipt.json \
  --reason "Accept the reviewed Allium behavior and implementations"
```

The supplied receipt must cover every selected definition and candidate target, match the
exact candidate commit, and retain current tooling and passing mapped test observations.
All existing policy, review, coverage and compare-and-swap gates still apply. A successful
adoption embeds the complete receipt in the Git accepted record; ephemeral `.allium-loop/`
files are not the durable authority. Accepted graph exports retain that historical observation.
No receipt can select alternatives or advance the accepted ref by itself.

## Validation boundaries

The current Rust integration tests under `native/tests/` use explicitly synthetic phase and
witness records to test the host contract, while ingestion runs real configured target
processes. Those fixtures test plumbing,
contradiction rejection, freshness and Git retention. They are not evidence of a live agent
loop or of semantic conformance judged by upstream weed. Historical integration
trials tested the Allium CLI, ordinary test evidence and Git adoption independently.
