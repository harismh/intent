# Portable native conformance boundary, version 1

The executable is a real ELF or Mach-O Rust binary. The test runner starts one process
per call as `BINARY __rpc` with the repository root as its working directory. It sends
one UTF-8 JSON line on stdin and reads JSON lines on stdout. It never imports the Python
`intent` implementation. Ordinary CLI cases start `BINARY COMMAND ...` directly.

Request: `{ "module": "allium", "function": "tool", "args": [], "kwargs": {},
"callbacks": [] }`. Module/function names match the frozen Python public interface
without the `intent.` prefix. Positional/default/keyword argument semantics stay unchanged.
`test-coverage.json` lists every proxy and its signature. Target/graph/workspace objects
remain their ordinary JSON values, not opaque server handles. No contextmanager API is
called by these 93 existing tests. No target calculation runs in the facade.

Success: `{ "ok": true, "result": VALUE }`. Failure:
`{ "ok": false, "error": { "code": CODE, "message": MESSAGE, "source": SOURCE_OR_NULL } }`.
This final frame exits with process status zero; service failure is carried in the frame.
Process crashes, invalid/missing frames, extra stdout, unsupported types, a 120-second
transport timeout, or unsupported operations are explicit test errors. There is no retry,
fallback, cached successful result, broad exception-to-pass translation or assertion skip.
An unfinished operation may return the service error `not_implemented`; an unavailable
engine is not evidence that individual behavioral assertions discriminate correct behavior.

Paths cross as strings; tuples cross as arrays. On return `allium.tool` and
`workflow.runtime` restore `(Path, metadata)`, and `git_registry.config_path` restores
`Path`. Bytes cross as `{ "__intent_bytes__": "BASE64" }`, with exactly that key; this
reserved transport form is needed for `git_registry.git`. CompletedProcess callbacks
return `{ "args": ..., "returncode": ..., "stdout": ..., "stderr": ... }` with byte
members tagged if required. `allium.run` restores a CompletedProcess on direct calls.

`allium.normalize_ast(value, spans, pointer='')` must return the exact final supplied
spans dictionary in `updates.args["1"]`, or `updates.kwargs.spans` when supplied by keyword.
The facade copies that update into the original dictionary. No update is sent if `spans`
is absent/null, and other functions may not return mutation updates. The facade does not
derive spans or repair returned values. Optional final `stdout`/`stderr` strings replay
captured output for the direct `__main__.main(argv)` case, whose result is its exit integer.
The real CLI continues to use its ordinary output/error and exit-status contract.

## Existing fault-injection seams

Requests list only seams actively replaced by the unchanged test's `unittest.mock.patch`:

| Callback name | Required native interception |
| --- | --- |
| `allium.run` | Every official CLI invocation through the Allium runner |
| `verification.subprocess.run` | Declared target runner invocation, including actual stdin and cwd |
| `verification.verifier_hash` | Verification freshness fingerprint reads |
| `workflow.verify` | Target verification called from workflow operations |
| `workflow.verifier_hash` | Workflow freshness fingerprint reads |
| `git_registry.git` | Git command boundary, including compare-and-swap `update-ref` |
| `__main__.analyze` | CLI analyzer invocation |
| `subprocess.run` | Any native child-process attempt when no more-specific process seam is active |

The global subprocess seam is essential: discovery's no-process assertion must observe
native attempts, not merely patch an unused Python function. Transport uses Popen, so it
does not trigger or disable this sentinel. Production execution with no callbacks runs
native functions normally. These seams inject finite fault scenarios; they are not a
production Python dependency and must not become an alternative implementation path.

Native callback frame: `{ "callback": NAME, "id": OPAQUE_ID, "args": [...],
"kwargs": {...} }`. It must flush stdout before waiting. Host reply:
`{ "callback_result": OPAQUE_ID, "ok": true, "result": VALUE }`.
The two expected exception replies have `ok: false` and an `error` object:
`{ "type": "IntentError", "code": ..., "message": ..., "source": ... }` or
`{ "type": "TimeoutExpired", "message": ..., "cmd": ..., "timeout": ...,
"output": ..., "stderr": ... }`. Native code must apply the same service error/timeout
handling as the replaced boundary. An AssertionError or any unexpected callback exception
immediately terminates the active RPC and fails the Python test; it cannot be caught and
converted to successful service output. The existing callbacks contain the expected values.

Callbacks may invoke another native call, using a separate process. Calling a captured
original proxy directly suppresses only its own named seam for that direct operation
(for example `real = store.git; real(...)` inside the Git race callback), preserving its
original-call meaning and retaining other active seams. Native callbacks are never
resolved by importing Python service code. Public native commands must reject any RPC
shape outside this test boundary rather than accidentally interpreting it as a CLI action.

## Review and acceptance

The original 93 methods and test helpers are immutable. Two CLI helper bodies are
rebound in memory solely to replace `[python, '-m', 'intent']` with the native executable;
their return-code assertions and result object interface are retained. No test body is
edited or dynamically rewritten. The runner checks all baseline hashes before and after,
requires exact selected test identities and successful execution, and rejects every skip.
Only a full original-plus-supplement run can report `full_conformance_passes: true`.
Stage-one selection excludes context graph, verification and Git adoption dependencies.

The supplements independently reconstruct CLI ASTs from native span maps, compare frozen
preimplementation semantic hashes, check exact native parser provenance, deny CLI parsing
while retaining official report commands, check pinned vendor bytes, reject runtime lock
relabeling, test independent canonical digest vectors, inspect partial parse output, and
deny PATH Python commands during lowering. PATH denial does not prove that absolute-path
Python execution is impossible; native implementation review remains required. Native
verifier fingerprints deliberately stale Python evidence. Ordinary declared Python target
tests remain valid external test programs, distinct from a forbidden Python engine fallback.

The migration-process gates in `specs/harness/rust-migration.allium` remain host duties:
independent baseline review; adapter then graph/retrieval then workflow/Git; current full
conformance, clean weed, actual witness PASS and no blocking questions before switching
the default. No process controller is being added. Tests establish finite observed parity,
not a formal proof, complete upstream agent execution, deployment permission or adoption.
