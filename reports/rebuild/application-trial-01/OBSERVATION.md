# Attempt 1: execution environment limitation

The approved trial ran against native binary SHA-256
`ed42b11332639b70e691090d4083113ab536a9d1407aaed0441be53e3d11e0c5`.
The binary hash was identical at the beginning and end. The trial used the default
sandbox; it did not request the process access required by the host census.

The first Python currency invocation actually executed. It recorded two passing
cases (USD and Unicode), one failing case (empty currency), exit status 1, and
`cessation: unknown`. The next command, the JavaScript currency run, rejected
before execution with `invalid_core`: a previous command had uncertain cessation.
This fail-closed behavior is not a product conformance failure. A separate
`ps -p $$ -o pid=,ppid=,stat=,command=` probe in the same sandbox returned
`operation not permitted`.

`report.json` records status `failed`, 20 observed commands, 277,756 stdout/stderr
transport bytes and approximately 3,255 ms of script wall time. No later trial
checkpoint completed. Exact commands, output bodies, and the disposable workspace
archive are retained. These measurements describe this stopped script attempt;
they do not measure model tokens, human effort, or product outcomes.

The operator correction is to rerun the unchanged approved script in a fresh
output directory with process census access after the parent declares the next
binary stable. This attempt remains unchanged evidence. The parent subsequently
reported additional runtime corrections, so it must not be retried against a
moving binary or counted as an application success.
