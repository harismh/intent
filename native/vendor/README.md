# Pinned official Allium source

`allium-tools/` contains unchanged files from
`https://github.com/juxt/allium-tools.git`, commit
`190ea5ce960785ba9a7caff58b673ce234ed41ca` (Allium Tools 3.6.1).
The upstream MIT license is retained in `allium-tools/LICENSE`.

The retained upstream workspace contains all three crates so Cargo can resolve
the parser's inherited package metadata without changing upstream manifests.
The native harness depends on `allium-tools/crates/allium-parser` and calls its
public parser API. Cross-module checking, analysis, and planning continue to use
the pinned official CLI.

`allium-tools.source.json` records the upstream revision and SHA-256 of each
retained file. `allium-tools.sources.sha256` contains the same fingerprints in
the standard checksum format. From this directory, verify them with:

```sh
shasum -a 256 -c allium-tools.sources.sha256
```

The upstream `Cargo.lock` is preserved as provenance. The native harness's own
`Cargo.lock` determines its resolved build dependencies. A parser upgrade must
update the harness's `allium-tools.lock.json`, this source snapshot and receipt,
the semantic profile, and the parser parity tests together.
