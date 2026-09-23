# Observed operator work and limits

The successful sequence required explicit recording of the mismatch, an intent
decision, execution evidence, a scoped implementation review, finding resolution,
renewed design review, and exact work acceptance. A green test result alone did
not finish those steps. The final trial records six scripted interventions and
93 tool/Git invocations, including inspections and evidence capture; it does not
claim that a human needs 93 commands for normal use.

Two setup details caused concrete friction. Publishing the intent decision made
the prior design basis stale, requiring an explicit current review before work.
Attempt IDs are unique across the Git authority, so the final independent work
needed `delivery-first` after the earlier work consumed `first`. The retained
structured rejections explained both conditions. Narrow fixture corrections were
independently reviewed and their failed runs were preserved.

First-host readiness took 15.073 seconds in the successful run, including
preparation and host setup. The inherited eight-second small-fixture wait was
insufficient for an earlier attempt that still showed actual preparation progress.
The trial now records a bounded 60-second readiness budget and the observed wait;
process interruption, quiescence, session, and acceptance assertions were retained.
This single observation does not isolate the contribution of store size, Git
materialization, process inspection, or concurrent conformance runs.

The integrated trial also found two behavior defects that simpler passing suites
had not exposed: a retained correcting commit appeared stale after a later
records-only commit, and a successor requirement in the owning authority did not
block continuation in an older workspace. Their counterexamples and subsequent
passing controls remain available in attempts 03, 05, and 07.

The scripted host supplies deterministic protocol behavior and does not perform
the application correction. The script applies the exact maintained correction
after demonstrating the actual immutable old-source failure. This exercise tests
public recording, governance, process control, and acceptance together; it does
not measure autonomous agent problem solving or human productivity.
