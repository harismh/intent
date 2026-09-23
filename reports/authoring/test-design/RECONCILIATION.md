# Authoring test reconciliation

The ten named `EverydayAuthoring` invariants map to thirteen public CLI integration
groups. Expected values derive from Allium and its sealed transport, never from
runtime implementation source. `reconciliation.json` retains the exact mapping and
limits. The broader experience proposal is not claimed as fully implemented.

| Source invariant | Actual CLI groups | Observation |
| --- | --- | --- |
| SourceAnchoredOnboarding | `ordinary_setup_discovers_allium_without_json_or_execution_and_reuses_configuration`, `ambiguous_sources_targets_and_unsafe_output_require_concrete_choices_without_effects`, `invalid_setup_has_no_publication_and_existing_authored_catalog_survives_setup` | Discovery, zero execution, exact idempotence, invalid setup nonpublication and authored catalog retention. |
| ReviewedAlternativeRelationship | `open_alternatives_are_source_anchored_and_invalid_choice_cannot_change_history`, `invalid_setup_has_no_publication_and_existing_authored_catalog_survives_setup` | Explicit retained source anchors and initial unresolved decision; preserves authored catalog meaning. |
| ExplicitScopedChoice | `open_alternatives_are_source_anchored_and_invalid_choice_cannot_change_history`, `changed_choice_explains_impacts_and_preserves_passing_observations_without_adoption`, `explicit_git_acceptance_preserves_prior_basis_until_second_candidate_is_ready` | Candidate membership, exact non-mutating rejection, idempotence and explicit choice distinct from adoption. |
| ProposedActualTestMapping | `review_exposes_real_source_assertions_helper_and_runner_before_independent_verdict`, `one_passing_native_case_cannot_fill_other_missing_mapped_cases` | Actual files/cases and proposed prose coverage distinct from zero machine-planned counts; missing cases cannot become proof. |
| InspectBeforeIndependentVerdict | `review_exposes_real_source_assertions_helper_and_runner_before_independent_verdict`, `changed_source_test_helper_runner_or_baseline_never_approves_unseen_inputs`, `adverse_review_never_becomes_positive_execution_support` | Exact inspected source/tests/helper/runner; required distinct identity/evidence; stale source/test/helper/runner/baseline/decision and adverse verdict gates. |
| CurrentExecutionWithoutAutomaticAdoption | `implementation_changes_preserve_design_review_but_require_new_observation`, `wrong_policy_fails_real_cases_and_green_process_without_cases_cannot_prove_coverage`, `one_passing_native_case_cannot_fill_other_missing_mapped_cases` | Actual configured native execution, implementation-only freshness, wrong-policy failures, empty output and one observed pass with four missing mappings. |
| MeaningfulSelectionImpact | `changed_choice_explains_impacts_and_preserves_passing_observations_without_adoption`, `explicit_git_acceptance_preserves_prior_basis_until_second_candidate_is_ready` | Known test/review/target impact without invented work; original passing observations and accepted revisions retain original scope. |
| RetainedGitAcceptance | `explicit_git_acceptance_preserves_prior_basis_until_second_candidate_is_ready` | Explicit committed candidate, missing-support rejection, actual independently reviewed evidence, checkout/index preservation and two-policy acceptance history. |
| ResumableMechanicalRecording | `ordinary_setup_discovers_allium_without_json_or_execution_and_reuses_configuration`, `explicit_source_move_preserves_justified_identity_and_ambiguous_move_never_guesses` | Controlled absent generated manifest reconstruction preserving canonical state; unambiguous source move and ambiguous identity nonpublication. |
| OrdinaryOutputAndDiagnosticAccess | `open_alternatives_are_source_anchored_and_invalid_choice_cannot_change_history`, `ambiguous_sources_targets_and_unsafe_output_require_concrete_choices_without_effects` | Readable source-first alternatives with concrete outcomes, diagnostic inspection, actionable unresolved state and protected output before effects. |

The two policy fixtures contain ten real unittest cases. Two half-cents produce
0.02 or 0.01, with a second discriminating example, order/duplicate/empty cases and
a bounded precision example. A declared helper verifies exact exponent -2. The
independent review retains both correct controls and wrong-policy swap failures.

Initial native CLI execution is **missing-interface**, not semantic red: the prior
completed runtime rejects `author` before reaching all thirteen test groups.
Relevant future failures must be examined again after the interface exists.

The deterministic recovery case deletes only the generated target manifest after
choice and before tests; a normal explicit setup retry must restore it without
changing canonical choices/history or fabricating support. This does not simulate
a real write tear, kill race or host recovery. Existing canonical concurrency and
continuation tests remain required; source alignment and the independent witness
must verify this wrapper still uses those authorities.

A separate live-agent trial is required to substantiate discoverability and zero
manual machinery edits. No universal monetary proof, reviewer authentication,
all-layout migration or new host-supervision claim follows from these finite tests.
