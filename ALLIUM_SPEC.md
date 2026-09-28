# Allium frontend integration

Status: preserved service contract with the Rust native frontend.
Current adapter: Rust `intent-allium-adapter/0.8`; historical Python producer: `intent-allium-adapter/0.6`.
Module schema: `intent-module/1`. Semantic profile: `allium-ast-3.6.1/1`.

## 1. Purpose and ownership

Allium Tools owns Allium parsing, structural checking, process analysis and generation
of test obligations. The historical Python reference invoked its official CLI. The native
adapter uses the upstream parser crates with the locked, reviewed patch series in process and
retains the same patched CLI for `check`, `analyse` and `plan`; neither adapter contains an Allium
lexer, grammar or alternative expression evaluator. The graph adapter preserves upstream
structures and attaches logical identities, organizational intent and source provenance.

The implementation pins Allium Tools 3.6.1 at the upstream commit in
[allium-tools.lock.json](allium-tools.lock.json). The historical Python reference consumed CLI
`parse`, `check`, `analyse` and `plan`; the native adapter consumes crate parse results and CLI
`check`, `analyse` and `plan`. The full AST is the behavioral payload. The smaller `model` export
is not used as a replacement for rules, invariants, annotations or expressions.

## 2. Installation and execution

The Rust harness, Git and the pinned Allium CLI are required at runtime. Installation
uses Rust/Cargo and POSIX tools; Python is optional contributor or target tooling.
Building requires Cargo and
cached sources/dependencies or download access:

```sh
sh scripts/setup_native.sh
bin/intent advanced allium-lower --project examples/billing/project.json --output /tmp/allium-module.json
bin/intent advanced module-check --module /tmp/allium-module.json
bin/intent advanced module-graph --module /tmp/allium-module.json --output /tmp/allium-graph.json
bin/intent advanced context --graph /tmp/allium-graph.json --focus billing.issue --purpose implementation --output /tmp/allium-context.json
bin/intent advanced trace --graph /tmp/allium-graph.json --intent billing.issue
```

The setup script installs both native tools. Its Rust bootstrap builds the
vendored CLI after validating its source inventory and reviewed patches against the locked revision, into
`.tools/allium/bin/allium`, without installing a global tool. This directory is ignored
by Git and excluded from portable source archives. Its installation receipt records the
upstream commit, patch checksums, source-receipt checksum and binary SHA-256. To build only Allium, use `sh scripts/setup_allium.sh`;
its `--source PATH` option accepts a clean existing checkout at that exact commit and
applies the locked patches in temporary staging, leaving that checkout untouched.
Both setup scripts accept `--offline` for cached Cargo dependencies.
`--allium PATH` or `INTENT_ALLIUM` selects another installation; its
reported version must match the lock. A matching version alone does not attest an upstream
commit: the export records `source_revision: null` without a matching installation receipt.
When a patch series is active, a matching installation receipt and source-receipt
checksum are required: the parser and CLI must share the same patched basis.
All executions record the binary hash. The receipt is local provenance, not a signature.

Once installed, the adapter works offline. It does not fetch imports or install software
implicitly. CLI exit 0 means an export without blocking diagnostics; exit 1 still writes
an inspectable export containing diagnostics or incomplete input; exit 2 reports invalid
configuration, incompatible tooling, tool failures, I/O errors or unsafe output paths.
A clean export does not certify an implementation.

## 3. Project and identity interface

A project file has exactly these fields:

```json
{
  "schema": "intent-allium-project/1",
  "namespace": "billing",
  "files": ["invoices.allium"],
  "identities": {
    "invoices.allium#Module": "billing.module",
    "invoices.allium#Rule:IssueInvoice": "billing.issue"
  },
  "catalogs": ["catalog.json"]
}
```

