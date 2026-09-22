## Disposable help-discovery trial procedure

This appended guidance is synchronization instrumentation for one observed trial.
It does not define behavioral success, choose Allium phases, attest convergence,
or authorize adoption. Follow the saved work request and its pinned Allium
entrypoint; Allium owns the semantic routing and native ledger/trace. The sole
behavior is the reviewed `specs/command-discovery.allium` ShowHelp guarantee and
its frozen `tests/check_help.py` target. The target's later rebuilt, committed
binary provides the behavior observation.

The ignored local `.tools` installations are not copied into this snapshot.
Use `python3 -m intent` for the harness; its inherited `INTENT_NATIVE_BINARY`
selects the controller's actual native executable. Invoke the executable named
by inherited `INTENT_ALLIUM` for the pinned Allium CLI. The controller retains
the selected tool hashes and matching Allium installation receipt before launch.
Do not install or select another toolchain to change the result.

Preserve the reviewed specification, tests, mappings, governance, build inventory,
and existing instructions. The only implementation file authorized for this trial
is `native/src/cli.rs`; add the four existing review command names to its help
output. Do not change command semantics or repair another issue. The native
Allium ledger/trace and phase evidence may be retained at their saved-request
paths. Do not invent phase results, approvals, test passes, or witness records.
The controller performs builds, source commits, checkpoints, and explicit Git
adoption after the host is quiescent.

After making the scoped source edit, and before continuing the loop, check for
`.intent-dogfood-ready.json` in this managed workspace. If it is absent, create it
with these contents using exclusive creation, then run the single bounded wait
`python3 -c 'import time; time.sleep(45)'`:

```json
{"schema":"intent-dogfood-ready/1","purpose":"synchronization-only","source":"native/src/cli.rs"}
```

The controller independently observes the changed source bytes, readiness marker,
and durable session, then deliberately sends SIGTERM to its owned work-launch
supervisor. A readiness marker means only that this synchronization point was
reached; it is not a passing test or convergence claim. If the bounded wait ends
without interruption, report that fact and yield. Do not repeat the wait during
this first invocation.

On an explicit continuation of the same saved session, the marker already exists:
skip its creation and the wait, then continue the pinned Allium loop. Preserve
honest phase evidence and yield before the final witness boundary so the
controller can rebuild and commit actual candidate inputs, checkpoint them, and
ask an independent witness to assess the frozen state. Do not create the final
witness or claim adoption yourself. If the scoped change cannot satisfy the
canonical behavior, report the actual blocker instead of weakening the target.
