# Allium workspace conventions and discovery

Workspace interface profile 0.7 within the Rust harness 0.8. Normative requirements
are in [SPEC.md](SPEC.md).

## Purpose

A reader should be able to find who owns a concept, follow its lifecycle, understand the
boundary, and find its implementations. The filesystem supplies a stable reading path;
the graph supplies alternate views. File locations do not determine semantic equivalence,
readiness, acceptance, or implementation correctness.

## Recommended layout

```text
README.md                       # First edit and routine workflow
project.json                    # Generated entry points, stable IDs, catalog references
targets.json                    # Generated target bindings and proposed test mappings
intent-records/                 # Durable plans, judgments and observations
allium-workspace.json           # Tool-maintained discovery overrides
specs/
  README.md                     # Context map and reading guide
  billing/
    README.md                   # Owned vocabulary and boundaries
    invoices.allium             # Cohesive lifecycle, rules, invariants, surface
    refunds.allium
  fulfillment/
    shipments.allium
  processes/
    order-to-cash.allium         # Coordination using qualified imports
  shared/
    money.allium                # Deliberately shared semantics
decisions/
  0001-invoice-corrections.md
implementations/
  python/                       # Idiomatic native project layout
  javascript/
.allium-loop/                   # Native ignored Allium ledger, trace, witness
.intent/                       # Local exports, caches, receipts and recovery journals
```

This is a growing project example, not a mandatory set of directories. Start small.
One implementation can remain at repository root. Existing repositories can retain their
native layouts. A shared shape does not make two concepts identical: agree on meaning and
ownership before introducing a shared module. A cross-context feature is usually a reading
path or coordinating process, rather than a new owner for copies of domain definitions.

Keep declarations in Allium's upstream order: version, imports, givens, external entities,
values, contracts, enums, entities/variants, config/defaults, rules, invariants, actors,
surfaces, deferred specifications, open questions. Use the upstream naming conventions.
Specs mature in place; avoid draft/approved/implemented folders. Completeness, open questions,
implementation evidence and adoption are independent properties.

Quality constraints live beside the behavior or surface they constrain. State measurable
conditions and responses in Allium, then bind target checks. Extract reusable quality or
contract modules when multiple owners actually share the obligations. Document representative
normal, error and recovery journeys by linking declarations; author new coordination behavior
in Allium. Do not restate its assertions in a second prose or test-specification language.

ADRs record context, decision, status and consequences, with links to affected declarations.
Retain superseded records with replacement links. Markdown status is documentary: it cannot
select a refinement or advance accepted state.

Generated configuration retains explicit choices such as source identity and runner
commands; Allium alone cannot recreate those choices or execution history.
`intent-records/` is committed durable evidence, including native support plans.
`.allium-loop/` holds local upstream artifacts; adopted receipts retain their
relevant evidence through Git. Only derived caches are freely disposable: keep an
active mapping-publication journal until the same `intent tests` action recovers.
See [support retention and recovery](design/ALLIUM_SUPPORT.md).

## Discovery contract

`discover --root PATH` is read-only and does not invoke Allium, execute test commands, merge
projects, create identity mappings, or infer accepted decisions. It emits
`intent-workspace/1`: namespace, selected project/manifest locations, discovered file hashes,
folder context hints, entry files, native implementation configuration hints and warnings.
Its fingerprint excludes the absolute checkout path, so equivalent copies are comparable.

The optional `allium-workspace.json` uses `intent-workspace-config/1`:

```json
{
  "schema": "intent-workspace-config/1",
  "namespace": "commerce",
  "spec_roots": ["contracts"],
  "implementation_roots": ["services", "clients"],
  "decision_roots": ["docs/decisions"],
  "project": "project.json",
  "manifest": "targets.json"
}
```

Only `schema` is required when the file exists. Unknown fields fail explicitly. All configured
paths are workspace-relative and must exist; `..`, Git metadata and symlink inputs are rejected.
CLI project/manifest overrides take precedence. Conventional roots are `specs/`,
`implementations/`, and `decisions/` when present; otherwise specs and implementations are
discovered below the workspace root. Generated, dependency and hidden directories are skipped unless an explicit discovery root selects them; Git metadata and symlink traversal remain excluded.

At the workspace root, `project.json` and `targets.json` take precedence. Otherwise exactly one
discovered candidate can be selected. Multiple candidates remain an explicit selection warning.
Without a project, discovery emits an advisory `project_draft`; use `intent setup`
to validate and save the selected Allium files and identities before use.
An empty draft is not a valid behavioral project. Native configuration files are runner hints,
not reviewed commands or bindings; execution still requires `targets.json`.

`workspace-view` and `workspace-graph` lower the selected project with the official Allium CLI.
The selected project's entries and imports determine the behavioral graph. Discovered specs
outside that set are reported as `spec-not-in-project`; loaded imports outside discovery roots
are reported as `import-outside-discovery-roots`. Discovery never silently expands adoption scope.

## Views and graph attachments

`workspace-view --by` supports `context`, `lifecycle`, `actor`, `surface`, `contract`, `quality`,
`process`, `questions`, `target`, and `decision`. Views contain IDs and source locations,
not copied behavioral definitions. Lifecycle views list entities; quality views list named
invariants and their containing entities. These are navigation indexes, not additional
semantic resolution or quality verification.

Graph additions are `workspace` (derived) and `workspace_file` (authored bytes). `documents`
links files to declarations; `explains` links Markdown guides/decisions to their subjects.
Relative Markdown links may identify a stable ID in the fragment, for example
`../specs/billing/invoices.allium#billing.issue`. A file link with no fragment references all
its declarations. Unresolved links create no semantic relationship. External links are not
fetched. Navigation edges never enter behavioral closure hashes or choose alternatives.

Scoped agent retrieval attaches relevant guides and decisions without following their links
into every other domain. Their content hashes remain provenance, so a changed guide updates
the export and its context freshness while leaving behavioral hashes unchanged.

## Commands

```sh
bin/intent advanced workspace-init --root /tmp/new-allium-project --namespace commerce
bin/intent advanced discover --root examples/billing
bin/intent advanced workspace-view --root examples/billing --by lifecycle
bin/intent advanced workspace-graph --root examples/billing --output /tmp/workspace-graph.json
bin/intent advanced context --graph /tmp/workspace-graph.json --focus billing.issue --purpose implementation
```

Scaffolding requires a new or empty directory. It writes a root README with the first
edit and routine top-level commands, reading guides, an Allium open question, a project
manifest and ignore rules. Replace `specs/main.allium`'s question with concrete
behavior before running `intent setup`. It invents no domain behavior or passing tests.

The [billing example](examples/billing/README.md) demonstrates the convention with four
canonical Allium files, two implementations, a runtime reading path and a linked decision.


## Design references

These conventions adapt [bounded contexts](https://martinfowler.com/bliki/BoundedContext.html),
[arc42 runtime views](https://docs.arc42.org/section-6/),
[quality scenarios](https://docs.arc42.org/section-10/), and
[architecture decision records](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions).
The upstream [Allium assessment guide](vendor/allium/skills/allium/references/assessing-specs.md)
and [language reference](vendor/allium/skills/allium/references/language-reference.md) remain
canonical for Allium structure and progressive specification detail.
