# Attempt 4: readiness observation ended during preparation

This attempt used the reviewed current-design setup, process census access, and
binary `e9b8fd6043b0553b945a5314bad81c7e2f3666db63ad64033aca00d552404116`.
The binary remained unchanged. Currency counterexamples, actual corrections,
the explicit decision, supported finding resolution, and renewed current design
review completed. The trial still failed the inherited eight-second wait for
the first host to receive its goal.

The controller was still running when the report captured that failure. The
retained archive shows real preparation progress: the last prelaunch work
inspection ended at 03:36:17.270 UTC; the invocation manifest was written at
03:36:24.006; the host version marker at 03:36:24.266; and the version process's
after-exit and quiescence observations at 03:36:24.391 and 03:36:24.494. No goal
capture or ready marker is retained. `MILESTONES.json` records the exact archive
paths and hashes. These file timestamps do not measure precise internal durations,
and an archive created while the controller ran is not an atomic process snapshot.

The canonical store contained 69 regular files totaling 8,035,962 bytes. The parent
also reported concurrent conformance and preservation runs. Those facts motivate
reviewing a larger bounded orchestration wait, but do not establish the cause or
expected duration of preparation. No launch rejection or successful host delivery
is inferred from the eight-second cutoff.

The unchanged helper registers owned-child cleanup after temporary-directory
cleanup, so its LIFO cleanup stops the owned controller before deleting the
disposable authority. A later read-only process inspection found none of the
recorded controller, version, or probe PIDs present. That later inspection is not
an earlier completion observation. No extra signals were sent by the diagnosis.

The report, invocation receipts, bodies, failure text, and archive remain unchanged.
No host interruption/resume or final adoption success is claimed for this attempt.
