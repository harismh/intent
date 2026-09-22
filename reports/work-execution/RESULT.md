# Git work execution and Codex reference host

Implemented the local work-execution slice in [intent-prototype](</Users/hareisu/Developer/intent-prototype>). Allium remains the behavioral authority. The [usage and wire-contract guide](</Users/hareisu/Developer/intent-prototype/WORK_EXECUTION.md>) covers immutable work definitions, Git compare-and-swap history, fenced attempts, isolated worktrees, holds/cancellation, conservative recovery, explicit saved-session continuation, and completion from an exact accepted decision.

Status: installed; **independent root witness PASS**, all 196 cases passed, weed clean, and no blocking or parked questions. [Witness record](</Users/hareisu/Developer/intent-prototype/.allium-loop/work-execution.witness.json>).

## Final artifact and validation

The installed binary is the exact controller-built artifact with SHA-256 `dfcaa8164e45923a6ff690ab4b8a7ddd2bf4db0827f4e2affe79286ab4f7addc`. It was copied without rebuilding. All 54 source/build inputs in the real checkout match its build receipt. Both installed entry points passed help checks and fresh read-only billing lowering from outside the repository with trial overrides removed. [Installation and preservation evidence](</Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/work-execution-2026-09-21/live-trial-control-v3/installation-v1/verification.json>)

All **196 distinct cases passed** on those same bytes: 146 preserved cases, 43 new work-execution cases, and seven supplemental cases. There were no failures, errors or skips. [Independent execution review](</Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/work-execution-2026-09-21/live-trial-control-v3/final-conformance-v1/review.json>)

| Profile | Cases | Runner |
| --- | ---: | --- |
| Main conformance and work execution | 189 | `tests/run_work_execution.py` |
| Help discovery | 1 | `tests/run_help_discovery.py` |
| Edge cases | 2 | `tests/run_work_execution_edges.py` |
| Terminal lifecycle | 1 | `tests/run_work_execution_lifecycle.py` |
| Descendant cessation | 1 | `tests/run_work_execution_descendants.py` |
| Malformed recovery identity | 1 | `tests/run_work_execution_recovery_shape.py` |
| Ambiguous supervisor identity | 1 | `tests/run_work_execution_owner_identity.py` |

The main propagation record reconciles 189 work-execution obligation rows to 43 work cases and explicit reviewed adaptations. Its count happens to equal the main runner's 189 test cases, which includes legacy cases. The supplements add three narrow help mappings and six refinements of existing work obligations. No global unique-obligation total is inferred from these counts. [Coverage accounting and limits](</Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/work-execution-2026-09-21/live-trial-control-v3/reviews/final-reconciliation-v1/reconciliation.json>)

## Actual Codex trial

A real Codex CLI 0.155.1 session edited the disposable checkout. The controller interrupted its owning supervisor, retained uncertainty while a child still existed, independently observed cessation, and recovered before explicitly resuming the exact saved session. The continuation completed, a genuine native witness passed, the candidate was explicitly adopted, and `work-complete` independently recorded the matching accepted outcome. [Completion review](</Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/work-execution-2026-09-21/live-trial-control-v3/reviews/work-completion-v1/close-review.json>)

- Candidate: `b17888eba311f3b4ecd1fa70e429148ba214c25f`.
- Accepted basis: `9a3ee9ea5218473362a27a675662645b927b7def`.
- Completed work revision: `c5a511b50d5eda69bfa6775335f7fa6e5aa23844`.
- Final attempt: `trial-resume-2`, fence `3`.
- Saved session: `01a0c211-3bcd-7d03-8585-a865ce6bf839`.

The live trial required reviewed interventions, all retained with their original failures:

- An earlier trial exposed inadequate descendant-process observations. The native behavior was corrected and covered by independently reviewed regressions before the final trial.
- The first continuation attempt stopped during the version probe, before goal delivery. A separately reviewed, bounded retry resumed the same session successfully.
- The model's loop ledger needed a schema and materialized-path projection. Original ledger bytes, unchanged trace, review and exact projection remain recorded.
- The procedural completion helper expected `basis_id` where the public registry view supplies `head`. An independently reviewed direct invocation of the documented native command completed the work. The frozen helper's failed stage remains recorded.

## Preservation and scope

The real repository's HEAD, refs and index were preserved, together with 15 original test/helper files, 541 historical reports and all nine frozen input sets. The old installed binary is backed up in the installation evidence directory.

Fresh billing-lowering outputs were identical and complete. They do not report the selected runtime root directly; that part of installation verification rests on inspection of the unchanged resolver. [Final ground-truth checks](</Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/work-execution-2026-09-21/live-trial-control-v3/reviews/root-witness-v1/ground-truth.json>).

The live trial ran on macOS. The reference profile targets local macOS/Linux POSIX execution, with trusted local Git access as authority. Remote scheduling, authenticated actors, distribution and release CI remain outside this implementation slice.

The loop ended at 196 passing cases, clean weed and zero open questions. Earlier failed trials and red observations remain in the retained history. The canonical final-verification trace records one tick; its prior coordinator tick and 25-event journal are archived without inventing retrospective phase entries. [Evidence index](</Users/hareisu/Developer/intent-prototype/reports/work-execution/final-evidence-v1.json>).

## Reproducing the conformance run

Run from the real checkout with a fresh output directory. These commands exercise deterministic fixture hosts; the retained live-Codex evidence is separate.

```sh
cd /Users/hareisu/Developer/intent-prototype
work_execution_reports=$(mktemp -d)
export INTENT_HOME="$PWD"
export INTENT_NATIVE_BINARY="$PWD/.tools/intent/bin/intent"
export INTENT_ALLIUM="$PWD/.tools/allium/bin/allium"
export PYTHONDONTWRITEBYTECODE=1

python3 -B tests/run_work_execution.py \
  --scope full --manifest reports/work-execution/test-coverage-v2.json \
  --binary "$INTENT_NATIVE_BINARY" --output "$work_execution_reports/main.json"

for work_execution_runner in \
  run_help_discovery run_work_execution_edges run_work_execution_lifecycle \
  run_work_execution_descendants run_work_execution_recovery_shape \
  run_work_execution_owner_identity
do
  python3 -B "tests/$work_execution_runner.py" \
    --binary "$INTENT_NATIVE_BINARY" \
    --output "$work_execution_reports/$work_execution_runner.json" || break
done
```
