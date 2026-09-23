# Legacy regression runner review 01

Reviewer: `/root/allium_review_rebuild`; author: `/root/allium_propagate_rebuild`. Verdict: **changes requested**, limited to the new contributor runner. No implementation or complete rebuild test baseline is approved here.

Reviewed file: `work/rebuild-2026-09-22/propagate/reports/rebuild/test-design/run_legacy.py`, SHA-256 `20221ab75ea22298661cd6a406b2c28f157820b5c54ee16c9c38151c10e941c3`. Related matrix SHA-256: `f8c9c8f2c71f9ac16807784948616ca930d42db107f3cbdf1d1bbb6261e84853`. Historical source basis: `ec6625e0894fa68d95a28b0a792014023d5b5922`.

The runner obtains the exact selected identities and original assertion/helper bytes from immutable Git objects, rejects changed inputs and unexpected discovery, forwards through the original native transport, rejects skips/expected failures/missing or duplicate starts, and distinguishes a selected run from the full original 205 identities. Inspection of the original `tests/rust_facade.py` confirms that transport failures and unexpected callback exceptions propagate; the facade does not restore erroneous service effects or synthesize successful results. Actual CLI cases use the selected binary.

Required corrections:

1. The approval predicate does not require a nonempty reviewer ID or valid reviewer kind. An approval with the correct three hashes, `test_author: "author"`, and no reviewer passes the independence inequality (`None != "author"`). Require the intended review schema/scope, actual nonempty distinct reviewer/author identities, and the visible reviewer kind. State that these are trusted local assertions, not authentication.
2. `state()` captures only Git-tracked `native/src`, Cargo files and `bin/intent`. A new untracked core module, `native/build.rs`, selected Allium tool/locks, copied target application inputs, or the portable retrieval bridge is not represented. The report presently calls this `runtime_inputs` and claims source preservation. Capture actual observed candidate inputs or name the narrower observation honestly. Do not turn implementation bytes into frozen test-design inputs.

Scope improvement: the test pin inventory currently includes every historical runner under `tests`, although the new runner does not import them. Derive or explicitly list the selected test/helper/fixture inputs actually consumed. Retaining all historical sources in Git is enough; historical runners need not become a new current freeze chain.

The matrix is suitable as an intended coverage inventory. It is not yet a source-to-assertion reconciliation or an approved executable baseline. The old 205 identities are historical regression evidence; preserving them does not require preserving every old public command forever, and their passing result cannot substitute for exercising the rebuilt integrations.

This was source inspection. I have not executed this runner, fabricated an approval, or modified its code/tests.
