# Attempt 5: stale requirement continuation delivered a real host goal

This attempt used the reviewed readiness amendment and unchanged binary
`e9b8fd6043b0553b945a5314bad81c7e2f3666db63ad64033aca00d552404116`.
The first host became ready after 15.659 seconds within the bounded setup wait.
Actual currency failure and correction, explicit decision, finding resolution,
owned-supervisor interruption, observed quiescence, recovery, and explicit session
resume all passed their retained assertions.

The next step exposed a semantic failure. Public `review-record` invocation 56
admitted `need.work` revision 2, fingerprint
`a156bd08da74c6e7bf7f5d81aad0480b3f42861c3dd2817f50137f4ac2a74241`,
whose predecessor is the requirement revision pinned by the work. The current
authority retained this successor. The existing work and its workspace still
referenced the original revision.

Public `work-resume` invocation 63 nevertheless returned exit 0 and a succeeded
third attempt. The retained `stale-continuation-captured.json` contains the actual
resume argv, session `fixture-session-0001`, and 1,457 bytes of delivered stdin.
The trial expected rejection before any third goal delivery and failed without
changing that assertion. `COUNTEREXAMPLE.json` links exact command receipts,
requirement revisions, and separately retained archive-extracted bytes.

No final adoption or task completion is claimed. The deterministic process host
does not measure live-agent ability, and locally asserted judgment identities are
not authenticated human approvals. Earlier failed attempts remain separate.
The readiness amendment changed only bounded orchestration patience; it did not
change this requirement-currentness expectation or any process assertion.
