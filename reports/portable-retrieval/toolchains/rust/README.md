# Rust setup feasibility

Status: **ready for an offline native build**. This directory contains a dependency
smoke probe only. No retrieval implementation or retrieval contract was read or
implemented during setup.

Verified installed tools:

- rustc 1.98.0, commit `88d9e12ae178fab0fb5cc050a94da85685d449ea`
- cargo 1.98.0, commit `797e8a9bca276c1c9f9f738d2a20f484fa4eea9d`
- Host: `aarch64-apple-darwin`, LLVM 22.1.8

Pinned cached dependencies: `serde_json = 1.0.151`, `sha2 = 0.11.0`, and
`base64 = 0.23.1`. Cargo.lock resolves 22 registry packages; every locked archive
was available locally and checked against its lockfile checksum. Cargo.lock SHA256:

`c14cc891d2f7bfe7b2123f3fe82746540455a1b0d2494933f78a7104a40c9fb3`

The isolated `cargo-home/` was populated by copying read-only cached registry data.
All extraction, lock handling and build output use this directory and `target/`.
No package installation, global Cargo configuration change, toolchain change,
global build-cache write or source-repository edit was needed. All Cargo commands
used `--offline`; no network access was used.

Rebuild from the probe directory, substituting the absolute setup path below:

```sh
CARGO_HOME=/absolute/path/to/rust-setup/cargo-home \
CARGO_TARGET_DIR=/absolute/path/to/rust-setup/target \
CARGO_NET_OFFLINE=true \
RUSTC=/Users/hareisu/.rustup/toolchains/1.98.0-aarch64-apple-darwin/bin/rustc \
RUSTDOC=/Users/hareisu/.rustup/toolchains/1.98.0-aarch64-apple-darwin/bin/rustdoc \
/Users/hareisu/.rustup/toolchains/1.98.0-aarch64-apple-darwin/bin/cargo build --offline --locked
```

`environment.json` contains the exact paths used. The native output is
`target/debug/rust-dependency-setup-probe`. It reads one JSON object per input line
with a `text` string and emits one JSON result per line containing the SHA256,
standard base64 and unpadded URL-safe base64 of the UTF-8 bytes. This is a setup
test, not a proposed retrieval protocol.

The smoke execution verified four valid UTF-8 cases (empty, ASCII, Unicode and
continued processing after an invalid line), plus one malformed JSON response.
All five lines were returned by the same native process. Outputs were checked
against standard-library SHA256/base64 computations in the setup orchestrator.

Two setup incidents are retained in the logs: the first local cache subset missed
the already-cached `const-oid 0.10.2` archive, and sha2 0.11's digest array lacks
LowerHex formatting. Copying that archive and formatting digest bytes individually
resolved them. No custom digest implementation or dependency patch was added.

`SETUP.json` records versions, artifact/tool/lock hashes and results.
`commands.jsonl` and adjacent stdout/stderr files retain actual commands and exits.
`cache-copy.json` and `lock-cache-check.json` record cache provenance. The isolated
cache can be reused for the later Rust target once its reviewed contract arrives.
