# Reviewed Allium Tools patches

Base: Tools 3.6.1, upstream `190ea5ce960785ba9a7caff58b673ce234ed41ca`.

`0001-track-contract-return-type-references.patch` fixes reference collection for
contract signatures: the parser represents an arrow return as a projection field,
but in a contract it denotes a type. A return-only value therefore counts as
referenced. Ordinary projection fields retain their existing meaning. The patch
includes upstream regression tests and does not suppress unrelated unused warnings.

The ordered `patches` list in `allium-tools.lock.json` pins each diff checksum.
`native/vendor/allium-tools.source.json` records effective file hashes, original
`upstream_sha256` for changed files, and the same series in `modifications`. The
committed vendor tree already contains these patches so Cargo path dependencies
work without an install-time mutation. Builds verify effective bytes and reverse
the patches in temporary staging to reproduce the upstream inventory. The Rust
CLI bootstrap shares this verifier; external clean source checkouts are copied
and patched in staging. Never patch the user's checkout or Cargo registry cache.

The embedded parser binds the lock and vendor receipt into its fingerprint. The
installed CLI receipt records both the patch list and source-receipt hash; runtime
rejects mismatches. Patch changes therefore invalidate prior tool provenance.

Reproduce:

```sh
sh scripts/setup_native.sh --offline
cargo test --locked --manifest-path native/vendor/allium-tools/Cargo.toml \
  -p allium-parser --lib --target-dir .tools/allium-tests
cargo test --locked --manifest-path tools/bootstrap/Cargo.toml
```

Keep fixes narrow and suitable for upstream submission. This patch has not been
submitted upstream. Once an upstream pin includes it, remove the patch, restore
`modifications` to an empty list (or the remaining series), regenerate the inventory,
remove obsolete `upstream_sha256` entries, rebuild both tools and run regressions.
