# Go and Rust compact-delivery trial

The behavioral authority is `specs/retrieval/delivery.allium`. Both native targets
implement prepare/read/check over a fresh selected closure. The existing Python
host continues to parse Allium, validate graphs, select semantic context and
rebuild live state. This is a portable delivery engine, not a complete harness port.
`host_bridge.py` projects a host-validated selection into the typed transport
boundary; it does not perform native delivery work.

Build with `python3 build.py go` / `python3 build.py rust`. Set GO to the installed
Go executable and CARGO/CARGO_HOME/RUSTC as needed for an offline Rust build.
The exact toolchains used by the trial are retained in the trial report; binary
and cache outputs are deliberately outside version control.

Run each target through the frozen host:

```
python3 -m intent verify --project /absolute/trial/project.json --manifest /absolute/trial/targets.json --output /absolute/evidence.json
```

Run the 20 portable black-box groups directly with RETRIEVAL_COMMAND set to a JSON
argv array, using `python3 tests/contract_suite.py`. The adapter launches the actual
native program; it never substitutes Python delivery behavior. Run interop with
`python3 tests/interop.py --go .build/go/retrieval --rust .build/rust/retrieval --output report.json`.

The official Allium plan inventories 13 method, value-shape/equality, exposure
and generic actor obligations. `tests/coverage.json` additionally reconciles ten
contract invariants and one surface guarantee that the planner omits. The surface
has no identity restriction; it is a process-local tool boundary. Typed value
shapes and conditional page fields are checked through the actual native outputs.
Allium check, plan, model and analyse have no diagnostics for the reviewed source.

Encoding/profile decisions exposed by this experiment are explicit in Allium:
integers only, JSON container depth at most 64, Unicode scalar positions/order, three precise JSON encodings,
maximal fitting prefixes, and canonical cursor spelling. The current Python
retrieval entry point accepts more cursor spellings and wider JSON values; native
compatibility is scoped to this profile. The supplied graph fingerprint is the
full graph pin, not a replacement selected-slice hash.

A native target can reject a stale packet compared with its supplied current
selection; it cannot tell whether the host supplied an old graph file. Neither
hashes nor Git commits authenticate the host. Pages do not prove comprehension,
semantic completeness of source, bounded backend memory, or target application
correctness. The equipment fixture intentionally retains an incomplete closure.

This isolated change drill shortens descriptor labels from 160 to 96 Unicode
scalars. Exact full node data remains available through node retrieval.
