#!/usr/bin/env bash
set -Eeuo pipefail
harness=/target/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
selectors=(
  runtime::eval::indexed::full::tests::inferred_host_replace_executes_after_frontend_drop_on_both_routes
  runtime::eval::indexed::full::tests::inferred_host_nested_split_executes_after_frontend_drop_on_both_routes
  sema::check::infer_param::host_anchor_tests::inferred_host_facts_follow_late_parameter_constraints
  sema::check::infer_param::host_anchor_tests::inferred_host_anchors_preserve_ambiguity_arguments_effects_and_annotations
  runtime::eval::indexed::full::tests::user_schemes_execute_after_frontend_drop_on_both_routes
  sema::check::module_driver::tests::repeated_generic_calls_add_call_facts_without_increasing_final_checker_body_entries
  sema::check::module_driver::tests::recursive_inferred_parameters_share_provisional_types_in_both_orders
  sema::check::module_driver::tests::recursive_parameters_are_solved_without_caller_evidence
  frontend_stats::tests::frontend_stats_reports_final_checker_body_entries
  sema::constraints::tests::ground_record_resolution_preserves_depth_errors
  sema::constraints::tests::record_resolution_preserves_foreign_variable_errors
  sema::check::module_driver::tests::captured_mutable_bindings_are_not_generalized
)
for selector in "${selectors[@]}"; do
  "$harness" --exact "$selector" > "/scratch/logs/${selector##*::}-final.log" 2>&1
done
