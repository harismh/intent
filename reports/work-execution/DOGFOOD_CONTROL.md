# Disposable actual-host trial stages

`dogfood_control.py` is a separately reviewed controller for the tiny help
requirement. Invoke it only after its supplemental review approves the exact
helper and procedural guidance. It does not modify the real source repository,
copy model credentials or configuration, author approvals, or synthesize native
Allium phase/witness records. The actual host retains its configured model and
runs through the frozen `work-launch` / `work-resume` contract with
`workspace-write`.

Create a fresh full authored-source snapshot with the independently reviewed
`create_snapshot.py`. Keep its actual receipt and this controller's evidence
outside the snapshot. Use the real compiled harness and the actual Codex path
already verified in `host-interface.json`. Each invocation is of this form:

```text
python3 /absolute/source/reports/work-execution/dogfood_control.py \
  --repository /absolute/disposable/snapshot \
  --control /absolute/external/trial-evidence \
  --binary /absolute/compiled/intent \
  --allium /absolute/pinned/allium \
  --host-executable /opt/homebrew/bin/codex STAGE
```

The actual host stages require `--allium` and its matching pinned installation
receipt. The helper explicitly sets `INTENT_ALLIUM` and `INTENT_NATIVE_BINARY`,
so the snapshot's missing ignored `.tools` directory does not alter resolution.
A desktop execution sandbox may require approval to
observe local processes with `ps`; that outer approval does not change the
child Codex sandbox. The helper only signals the supervisor `Popen` handle it
created in that live stage. Saved PIDs are observations, never signal authority.

1. `materialize --snapshot-manifest /absolute/actual-receipt.json` rechecks the
   clean checkout's full inventory, byte hashes, executable modes and HEAD,
   copies the frozen tiny template, and appends the exact reviewed procedural
   guidance to the disposable root's existing `AGENTS.md`. Existing content is
   retained. The resulting exact bytes are retained externally and included in
   the trial's review baseline and external build-stage metadata. The fixed
   build receipt keeps exactly its six documented fields.
2. `build` actually builds the selected source offline, preserves prior build
   outputs, and publishes its actual source/binary/toolchain receipt.
3. `prepare-review` requires the intended observed red help result, creates the
   requirement from that observation and canonical closure, and captures the
   actual review baseline. Give its returned baseline and exact source/test/
   mapping/build/guidance bytes to an independent reviewer.
4. `record-review --review-record /absolute/actual-review.json` consumes only the
   real independently authored review. `register-work` commits the reviewed
   disposable inputs and registers a work definition with both review and loop
   gates required. It does not create an approval itself.
5. `commands` reads current state and emits the next applicable exact stage
   argv. Regenerate after every mutation. `launch-and-interrupt` starts actual
   `work-launch`, observes the scoped source edit, readiness marker, raw
   `thread.started` session and owned Codex process tree, then sends SIGTERM to
   its own live supervisor. It requires exit 1, independent observed process
   termination, and the saved stopped/quiescent `supervisor_interrupted` state.
   Readiness means synchronization; behavior and convergence remain unproven.
6. `recover` uses fresh public revision/fence and checks the exact saved session.
   The next offered `build` runs in the quiescent managed workspace so the real
   resumed Allium loop can test the actual edited source's rebuilt binary.
   Only after that build is `resume` offered. It runs explicit `work-resume` with the saved
   predecessor, observes the actual child, and retains the continued session
   and quiescence evidence. The committed guidance says to skip the first
   invocation's wait when the readiness marker already exists.
7. Subsequent `commands` output selects the current managed workspace for
   `build`, `commit`, and `checkpoint`. Those stages reject active/uncertain
   work and wrong workspaces. They preserve all original source bytes except
   the scoped help implementation; template/tests/guidance remain fixed. The
   controller lock coordinates these stages, not unrelated direct CLI users.
8. The checkpoint result names the actual native witness path. Ask an
   independent witness to follow the pinned witness skill against frozen
   source/tests/ledger/trace. Native phase artifacts must come from the real
   Allium run; missing, incomplete or blocked records are failures to address,
   not records for this helper to manufacture. Then run `ingest`.
9. `propose` obtains actual Git proposal, verification and review observations.
   `adopt` is the explicit adoption action. `handoff` records the managed HEAD.
   Regenerate commands; `complete` is offered only when a newly observed real
   accepted decision matches the handoff, and the work CLI independently
   enforces its complete acceptance contract.

Every stage has a unique append-only evidence directory. Commands, raw output,
exit results, prior projected build files, failures and successful stage records
are retained. Retries create new directories. A failed interruption or missing
independent process evidence yields no successful stage record and therefore
cannot authorize continuation. Process snapshots have the documented `ps`
identity-resolution limit and are scoped observations, not universal proofs
about every possible unobserved process.

The supplemental `tests/run_help_discovery.py` records one durable help
regression after its own independent manifest approval. Run the unchanged main
189-case profile separately. Together their results can establish 190 distinct
test identities; neither runner claims the other ran. The actual model trace,
build, witness, adoption and completion evidence are separate from these
deterministic regression results.
