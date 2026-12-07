# Intent v2 User Guide

```mermaid
flowchart TD
    init["intent init"] --> status["intent status"]
    status --> select["intent select / decision"]
    select --> tests["intent tests"]
    tests --> review["intent review --inspect / --verdict"]
    review --> run["intent run"]
    run --> status
    status -->|"code bug"| finding["intent finding open -> fix -> run -> resolve"]
    status -->|"adoption_ready"| accept["git commit && intent accept"]
```

Allium owns behavioral specification and the agent semantic loop. Intent v2 connects
authored Allium declarations to native implementations, reviewed test baselines,
bounded target runs, external verification claims, and explicit Git adoption.

## Workspace Layout

```text
intent.toml               Single workspace config (namespace, specs, aliases, policy, targets)
specs/**/*.allium         Authored Allium entities, values, rules, surfaces, open questions
intent-records/           Atomic RFC 8785 JCS store (HEAD, ops/, records/, blobs/)
.allium-loop/             Ephemeral Allium loop ledger, trace, and witness artifacts
refs/heads/intent-accepted
                          Git orphan ref storing accepted candidate history (intent-accepted/2)
```

Keep `intent.toml`, `.allium` specs, implementation/test files, and `intent-records/`
in Git. When running `intent accept`, Intent materializes the exact committed Git tree
into an isolated temporary directory so uncommitted working-tree edits can never satisfy
an adoption gate.

## Daily Workflow

### 1. Initialize & Inspect

```sh
bin/intent init --root /path/to/project --namespace billing
bin/intent init --root /path/to/project \
  --target unit --command cargo --arg test --adapter cargo_test \
  --artifact src/lib.rs --artifact tests/integration.rs
bin/intent status --root /path/to/project
```

Before `intent.toml` exists, `intent status` discovers `.allium` files and prints
onboarding guidance with exit code `0`.

### 2. Select Intent & Resolve Decisions

Select a single behavioral declaration (by `SubjectId` or `file.allium#Kind:Name` locator),
or register competing candidates and choose one explicitly:

```sh
# Single behavior
bin/intent select --subject specs/billing/invoices.allium#Rule:IssueInvoice \
  --by alice --kind human --reason "Scope invoice issuance"

# Competing alternatives
bin/intent select --subject billing.policy \
  --candidate billing.issue_v1 --candidate billing.issue_v2 \
  --by alice --kind human --reason "Evaluate v1 vs v2"
bin/intent select --subject billing.policy --choose billing.issue_v2 \
  --by alice --kind human --reason "Adopt v2 semantics"
```

Record explicit decisions (with optional `--human-required`, which blocks agent
resolution):

```sh
bin/intent decision --id dec-rounding --subject billing.issue \
  --question "How should half-cents round?" --option half_even --option half_up \
  --status resolved --choice half_even --human-required \
  --by alice --kind human --reason "Match accounting standard"
```

### 3. Pin Test Baseline & Independently Review

Pin test files, helper files, native case IDs, and obligation mappings (`--covers` or
`--reconciliation`):

```sh
bin/intent tests --subject billing.issue --target python \
  --test implementations/python/python_tests.py \
  --case billing.issue \
  --covers behavior=billing.issue \
  --covers rule-success.IssueInvoice=billing.issue \
  --by coder-agent --kind agent --reason "Map IssueInvoice obligations"
```

Inspect the exact authored Allium source, tests, helpers, and mappings, then record an
independent review (self-review by the baseline author is blocked with exit code `1`):

```sh
bin/intent review --subject billing.issue --target python --inspect
bin/intent review --subject billing.issue --target python \
  --verdict approved --by bob --kind human \
  --summary "Assertions faithfully cover IssueInvoice preconditions and transitions"
```

Notice the three-boundary separation: editing an implementation file **never** invalidates
`TestReview`, so you do not have to re-review tests while iterating on code fixes. Editing
a spec closure, test file, helper file, or runner config **does** stale the review and
requires an updated baseline and re-review.

### 4. Execute Targets & Track Findings

```sh
bin/intent run --target python --by bob --kind human
```

If a counterexample is discovered, open a durable blocking `Finding`:

```sh
bin/intent finding open --id find-neg-amount --subject billing.issue --target python \
  --counterexample "Negative amount accepted when currency is non-USD" \
  --by bob --kind human --reason "Found during edge-case review"
```

An open blocking finding blocks adoption even when `intent run` is green. Resolve it
either via `implementation_correction` (requires `--commit` or `--file` plus a current
passing `TestObservation`) or `intent_change` (requires a resolved `--decision`):

```sh
# After fixing code and re-running `intent run`:
bin/intent finding resolve --id find-neg-amount --subject billing.issue --target python \
  --resolution implementation_correction --file implementations/python/python_app.py \
  --by bob --kind human --reason "Validated finite non-negative amount"
```

### 5. External Claims, Loop Ingestion & Git Adoption

Run pluggable static/formal verification checkers:

```sh
bin/intent claim --id claim-total-sum --subject arithmetic.sum \
  --method lean4 --version 4.12.0 --symbol exact_sum_thm --file proofs/Totals.lean \
  --command ./scripts/check_lean.sh --by verifier --kind agent
```

Ingest `.allium-loop/<slug>.*` artifacts produced by an agent host:

With `require_witness = true`, give the independent witness the observation records
from `intent run --json`. After verifying them against the candidate, the witness
adds one `intent-observation: <revision>` line per verified observation to the
`tests-pass` check's `ground_truth`. After a fresh test run, have the witness
attest to the new observation revisions before adopting.

```sh
bin/intent ingest --slug billing-slice --subject billing.issue --target python \
  --by allium-loop --kind agent
```

Commit the verified files and adopt the exact Git commit onto `refs/heads/intent-accepted`
without mutating your working tree or `HEAD`:

```sh
git add -A && git commit -m "Verify billing slice"
bin/intent accept --commit HEAD --by alice --kind human --reason "Adopt billing slice"
bin/intent status --history
```

### 6. Explore the Graph

```sh
bin/intent explore --root examples/billing
```

Opens the local specification graph explorer (`intent-explorer/1`) showing specs,
incoming/outgoing semantic edges, target bindings, support status, and clickable
source/code/test files.

## Exit Codes & JSON Scripting

- `0`: success (`status` and `review --inspect` always exit `0` on valid reads)
- `1`: blocked gate, failed test run, blocked loop witness, self-review, or CAS conflict
- `2`: invalid CLI usage, missing files, Git error, or I/O failure

Pass `--json` anywhere to emit canonical RFC 8785 JSON (`intent-jcs`) on stdout and
structured JSON errors on stderr.
