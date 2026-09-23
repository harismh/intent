# Attempt 3: retained launch rejection

The run used binary `f21d58a313adcbb2c62a2a99f97de0773dd31528fd9fe019aeb16c8733b44b98`
with process census access and the independently reviewed diagnostic recorder.
It completed both targets' currency counterexample and correction observations,
the explicit policy decision, and the finding's supported resolution.

The owned work-launch controller exited 1 without creating an attempt or delivering
a host goal. Invocation 41 retains its exact argv and result. Its structured
diagnostics explain two separate holds:

- The new `trial-currency-policy` decision changed the original design-review
  dependency set. The trial must capture and review that current baseline before
  beginning implementation work. A narrow setup amendment preserves the assertions
  and adds this required review operation.
- The resolved finding's correcting-commit dependency was treated as stale after
  a later commit retained its observation, review, and resolution records. The
  relevant application source and tests were unchanged. This was reported as a
  scoped-freshness defect to the implementation owner; the stopped trial is its
  independently reviewed public acceptance counterexample.

The eight-second readiness timeout was the script's visible failure. It does not
show that the launch took eight seconds to reject: background `wall_ms` is elapsed
time until output collection, and this recorder did not observe the precise
earlier exit time. The captured completed result rules out an uncompleted
controller at report time. No readiness budget was weakened, and no additional
signal was introduced to obtain these diagnostics.

All attempt receipts, command bodies and the disposable workspace archive remain
unchanged. Later attempts must use a fresh directory and the exact independently
reviewed runner version. No host interruption/resume or final acceptance success
is claimed for this attempt.
