# Intent: a specification-driven prototype

**Write behavioral intent, link shared meanings, and inspect implementation evidence.**

This repository contains an original draft language/service specification and a working
reference implementation built against its requirements. Start with [SPEC.md](SPEC.md).
The implementation is local and needs no API key, model, network service, or third-party
Python package.

## Run the complete demonstration

Requires Python 3.11+ and Node.js 18+. From this directory:

```sh
python3 -m intent demo --output reports/demo
```

Read [the generated demonstration report](reports/demo/REPORT.md) or inspect
[its JSON summary](reports/demo/summary.json).

The command runs actual Python and JavaScript implementations and checks these steps:

1. Billing's `SUM` and Sales' `TOTAL_OF` resolve to `arithmetic.sum`.
2. Invoice total and order total remain separate domain properties.
3. JavaScript's explicit `--legacy-empty` fault injection returns NULL for an empty sum.
   Three shared scenarios fail; Python passes the same contract.
4. Removing that flag produces 18 passing examples across the two targets.
5. The command changes a **copied** sum contract to require NULL for empty input.
   Sum, invoice, and order evidence becomes stale. Finalization remains current.
6. Rechecking the unchanged targets produces six fresh failures, demonstrating that stale
   evidence cannot establish satisfaction of the changed contract.
7. An incomplete document produces separate clarification and binding work items.

The deliberate defect is a controlled test fixture. The demo does not claim autonomous
agent repair. Source examples remain unchanged. The copied project under `reports/demo`
ends at revision 2, so its sources correspond to the revised graph/evidence; the original
examples in this repository retain revision 1.

## What the document looks like

```text
INTENT 0.1
DOMAIN Billing
IMPORT "core.intent" AS Core
ALIAS SUM = Core.Sum

ENTITY Line ID "billing.line"
    FIELD amount: Decimal
END

ENTITY Invoice ID "billing.invoice"
    FIELD lines: List<Line>
    FIELD status: String
END

DERIVE Invoice.total ID "billing.invoice.total"
    RETURNS Decimal?
    AS SUM(Invoice.lines.amount)
END

SCENARIO "Three lines" ID "billing.total.three"
    FOR Invoice.total
    GIVEN Invoice = {lines: [{amount: 100}, {amount: 200}, {amount: 50}], status: "draft"}
    EXPECT result = 350
END
```

`Invoice.total` denotes a property. `SUM` denotes an operation used to derive it.
The alias is an explicit accepted mapping. An undeclared `TOTAL(...)` produces an
unresolved reference; the linker does not guess that it means summation.

## Explore individual stages

```sh
# Lexical tokens, source positions, and document-local syntax.
python3 -m intent parse examples/billing.intent --output reports/syntax.json

# Cross-document meanings, references, dependencies, and fingerprints.
python3 -m intent link examples/billing.intent examples/sales.intent --output reports/graph.json

# The intentional defect returns exit code 1 and writes all evidence.
python3 -m intent verify examples/billing.intent examples/sales.intent --manifest examples/targets.json --output reports/baseline.json

# Both corrected targets pass.
python3 -m intent verify examples/billing.intent examples/sales.intent --manifest examples/targets.fixed.json --output reports/passing.json

# Independent meaning / binding / evidence / freshness dimensions.
python3 -m intent check examples/billing.intent examples/sales.intent --manifest examples/targets.fixed.json --evidence reports/passing.json --output reports/status.json

# Work packets for an engineer or future agent runner.
python3 -m intent plan examples/billing.intent examples/sales.intent examples/incomplete.intent --manifest examples/targets.fixed.json --evidence reports/passing.json --output reports/work.json

# Semantic impact between the two snapshots from the demo.
python3 -m intent impact --before reports/demo/01-graph.json --after reports/demo/07-revised-graph.json
```

Exit codes: `0` means the requested analysis completed; `1` means verification has failed
or blocked examples; `2` means invalid source syntax, configuration, input, or I/O.
Linking partial knowledge is a successful analysis with diagnostics in its output.

## Implementation map

| Component | Implementation | Specification |
| --- | --- | --- |
| Tokens, declarations, expressions | [intent/syntax.py](intent/syntax.py) | §§5–6 |
| Identity, alias resolution, dependency graph, fingerprints | [intent/graph.py](intent/graph.py) | §§4, 7–8 |
| Types, assertions, action snapshots, adapter calls | [intent/runtime.py](intent/runtime.py) | §§6, 9–10 |
| Evidence, status, work packets | [intent/service.py](intent/service.py) | §§10–11 |
| CLI | [intent/__main__.py](intent/__main__.py) | §12 |
| Acceptance demonstration | [intent/demo.py](intent/demo.py) | §15 |
| Target implementations | [Python](adapters/python_target.py), [JavaScript](adapters/javascript_target.mjs) | §9 |

The lexer preserves source positions. Linking uses explicit IDs and scoped declarations.
Semantic hashes resolve aliases to canonical IDs and exclude labels, comments, and paths.
Dependency hashes include relevant scenarios. Target fingerprints cover command, bindings,
and declared implementation artifacts; evidence also records the verifier's source hash.

The same declared scenarios exercise both targets through a tagged-decimal JSON protocol.
JavaScript uses scaled BigInt arithmetic; Python uses Decimal with sufficient precision.
Examples include negative values, duplicates, and amounts beyond JavaScript's safe-integer
range. Expected results are literal values written in the specification documents.

## Verify the implementation against the specification

```sh
python3 tests/run_conformance.py --output reports/conformance.json
```

This runs the acceptance suite and generates a [requirement-to-test matrix](reports/conformance.md)
plus [structured results](reports/conformance.json). The tests cover both valid operation
and failure modes: aliases, identity, incomplete meaning, precision, stale evidence,
invalid inputs, cyclic references, protocol failures, and action contracts.

After changing verifier source, rerun the demo to refresh the bundled example evidence.
Verifier changes intentionally invalidate previous evidence.

## Scope of the prototype

The draft uses a deliberately bounded executable profile. It supports records, lists,
exact decimals, derived properties, abstract capability contracts, action pre/post-state
snapshots, scenarios, explicit aliases, and blocking questions.

Derived properties execute in the service using each target's capability bindings. The
prototype therefore demonstrates portable domain composition, not an independently
generated invoice application in each language. Actions do execute target code and
validate its returned state. External effects and persistent state are outside the model.

Passing evidence means **the authored examples passed**. Normative prose is fingerprinted
but is not automatically evaluated. The system does not prove completeness or universal
correctness. It does not discover all existing code, automatically reconcile synonyms,
dispatch agents, generate full applications, or call a theorem prover.

Adapters execute as trusted local subprocesses selected by the manifest. Source files
and evidence are not executed as code. Runtime versions are recorded during verification;
freshness checks compare declared artifacts and configuration without re-running runtime
probes. Environment changes beyond those fingerprints are not fully attested.

The next design decision is whether this language should remain its own small frontend or
become an interchange layer beneath Allium or another authoring format. The prototype
makes the graph, adapter protocol, and evidence model explicit so that decision can be
made independently of the syntax.
