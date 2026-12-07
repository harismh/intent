# Verification Evidence and Behavioral Authority

Status: implemented in Intent v2 (`VerificationClaimData`, `intent claim`,
`intent_runtime::runners::verify_external_claim`).

```mermaid
flowchart LR
    intent["Reviewed Allium closure"] --> claim["Native formal claim (symbol + file)"]
    claim --> checker["External checker (intent-claim-result/1)"]
    checker --> record["VerificationClaimData + report_blob + InputPins"]
    record --> review["Independent review & explicit intent accept"]
```

## Authority Boundaries

| Question | Authority |
| --- | --- |
| What behavior is intended? | Authored Allium source + explicit `Selection` / `Decision` records |
| What proposition is being checked? | Native formalization (`claim_symbol` in `claim_file`) pinned to `against_closure` |
| Was the proposition accepted under stated assumptions? | External checker emitting `intent-claim-result/1` JSON |
| Is the candidate ready for adoption? | `assess_workspace` three-boundary gate + explicit `intent accept` |

An external checker cannot revise Allium intent, resolve open questions, or automatically
adopt a Git commit.

## Pluggable Claim Contract (`intent claim`)

`intent_runtime::runners::verify_external_claim` executes the external checker inside a
bounded process group (`setpgid`, timeout termination, pre/post input-file immutability
verification) and captures `VerificationClaimData`:

- `method_name`, `method_version`
- `claim_symbol`, `claim_file`
- `against_closure` (exact `Digest` of the target Allium declaration closure)
- `obligations` and explicit `assumptions`
- `outcome`: `Accepted | Rejected | Inconclusive | Error`
- `report_blob` (content-addressed raw stdout/stderr in `intent-records/blobs/`)
- `InputPin`s for `SpecClosure`, `ImplementationFile`, `HelperFile`, and `RunnerConfig`

### Strict Acceptance Rules

- The checker must emit valid `intent-claim-result/1` JSON on stdout whose `claim_symbol`
  matches the requested symbol, with `outcome == "accepted"` **and** exit code `0`.
- Exit code `0` without a valid `intent-claim-result/1` report records `Inconclusive`,
  never `Accepted`.
- Input file mutation during execution or spawn errors record `Error`.
- Timeouts record `Inconclusive`.
- Unsuccessful outcomes (`Rejected`, `Inconclusive`, `Error`) are retained as durable
  `VerificationClaim` records alongside `Accepted` claims.

See [ALLIUM_FIRST.md](ALLIUM_FIRST.md) and [WORKFLOW_SPEC.md](../WORKFLOW_SPEC.md).
