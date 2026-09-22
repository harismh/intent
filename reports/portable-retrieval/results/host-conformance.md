# Prototype conformance

93 tests; 0 failures; 0 errors; 0 skipped.

This matrix maps the draft's requirements to executable behavioral checks. It is not a proof of exhaustive conformance.

| Requirement | Tests | Result |
| --- | --- | --- |
| ADOPT-01 | `test_complete_workflow_preserves_dirty_checkout_and_history`, `test_tests_do_not_adopt_alternatives` | PASS |
| ADOPT-02 | `test_changed_governing_intent_requires_policy_proposal`, `test_implementation_only_change_can_be_adopted`, `test_weakened_allium_contract_cannot_be_called_implementation_work` | PASS |
| ADOPT-03 | `test_failing_or_uncovered_selected_obligations_block_adoption`, `test_required_scope_cannot_be_shrunk` | PASS |
| ALLIUM-01 | `test_comments_preserve_semantic_hashes_and_unicode_spans`, `test_deferred_questions_and_nested_semantics_are_preserved`, `test_upstream_ast_roundtrip_and_provenance` | PASS |
| ALLIUM-02 | `test_import_cycle_terminates`, `test_imports_catalog_and_scoped_context`, `test_missing_and_external_imports_are_unresolved_frontiers`, `test_outside_root_import_is_not_read` | PASS |
| ALLIUM-03 | `test_explicit_ids_survive_rename_and_relocation`, `test_imports_catalog_and_scoped_context` | PASS |
| ALLIUM-04 | `test_behavior_change_invalidates_connected_closure`, `test_comments_preserve_semantic_hashes_and_unicode_spans` | PASS |
| ALLIUM-05 | `test_deferred_questions_and_nested_semantics_are_preserved`, `test_missing_and_external_imports_are_unresolved_frontiers`, `test_parse_error_retains_partial_graph_and_nonzero_exit` | PASS |
| ALLIUM-06 | `test_cli_roundtrip_and_protected_inputs`, `test_tool_and_mapping_mismatches_fail_explicitly` | PASS |
| ALLIUM-07 | `test_plan_does_not_verify_an_implementation` | PASS |
| ALLIUM-08 | `test_committed_snapshot_pins_sources_and_preserves_checkout` | PASS |
| CLI-01 | `test_cli_allium_only_roundtrip_and_output_protection`, `test_check_reports_failure_with_passing_tests_and_unresolved_catalog`, `test_warning_only_status_keeps_successful_check_exit`, `test_cli_compact_default_full_escape_and_output_protection` | PASS |
| CLI-02 | `test_git_cli_roundtrip_and_preflight_before_mutation` | PASS |
| CLI-03 | `test_public_commands_and_output_protection`, `test_cli_roundtrip_and_artifact_protection` | PASS |
| EVID-01 | `test_frontend_and_verifier_changes_stale_evidence`, `test_implementation_and_test_artifact_edits_stale_evidence` | PASS |
| EVID-02 | `test_wrong_subject_and_coverage_do_not_match`, `test_stale_evidence_remains_observable_without_current_support` | PASS |
| GIT-01 | `test_complete_workflow_preserves_dirty_checkout_and_history`, `test_git_archive_attributes_do_not_change_inputs`, `test_sha256_repositories_are_supported` | PASS |
| GIT-02 | `test_complete_workflow_preserves_dirty_checkout_and_history`, `test_concurrent_adoption_cannot_overwrite_accepted_ref`, `test_reinitialization_and_legacy_registry_configs_fail` | PASS |
| GIT-03 | `test_wrong_snapshot_and_configuration_are_rejected` | PASS |
| GRAPH-01 | `test_deterministic_inputs_and_provenance` | PASS |
| GRAPH-02 | `test_alternatives_remain_open_until_selection`, `test_deleted_accepted_goal_remains_decision_work`, `test_old_and_new_accepted_definitions_coexist` | PASS |
| GRAPH-03 | `test_graph_tampering_and_cross_subject_observation_are_rejected`, `test_stale_evidence_remains_observable_without_current_support` | PASS |
| LOOP-01 | `test_malformed_envelopes_fail_explicitly`, `test_runtime_pinned_and_upstream_schemas_enforced` | PASS |
| LOOP-02 | `test_cli_roundtrip_and_artifact_protection`, `test_preparation_uses_upstream_host_contract_and_scoped_context` | PASS |
| LOOP-03 | `test_input_edits_invalidate_witness_and_prior_receipt`, `test_native_mutation_and_cross_run_witness_are_rejected`, `test_receipt_preserves_native_records_and_reruns_tests`, `test_stale_receipt_does_not_observe_revised_definitions` | PASS |
| LOOP-04 | `test_generated_test_baselines_and_gaps_remain_visible`, `test_malformed_envelopes_fail_explicitly`, `test_receipt_preserves_native_records_and_reruns_tests`, `test_vacuous_or_contradictory_success_stays_blocked` | PASS |
| LOOP-05 | `test_loop_gate_requires_committed_scope_and_retains_adopted_receipt`, `test_narrow_and_dirty_workflows_cannot_adopt_broader_commits` | PASS |
| LOOP-06 | `test_check_reports_failure_with_passing_tests_and_unresolved_catalog`, `test_prepare_rejects_unresolved_canonical_source`, `test_prepare_rejects_unresolved_selected_catalog_without_running_tests`, `test_ready_slice_can_proceed_beside_unrelated_unresolved_meaning`, `test_checkpoint_allows_ready_scope_beside_unrelated_catalog_error`, `test_checkpoint_rechecks_scope_after_preparation`, `test_compact_readiness_blocks_source_questions_but_allows_unrelated_scope` | PASS |
| LOOP-07 | `test_cli_compact_default_full_escape_and_output_protection`, `test_compact_readiness_blocks_source_questions_but_allows_unrelated_scope`, `test_live_reads_detect_source_and_workspace_only_changes`, `test_loop_compact_handoff_and_live_retrieval` | PASS |
| ONLY-01 | `test_legacy_schemas_and_expression_expectations_are_rejected`, `test_reinitialization_and_legacy_registry_configs_fail` | PASS |
| QUERY-01 | `test_old_and_new_accepted_definitions_coexist`, `test_scoped_context_and_frontier`, `test_history_keeps_contexts_and_definition_revisions` | PASS |
| QUERY-02 | `test_scoped_context_and_frontier`, `test_delivery_and_semantic_frontiers_remain_distinct`, `test_live_reads_detect_source_and_workspace_only_changes`, `test_packet_tampering_and_stale_graphs_are_rejected` | PASS |
| QUERY-03 | `test_compact_packet_is_small_and_preserves_retrievable_scope`, `test_every_selected_node_including_receipts_roundtrips`, `test_history_keeps_contexts_and_definition_revisions`, `test_large_unicode_node_is_losslessly_chunked` | PASS |
| QUERY-04 | `test_cursor_and_budget_validation`, `test_delivery_and_semantic_frontiers_remain_distinct`, `test_initial_index_cursor_continues_without_skipping`, `test_large_unicode_node_is_losslessly_chunked`, `test_oversized_headers_entries_and_long_labels`, `test_packet_tampering_and_stale_graphs_are_rejected` | PASS |
| TEST-01 | `test_python_and_javascript_execute_reviewed_allium_tests` | PASS |
| TEST-02 | `test_known_target_defect_fails_only_its_implementation`, `test_python_and_javascript_execute_reviewed_allium_tests` | PASS |
| TEST-03 | `test_changed_allium_cannot_relabel_old_tests_as_current`, `test_comment_only_change_preserves_test_review_pins` | PASS |
| TEST-04 | `test_allium_plan_duplicate_ids_are_not_collapsed`, `test_no_tests_do_not_pass_vacuously`, `test_passing_test_with_missing_coverage_is_insufficient` | PASS |
| TEST-05 | `test_incomplete_duplicate_or_replayed_runner_output_is_blocked`, `test_legacy_schemas_and_expression_expectations_are_rejected`, `test_malformed_manifests_fail_early`, `test_mutating_test_artifacts_during_run_is_blocked`, `test_skipped_tests_are_blocked`, `test_unbound_and_missing_artifacts_block_tests` | PASS |
| TEST-06 | `test_invalid_binding_reports_target_id_and_kind`, `test_requirements_identify_eligible_subjects_without_dropping_actors` | PASS |
| WORK-01 | `test_discovery_is_read_only_and_advisory`, `test_public_commands_and_output_protection` | PASS |
| WORK-02 | `test_ambiguous_projects_need_selection`, `test_explicit_hidden_root_is_supported`, `test_explicit_roots_and_unincluded_specs`, `test_paths_do_not_escape_or_follow_symlinks` | PASS |
| WORK-03 | `test_navigation_and_decisions_do_not_change_semantics` | PASS |
| WORK-04 | `test_scaffold_is_honestly_incomplete_and_non_destructive` | PASS |
