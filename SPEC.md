# Intent Language and Conformance Service Specification

Status: Draft 0.1, reference prototype profile

Purpose: Describe software intent as persistent behavioral obligations, reconcile
references across documents, and connect those obligations to implementation evidence.

This is an original specification. Its organization follows the service-contract
approach of [OpenAI Symphony's specification](https://github.com/openai/symphony/blob/main/SPEC.md).
The behavioral language is informed by the discussion accompanying this project
and [Allium](https://github.com/juxt/allium/blob/main/skills/allium/references/language-reference.md).
Neither project defines this format or endorses this implementation.

## Normative Language

MUST and MUST NOT identify conformance requirements. SHOULD identifies a recommended
default for which an implementation may document a reason to depart. MAY identifies
an optional facility. `Implementation-defined` requires an explicit documented choice.

Requirement identifiers in square brackets are stable acceptance-test references.
The numbered sections define the supported 0.1 profile. Section 17 describes future
extensions and imposes no requirements on this prototype.

## 1. Problem Statement

A program's source mixes deliberate behavior with accidental implementation choices.
Natural-language requirements preserve purpose but make identities, dependencies,
incompleteness, and implementation coverage difficult to inspect mechanically.

Intent provides a small document language and a conformance service. Documents define
entities, abstract capabilities, derived properties, actions, and concrete scenarios.
The service produces a semantic graph, resolves accepted aliases, evaluates scenarios
through target bindings, and emits evidence and work items.

An unresolved capability is useful information. A syntactically invalid document is
still invalid. Neither an implementation binding nor a passing example is a proof
that all intended behavior is satisfied.

## 2. Goals and Non-Goals

### 2.1 Goals

- Keep intent readable without exposing storage layouts or implementation algorithms.
- Preserve stable identities across files, local names, target languages, and revisions.
- Make explicit semantic equivalence reproducible.
- Describe both return values and preconditions/postconditions of actions.
- Admit incomplete specifications and plan clarification independently of implementation.
- Exercise multiple implementations against shared examples and contracts.
- Invalidate evidence when any recorded semantic or implementation dependency changes.
- Produce bounded, traceable work items suitable for an agent or engineer.

### 2.2 Non-Goals

- A general-purpose execution language, optimizing compiler, or universal ontology.
- Automatic proof of equivalence from similar words or embeddings.
- Proving completeness, arbitrary satisfiability, or the absence of code in a repository.
- Automatic agent dispatch, installation, network access, or deployment.
- Full application generation, temporal verification, or Lean integration in 0.1.
- Inferring approved requirements from existing code without a separate review decision.

## 3. System Overview

### 3.1 Components

1. Loader: reads requested roots and recursively follows explicit local imports.
2. Lexer/parser: emits syntax objects with source locations.
3. Linker: resolves names, types, aliases, calls, scenarios, and graph dependencies.
4. Fingerprinter: records semantic dependency closures independently of source spelling.
5. Target runner: invokes explicitly configured local adapters using a JSON protocol.
6. Verifier: evaluates examples, preconditions, and postconditions; records evidence.
7. Analyzer: reports independent meaning, binding, evidence, and freshness states.
8. Planner: derives clarification, binding, verification, and repair work items.

### 3.2 Data Flow

```text
documents -> syntax -> linked graph -> obligations -> target adapters
                            |                            |
                            +------- evidence <----------+
                            |
                            +-> status / impact / work items
```

### 3.3 Runtime Boundary

The service MAY interpret the bounded assertion language and derived expressions.
It MUST NOT synthesize or execute an undeclared capability's implementation. Calls
cross into explicitly bound adapters. Formal meaning may exceed what the verifier
can check; the report MUST identify its verification method as example-based.

## 4. Core Domain Model

### 4.1 Declarations

- `Entity`: named domain record with declared field types.
- `Capability`: abstract operation with named inputs, a return type, optional prose
  meaning, preconditions, and postconditions.
- `Derivation`: a property of a declared entity, with a return type and expression.
- `Action`: operation contract over input snapshots and a returned result.
- `Scenario`: concrete input values and expected predicates for one obligation.
- `Question`: unresolved prose attached to a declaration; blocks that declaration
  and its dependents from verification and implementation planning.

Every declaration MUST have an explicit globally unique `ID` [ID-01]. `REVISION`
defaults to 1 and MUST be a positive integer. IDs are opaque strings; a display-name
change MUST NOT change identity. A reused ID is a conflict, even if bodies match.

### 4.2 Relationships

The graph MUST distinguish aliases, operation calls, property derivations, scenario
coverage, ownership, and type dependencies [GRAPH-01]. Two documents using different
aliases for one capability share its ID. A property and the operation it calls remain
distinct nodes. Alias occurrences retain their spelling and source locations.

Bindings and evidence reference IDs. They do not replace declarations in the graph.

### 4.3 Status Dimensions

| Dimension | States |
| --- | --- |
| Meaning | resolved, unresolved, conflicting |
| Binding | bound, unbound, derived, not-applicable |
| Evidence | none, passing-examples, failing, blocked |
| Freshness | current, stale, not-applicable |

No binding means `unbound`, not a claim that the code does not exist. Missing evidence
means `none`, not a passing result. Empty scenario sets MUST NOT pass vacuously [EVID-01].

## 5. Document Format

### 5.1 File and Lexical Rules

Files use UTF-8 and the extension `.intent`. The first statements MUST be:

```text
INTENT 0.1
DOMAIN Billing
```

[PARSE-01] Keywords are uppercase and case-sensitive. Names are case-sensitive ASCII
identifiers beginning with a letter or underscore, followed by letters, digits, or
underscores. Dot-separated names identify qualified references. Whitespace and blank
lines have no meaning outside strings. `#` starts a line comment outside a string.
Strings use JSON double-quote escaping. Numeric literals are finite base-10 decimals
without exponent notation. Negative literals and unary minus are supported.

Newlines separate statements. Declaration blocks end with `END`. Each clause occupies
one logical line; collection/object literals may not span lines in 0.1. Unknown clauses,
duplicate single-valued clauses, unexpected END, and unsupported versions are errors.
Diagnostics MUST carry a file, one-based line and column, code, and message [PARSE-02].

### 5.2 Imports and Aliases

```text
IMPORT "core.intent" AS Core
ALIAS SUM = Core.Sum
ALIAS TOTAL_OF = SUM
```

Imports are resolved relative to the containing document. They MUST be local paths.
The same physical file is loaded once. Import cycles and alias cycles are errors.
An import namespace exposes declaration names; imports do not introduce unqualified
names. Local names, import namespaces, and alias names MUST NOT collide [LINK-01].

Aliases are explicit accepted name mappings, not statistical guesses. An alias MUST
resolve to a capability or action. Alias chains are allowed. Unknown callable references
are unresolved semantic diagnostics, not lexical errors. The linker MUST NOT silently
choose a similarly named declaration [LINK-02].

### 5.3 Entities

```text
ENTITY Line ID "billing.line"
    FIELD amount: Decimal
END

ENTITY Invoice ID "billing.invoice"
    FIELD lines: List<Line>
    FIELD status: String
END
```

Record fields are required unless their type has a `?` suffix. Unexpected fields are
rejected by input/result validation. Optional fields may be absent or NULL.
0.1 types are `Decimal`, `String`, `Boolean`, entity references, `List<T>`, and optional
types `T?`. NULL is not a number. Boolean values MUST NOT be accepted as decimals.
List order and multiplicity are preserved. Recursive types are permitted; finite
example values terminate validation. A field MUST NOT duplicate a derived property.

### 5.4 Capabilities

```text
CAPABILITY Sum ID "arithmetic.sum" REVISION 1
    INPUT values: List<Decimal>
    RETURNS Decimal?
    MEANING "Return the exact arithmetic sum of the values."
    ENSURES values != [] OR result = 0
END
```

INPUT names are unique. `result` is reserved for the returned value. RETURNS is required
exactly once. MEANING is optional normative prose and affects the semantic fingerprint,
but is not automatically proved by the verifier. REQUIRES and ENSURES may repeat;
each is conjunctive with other clauses of its kind.

### 5.5 Derived Properties

```text
DERIVE Invoice.total ID "billing.invoice.total"
    RETURNS Decimal?
    AS SUM(Invoice.lines.amount)
END
```

The owner MUST be a declared entity. A derivation receives one context value named for
its owner's unqualified name, here `Invoice`, including when the owner is imported.
Dot navigation over a list projects that field for each
element, preserving order and duplicates. A derived property can refer to other derived
properties; recursive derivation dependencies are conflicting [LINK-03].

Executable cycles through capability contract expressions are also rejected; this
profile does not define recursive operations.

Derivations are evaluated by the service through the selected target's capability
bindings. This verifies the target operations under the declared composition. It does
not claim that a target application exposes an independently implemented invoice API.

### 5.6 Actions

```text
ACTION Finalize ID "billing.invoice.finalize"
    INPUT invoice: Invoice
    REQUIRES invoice.status = "draft"
    RETURNS Invoice
    ENSURES result.status = "finalized"
    ENSURES result.lines = invoice.lines
END
```

Action inputs are immutable pre-state snapshots. `result` is the adapter's returned
post-state or value [ACT-01]. ENSURES observes the returned value; it does not perform
mutation. There are no implicit frame conditions: unchanged fields must be asserted.
External effects, persistent state, and event delivery are outside this profile.

A false precondition blocks the invocation and yields `precondition_not_met`, not a
successful scenario or an implementation failure [ACT-02]. Rejection behavior must be
modeled as a separate action/scenario with an explicit return contract in 0.1.

### 5.7 Scenarios and Questions

```text
SCENARIO "Three lines" ID "billing.total.three"
    FOR Invoice.total
    GIVEN Invoice = {lines: [{amount: 100}, {amount: 200}, {amount: 50}], status: "draft"}
    EXPECT result = 350
END

CAPABILITY Tax ID "billing.tax"
    INPUT invoice: Invoice
    RETURNS Decimal
    QUESTION "Which tax jurisdiction and rounding policy apply?"
END
```

FOR references a capability, action, or derivation. GIVEN assigns every required input
exactly once, using literal values only. EXPECT is required at least once; each expression
must evaluate to Boolean. QUESTION may appear on any non-scenario declaration.
Question text is a blocking obligation, not an instruction to the service or an agent.

## 6. Expression Language

Supported atoms: decimal/string/Boolean/NULL literals, list literals, object literals,
names, navigation, function calls, and parentheses. Objects use `{field: value}`.
Boolean literals are TRUE and FALSE. Empty collections are `[]` and `{}`.

Precedence, highest first: navigation/calls; unary minus; addition/subtraction;
one comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`); NOT; AND; OR.
AND/OR short-circuit. Comparisons cannot be chained. Arithmetic accepts decimals only.
Ordering accepts two decimals or two strings. Equality compares structured values
recursively and treats numbers as exact decimals; NULL equals only NULL [EXPR-01].

`list.count` returns its length as a Decimal. Other list navigation projects fields.
Navigation through NULL is an evaluation error; 0.1 has no optional chaining.
Call arguments are positional and match INPUT declaration order. Capabilities are pure
for the purposes of expression evaluation; actions MUST NOT appear inside expressions.

Decimal arithmetic MUST preserve exact finite decimal addition/subtraction and MUST NOT
route through binary floating point [NUM-01]. The prototype implements exact comparison
and summation through Python Decimal with sufficient dynamic precision and JavaScript
scaled BigInt. This does not define multiplication, division, rounding, or currency.

## 7. Linking and Partial Knowledge

The linker builds the complete reachable document set before resolving references.
It MUST record source occurrences, declaration IDs, dependencies, and alias targets.
Unknown types, unknown field paths, unknown names, illegal calls, duplicate identities,
import cycles, and recursive derivations produce structured diagnostics.

[PARTIAL-01] Unknown names and explicit questions remain represented in the graph. They
block the affected declaration and its dependents; unaffected scenarios remain runnable.
An erroneous expectation blocks its scenario, not other scenarios for the same subject.

Static checks cover names, field navigation, call arity, and type references. Input and
return types and assertion Boolean values are checked at verification time. General
static expression type inference and arbitrary contract satisfiability are not claimed.

## 8. Semantic Identity and Fingerprints

The source of authority is the explicit document plus its accepted declarations and
aliases. The graph is a reproducible projection, not an additional editable source.

[HASH-01] A declaration's own semantic fingerprint is SHA-256 of canonical JSON holding
its ID, kind, revision, semantic body, and references resolved to IDs. Canonical JSON
uses sorted object keys and compact separators. Decimal literals are canonical tagged
decimal strings. Display labels, paths, comments, clause indentation, and alias spelling
are excluded. Input and field names remain semantic because they name contract data.

MEANING, QUESTION, types, conditions, expected values, and derivation expressions are
semantic. Own fingerprints describe local content. Evidence fingerprints additionally
include the transitive dependency closure and all scenarios attached to reachable
obligations [HASH-02]. Scenario-only failures do not taint the semantic status of their
subjects; scenario revisions still conservatively invalidate dependent evidence.

Cycles among entity types terminate through a visited-ID set. Derived recursion is
invalid. Every dependency fingerprint is computed from the sorted set of reachable
IDs and own fingerprints, never from recursively hashed cyclic values.

An unchanged ID with changed content is detected even if REVISION was not incremented.
Authors SHOULD increment REVISION for behavioral changes. Deletions, additions, own
changes, and transitively affected nodes appear in impact output [HASH-03].

## 9. Target Manifest and Adapter Protocol

### 9.1 Manifest

```json
{
  "protocol": "intent-json/1",
  "targets": [{
    "id": "python",
    "command": ["python3", "../adapters/python_target.py"],
    "artifacts": ["../adapters/python_target.py"],
    "bindings": {"arithmetic.sum": "sum", "billing.invoice.finalize": "finalize"}
  }]
}
```

Paths are relative to the manifest directory. The command executes with that directory
as cwd, without a shell. Targets require a nonempty unique ID, command string array,
artifact path array, and string-to-string binding map. Bindings MUST refer to known
capabilities/actions. Unbound targets remain analyzable without execution [BIND-01].
Artifacts MUST include adapter source and every local dependency needed to detect
changes. The prototype's adapters have one source file each.

### 9.2 Request and Response

One subprocess is invoked per operation; stdin contains one JSON object:

```json
{"protocol":"intent-json/1","operation":"sum","inputs":{"values":[{"$decimal":"0.1"},{"$decimal":"0.2"}]}}
```

Success writes `{"ok":true,"value":{"$decimal":"0.3"}}` to stdout.
Failure writes `{"ok":false,"error":"description"}`. JSON values use tagged decimals
recursively. Raw JSON numbers in adapter payloads are prohibited. `$decimal` is reserved
and cannot be a user field. Decimal strings must match the source numeric grammar.

[RUN-01] Exit failure, invalid JSON, protocol violation, missing artifact, and timeout
must be reported. Timeout is implementation-defined; the prototype uses 5 seconds.
The runner does not sandbox adapters. Only trusted, explicitly selected local manifests
should be executed. Link, parse, impact, and plan do not invoke target commands.

### 9.3 Implementation Fingerprint

[HASH-04] Fingerprint the command arguments, binding map, artifact paths and bytes, and
protocol version. Missing artifacts block execution. Evidence also records runtime
identity: the resolved executable and `--version` output. Check compares the configured
fingerprint; it does not execute runtime version probes. Runtime/environment attestation
beyond the recorded observation is outside this prototype's freshness guarantee.

## 10. Verification and Evidence

For each resolved scenario and target [VERIFY-01]:

1. Resolve the subject and recursively required bindings.
2. Validate input keys and types.
3. Evaluate preconditions. Do not invoke the target when a precondition is false.
4. Evaluate the derivation or invoke the action/capability adapter.
5. Validate return type and all applicable ENSURES clauses.
6. Evaluate all scenario EXPECT clauses against inputs and result.
7. Record success, failure, or blocked state, including actual values and diagnostics.

Postcondition failures are evidence against an implementation. Invalid scenario inputs,
missing bindings, unresolved meaning, and unmet preconditions are blocked verification.
An adapter exception/protocol failure is a failed run. Failures MUST NOT abort unrelated
scenarios or targets [VERIFY-02].

Evidence files contain schema/method, graph fingerprint, creation timestamp, verifier
fingerprint, target fingerprints/runtime observations, and per-scenario records. Each
record has target ID, subject ID, scenario ID, obligation fingerprint, outcome, expected
predicates, actual value when available, and diagnostic details [EVID-02].

Passing means `passing-examples`. It MUST NOT be displayed as universally verified or
proved. An evidence file is an unsigned local observation, not an attestation against
tampering. A different verifier fingerprint makes its evidence stale [EVID-03].

## 11. Conformance Analysis and Planning

Analysis evaluates each obligation per target. Current evidence is evidence whose
scenario/closure, target, and verifier fingerprints match. Deleted scenarios do not
count; new scenarios have no evidence. Aggregation priority is failing, blocked, then
passing-examples only if every current scenario has a current passing record; otherwise
none. Any matched historical record with a changed dependency marks freshness stale.

[PLAN-01] Work items contain stable ID, intent ID, target ID when applicable, kind,
blocking reasons, source, current fingerprint, scenario IDs, and acceptance text.
Kinds and selection priority:

1. `clarify`: unresolved/conflicting meaning; no implementation dispatch.
2. `bind`: unbound capability/action; inspect reusable code or implement it.
3. `repair`: current failing evidence; satisfy the failed examples and contract.
4. `verify`: stale, absent, or blocked evidence; resolve blockers and run scenarios.
5. `specify-examples`: no scenarios for an obligation.

The planner MUST emit one bind task per canonical capability per target, even if many
derivations call it [PLAN-02]. Derived obligations may separately need verification;
their missing capabilities are listed as blockers. Planning writes work items only.
This profile does not launch agents or claim task completion from generated code.

## 12. CLI Contract

```text
python3 -m intent parse FILE...
python3 -m intent link FILE... [--output graph.json]
python3 -m intent verify FILE... --manifest targets.json --output evidence.json
python3 -m intent check FILE... --manifest targets.json [--evidence evidence.json]
python3 -m intent plan FILE... --manifest targets.json [--evidence evidence.json]
python3 -m intent impact --before graph-before.json --after graph-after.json
python3 -m intent demo --output reports/demo
```

Commands emit machine-readable JSON. `--output` is also available on check, plan, and
impact. parse returns declarations, expressions, and lexical tokens with locations.
link returns declarations, occurrences, edges, diagnostics, and fingerprints.

[CLI-01] Exit 0: requested analysis completed, even with reported partial knowledge.
Exit 1: verify contains a failing or blocked scenario. Exit 2: invalid source syntax,
manifest, arguments, or unreadable files. Demo exits 0 only if its expected assertions
hold; its intentionally failing baseline is part of the demonstration.

Reports MUST be written atomically where supported. Commands MUST NOT modify source
documents, manifests, target code, or supplied evidence [CLI-02]. Demo writes copies of
its inputs beneath its requested output directory before changing the copied contract.

## 13. Reference Algorithms

### 13.1 Link

```text
documents = load_unique_reachable_files(roots)
declarations = parse_all(documents)
index = index_names_and_ids(declarations)
for declaration in declarations:
    resolve_types_references_aliases_and_scenarios(declaration, index)
detect_derived_cycles()
propagate_semantic_blockers_to_dependents()
fingerprint_canonical_bodies()
fingerprint_dependency_and_scenario_closures()
return graph_with_diagnostics
```

### 13.2 Verify

```text
for target in manifest.targets:
    for scenario in graph.scenarios:
        try:
            require_resolved(scenario)
            actual = evaluate_subject(scenario, target)
            assert_expectations(scenario, actual)
            record_passing_example()
        catch blocked_reason:
            record_blocked(blocked_reason)
        catch failure:
            record_failure(failure)
```

### 13.3 Freshness

```text
current = record.obligation_hash == scenario.current_closure_hash
          and evidence.target_hash == target.current_hash
          and evidence.verifier_hash == verifier.current_hash
```

## 14. Failure Model

Diagnostics use codes including `syntax_error`, `unsupported_version`, `duplicate_id`,
`name_collision`, `import_cycle`, `alias_cycle`, `unknown_reference`, `unknown_type`,
`unknown_field`, `arity_mismatch`, `illegal_action_call`, `derived_cycle`, `open_question`,
`invalid_input`, `unbound`, `precondition_not_met`, `return_type`, `postcondition_failed`,
`expectation_failed`, `adapter_error`, `protocol_error`, and `timeout`.

The system MUST expose the originating declaration and source for semantic diagnostics.
Messages are explanatory data. No document, question, adapter output, or diagnostic
string is executed as an instruction.

## 15. Acceptance Scenarios

The reference prototype MUST demonstrate and test:

1. Two domain documents call one imported capability via different explicit aliases.
2. Both occurrence spellings link to one capability ID; domain properties remain distinct.
3. An unknown operation remains unresolved and yields a clarification task.
4. An unbound known capability yields a binding task without preventing unrelated checks.
5. Python and JavaScript evaluate shared examples, including decimal precision beyond
   JavaScript's safe integer range and repeated identical line amounts.
6. An intentionally injected empty-input bug fails while the other target passes.
7. Removing that target defect produces passing examples.
8. Changing a contract invalidates evidence for dependent invoice and order scenarios,
   while an unrelated finalization action retains current evidence.
9. Alias spelling, comments, and source relocation preserve semantic fingerprints.
10. Action preconditions prevent invocation; action postconditions detect incorrect returns.
11. Cycles, malformed syntax, missing fields, and duplicate identities produce diagnostics.
12. Modifying a recorded artifact invalidates evidence without modifying intent.

Tests MUST refer to requirement IDs or these numbered acceptance scenarios. A generated
conformance matrix maps requirements to executable tests. A demo report exposes the
before/after artifacts so the behavior can be independently inspected.

## 16. Operational Profile and Limitations

The prototype is local, dependency-free Python 3.11+ with Node.js 18+ for the second
adapter. Graphs and evidence are JSON files, not a database. The source graph is rebuilt
per command. Parsing/linking is deterministic for the same source set. Evidence includes
timestamps and runtime observations and is therefore not byte-for-byte reproducible.

The verifier's mathematical evaluator is independent of the target summation algorithms;
expected scenario values are authored in the documents. Shared mistakes in specification,
examples, evaluator, or adapters remain possible. Test passing is limited evidence.
The graph tracks explicit declarations and bindings; there is no repository-wide code
discovery. The model is finite snapshots and pure calls, not a running distributed system.

## 17. Extension Points and Open Design Questions

Future profiles MAY define:

- Reviewed semantic-equivalence proposals, scoped vocabulary packages, contract refinement.
- A formal core with quantified laws, temporal properties, error outcomes, and effect contracts.
- Application API bindings for derived properties, beyond capability composition.
- LSP/editor support, natural-language authoring assistance, and richer explanations.
- Agent execution using immutable work packets and separate acceptance evaluation.
- Lean/SMT backends with explicit translation assumptions and proof provenance.
- Signed evidence, runtime/environment attestation, and CI integration.
- Sounder incremental invalidation and independently implemented conformance checkers.

Questions to resolve through use: Which domain concepts justify shared vocabulary?
Which unknowns block construction versus merely reduce assurance? What is the smallest
contract language domain authors can read while preserving meaningful portability?
