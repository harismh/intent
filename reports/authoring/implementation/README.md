# Authoring adapter implementation evidence

The eight public `author` actions now pass all twenty-one independently reviewed authoring groups, including actual unittest and intent_json execution. The runtime is paused at [release-candidate-01.json](release-candidate-01.json) for independent final weed, a fresh live-agent trial and full regressions. The earlier [snapshot-01.json](snapshot-01.json) remains historical. This is a targeted implementation milestone, not release approval.

## Authority integration

`native/src/authoring.rs` is an ergonomic adapter over existing Allium, canonical core records, test-baseline review, native verification and Git adoption. It generates navigation/catalog/target support but does not establish another approval or evidence store. The canonical baseline supplies the actual test author, assertions, helpers and mappings displayed for review. A verdict is bound to the exact inspected payload and canonical review-head revision. It cannot silently capture changed inputs.

`native/src/core/target.rs` retains the actual existing native verifier execution, including argv, cwd, stdout, stderr, process observation, native cases and counts. A successful process with absent mapped cases remains an error with its actual counts. Currentness retains source, selected decision, target, invocation and implementation inputs. No observation is synthesized from status text.

`native/src/core/identity.rs` adds whole-file reconciliation through the official Allium frontend. Both module and declaration identities must retain independently supported meaning hashes, including current catalog relationships. The helper validates every prior record kind/scope/imported ownership before publication, preserves revision checks, retains before/after project bodies and uses the existing coupled project publication. A same-name declaration is not identity proof.

Existing configured native project/manifest parent directories remain the bases for their declarations. Public input flags remain workspace-relative. New target manifests are bounded to the workspace root as specified. Protected-output preflight includes actual configured sources/catalogs, native artifacts/executables, reviewed files and receipts, not only normal discovery inventory.

## Retained attempts

- `authoring-01.log`: eleven passed, two failed (source-move basis and prose-obligation counting).
- `authoring-02.log`: compile failure during the repair; no passing tests claimed.
- `authoring-03.log`: eleven passed, two failed (catalog relationship identity basis and cwd lexical alias assertion).
- `authoring-04.log`: all thirteen passed after runtime repairs and independent approval04 of the cwd assertion correction. Exact native fixture assertions remained frozen under approval03/04.
- `authoring-05.log`: seven boundary groups passed; the protocol group exposed a new-baseline review-state error after actual protocol positive/negative execution. The original thirteen-group suite did not run in this failed command.
- `authoring-06.log`: all eight boundary groups and all thirteen original groups passed unchanged under approval05.
- `cas-01.log`: two existing core atomicity/input-capture checks passed for the narrow validated-predecessor repair.
- `build-01.log` and `build-02.log`: compiler diagnostics and subsequent clean check.
- `release-build-01.log`: optimized release candidate built successfully; its help entry point also ran. Release behavior is pending parent validation.

The tested binary is `native/target/debug/intent`; the stable optimized candidate is `native/target/release/intent`. Both are pinned in the candidate receipt. The installed `.tools/intent/bin/intent` was not replaced. No commit was made.

## Remaining work

Independent final weed, fresh live usability observations and the full repository suite remain. The eight new boundary groups include exact intent_json case-ID transport with a fixed actual assertion registry, failed assertions, omitted results and wrong IDs. New baselines require their own independent review; older stale approvals grant no permission.

[Live trial01 diagnosis](live-trial-01-diagnostic/report.json) retains the failed run's actual two-pass/three-fail result and process census permission failure. The target/group is absent in a later permitted observation, but that cannot reconstruct unknown descendants. This release has no command-observation recovery producer, so the historical unknown-cessation fence remains. A distinct fresh trial must not be described as recovering trial01.

The absent-manifest retry fixture does not establish crash-race, torn-write or general multi-file transaction guarantees. The runtime adds no scheduler, behavioral DSL, formal prose proof or alternative adoption authority.
