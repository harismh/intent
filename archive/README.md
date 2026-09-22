# Historical sources

## Python harness before Rust-only promotion

The Rust-only distribution retains `python-harness-pre-rust-only.zip` for the retired
authored `intent/*.py` package and the old direct Python-engine conformance runner,
`tests/run_conformance.py`. Its accompanying `python-harness-pre-rust-only.manifest.json`
maps each original repository path to the archive member, SHA-256 digest and original
file mode. Archived members preserve those exact bytes and modes; caches and tool
installations are excluded. The archive is outside the active import/runtime path.
It also retains clearly labeled historical copies of the guides and trial bridge whose
current paths evolve during promotion. The current profile can therefore resolve old
frozen hashes against their exact original bytes, rather than against revised content.

Recover historical code only into a separate directory. Current tooling executes the
Rust harness; it does not import the archive or restore a fallback engine. Earlier
reports and frozen baselines retain their original bytes and scope. A new reviewed
profile accounts explicitly for moved or evolved paths without rewriting those records.

## Prototype 0.5

`prototype-0.5.zip` preserves the source, documentation, examples, tests, and reports from
before the Allium-only refactor. It excludes `.git`, `.tools`, and generated Python caches.
It is retained for comparison and recovery, not imported by the active service.

The 0.6 implementation and tests use Allium exclusively for behavioral authoring. Extract
historical material to a separate directory if needed; do not mix old evidence or registry
schemas into the current pipeline.