The project directory is the snapshot root. `files` supplies entry files; parsed `Use`
declarations discover local `.allium` imports recursively. `catalogs` names existing
`intent-catalog/1` files containing goals and refinements. A refinement can name an Allium
rule, entity, value type, enum, surface, contract, invariant or variant as an obligation.
Behavior remains authored in `.allium`; the catalog stores organizational relationships.

Selectors use the upstream block kind or declaration tag followed by its name, for
example `Entity:Invoice`, `Value:Money`, `Rule:IssueInvoice`, `Use:money.allium` or
`Invariant:NonNegative`. A source module uses `Module`. Unnamed declarations use a zero-based
ordinal within their category, such as `Config:0`. Selectors are recorded on source anchors.
Explicit mappings give durable logical IDs. Unmapped selectors receive
`<namespace>:<relative-file>#<selector>`; those fallback identities change on rename or
relocation. Maintain explicit mappings when identity must survive those edits. Duplicate
IDs and stale selectors in otherwise complete inputs are errors. Partial parses and
missing imports retain unrecovered mapping diagnostics rather than discarding their export.
The adapter never merges two declarations based on similar names.

## 4. Semantic and source preservation

Every upstream top-level declaration gets a graph definition. Each body retains its full
AST under `allium_ast`, the language version, and the ordinary graph identity envelope.
Only byte `span` fields move out of the semantic payload: `source.ast_spans` maps their
JSON pointers to the original spans. Together, those two structures reconstruct the
upstream declaration exactly. Nested invariants, conditions, transitions, annotations,
string interpolation and expression trees remain intact.

Source anchors contain relative file, one-based Unicode line/column, byte start/end and
selector. The module also preserves the source-module AST header. File SHA-256s and the
snapshot fingerprint cover the source, project file and catalogs. Upstream commands read
private copies of the captured bytes; concurrent source or executable changes abort the
export. Upstream raw diagnostics, analysis findings and test plans remain attached to each
module's source provenance with `reports_provenance: derived`.

Comments and whitespace change source provenance without changing canonical AST hashes.
Allium declaration names remain in its AST: renaming may change a semantic hash while
retaining an explicitly mapped logical identity. This is structural normalization, not a
proof that two different ASTs mean the same thing. The parser-format version participates
in the semantic profile; upgrades require an explicit adapter/lock update and validation.

## 5. Dependency and incompleteness contract

This version uses **conservative module/import components**. Each declaration depends on
its module context, which includes every declaration in that module. Imports connect their
module contexts in both directions because Allium allows importing modules to contribute
relationships or behavior back to imported entities. Traversal therefore retains the
entire connected import component, plus relevant organizational context. Independent
entry modules remain outside that slice.

These are explicit context dependencies, not a claim to have resolved individual expression
references. `references_complete: true` means the retained local declaration/import context
is a conservative superset; it does not mean minimum context or formally complete Allium
analysis. Upstream declarations and checks remain the source of language interpretation.
Precise symbol-level slicing can replace this strategy when a suitable upstream resolved
reference export is available. Test-plan dependency summaries are preserved, but are not
assumed to enumerate every dependency in arbitrary behavioral expressions.

Missing, remote, outside-root or otherwise unavailable imports produce unresolved graph
references and an incomplete export. No remote package is fetched. Deferred specifications
produce unresolved references too. Open questions remain questions. Unknown declaration
kinds preserve their AST as generic declarations and explicitly mark translation incomplete.
Upstream parse errors retain their partial tree and conflicting diagnostics. Structural
errors are conflicting, warnings and analysis findings unresolved; informational diagnostics
remain in the raw report without blocking meaning. Module diagnostics propagate through
its dependency component. The existing module contract conservatively marks every definition
unresolved if any reference extraction is incomplete. Bounded slices expose their frontier.

## 6. Git provenance

Read a committed project without changing its working tree, index or current branch:

```sh
bin/intent advanced allium-lower --repository /path/to/project --candidate HEAD \
  --project path/from/repository/project.json --output /tmp/module.json
```

