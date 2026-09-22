# Portable Go toolchain setup

Go 1.27.1 for darwin/arm64 is installed only under this directory and can compile and execute a standard-library program. No retrieval implementation was read or written. The source repository and other agents' directories were not inspected.

- Host: macOS 26.6.2, build 25G83, arm64.
- PATH and standard Homebrew, /usr/local/go, and MacPorts binary locations contained no Go; see discovery.json.
- Official release metadata: https://go.dev/dl/?mode=json (saved as official-releases.json).
- Official archive: https://go.dev/dl/go1.27.1.darwin-arm64.tar.gz
- Archive size: 68100347 bytes.
- Verified archive SHA-256: `ee215d57e0ec269c60cc9ceca68e6bda321ba9ee5afe24f4b0988703c2d87d12`.
- Installed binary: `/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/toolchains/go/go1.27.1.darwin-arm64/go/bin/go`.
- Installed binary SHA-256: `132b69336a1f809932a8a20b0201dbbb980e86e3a323ae32e893639d83d71598`.
- Version output: `go version go1.27.1 darwin/arm64`.
- Smoke command compiled smoke/main.go (encoding/json and os only), exit 0. Executable output: `{"toolchain":"ready"}`, exit 0.
- Smoke executable SHA-256: `11d4b399a224fbd3e88178745029eedf8ff01fabd87617b780a243236eacfe71`.

## Commands

Run in `/Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/toolchains/go`. The downloads succeeded under the normal sandbox without an escalation.

```sh
/usr/bin/curl --fail --show-error --location --proto '=https' --tlsv1.2 --connect-timeout 20 --max-time 120 --output official-releases.json 'https://go.dev/dl/?mode=json'
/usr/bin/curl --fail --show-error --location --proto '=https' --tlsv1.2 --connect-timeout 20 --max-time 180 --output go1.27.1.darwin-arm64.tar.gz https://go.dev/dl/go1.27.1.darwin-arm64.tar.gz
python3 - <<'PYVERIFY'
import hashlib
from pathlib import Path
archive = Path('go1.27.1.darwin-arm64.tar.gz')
assert archive.stat().st_size == 68100347
assert hashlib.sha256(archive.read_bytes()).hexdigest() == 'ee215d57e0ec269c60cc9ceca68e6bda321ba9ee5afe24f4b0988703c2d87d12'
PYVERIFY
mkdir go1.27.1.darwin-arm64
/usr/bin/tar -xzf go1.27.1.darwin-arm64.tar.gz -C go1.27.1.darwin-arm64
. ./go-env.sh
go version
go build -trimpath -o smoke/go-smoke smoke/main.go
./smoke/go-smoke
```

The mkdir/extraction commands are one-time setup. The exact executed extraction and verification result is in verification.json; each actual version/environment/smoke invocation and its exit/stdout/stderr is in toolchain-observations.json. go-env.sh confines build and module caches to this directory and pins automatic toolchain selection to local; it does not alter shell startup files.

## Observed limitation

GOTELEMETRY=off was ignored by this Go version. Setting TEST_TELEMETRY_DIR redirects tool counter collection to this directory, but the optional `go telemetry off` command still attempted `/Users/hareisu/Library/Application Support/go/telemetry/mode` and failed with `operation not permitted` (exit 1). That attempt and error are retained verbatim in toolchain-observations.json. No global telemetry configuration was changed and no retry with broader permissions was requested. Compilation and execution both succeeded afterward.

Setup is complete. Retrieval work awaits the shared contract freeze.
