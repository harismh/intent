# Current Rust-only harness

Run `bin/intent`, or its selected Rust executable directly. `INTENT_NATIVE_BINARY` selects
the executable; `INTENT_HOME` selects the harness resource root. With neither override,
the launcher uses this repository even when invoked from another directory. A missing
or non-executable native installation exits 2 with setup guidance; it does not build,
download, invoke Python or select another engine. Build both native tools explicitly
with `sh scripts/setup_native.sh`; this installation path needs no Python.

The active distribution has no supported Python package API, module launcher or reference
engine. [The retirement archive](archive/README.md) preserves the authored Python files and
old direct conformance runner with their original bytes and modes. Recover them only into
a separate directory. Python remains available for contributor test/process tooling and
independent targets; those tools do not compute harness answers. The portable-retrieval
bridge projects the native `context --format full` result.

The [installation contract](specs/harness/bootstrap.allium) narrows the earlier allowance
for Python bootstrap tooling. The Python installer is preserved in
[its archive](archive/python-bootstrap.zip). A standalone Rust bootstrap validates and
builds the captured official Allium source; an existing clean pinned checkout remains
selectable with `sh scripts/setup_allium.sh --source PATH`. Setup runs from any directory,
accepts `--offline`, and records the installed binary hash. Python and Node.js are optional
example/contributor requirements, listed separately in the [user guide](USER_GUIDE.md).

[The current contract](specs/harness/rust-only-promotion.allium) changes this runtime boundary,
while existing service contracts retain their meaning. New reviewed conformance records
account explicitly for archived and evolved paths. Earlier specs, reports, frozen hashes
and results remain historical and are not rewritten. This promotion does not change the
Rust producer version or require a rebuild when native source and build inputs are unchanged.

# Historical migration to the Rust harness 0.8

The earlier native-default migration introduced `bin/intent` and retained the compatibility
command `python3 -m intent`, which executed the same Rust binary. That compatibility entry
point belonged to the earlier migration scope and is retired by the current contract above.

The official parser crate is consumed in process at the unchanged pinned Allium revision.
The official CLI still supplies check, analyse and plan reports. Both sources are identified
in the generated provenance; the adapter producer version is now `0.8`.

Allium source, logical identities, target mappings and graph/retrieval schemas keep their
existing meanings. Unchanged source retains its semantic hashes and reviewed closure pins.
Native verifier fingerprints and parser provenance make Python-era test evidence stale.
Rerun verification and regenerate workflow checkpoints/receipts; never relabel old evidence
or refresh reviewed test mappings merely to make a run pass. Accepted Git history remains
readable, and its historical observations remain historical.

That migration retained the Python implementation as a comparison reference, with its CLI
at `python3 -m intent.reference_cli`. The current promotion archives that reference. The
unchanged original test bodies were run against Rust via `tests/rust_conformance.py`; that
test transport performs no service computation. Python and JavaScript example targets remain
independent programs. The Go/Rust retrieval experiments remain under
`trials/portable-retrieval` and are not runtime dependencies.

The [migration record](reports/rust-migration/README.md) distinguishes executable engine
conformance from manually checked migration process duties. It is not a formal proof or a
synthetic native loop receipt.

# Historical migration to workspace profile 0.7

Existing 0.6 Allium projects, target mappings and Git registries continue to work. The adapter
and behavioral profile are unchanged. Workspace discovery and native loop integration add
interfaces without reintroducing a behavioral DSL.

The billing example now lives under `specs/<context>/` and `implementations/<language>/`.
Its explicit logical IDs are preserved. Moving its Money import changed the authored import
path in the upstream AST, so the unchanged fixture assertions were reviewed and their closure
pins refreshed deliberately. Verification never does this automatically.

Adopt the layout incrementally, or retain an existing layout with `allium-workspace.json`.
Add reading guides and linked decisions without copying behavioral clauses. Native loop state
belongs in ignored `.allium-loop/`; accepted receipts are retained in Git adoption metadata.
Upstream skills are vendored under their own independent lock; no plugin or hooks are installed.

`--require-loop` is opt-in for new Git registries. Existing authorities are not changed silently.
Changing a registry policy invalidates existing prepared attempts and requires renewed review.

# Historical migration to Allium-only 0.6

Allium is now the only behavioral source. The active custom lexer/parser, expression runtime,
native `.intent` examples, old adapter protocol, and credential-registry backend are removed.
The pre-refactor files, tests, and reports remain in [archive/prototype-0.5.zip](archive/prototype-0.5.zip).
The archive excludes Git metadata, build tools, and generated Python caches.

## Moving a project

1. Write the behavioral model in `.allium` using the official language. Preserve intended
   behavior through review; this service does not mechanically equate old expressions to Allium.
2. Add an `intent-allium-project/1` project with stable identity mappings. Retain organizational
   goals and alternative links in `intent-catalog/1`; remove behavioral restatements from them.
3. Implement target programs and ordinary tests. Use `requirements --project ...` to inspect
   declaration and upstream-plan coverage requirements.
4. Create `intent-targets/2` mappings. Review each test against its Allium subject, declare its
   covered IDs, and record that subject's closure hash in `against`. Do not re-pin stale tests
   merely to make a run green. Include all relevant implementation and test artifacts.
5. Run `verify`, inspect `check`/`plan`, and regenerate graph/context exports.
6. Commit the reviewed source. Establish a new Git accepted-state configuration and explicitly
   adopt a policy using current evidence. Preserve any older registry/ref separately for history;
   initialization refuses to overwrite existing registry configuration or accepted refs.

## Format changes

| Artifact | Current schema |
| --- | --- |
| Target manifest | `intent-targets/2` |
| Test request/result | `intent-test-request/1`, `intent-test-results/1` |
| Evidence | `intent-evidence/2` |
| Assessment/work | `intent-status/2`, `intent-work/2` |
| Context graph | `intent-context-graph/2` |
| Git registry configuration | `intent-git-registry/2` |
| Prepared attempt | `intent-attempt/3` |
| Accepted-state record | `intent-basis/2` |

The Allium project, module export, linked graph, catalog, and scoped packet schema versions
remain unchanged where their envelope is compatible. Active module validation now accepts only
the Allium producer and the Allium/catalog semantic profiles. Old module payloads and contexts
must be rebuilt, not relabeled. Old example evidence cannot verify an Allium implementation.

The `.intent/accepted.json` path inside accepted Git commits is registry metadata. It is not
an `.intent` behavioral document. That migration retained the `intent` package/CLI name;
the current Rust-only promotion retains the CLI name and retires the Python package.

This refactor does not initialize or modify accepted refs in the user's repository. Its
adoption demonstrations and tests use isolated temporary Git repositories.
