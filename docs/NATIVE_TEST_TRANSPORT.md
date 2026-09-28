# Native test result transport

Keep business behavior in Allium and assertions in each target's normal tests.
Use the existing `intent_json` adapter when a native runner can export structured
case results. A transport invokes tests and reports observations; it does not
interpret Allium or calculate expected business outcomes.

## Contract

The harness sends one `intent-test-request/1` JSON object on stdin. Preserve its
`request_id`; dispatch the exact IDs in `checks[].id` to real native cases. Other
check metadata and `definitions` provide context, not executable expectations.
Generated target mappings have their own IDs and explicit `cases` arrays.
Multiple mappings can name the same real case, including different Allium subjects.
The transport request deduplicates native IDs; each `checks` entry supplies its
`mappings` as context. Dispatch `checks[].id` once and report that native ID once.
The harness applies the observed outcome to the reviewed links afterward. Legacy
single-subject checks remain readable. Mapping-record totals in verification
reports are distinct from native execution totals in retained observations.

Return exactly one JSON object on stdout:

```json
{
  "schema": "intent-test-results/1",
  "request_id": "the-current-request-id",
  "results": [
    {"check_id": "native.case", "outcome": "passed", "details": "3 native assertions passed"}
  ]
}
```

Every requested check must appear exactly once; no extra results are allowed.
Outcomes are `passed`, `failed`, or `skipped`. Report failure for unknown cases,
test loading errors and zero executed assertions. Preserve skipped outcomes;
neither skipping nor successful process startup supplies coverage. The harness
validates identities, response shape, freshness and process completion, but the
transport must truthfully observe the native framework's counters.

Send compiler/framework logs to stderr. Do not search arbitrary stdout for a JSON
substring or a phrase such as “0 failures”; parse structured native counters.
A runner may exit 0 with declared failing results, or 1 for failed tests; a nonzero
exit with all cases marked passed is rejected. Setup/protocol errors can exit 2
without claiming test results. Timeouts and unproven process cessation remain
separate execution problems under the existing policy.

## Executable host-side example

[The Rust example](../native/examples/native_test_transport.rs) supplies a small
case registry and the transport boundary. Its two sample cases test standard-library
collections; replace that registry with your framework's named-case API. Never copy
its sample assertions as a business specification. It is not a new core adapter.

From the harness repository:

```sh
cargo build --locked --manifest-path native/Cargo.toml --example native_test_transport
printf '%s\n' '{"schema":"intent-test-request/1","request_id":"smoke","checks":[{"id":"collection.empty"},{"id":"collection.duplicates"}]}' \
  | native/target/debug/examples/native_test_transport
cargo test --locked --manifest-path native/Cargo.toml --test native_test_transport
```

For a project runner, register its executable, arguments, source/tests/helpers and
`--adapter intent_json` through `intent setup`. Use `intent tests --case CASE_ID`
and explicit `--covers` or `--reconciliation` links, then independent `review`
and `run`. Exact flags are in `intent setup --help` and `intent tests --help`.
If a runner groups assertions, map the real group identity; do not invent a
separate case for each assertion or treat an obligation count as an assertion count.

## Required failing-case smoke test

Before approving a new or changed transport, execute a real native assertion that
fails, as well as one that passes. Parse the **entire stdout** of both processes
as one JSON result object. Confirm the failing case is reported as failed, other
cases retain their own outcomes, and framework failure diagnostics appear on
stderr. Restore the implementation and observe green with unchanged tests. Keep
the commands, exit codes, stdout and stderr as review evidence. A green-only smoke
test does not validate the failure reporter.

Redirect the framework's reporter stream as well as ordinary logging. In the
Clojure trial, binding `*out*` alone left `clojure.test/*test-out*` writing failure
reports to stdout. Framework-specific wiring belongs in the native runner; the
harness protocol stays language-neutral.

The example's `--smoke-failure` option deliberately fails a real assertion for
`collection.empty`; it is a transport probe, not a business case or coverage claim.
The Rust integration test executes green → failing assertion → restored green as
separate processes and validates complete stdout plus stderr:

```sh
cargo test --locked --manifest-path native/Cargo.toml --test native_test_transport
```

## Conformance checks for a host integration

| Probe | Required observation |
| --- | --- |
| Known native case | Real nonzero assertions execute; exact requested identity is returned. |
| Unknown identity or test-load failure | Explicit failure, never a guessed case or passing result. |
| Zero assertions | No passing coverage claim, even when the framework exits successfully. |
| Failing assertion | That case fails; other cases retain their actual outcomes. |
| Skipped case | Remains skipped and cannot supply a passing obligation. |
| Duplicate request / response identity | Reject rather than double-count. |
| Noisy framework output | Logs go to stderr; stdout remains one complete result object. |
| Changed request identity, missing/extra result | The harness rejects the response. |

The executable example's Rust tests exercise classification and dispatch failures.
A real integration must additionally run its native framework, mutate one relevant
implementation path, observe red, restore it and observe green with unchanged tests.
[Support mappings](../design/ALLIUM_SUPPORT.md) describe how those observations
relate to reviewed Allium obligations. Transport correctness alone proves no
business behavior and grants no adoption authority.
