# Prototype conformance

30 tests; 0 failures; 0 errors; 0 skipped.

This matrix maps the draft's requirements to executable behavioral checks. It is not a proof of exhaustive conformance.

| Requirement | Tests | Result |
| --- | --- | --- |
| ACT-01 | `test_action_postcondition_detects_wrong_return`, `test_action_precondition_prevents_execution` | PASS |
| ACT-02 | `test_action_precondition_prevents_execution` | PASS |
| BIND-01 | `test_bad_manifests_and_missing_artifacts`, `test_unbound_capability_deduplicates_work` | PASS |
| CLI-01 | `test_cli_exit_codes_and_input_immutability`, `test_malformed_saved_analysis_is_rejected` | PASS |
| CLI-02 | `test_cli_exit_codes_and_input_immutability`, `test_demo_is_reproducible_and_leaves_sources_unchanged` | PASS |
| EVID-01 | `test_no_examples_never_pass_vacuously` | PASS |
| EVID-02 | `test_cross_language_examples_and_injected_defect`, `test_evidence_roundtrip_including_unknown_subject`, `test_malformed_saved_analysis_is_rejected` | PASS |
| EVID-03 | `test_verifier_change_invalidates_evidence` | PASS |
| EXPR-01 | `test_assertion_precedence_and_short_circuit`, `test_expectations_do_not_treat_booleans_as_numbers`, `test_extreme_precision_and_cancellation` | PASS |
| GRAPH-01 | `test_shared_identity_and_source_occurrences` | PASS |
| HASH-01 | `test_alias_label_comments_and_relocation_stability` | PASS |
| HASH-02 | `test_contract_change_invalidates_only_dependents`, `test_recursive_entity_types_are_finite`, `test_scenario_change_invalidates_callers` | PASS |
| HASH-03 | `test_contract_change_invalidates_only_dependents` | PASS |
| HASH-04 | `test_code_change_invalidates_evidence` | PASS |
| ID-01 | `test_duplicate_identity_is_conflicting`, `test_shared_identity_and_source_occurrences` | PASS |
| LINK-01 | `test_explicit_alias_chain`, `test_import_alias_and_derived_cycles`, `test_shared_identity_and_source_occurrences` | PASS |
| LINK-02 | `test_unknown_call_remains_unresolved` | PASS |
| LINK-03 | `test_import_alias_and_derived_cycles` | PASS |
| NUM-01 | `test_cross_language_examples_and_injected_defect`, `test_extreme_precision_and_cancellation`, `test_protocol_rejects_raw_numbers_and_invalid_decimal_tags` | PASS |
| PARSE-01 | `test_malformed_source_and_unsupported_version` | PASS |
| PARSE-02 | `test_malformed_source_and_unsupported_version` | PASS |
| PARTIAL-01 | `test_scenario_error_is_local`, `test_unknown_call_remains_unresolved`, `test_unknown_type_and_field` | PASS |
| PLAN-01 | `test_no_examples_never_pass_vacuously`, `test_unknown_call_remains_unresolved` | PASS |
| PLAN-02 | `test_unbound_capability_deduplicates_work` | PASS |
| RUN-01 | `test_bad_manifests_and_missing_artifacts`, `test_protocol_rejects_raw_numbers_and_invalid_decimal_tags`, `test_timeout_and_invalid_response_are_failures` | PASS |
| VERIFY-01 | `test_action_postcondition_detects_wrong_return`, `test_cross_language_examples_and_injected_defect`, `test_invalid_inputs_are_blocked` | PASS |
| VERIFY-02 | `test_cross_language_examples_and_injected_defect`, `test_scenario_error_is_local`, `test_timeout_and_invalid_response_are_failures` | PASS |
