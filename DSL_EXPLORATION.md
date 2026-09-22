# Racket and DSLs for driving implementations

Exploration dated 2026-09-20. This is a design proposal, not an implemented language
or an amendment to the service contract. Examples using `intent/blueprint`,
`intent/realize`, or `intent/doc` name proposed languages. None is installed.

The current repository uses Allium for behavioral specifications, the official Allium
parser and tools for language interpretation, and a Rust service for graphs, evidence,
retrieval, and adoption. This exploration was checked against the current README,
ALLIUM_SPEC.md, and GRAPH_SPEC.md. It supersedes assumptions from the earlier custom
`.intent` prototype when discussing integration.

Racket is worth exploring as a language-construction platform. Its reader and module
language facilities let a designer choose both surface notation and the forms that a
module accepts. A DSL can produce structured declarations as its result. Adopting
Racket therefore does not require making intent authors write ordinary Racket programs.
[Racket: Creating Languages](https://docs.racket-lang.org/guide/languages.html)

## 1. Separate the language jobs

| Job | Candidate | Result | What the result establishes |
| --- | --- | --- | --- |
| Describe behavior | Existing Allium | Preserved Allium AST and obligations | Authored behavioral claims |
| Author goals and connect specifications | Restricted Racket module language | Catalog, identity mappings, source map | Authored organizational claims and references |
| Present a reviewable specification | Scribble or a restricted `@` reader | Human-readable document from those declarations | A presentation of the same claims |
| Query dependencies and impact | Datalog | Derived relations over a pinned graph | Consequences of the supplied facts and rules |
| Implement a selected interpretation | Typed Racket, Python, JavaScript, or a target DSL | Executable target artifacts | A candidate implementation |
| Check and adopt | Existing harness and Git decision workflow | Observations, reviews, accepted revisions | Evidence and decisions with their separate provenance |

Racket can host several of these jobs, but each job retains its own semantics and
authority. One `#lang` does not need to own the whole lifecycle.

## 2. What the three supplied examples contribute

**Typed Racket** is relevant to implementing a target or the language tooling.
Occurrence typing narrows a value's type using facts learned from predicates. In the
supplied example, filtering with `string?` gives the type checker information needed
to accept string concatenation. The combination of `filter`, `apply`, and
`string-append` also chooses an implementation strategy. That example is not yet an
intent specification. Type checking it establishes properties within its type system;
it does not establish that the chosen behavior meets an organizational goal.
[Occurrence typing](https://docs.racket-lang.org/ts-guide/occurrence-typing.html)

**Scribble** supports documents with prose and embedded structure and can render HTML
or PDF. That is attractive for a Symphony-style specification whose declarations and
explanations can be reviewed together. Our proposed document language would associate
prose with identified declarations and render them from one authored source. Scribble's
rendering by itself does not supply the domain semantics or a graph schema.
[Scribble](https://docs.racket-lang.org/scribble/)

**Datalog** provides a compact way to express consequences of graph relationships,
such as transitive dependencies. It is a good candidate for graph queries and impact
analysis. A query result carries the assumptions and scope of its input facts; it is
not evidence that a target executed correctly or that a decision was authorized.
[Datalog](https://docs.racket-lang.org/datalog/)

## 3. Start with an organizational authoring DSL

The smallest useful frontend experiment would put the current catalog and explicit
Allium identity mappings into a readable, validated document. Behavioral content would
continue to be authored once in its Allium file.

Illustrative syntax, not executable code:

```racket
#lang intent/blueprint

(goal arithmetic.goal.exact
  "Preserve every decimal amount when totaling a collection,
   including an empty collection.")

(allium-module "specs/arithmetic/totals.allium"
  [Rule:TotalValues arithmetic.sum]
  [Entity:Total arithmetic.total])

(refinement arithmetic.refinement.sum
  #:goal arithmetic.goal.exact
  #:obligations (arithmetic.sum arithmetic.total)
  "Use the TotalValues rule and the Total invariants.")
```

The goal, refinement, and logical IDs correspond to the existing billing fixture.
The proposed builder would emit the existing catalog and project formats, with a
separate source map back to these forms. The regular Allium parser would interpret the
referenced behavioral file. A complete project would also supply its namespace, entry
files, and remaining identity mappings; the fragment above deliberately shows only one
goal and its refinement.

This prototype would evaluate whether a document language improves the authoring of
organizational context. It would not demonstrate a new behavioral language.

For projects using this frontend, the blueprint would be the editable organizational
source and its catalog/project exports would be generated outputs. Existing projects
could continue authoring JSON. A project would choose one owner for each fact so that
editing generated JSON cannot create a second organizational truth.

Any source map used for provenance would have to enter a versioned adapter contract.
The current graph would initially identify generated JSON locations; original blueprint
locations must not be claimed until that contract and its snapshot hashing are supported.

## 4. A behavioral DSL is a separate experiment

An alternative `#lang` could eventually express entities, obligations, constraints,
examples, and unresolved questions directly. Its reader could use parentheses, SQL-like
clauses, or a prose-oriented `@` notation. Racket supports custom reader syntax as well
as module-language restrictions.
[Module languages](https://docs.racket-lang.org/guide/module-languages.html),
[Reader languages](https://docs.racket-lang.org/guide/hash-lang_reader.html)

There are two integration routes to evaluate:

| Route | Benefit | Work required |
| --- | --- | --- |
| DSL emits a defined subset of Allium, then uses the official tools | Reuses existing behavior interpretation and graph ingestion | Specify the translation, reject unsupported constructs, preserve source maps, and compare meaning on a shared corpus |
| DSL emits a new versioned semantic profile into the graph | Can retain concepts that Allium cannot express | Extend frontend validation, profile handling, requirement planning, review, and verification explicitly |

The current frontend accepts the pinned Allium AST profile for behavior. A Racket
export cannot claim to be an Allium adapter or pass arbitrary expressions through the
existing profile. Direct multi-language graph ingestion is a proposed extension.

In the Allium-generating route, the DSL would become the authoring source for that
behavioral unit and Allium its generated semantic representation. That changes the
current authoring policy and needs an explicit design decision. Manually maintaining
equivalent behavioral rules in both files would defeat the purpose.

The initial behavioral subset should describe admissible outcomes and relationships.
For example, exact aggregation, an empty-total rule, and preservation of issued history
constrain implementations without choosing a loop, database, or event storage strategy.
Unspecified rounding and currency policies should remain visible questions.

An occurrence of `SUM` can resolve to `arithmetic.sum` through an explicit binding.
Racket lexical binding can help implement that mechanism, but it cannot infer that
`TOTAL`, `SUM`, and a domain property have equivalent intent. Domain identity still
requires our explicit IDs and reviewed mappings. Racket syntax objects retain lexical
and source-location information useful for diagnostics and traceability.
[Syntax objects](https://docs.racket-lang.org/guide/stx-obj.html)

## 5. Drive implementations through explicit obligations

The complementary experiment begins downstream of the current Allium graph:

```text
Allium and organizational intent
              |
       pinned graph context
              |
     implementation obligations
        /                 \
 target-specific DSL    ordinary target code
        \                 /
       independent reviewed tests
              |
      evidence, review, adoption
```

A proposed implementation language could make the work assignment explicit:

```racket
#lang intent/realize

(against #:context "arithmetic-context.json"
         #:subject arithmetic.sum
         #:closure "<reviewed semantic closure hash>")

(target python
  #:binding "totals.sum_values"
  #:implementation pending)

(target javascript
  #:binding "totals.sumValues"
  #:implementation pending)
```

This sketch produces implementation obligations and unfinished bindings. `pending`
would produce a work item and prevent a completion claim. The context pin must be
checked against current graph and basis state before the work is reviewed.

There are three distinct levels of generation to measure:

1. **Scaffolding:** generate interfaces, adapters, traceability metadata, and missing-work
   reports. Agents or engineers implement the behavior.
2. **Restricted synthesis:** generate complete behavior for a small, documented subset
   whose semantics and target mappings are defined. Unsupported behavior stays pending.
3. **Agent implementation:** supply the source, obligations, allowed scope, and baseline
   to an agent, which proposes code and evidence through the existing review flow.

Successful DSL expansion establishes none of these implementations as accepted.
Target artifacts, generator version, relevant configuration, and reviewed specification
closure must participate in the recorded provenance. Changes require the appropriate
revalidation and review.

Generated checks can reduce routine work, but a generator and its own oracle can share
the same mistake. Retain independently reviewed examples and counterexamples, and
challenge the implementation with deliberate defects. Expected values must not simply
be copied from the target's result. The existing Python/JavaScript exact-decimal fixtures
provide a useful comparison case; a Racket experiment must preserve their decimal
semantics rather than silently adopting binary floating-point behavior.

## 6. Use Datalog for a scoped graph question

This sample follows the documented `#lang datalog` syntax. It has not been executed in
this exploration because `racket` and `raco` were not available on PATH.

```racket
#lang datalog

depends(candidate, "billing.total", "arithmetic.sum").
depends(candidate, "arithmetic.sum", "rounding.policy").
changed(candidate, "rounding.policy").

affected(C, X) :- changed(C, X).
affected(C, X) :- depends(C, X, Y), affected(C, Y).

affected(candidate, X)?
```

The intended answer includes all three logical IDs. These are illustrative graph facts,
not an exact export of the current conservative Allium import-component dependencies.
In an integration, the exporter must take facts from the actual graph and identify the
exact candidate or accepted context. Mixing edges across revisions would produce invalid
impact claims.

Keep this trial to finite facts and positive recursive rules. Racket's Datalog manual
warns that external queries can break its termination guarantee. Retractions and host
function imports also need separate semantics; the trial does not require them.
[Datalog module language](https://docs.racket-lang.org/datalog/datalog.html)

An absent binding fact in a partial slice does not establish that no binding exists.
Claims about missing work require a complete declared scope or an explicit unknown
result. Querying an `accepted` fact is a view of an existing decision, never the act of
accepting a candidate.

## 7. Preserve a declarative authoring boundary

A language implemented with Racket can deliberately expose only domain forms. The
proposed reader/expander should construct inspectable data for declarations and symbolic
constraints; business operations should remain references rather than execute during
specification loading. Malformed grammar is an error. A valid question or missing
implementation is retained semantic information.

For the blueprint experiment, the authoring surface should have no arbitrary Racket
imports, host expressions, filesystem operations, or user-defined expansion procedures.
Language tooling is separately trusted and versioned. Restricting module forms alone is
not a sandbox for arbitrary `#lang` readers: the loader also needs to select the permitted
reader explicitly. A Scribble-derived authoring surface would need the same discipline
around embedded Racket expressions.

The useful question is what a form means. Parentheses can describe a contract; English-like
syntax can describe an algorithm. Syntax alone does not decide the abstraction level.

## 8. Design exercises and adoption criteria

These are proposed exercises, not completed runs or dispatched agents.

| Exercise | Comparison | Evidence to retain |
| --- | --- | --- |
| Organizational authoring | Existing catalog/project JSON versus `intent/blueprint` for the same Allium files | Exact logical IDs and relationships, diagnostics, and generated-file ownership |
| Two correction models | Revision history versus cancel-and-reissue under one goal | Both alternatives and arguments survive expansion; neither becomes selected implicitly |
| Rounding policy change | Sum-then-round versus round-each-line | Changed requirements, current/obsolete context pins, independent target counterexamples |
| Disputed intent | Weakened contract with passing tests | Explicit policy change, retained prior basis, no inferred authorization |
| Implementation generation | Python and JavaScript from the same pinned obligation | Artifact provenance, missing-work behavior, reviewed tests, injected-defect detection |
| Query equivalence | Datalog dependency queries versus the existing graph traversal | Identical scoped answers on complete inputs; explicit incompleteness on truncated inputs |
| Authoring experience | Equivalent Allium and proposed DSL examples | What readers can explain, ambiguities they detect, and maintenance effort after changes |

Before deciding on a new frontend, measure translation loss, debugging quality, semantic
drift after edits, duplicate authoring, and maintenance cost. Compare against the same
Allium examples and acceptance expectations. No frontend wins merely by having shorter
syntax or compiling successfully.

The first recommended implementation trial is the organizational wrapper plus a scoped
Datalog query. A target-generation experiment can then consume the existing graph
without changing behavioral authoring. A replacement behavioral DSL should earn its
place through the same exercises and an explicit profile decision.

## 9. Relationship to the engineering precedents

The intended blueprint resembles an engineering definition: it constrains acceptable
results and records the assumptions needed to interpret them. The graph plays the role
of connected design data; target generation resembles manufacturing planning; target
checks resemble inspection. IBIS-style issues and arguments explain design choices,
while controlled baselines identify what was accepted. Racket supplies a way to build
the authoring and tooling around those distinctions.

## 10. Status and reading path

Completed here: research against official Racket documentation, comparison with the
current Allium/Rust architecture, illustrative language forms, integration routes,
provenance boundaries, and evaluation exercises. This document adds no runtime, parser,
generator, new semantic profile, or executable conformance claim.

Read the language-construction guide first, then module languages and syntax objects.
Use Scribble for document presentation and Datalog for a bounded graph-query trial.
Typed Racket becomes relevant when implementing the tooling or a concrete target.

- [Creating Languages](https://docs.racket-lang.org/guide/languages.html)
- [Module Languages](https://docs.racket-lang.org/guide/module-languages.html)
- [Using a custom reader](https://docs.racket-lang.org/guide/hash-lang_reader.html)
- [Syntax Objects](https://docs.racket-lang.org/guide/stx-obj.html)
- [Scribble](https://docs.racket-lang.org/scribble/)
- [Datalog Module Language](https://docs.racket-lang.org/datalog/datalog.html)
- [Typed Racket occurrence typing](https://docs.racket-lang.org/ts-guide/occurrence-typing.html)