This uses the existing exact Git tree/blob snapshot reader, including committed imports
and catalogs. Every definition records the full source commit. Git archive substitution
and exclusion attributes do not alter the input. The project path is repository relative;
imports still stay within the project directory. Uncommitted files do not enter a `HEAD`
export. This operation records provenance and does not adopt policy or advance an accepted
ref. The `git-verify`/`git-adopt` pipeline uses this same committed Allium frontend end to end,
with reviewed target tests and explicit adoption decisions. See [SPEC §8](SPEC.md#8-git-review-and-adoption).

## 7. Verification responsibility

`allium plan` generates candidate test obligations. `check` and `analyse` inspect the
specification. These results remain derived information and cannot select a refinement or
create passing evidence on their own.

The service maps planner obligations by byte span to their enclosing behavioral declaration,
retains duplicate obligation IDs using occurrence suffixes, and adds a whole-declaration
`behavior` coverage requirement. A target manifest maps ordinary implementation tests to
these IDs and pins each test's reviewed Allium closure. The service invokes the test process,
validates its result protocol, fingerprints its declared artifacts, and assesses coverage.
It contains no Allium evaluator. See [SPEC §5](SPEC.md#5-target-implementation-and-verification).

Changing an Allium closure blocks old test mappings until reviewed and explicitly updated.
Passing tests retain their declared scope; coverage mapping is not proof of exhaustive testing.
Allium entities, rules, surfaces, contracts, and nested invariants remain authoritative even
when a target test has not yet been written.

## 8. Native parser provenance and migration boundary

The native producer is `{ "name": "intent-allium-adapter", "version": "0.8" }`.
Its `source.allium_tools.parser` is exactly a record with `name: "allium-parser"`,
`version: "3.6.1"`, `method: "in-process"`, the lock's `source_revision`, and a
`source_fingerprint` equal to SHA-256 of the exact `native/vendor/allium-tools.source.json`
bytes verified at build time. The remaining `allium_tools` fields retain their CLI
meanings; an unavailable CLI installation receipt still gives a null CLI source revision.
The crate revision and fingerprint MUST NOT be presented as CLI installation attestation.

The semantic profile, complete AST serialization, declaration identities, normalized
span-free bodies, own hashes and closure hashes remain unchanged for unchanged inputs.
Parser-source and adapter provenance are intentional differences. Native verifier
provenance identifies the native source/build inputs rather than the Python verifier;
prior Python evidence therefore does not become fresh native evidence. Conformance
must not normalize these material provenance differences away. The migration contract
and reviewed portable test boundary are in `specs/harness/` and `reports/rust-migration/`.

```sh
bin/intent --help
bin/intent advanced --help
```

Current regression tests use Rust controllers, the real native engine and pinned tool.
Historical Python test transport remains a migration reference, and independent target
examples retain their own runtimes. Tests fail explicitly when required tools are missing.
The [Rust-only profile](specs/harness/rust-only-promotion.allium) and its retained records
account for retirement without relabeling the [historical executed report](reports/demo/REPORT.md).

## 9. Retaining upstream obligations

`advanced requirements` preserves the upstream plan and adds revision-pinned
`obligation_refs`. The harness validates identity and currentness without inferring
semantic equivalence from names or treating planner counts as case links.
`intent tests` retains explicit mappings and independent review; whole-declaration
review remains necessary when the planner does not enumerate prose meaning.
See [the support handoff](design/ALLIUM_SUPPORT.md) for the host sidecar and shared
assessment, and [graph interfaces](GRAPH_SPEC.md) for its derived nodes.

## Reviewed upstream patches

[The patch series](patches/allium-tools/README.md) contains small upstream-oriented
fixes, not harness-specific semantic rules. Both build paths verify patch checksums
and reverse the series in temporary staging to reproduce the pinned upstream file
hashes. Undeclared edits fail. Remove a patch when the upstream pin incorporates
its fix; update the source receipt, toolchain lock and regression evidence together.
