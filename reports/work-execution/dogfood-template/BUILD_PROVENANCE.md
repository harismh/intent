# Dogfood build binding

Materialize this template at the disposable repository root alongside the real
`native/` source tree. The target invokes only `artifacts/dogfood/intent --help`;
it never compiles during the ten-second target-runner boundary.

Before committing a candidate/checkpoint, the trusted controller builds the
actual native sources with the recorded command and toolchain, retains the real
subprocess output/exit evidence, and copies the resulting executable to the fixed
artifact path. It records `artifacts/dogfood/build-provenance.json` with exactly:

- `schema`: `intent-dogfood-build/1`.
- `build_command`: the actual nonempty argv array.
- `exit_code`: the observed successful build exit code, zero.
- `source_files`: the complete mapping from every path in `build-inputs.json` to
  that file's SHA-256; the keyset must match exactly.
- `binary`: `path` equal to `artifacts/dogfood/intent` and its `sha256`.
- `toolchain`: the observed `rustc` and `cargo` version strings.

The frozen input inventory includes the planned work_execution/codex_host modules,
all other native source, Cargo/build files, and every file checked by the pinned
vendored-parser build receipt. Source bytes must be unchanged across the build.
The independent test validates the exact source inventory and source/binary
hashes as well as successful native help and exact command tokens. It does not
claim authenticated build provenance or reproducibility. Never fabricate a
receipt to turn missing/stale source or a failing build into a pass.
