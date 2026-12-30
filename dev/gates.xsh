##! Changed-path verification plans and the complete integration gate.
use cargo_steps
use codegen
use context
use docker
use docs as documentation
use gate_execution
use gate_lane
use gate_source
use stage as stages
use stage_contract as contract
use test_workflows as tests

## Gate families owned by the repository's testing contract.
export enum Area { Compile, Syntax, Grammar, Checker, Lowering, Runtime, RouteWitness, Sugar, Tooling, Api, Stdlib, Memory, Docs, Examples, Formal, Automation, Core, Showcase, Soundness, Interactive }

## A path that has no known verification owner.
export error GateError = UnmappedPath(path: Str)

## Selected gate families and exact changed native test modules.
export type Selection = {areas: List[Area], native_files: List[Str]}

## Automatic tiers exclude full verification authority.
export enum Tier { Edit, Change, Scenario }

## Runtime limits use seconds; manual cases retain their existing owner lifecycle.
export enum CaseLimit { RuntimeSeconds(Int), ManualOwner }

## Products provided by one retained manual preparation command.
export type ManualProducts = {products: List[tests.Product], command: contract.CommandSpec}

## Commands and aliases cannot grant a manual full request.
export enum CaseExecution {
  RunCommand(contract.CommandSpec), DocumentationCheck, Alias, ManualFull,
  ManualPreparation(ManualProducts),
  ManualCommand(contract.CommandSpec), ManualNative, ManualDocumentation,
}

## A declared case owns its command, prerequisites, products and bounded scope.
export type CatalogCase = {
  id: Str,
  tier: Tier,
  limit: CaseLimit,
  products: List[tests.Product],
  prerequisite_ids: List[Str],
  reasons: List[Str],
  execution: CaseExecution,
}

## A focused plan describes selected cases and unresolved scope.
export type CatalogPlan = {
  tier: Tier,
  cases: List[CatalogCase],
  products: List[tests.Product],
  unresolved: List[Str],
  available_scenarios: List[Str],
}

enum OutputMode { Execute, InspectText, InspectJson, InspectStatus }

enum RequestAuthority { FocusedAuthority, FullAuthority }

enum GateRequest { Focused(Tier, List[Str], List[Str], OutputMode, Str?), Full }

## Invalid requests and dependency closures fail before process execution.
export error PlanError = Invalid(detail: Str)

## Compilation and leaf execution remain distinct process boundaries.
export enum CaseAction { Prepare, ExecuteLeaf }

## Focused execution retains raw child status and structured failure causes.
export error ExecutionError = Failed(case_id: Str, raw_status: Int) | TimedOut(case_id: Str, cause: ProcessError) | Cancelled(case_id: Str, raw_status: Int) | ProcessFailed(case_id: Str, cause: ProcessError) | BudgetExpired(case_id: Str) | Incomplete(case_id: Str, raw_status: Int) | DiscoveryUnavailable(case_id: Str, detail: Str) | ResultsUnavailable(case_id: Str, detail: Str) | ProductChanged(case_id: Str, product: Str) | ProductUnavailable(product: Str, detail: Str) | SourceChanged(case_id: Str) | SourceUnavailable(detail: Str)

const cargo_caller_native_files = [
  "dev/tests/test-cargo-steps.xsh",
  "dev/tests/test-lifecycle.xsh",
  "dev/tests/test-gates.xsh",
  "dev/tests/test-native-workflows.xsh",
]

const lsmem_edit_test_ids = [
  "core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_upstream_s390_zvm_6g",
  "core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_version_identity",
  "core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_help_matches_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_sparse_memory_attributes_and_output_modes",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_columns_environment_and_explicit_output_precedence",
  "core/tests/test-lsmem.xsh::test_lsmem_non_utf8_environment_columns",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_column_list_grammar",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_all_columns_hidden",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_short_option_aliases",
  "core/tests/test-lsmem.xsh::test_lsmem_separate_values_after_clusters_and_prefixes",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_non_utf8_sysroot_arguments_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_sysroot_with_absolute_sys_symlink",
  "core/tests/test-lsmem.xsh::test_lsmem_sysroot_memory_symlink_escaping_the_root",
  "core/tests/test-lsmem.xsh::test_lsmem_sysroot_sys_symlink_keeps_firmware_configuration",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_configured_memory_and_memmap_summary",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_malformed_block_attributes",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_numeric_and_state_parsing_matches_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_attribute_bytes_after_value",
  "core/tests/test-lsmem.xsh::test_lsmem_wrapped_attribute_integers",
  "core/tests/test-lsmem.xsh::test_lsmem_block_size_bare_prefix",
  "core/tests/test-lsmem.xsh::test_lsmem_empty_block_size_diagnostics",
  "core/tests/test-lsmem.xsh::test_lsmem_zones_read_limit",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_zone_tokenization_and_invalid_bytes_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_permission_error_precedence",
  "core/tests/test-lsmem.xsh::test_lsmem_firmware_permission_errors",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_dangling_and_cyclic_attribute_symlinks_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_required_block_size_wrong_types_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_firmware_inventory_can_differ_from_sysfs_blocks",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_firmware_integer_parsing_matches_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_unsigned_block_indexes",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_leading_zero_block_ids_follow_reference_order",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_missing_block_size_is_an_error",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_nonnumeric_memory_entries_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_nonnumeric_memory_entry_does_not_hide_numeric_block",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_missing_sysfs_tree_does_not_use_host_memory",
  "core/tests/test-lsmem.xsh::test_lsmem_rooted_option_errors_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_missing_or_nondirectory_sysroot_matches_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_sysroot_error_precedes_unknown_column",
  "core/tests/test-lsmem.xsh::test_lsmem_abbreviated_options_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_option_diagnostics_and_empty_columns_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_long_option_diagnostics_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_validation_precedes_help_in_argument_order",
  "core/tests/test-lsmem.xsh::test_lsmem_column_list_errors_and_limits_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_empty_sysroot_matches_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_non_utf8_option_values_match_reference",
  "core/tests/test-lsmem.xsh::test_lsmem_non_utf8_long_option_diagnostics",
  "core/tests/test-lsmem.xsh::test_lsmem_help_in_short_option_cluster",
  "core/tests/test-lsmem.xsh::test_lsmem_noheadings_size_width",
  "core/tests/test-lsmem.xsh::test_lsmem_ascii_column_case",
  "core/tests/test-lsmem.xsh::test_lsmem_smartcols_json_environment",
  "core/tests/test-lsmem.xsh::test_lsmem_human_size_rounding",
  "core/tests/test-lsmem.xsh::test_lsmem_unreadable_optional_inventory_links",
  "core/tests/test-lsmem.xsh::test_lsmem_multibyte_short_option",
  "core/tests/test-lsmem.xsh::test_lsmem_unset_locale_is_utf8",
  "core/tests/test-lsmem.xsh::test_lsmem_option_order_and_musl_diagnostics",
  "core/tests/test-lsmem.xsh::test_lsmem_zero_terminal_columns",
]

const lsmem_heavy_test_ids = ["core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_upstream_x86_64_16g"]

const lsmem_consumer_test_ids = [
  "core/tests/test-util-linux-contexts.xsh::test_util_linux_context_terminal_rooted_memory",
  "core/tests/test-util-linux-io-boundaries.xsh::test_util_linux_lsmem_preserves_raw_sysroot_argv",
]

const cat_byte_stream_test_ids = [
  "core/tests/test-cat.xsh::test_cat_file_and_stdin",
  "core/tests/test-cat.xsh::test_cat_preserves_non_utf8_bytes_across_chunks",
  "core/tests/test-cat.xsh::test_cat_reports_each_failure_and_exits_one",
  "core/tests/test-cat.xsh::test_cat_accepts_non_utf8_file_path_arguments",
]

const cat_external_consumer_test_ids = [
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_b_ac843bd8",
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_e_6276c7a9",
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_n_17793a2a",
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_prints_a_file_70aae576",
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_prints_a_file_and_standard_input_ee00c67d",
  "core/tests/test-bb-cat.xsh::test_bb_cat_cat_v_03d8e57e",
  "core/tests/test-gnu-cat.xsh::test_gnu_cat_cat_E_log",
  "core/tests/test-gnu-cat.xsh::test_gnu_cat_cat_buf_log",
  "core/tests/test-gnu-cat.xsh::test_gnu_cat_cat_proc_log",
  "core/tests/test-gnu-cat.xsh::test_gnu_cat_cat_self_log",
  "core/tests/test-gnu-cat.xsh::test_gnu_cat_splice_log",
  "core/tests/test-gnu-cksum.xsh::test_gnu_cksum_md5sum_parallel_log",
  "core/tests/test-gnu-cp.xsh::test_gnu_cp_cp_HL_log",
  "core/tests/test-gnu-cp.xsh::test_gnu_cp_sparse_to_pipe_log",
  "core/tests/test-gnu-wc.xsh::test_gnu_wc_wc_parallel_log",
  "core/tests/test-gnu-misc.xsh::test_gnu_misc_invalid_opt_log",
  "core/tests/test-uu-cat.xsh::test_uu_cat_appending_same_input_output",
  "core/tests/test-uu-cat.xsh::test_uu_cat_cat_non_utf8_paths",
  "core/tests/test-uu-cat.xsh::test_uu_cat_directory",
  "core/tests/test-uu-cat.xsh::test_uu_cat_directory_and_file",
  "core/tests/test-uu-cat.xsh::test_uu_cat_domain_socket",
  "core/tests/test-uu-cat.xsh::test_uu_cat_error_loop",
  "core/tests/test-uu-cat.xsh::test_uu_cat_exit_code_is_one_regardless_of_error_count",
  "core/tests/test-uu-cat.xsh::test_uu_cat_fifo_symlink",
  "core/tests/test-uu-cat.xsh::test_uu_cat_no_options",
  "core/tests/test-uu-cat.xsh::test_uu_cat_no_options_big_input",
  "core/tests/test-uu-cat.xsh::test_uu_cat_non_blank_overrides_number",
  "core/tests/test-uu-cat.xsh::test_uu_cat_non_blank_overrides_number_even_when_present",
  "core/tests/test-uu-cat.xsh::test_uu_cat_numbered_lines_no_trailing_newline",
  "core/tests/test-uu-cat.xsh::test_uu_cat_numbered_lines_with_crlf",
  "core/tests/test-uu-cat.xsh::test_uu_cat_output_multi_files_print_all_chars",
  "core/tests/test-uu-cat.xsh::test_uu_cat_output_multi_files_print_all_chars_repeated",
  "core/tests/test-uu-cat.xsh::test_uu_cat_output_simple",
  "core/tests/test-uu-cat.xsh::test_uu_cat_piped_to_dev_full",
  "core/tests/test-uu-cat.xsh::test_uu_cat_piped_to_dev_null",
  "core/tests/test-uu-cat.xsh::test_uu_cat_piped_to_regular_file",
  "core/tests/test-uu-cat.xsh::test_uu_cat_show_ends_crlf",
  "core/tests/test-uu-cat.xsh::test_uu_cat_squeeze_all_files",
  "core/tests/test-uu-cat.xsh::test_uu_cat_squeeze_all_files_repeated",
  "core/tests/test-uu-cat.xsh::test_uu_cat_squeeze_blank_before_numbering",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_nonprinting_and_endofline",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_nonprinting_and_endofline_repeated",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_nonprinting_and_tabs",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_nonprinting_and_tabs_repeated",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_number_non_blank",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_show_all",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_show_ends",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_show_nonprinting",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_show_tabs",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_squeeze_blank",
  "core/tests/test-uu-cat.xsh::test_uu_cat_stdin_tabs_no_newline",
  "core/tests/test-uu-cat.xsh::test_uu_cat_three_directories_and_file_and_stdin",
  "core/tests/test-uu-cat.xsh::test_uu_cat_u_ignored",
  "core/tests/test-uu-cat.xsh::test_uu_cat_version_help_dev_full",
  "core/tests/test-uu-cat.xsh::test_uu_cat_write_fast_fallthrough_uses_flush",
  "core/tests/test-uu-cat.xsh::test_uu_cat_write_fast_read_error",
  "core/tests/test-uu-cat.xsh::test_uu_cat_write_to_self",
  "core/tests/test-uu-cat.xsh::test_uu_cat_write_to_self_empty",
  "core/tests/test-uu-numfmt-1.xsh::test_uu_numfmt_diagnostics_plain_message_when_stderr_is_a_pipe",
  "core/tests/test-uu-numfmt-1.xsh::test_uu_numfmt_field_diagnostics_plain_message_when_stderr_is_a_pipe",
  "core/tests/test-uu-stat.xsh::test_uu_stat_diagnostics_plain_message_when_stderr_is_a_pipe",
  "core/tests/test-uu-support.xsh::test_uu_support_command_preserves_parallel_input_and_append_output",
  "core/tests/test-uu-support.xsh::test_uu_support_non_utf8_argv",
  "core/tests/test-uu-support.xsh::test_uu_support_path_stdin_redirected_streams",
  "core/tests/test-uu-support.xsh::test_uu_support_redirected_stdout",
  "core/tests/test-uu-support.xsh::test_uu_support_same_input_append_output",
]

const uniq_record_test_ids = [
  "core/tests/test-uniq.xsh::test_uniq_merges_adjacent_lines_and_counts",
  "core/tests/test-uniq.xsh::test_uniq_count_spans_stdin_chunks",
  "core/tests/test-uniq.xsh::test_uniq_skips_fields_chars_and_limits_width",
  "core/tests/test-uniq.xsh::test_uniq_zero_terminated",
]

const find_traversal_test_ids = [
  "core/tests/test-find.xsh::test_find_boolean_expression_prune_and_print0",
  "core/tests/test-find.xsh::test_find_parentheses_negation_depth_and_predicates",
  "core/tests/test-find.xsh::test_find_metadata_survives_delete_for_later_actions",
  "core/tests/test-find.xsh::test_find_accepts_non_utf8_operands",
]

const sort_ordering_test_ids = [
  "core/tests/test-sort.xsh::test_sort_unique_reverse",
  "core/tests/test-sort.xsh::test_sort_numeric_preserves_decimal_precision_and_uniqueness",
  "core/tests/test-sort.xsh::test_sort_separator_null_and_invalid_character_counts",
  "core/tests/test-sort.xsh::test_sort_buffer_size_spills_sorted_runs",
]

const xargs_process_test_ids = [
  "core/tests/test-xargs.xsh::test_xargs_quotes_and_nul_preserve_argument_boundaries",
  "core/tests/test-xargs.xsh::test_xargs_batch_replacement_empty_and_status",
  "core/tests/test-xargs.xsh::test_xargs_parallel_and_fatal_child_status",
  "core/tests/test-xargs.xsh::test_xargs_argfile_preserves_child_standard_input",
  "core/tests/test-xargs.xsh::test_xargs_token_spans_reader_chunk_boundary",
]

const awk_record_test_ids = [
  "core/tests/test-awk.xsh::test_awk_fields_begin_end_and_precedence",
  "core/tests/test-awk.xsh::test_awk_arrays_functions_and_loops",
  "core/tests/test-awk.xsh::test_awk_record_and_field_mutation",
  "core/tests/test-awk.xsh::test_awk_gawk_regex_record_separators_and_rt",
]

const json_structured_test_ids = [
  "tests/xsh/stdlib/json.xsh::test_json_codec_rejects_duplicates_and_preserves_numeric_boundaries",
  "tests/xsh/stdlib/json.xsh::test_json_get_overloads_and_encoded_lines",
  "tests/xsh/stdlib/json.xsh::test_json_set_updates_the_named_position",
  "tests/xsh/stdlib/json.xsh::test_json_remove_drops_the_named_position",
]

const effect_inference_test_ids = [
  "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_preserves_promised_bounds_and_independent_types",
  "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_reports_a_missing_capability",
  "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_keeps_unknown_dynamic_effects_rejected",
  "tests/xsh/full-inference-stream-effects.xsh::test_full_inference_inferred_stream_effect_alias_rejects_empty_bound",
]

const local_inference_test_ids = [
  "tests/xsh/local-inference.xsh::nullable_local_has_one_fixed_optional_type",
  "tests/xsh/local-inference.xsh::empty_list_collects_loop_contributions_before_earlier_reads",
  "tests/xsh/local-inference.xsh::nullable_local_rejects_incompatible_branch_contributions",
]

const imported_inference_test_ids = [
  "tests/xsh/full-inference-callables.xsh::test_full_inference_imported_generic_alias_instantiates_int_str_bool",
  "tests/xsh/full-inference-callables.xsh::test_full_inference_imported_alias_flows_through_proc_result_and_producer",
  "tests/xsh/full-inference-callables.xsh::test_full_inference_private_module_callables_remain_inaccessible",
]

const ratchet_native_files = [
  "dev/tests/test-source-metrics.xsh",
  "dev/tests/test-ratchets.xsh",
]

# Only the repository contract checks in `dev/checks` read the origin data in
# `core/tests/origins`, so those files select the checks' tests, not core/tests.
const repository_contract_native_files = [
  "dev/tests/test-repository-contracts.xsh",
  "dev/tests/test-repository-checks.xsh",
]

const formal_inventory_case_id = "check-formal-inventory"

## Rust declarations tracked by the formal inventory checker.
export const formal_inventory_rust_paths = [
  "crates/xsh-registry/src/managed_resource.rs",
  "crates/xsh-registry/src/runtime_op.rs",
  "crates/xsh-registry/src/stream_parameters.rs",
  "crates/xsh-registry/src/types.rs",
  "src/runtime/eval.rs",
  "src/runtime/eval/indexed.rs",
  "src/runtime/eval/indexed/full.rs",
  "src/runtime/eval/indexed/full/schema.rs",
  "src/runtime/eval/indexed/semantic.rs",
  "src/runtime/value.rs",
  "src/sema/constants.rs",
  "src/sema/types.rs",
  "src/sema/validated.rs",
  "src/source.rs",
  "src/syntax/arena.rs",
  "src/syntax/grammar.rs",
  "src/syntax/node.rs",
]

const manual_raw_full_tests = [
  "formal_bridge::raw_full::image_round_trip::awk_program_image_write",
  "formal_bridge::raw_full::image_round_trip::awk_program_image_checked_start",
  "formal_bridge::raw_full::image_round_trip::awk_program_image_cached_",
  "formal_bridge::raw_full::image_round_trip::write_lean_raw_ir_modules",
  "formal_bridge::raw_full::image_round_trip::write_forged_image_verdicts",
]
const manual_eval_tests = [
  @manual_raw_full_tests,
  "runtime::eval::indexed::full::consumer_defect_tests::a_plain_slot_fact_never_describes_a_handle",
]
const manual_syntax_writers = [
  "syntax::spec_trees::write_spec_trees",
  "syntax::grammar::lean::tests::write_lean_token_module",
  "syntax::grammar::lean::tests::write_lean_lexer_corpus",
  "syntax::grammar::lean::tests::write_lean_diagnostic_corpus",
  "syntax::grammar::lean::names_and_paths::write_names_and_paths_corpus",
]
const manual_runtime_codes_writer = "trace::lean::tests::write_lean_runtime_codes"
const lint_format_corpus_filter = "lint_format_invariance::"
const laputa_case_id = "laputa/pm.make/plan"
const laputa_kbuild_case_id = "laputa/kbuild/discovery"
const laputa_kbuild_graph_case_id = "laputa/kbuild/graph-cache"
const laputa_kbuild_make_case_id = "laputa/kbuild/make-semantics"
const laputa_reuse_case_id = "laputa/pm.execute/reuse-count"
const laputa_root_case_id = "laputa/pm.root/compose"
const laputa_inventory_case_id = "laputa/pm.plan/inventory"
const laputa_world_case_id = "laputa/world/host-plan"
const root_native_case_id = "lane/root-native"
const namespace_native_case_id = "lane/namespace-native"
const cgroup_native_case_id = "lane/cgroup-native"
const cat_byte_stream_case_id = "core/cat/byte-stream"
const cat_full_module_case_id = "core/cat/full-module"
const cat_external_consumers_case_id = "core/cat/external-consumers"
const analysis_cases = [
  {stem: "abstraction", id: "verification/abstraction", seconds: 30, reason: "abstraction measurement contract"},
  {stem: "census", id: "verification/census", seconds: 30, reason: "source census contract"},
  {stem: "check", id: "verification/performance-check", seconds: 90, reason: "check analysis contract"},
  {stem: "fingerprint", id: "verification/fingerprint", seconds: 90, reason: "fingerprint analysis contract"},
  {stem: "m1", id: "verification/m1", seconds: 90, reason: "m1 analysis contract"},
  {stem: "matrix", id: "verification/matrix", seconds: 30, reason: "workload and oracle matrix contract"},
  {stem: "rank", id: "verification/rank", seconds: 90, reason: "rank analysis contract"},
  {stem: "resources", id: "verification/resource-diagnostics", seconds: 90, reason: "resources analysis contract"},
  {stem: "results", id: "verification/results", seconds: 90, reason: "results analysis contract"},
  {stem: "stats_shape", id: "verification/stats-shape", seconds: 30, reason: "stats shape measurement contract"},
]

const benchmark_cases = [
  {id: "verification/benchmark-driver", file: "dev/tests/test-bench.xsh",
    sources: ["dev/bench.xsh", "dev/performance/bench.xsh", "dev/performance/qualified_bench.xsh", "dev/performance/bench.py",
      "dev/performance/qualified_bench.py", "dev/performance/harness_tests.py", "dev/performance/test_bench.py", "dev/performance/test_qualified_bench.py"]},
  {id: "verification/measurement", file: "dev/tests/test-performance-measure.xsh",
    sources: ["dev/performance/measure.xsh"]},
  {id: "verification/owned-containers", file: "dev/tests/test-performance-owned-containers.xsh",
    sources: ["dev/performance/owned_containers.xsh"]},
  {id: "verification/owned-case", file: "dev/tests/test-performance-owned-case.xsh",
    sources: ["dev/performance/owned_case.xsh", "dev/performance/owned_containers.xsh"]},
  {id: "verification/profile-bench", file: "dev/tests/test-performance-profile-bench.xsh",
    sources: ["dev/performance/profile_bench.xsh", "dev/performance/measure.xsh"]},
  {id: "verification/workloads", file: "dev/tests/test-performance-workloads.xsh",
    sources: ["dev/performance/workloads.xsh", "dev/performance/consolidation_fixtures.xsh"]},
  {id: "verification/focused-adapter", file: "dev/tests/test-performance-focused.xsh",
    sources: ["dev/performance/focused.xsh", "dev/performance/focused_case.xsh", "dev/performance/focused_driver.xsh",
      "dev/performance/focused_diagnostics.xsh"]},
  {id: "verification/consolidation-fixtures", file: "dev/tests/test-consolidation-fixtures.xsh",
    sources: ["dev/performance/consolidation_fixtures.xsh", "dev/performance/consolidation-fixtures.xsh"]},
  {id: "verification/consolidation-harness", file: "dev/tests/test-consolidation-harness.xsh",
    sources: ["dev/performance/consolidation_harness.xsh", "dev/performance/consolidation-run.xsh", "dev/performance/consolidation_fixtures.xsh",
      "dev/performance/cli_options.xsh", "bench/consolidation/fetch.xsh", "bench/consolidation/sources.lock.json", "bench/consolidation/versions.lock.json",
      "bench/consolidation/Dockerfile", "bench/consolidation/README.md"]},
  {id: "verification/consolidation-prepare", file: "dev/tests/test-consolidation-prepare.xsh",
    sources: ["dev/performance/consolidation_prepare.xsh", "dev/performance/consolidation-prepare.xsh", "dev/performance/cli_options.xsh"]},
  {id: "verification/stdlib-port", file: "dev/tests/test-stdlib-port.xsh",
    sources: ["dev/performance/stdlib_port.xsh", "dev/performance/stdlib_parity.xsh", "dev/performance/stdlib_run.xsh",
      "dev/performance/stdlib-port-run.xsh", "dev/performance/stdlib-port-parity.xsh", "dev/performance/cli_options.xsh",
      "bench/stdlib-port/linux-runner.xsh", "bench/stdlib-port/README.md"]},
  {id: "verification/core-bench", file: "dev/tests/test-performance-core-bench.xsh",
    sources: ["dev/performance/core_bench.xsh", "dev/performance/cli/core_bench.xsh", "dev/performance/core_trace.xsh",
      "dev/performance/core_trace_run.xsh"]},
  {id: "verification/erase-sites", file: "dev/tests/test-performance-corpus-erase-sites.xsh",
    sources: ["dev/performance/corpus/erase_sites.xsh", "dev/performance/corpus/pycompat.xsh"]},
  {id: "verification/corpus-spans", file: "dev/tests/test-performance-corpus-spans.xsh",
    sources: ["dev/performance/corpus/apply_spans.xsh", "dev/performance/corpus/append_probes.xsh", "dev/performance/corpus/pycompat.xsh"]},
  {id: "verification/corpus-tools", file: "dev/tests/test-performance-corpus-tools.xsh",
    sources: ["dev/performance/corpus/compare_tree.xsh", "dev/performance/corpus/typing/cohort.xsh", "dev/performance/corpus/typing/cohort_sites.xsh",
      "dev/performance/corpus/typing/validate.xsh", "dev/performance/corpus/typing/view_digest.xsh",
      "dev/performance/corpus/typing/apply_witness_fixture.xsh"]},
  {id: "verification/cli-options", file: "dev/tests/test-performance-cli-options.xsh",
    sources: ["dev/performance/cli_options.xsh"]},
]

const tokei_corpus_case_id = "verification/tokei-corpus"
const tokei_adapter_case_id = "verification/tokei-scenario"
const laputa_adapter_case_id = "verification/laputa-adapter"
const focused_json_case_id = "performance/json-n/correctness"
const frontend_scenario_case_id = "performance/frontend-edit/correctness"

const core_standalone_trace_cases = [
  {id: "performance/core-wc-small/trace", name: "core-wc-small"},
  {id: "performance/core-wc-medium/trace", name: "core-wc-medium"},
  {id: "performance/core-sort-small/trace", name: "core-sort-small"},
  {id: "performance/core-awk-small/trace", name: "core-awk-small"},
  {id: "performance/core-traversal-small/trace", name: "core-traversal-small"},
  {id: "performance/core-traversal-medium/trace", name: "core-traversal-medium"},
  {id: "performance/core-traversal-large/trace", name: "core-traversal-large"},
  {id: "performance/core-spawn-small/trace", name: "core-spawn-small"},
  {id: "performance/core-spawn-medium/trace", name: "core-spawn-medium"},
  {id: "performance/core-spawn-large/trace", name: "core-spawn-large"},
  {id: "performance/core-json-small/trace", name: "core-json-small"},
]

const core_pipeline_cases = [
  {id: "performance/core-pipeline-small/correctness", shape: "small"},
  {id: "performance/core-pipeline-medium/correctness", shape: "medium"},
  {id: "performance/core-pipeline-large/correctness", shape: "large"},
]

const focused_core_workloads = [
  {id: "performance/core-json-small/correctness", name: "core-json-small"},
  {id: "performance/core-json-medium/correctness", name: "core-json-medium"},
  {id: "performance/core-json-large/correctness", name: "core-json-large"},
  {id: "performance/core-wc-small/correctness", name: "core-wc-small"},
  {id: "performance/core-wc-medium/correctness", name: "core-wc-medium"},
  {id: "performance/core-wc-large/correctness", name: "core-wc-large"},
  {id: "performance/core-sort-small/correctness", name: "core-sort-small"},
  {id: "performance/core-sort-medium/correctness", name: "core-sort-medium"},
  {id: "performance/core-sort-large/correctness", name: "core-sort-large"},
  {id: "performance/core-traversal-small/correctness", name: "core-traversal-small"},
  {id: "performance/core-traversal-medium/correctness", name: "core-traversal-medium"},
  {id: "performance/core-traversal-large/correctness", name: "core-traversal-large"},
  {id: "performance/core-awk-small/correctness", name: "core-awk-small"},
  {id: "performance/core-awk-medium/correctness", name: "core-awk-medium"},
  {id: "performance/core-awk-large/correctness", name: "core-awk-large"},
]

const tokei_scenario_case_id = "showcase/tokei/uutils-rust-correctness"
const constraint_solver_case_id = "compiler/constraint-solver/correctness"
const soundness_scenario_id = "test-soundness"
const core_suite_scenario_id = "native-core/tests"
const cargo_valued_options = ["--target", "--target-dir", "--profile", "-p", "--package", "--test", "--bin", "--features"]
const full_evidence_id = "full"

## Only the sole literal --full requests comprehensive verification.
export pure parse_request(arguments: List[Str]) -> Result[GateRequest, Error] {
  return Full when arguments == ["--full"]
  var tier = Change
  var paths: List[Str] = []
  var case_ids: List[Str] = []
  var laputa_root: Str? = null
  var inspect = false
  var machine = false
  var status = false
  var index = 0
  while index < arguments.len() {
    let arg = arguments[index]
    match arg {
      "--plan" => inspect = true
      "--status" => status = true
      "--json" => machine = true
      "--tier" => {
        return Err(PlanError.Invalid(detail: "--tier requires edit or change")) when index + 1 >= arguments.len()
        index += 1
        tier = match arguments[index] {
          "edit" => Edit
          "change" => Change
          else => { return Err(PlanError.Invalid(detail: "--tier accepts only edit or change")) }
        }
      }
      "--laputa-root" => {
        return Err(PlanError.Invalid(detail: "--laputa-root requires one absolute path")) when index + 1 >= arguments.len() or laputa_root != null
        index += 1
        let root = arguments[index]
        return Err(PlanError.Invalid(detail: "--laputa-root requires one absolute path")) when ! root.starts_with("/") or root == "/" or ".." in root.split("/") or "." in root.split("/")
        laputa_root = root
      }
      "--case" => {
        return Err(PlanError.Invalid(detail: "--case requires an ID")) when index + 1 >= arguments.len()
        index += 1
        let id = arguments[index]
        return Err(PlanError.Invalid(detail: "--case requires a non-option ID")) when id == "" or id.starts_with("-")
        return Err(PlanError.Invalid(detail: f"duplicate case ID {id}")) when id in case_ids
        case_ids += [id]
      }
      else => {
        return Err(PlanError.Invalid(detail: f"unsupported gate option {arg}")) when arg.starts_with("-")
        paths += [arg]
      }
    }
    index += 1
  }
  return Err(PlanError.Invalid(detail: "--json requires --plan")) when machine and ! inspect
  return Err(PlanError.Invalid(detail: "--status cannot be combined with --plan")) when status and inspect
  let output = if status { InspectStatus } else if machine { InspectJson } else if inspect { InspectText } else { Execute }
  let selected_laputa_ids = [id for id in case_ids if id in laputa_case_ids]
  let selected_core_workloads = [item for item in focused_core_workloads if item.id in case_ids]
  for lane_id in lane_scenario_ids {
    return Err(PlanError.Invalid(detail: f"{lane_id} must be selected alone")) when lane_id in case_ids and (case_ids.len() != 1 or ! paths.is_empty())
  }
  return Err(PlanError.Invalid(detail: "core workload correctness must be selected alone")) when ! selected_core_workloads.is_empty() and case_ids.len() != 1
  return Err(PlanError.Invalid(detail: "Laputa and json-n correctness must be selected separately")) when ! selected_laputa_ids.is_empty() and focused_json_case_id in case_ids
  return Err(PlanError.Invalid(detail: "Laputa and Tokei correctness must be selected separately")) when ! selected_laputa_ids.is_empty() and tokei_scenario_case_id in case_ids
  return Err(PlanError.Invalid(detail: "json-n and Tokei correctness must be selected separately")) when focused_json_case_id in case_ids and tokei_scenario_case_id in case_ids
  return Err(PlanError.Invalid(detail: "Laputa cases require --laputa-root")) when ! selected_laputa_ids.is_empty() and laputa_root == null
  return Err(PlanError.Invalid(detail: "select one Laputa case per request")) when selected_laputa_ids.len() > 1
  return Err(PlanError.Invalid(detail: "--laputa-root requires an explicit Laputa case")) when laputa_root != null and selected_laputa_ids.is_empty()
  Focused(tier, paths, case_ids, output, laputa_root)
}

pure resolve_case(entries: List[CatalogCase], id: Str, explicit: List[Str], visiting: List[Str], completed: List[CatalogCase], authority: RequestAuthority) -> Result[List[CatalogCase], Error] {
  return Err(PlanError.Invalid(detail: f"catalogue cycle at {id}")) when id in visiting
  return completed when id in [entry.id for entry in completed]
  let matches = [entry for entry in entries |> where .id == id]
  return Err(PlanError.Invalid(detail: f"case {id} has {matches.len()} declarations")) when matches.len() != 1
  let entry = matches[0]
  match entry.execution {
    ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => {
      return Err(PlanError.Invalid(detail: f"manual case {id} requires sole --full")) when authority == FocusedAuthority
    }
    RunCommand(_) | DocumentationCheck | Alias => {}
  }
  return Err(PlanError.Invalid(detail: f"scenario {id} requires explicit --case")) when entry.tier == Scenario and id not in explicit
  match entry.limit {
    RuntimeSeconds(seconds) => {
      return Err(PlanError.Invalid(detail: f"case {id} has no positive runtime limit")) when seconds <= 0
      match entry.execution {
        ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => { return Err(PlanError.Invalid(detail: f"manual case {id} must retain its owner lifecycle")) }
        RunCommand(_) | DocumentationCheck | Alias => {}
      }
    }
    ManualOwner => match entry.execution {
      RunCommand(_) | DocumentationCheck => { return Err(PlanError.Invalid(detail: f"case {id} requires a runtime limit")) }
      Alias | ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => {}
    }
  }
  var resolved = completed
  for dependency in entry.prerequisite_ids {
    resolved = resolve_case(entries, dependency, explicit, [@visiting, id], resolved, authority)?
  }
  [@resolved, entry]
}

pure validate_cases(entries: List[CatalogCase]) -> Result[Unit, Error] {
  var ids: List[Str] = []
  for entry in entries {
    return Err(PlanError.Invalid(detail: "catalogue case IDs cannot be empty")) when entry.id.trim() == ""
    return Err(PlanError.Invalid(detail: f"duplicate catalogue case ID {entry.id}")) when entry.id in ids
    ids += [entry.id]
  }
}

## Resolves the entire focused dependency closure before returning commands.
export pure resolve_selection(entries: List[CatalogCase], ids: List[Str], explicit_ids: List[Str], tier: Tier) -> Result[CatalogPlan, Error] {
  validate_cases(entries)
  var resolved: List[CatalogCase] = []
  for id in ids {
    resolved = resolve_case(entries, id, explicit_ids, [], resolved, FocusedAuthority)?
  }
  var products: List[tests.Product] = []
  for entry in resolved {
    return Err(PlanError.Invalid(detail: f"case {entry.id} requires Change; Edit cannot escalate")) when tier == Edit and entry.tier == Change
    for product in entry.products {
      products += [product] when product not in products
    }
  }
  {tier: tier, cases: resolved, products: products, unresolved: [], available_scenarios: []}
}

type SourceEditCase = {source: Str, id: Str, reason: Str, test_ids: List[Str]}

const source_edit_cases: List[SourceEditCase] = [
  {source: "core/uniq.xsh", id: "core/uniq/records", reason: "adjacent record grouping, chunk boundaries, comparison keys and NUL delimiters", test_ids: uniq_record_test_ids},
  {source: "core/find.xsh", id: "core/find/traversal", reason: "pruned and depth-limited traversal, metadata actions and raw path operands", test_ids: find_traversal_test_ids},
  {source: "core/sort.xsh", id: "core/sort/ordering", reason: "unique and numeric ordering, NUL separators and spilled runs", test_ids: sort_ordering_test_ids},
  {source: "core/xargs.xsh", id: "core/xargs/processes", reason: "argument boundaries, process status, parallel children and stdin streams", test_ids: xargs_process_test_ids},
  {source: "core/awk.xsh", id: "core/awk/records", reason: "record and field mutation, program evaluation and regex separators", test_ids: awk_record_test_ids},
  {source: "src/modules/json.rs", id: "runtime/json/structured-data", reason: "JSON numeric and duplicate boundaries, lines and path mutations", test_ids: json_structured_test_ids},
  {source: "src/sema/check/infer_effects.rs", id: "compiler/effect-inference/correctness", reason: "inferred capability bounds and rejected dynamic effects", test_ids: effect_inference_test_ids},
]

pure cargo_caller_tests(changed_path: Str) -> List[Str] {
  match changed_path {
    "dev/cargo_steps.xsh" => [
      "dev/tests/test-cargo-steps.xsh",
      "dev/tests/test-lifecycle.xsh",
    ]
    "dev/cargo_test_runner.sh" => ["dev/tests/test-cargo-steps.xsh"]
    "dev/macos_linker.xsh" | "dev/tools.lock.json" => ["dev/tests/test-macos-linker.xsh"]
    "dev/test_workflows.xsh" => cargo_caller_native_files
    "dev/route_differential.xsh" => ["dev/tests/test-route-differential.xsh"]
    "dev/gate_source.xsh" => ["dev/tests/test-gate-source.xsh"]
    "dev/check_workflows.xsh" => ["dev/tests/test-check-workflows.xsh"]
    "dev/ci_container.xsh" => ["dev/tests/test-ci-container.xsh"]
    ".github/forge.env" => ["dev/tests/test-check-workflows.xsh", "dev/tests/test-ci-container.xsh"]
    ".github/tools.lock.json" => ["dev/tests/test-check-workflows.xsh"]
    "dev/util_linux.xsh" => ["dev/tests/test-util-linux-check.xsh"]
    "dev/leases.xsh" => ["dev/tests/test-util-linux-check.xsh", "dev/tests/test-tokei-scenario.xsh", "dev/tests/test-frontend-cases.xsh", "dev/tests/test-core-cases.xsh"]
    "dev/util-linux/check.xsh" => ["dev/tests/test-util-linux-check.xsh"]
    else => {
      if changed_path.starts_with(".github/workflows/") {
        ["dev/tests/test-check-workflows.xsh"]
      } else if changed_path.starts_with("dev/bootstrap/") {
        ["dev/tests/test-ci-container.xsh"]
      } else {
        []
      }
    }
  }
}

## Determines the verification owner from repository-relative source paths.
export pure areas_for(changed_path: Str) -> Result[List[Area], Error] {
  return [Syntax] when changed_path.starts_with("tests/fixtures/syntax/") or changed_path.starts_with("tests/fixtures/fmt/")
  return [Checker] when changed_path.starts_with("tests/fixtures/sema/")
  return [Runtime] when changed_path.starts_with("tests/fixtures/runtime/") or changed_path.starts_with("tests/fixtures/interactive-parity/")
  return [Memory] when changed_path.starts_with("tests/fixtures/frontend-indexed/")
  return [Api, Stdlib] when changed_path.starts_with("tests/fixtures/modules/")
  return Err(GateError.UnmappedPath(path: changed_path)) when changed_path.starts_with("tests/fixtures/")
  return [Syntax, Grammar, Docs] when changed_path == "src/syntax/grammar.rs" or changed_path.starts_with("src/syntax/grammar/")
  return [Syntax] when changed_path.starts_with("src/syntax/") or changed_path == "tests/grammar.rs" or changed_path == "crates/xsht/tests/syntax.rs"
  return [Memory] when changed_path == "src/frontend_stats.rs"
  return [Checker] when changed_path.starts_with("src/sema/") or changed_path == "src/sema.rs" or changed_path == "tests/sema.rs" or changed_path == "tests/sema_bundle_view.rs" or changed_path == "src/loader.rs" or changed_path.starts_with("src/loader/")
  return [Lowering] when changed_path.starts_with("src/runtime/eval/indexed/") or changed_path == "src/runtime/eval/indexed.rs" or changed_path.starts_with("src/runtime/eval/lower.") or changed_path.starts_with("src/runtime/eval/lower/")
  return [RouteWitness] when changed_path == "src/runtime/eval/route_witness.rs"
  return [Runtime] when changed_path.starts_with("src/runtime/") or changed_path == "src/runtime.rs" or changed_path.starts_with("src/trace") or changed_path == "src/runner.rs" or changed_path.starts_with("tests/runtime/") or changed_path == "tests/runtime.rs"
  return [Sugar] when changed_path.starts_with("crates/xsht/src/sugar_") or changed_path.starts_with("crates/xsht/src/desugar")
  return [Tooling] when changed_path.starts_with("crates/xsht/src/") or changed_path.starts_with("crates/xsht/tests/")
  return [Api] when changed_path.starts_with("crates/xsh-registry/") or changed_path.starts_with("src/api/") or changed_path == "tests/libxsh_api.rs"
  return [Stdlib, Api] when changed_path == "src/stdlib.rs" or changed_path == "tests/stdlib_port.rs" or changed_path.starts_with("stdlib/") or changed_path.starts_with("src/modules/") or changed_path == "src/modules.rs"
  return [Docs, Api] when changed_path.starts_with("docs/snippets/api/")
  return [Docs] when changed_path == "README.md" or changed_path.starts_with("docs/") or changed_path.starts_with("work/")
  return [Examples] when changed_path.starts_with("examples/")
  return [Formal] when changed_path.starts_with("formal/")
  return [Core] when changed_path.starts_with("core/")
  return [Showcase] when changed_path.starts_with("showcase/")
  return [Automation] when changed_path.starts_with("dev/") or changed_path.starts_with("tools/") or changed_path == "Makefile"
  return [Soundness] when changed_path.starts_with("crates/xsh-fuzz/")
  return [Interactive] when changed_path.starts_with("crates/xshi/")
  return [Compile, Stdlib] when changed_path.starts_with("crates/xsh-fs/")
  return [Runtime] when changed_path.starts_with("crates/xsh-net/") or changed_path.starts_with("crates/graviola-cpu/") or changed_path == "tests/linux_priv.rs"
  return [Compile, Api] when changed_path == "Cargo.toml" or changed_path == "Cargo.lock" or changed_path == "build.rs" or changed_path == "rust-toolchain.toml" or changed_path.starts_with(".cargo/")
  return [Compile] when changed_path.starts_with("src/") or changed_path.starts_with("crates/") or changed_path.starts_with("tests/") or changed_path == "AGENTS.md" or changed_path == "xsht-config.ini" or changed_path == "Dockerfile.test"
  Err(GateError.UnmappedPath(path: changed_path))
}

## Deduplicates gates while retaining the order in which their owners appear.
export pure select(paths: List[Str]) -> Result[Selection, Error] {
  var areas: List[Area] = []
  var native_files = []
  for changed_path in paths {
    if changed_path.starts_with("crates/xsh-net/") {
      for file in ["core/tests/test-curl.xsh", "core/tests/test-wget.xsh"] {
        native_files += [file] when file not in native_files
      }
    }
    if changed_path in ["dev/source_metrics.xsh", "dev/ratchets.xsh", "dev/ratchets.json"] or changed_path in ratchet_native_files {
      for file in ratchet_native_files {
        native_files += [file] when file not in native_files
      }
      continue
    }
    if changed_path.starts_with("core/tests/origins/") {
      for file in repository_contract_native_files {
        native_files += [file] when file not in native_files
      }
      continue
    }
    let caller_tests = cargo_caller_tests(changed_path)
    if ! caller_tests.is_empty() {
      for file in caller_tests {
        native_files += [file] when file not in native_files
      }
      continue
    }
    if changed_path.split("/").len() == 3 and changed_path.starts_with("core/tests/test-") and changed_path.ends_with(".xsh") {
      native_files += [changed_path] when changed_path not in native_files
      continue
    }
    if ! changed_path.starts_with("tests/fixtures/") and changed_path.ends_with(".xsh") and (changed_path.starts_with("tests/") or changed_path.starts_with("dev/tests/") or changed_path.starts_with("showcase/tests/")) {
      native_files += [changed_path] when changed_path not in native_files
      continue
    }
    for area in areas_for(changed_path)? {
      areas += [area] when area not in areas
    }
  }
  {areas: areas, native_files: native_files}
}

pure rust_gate(ctx: context.Context, profile: tests.TestProfile, name: Str, args: List[Str], debug = false) -> Result[contract.CommandSpec, Error] {
  let profile_args = if debug { [] } else { ["--profile", tests.profile_name(profile)] }
  stages.command(name, ctx.target.triple, "cargo",
    ["cargo", "test", "--locked", "--target", ctx.target.triple, @profile_args, @args],
    ctx.root, tests.cargo_environment(ctx)?)
}

pure native_gate(ctx: context.Context, profile: tests.TestProfile, filter: Str) -> contract.CommandSpec {
  let xsht = tests.product_path(ctx, profile, tests.Xsht).display()
  stages.command(f"native-{filter}", ctx.target.triple, xsht, [xsht, "test", filter], ctx.root, codegen.test_environment())
}

pure native_exact_ids_gate(ctx: context.Context, profile: tests.TestProfile, name: Str, ids: List[Str]) -> contract.CommandSpec {
  let xsht = tests.product_path(ctx, profile, tests.Xsht).display()
  var argv = [xsht, "test"]
  for id in ids { argv += ["--exact-id", id] }
  stages.command(f"native-{name}", ctx.target.triple, xsht, argv, ctx.root, codegen.test_environment())
}

pure native_exact_gate(ctx: context.Context, profile: tests.TestProfile, name: Str, exact_test: Str) -> contract.CommandSpec {
  let xsht = tests.product_path(ctx, profile, tests.Xsht).display()
  stages.command(f"native-{name}", ctx.target.triple, xsht, [xsht, "test", "--exact", exact_test], ctx.root, codegen.test_environment())
}

pure requires_process_products(area: Area) -> Bool {
  match area {
    Compile => true
    Syntax => true
    Grammar => true
    Checker => true
    Lowering => true
    Runtime => true
    RouteWitness => true
    Sugar => true
    Tooling => true
    Api => true
    Stdlib => true
    Memory => false
    Docs => false
    Examples => true
    Formal => false
    Automation => true
    Core => true
    Showcase => true
    Soundness => false
    Interactive => false
  }
}

pure required_products(selection: Selection) -> List[tests.Product] {
  guard selection.native_files.is_empty() else {
    var cargo_caller_only = selection.areas.is_empty()
    for file in selection.native_files {
      cargo_caller_only = false when file not in cargo_caller_native_files
    }
    return [tests.Xsh, tests.Xsht] when cargo_caller_only
    return tests.all_products()
  }
  for area in selection.areas {
    return tests.all_products() when requires_process_products(area)
  }
  return [tests.Xsh, tests.Xsht] when Docs in selection.areas or Formal in selection.areas
  return [tests.Xsht] when Memory in selection.areas
  []
}

pure skipping(names: List[Str]) -> List[Str] {
  collect {
    for name in names { yield @["--skip", name] }
  }
}

pure unit_gates(ctx: context.Context, profile: tests.TestProfile, area: Area) -> Result[List[contract.CommandSpec], Error] {
  let root_lib = ["-p", "xsh", "--lib"]
  let root_target = ["-p", "xsh", "--test", "integration"]
  match area {
    Compile => {
      var compile_gates = [
        rust_gate(ctx, profile, "test-core-unit", [@root_lib, "--", @skipping(["sema::", "syntax::", "modules::", "runtime::", "runner::", "trace::", "stdlib::", "loader::"])], debug: true)?,
        rust_gate(ctx, profile, "test-core-integration", [@root_target, "--", @skipping(["runtime::", "sema::", "sema_bundle_view::", "stdlib_port::", "grammar::", "libxsh_api"])])?,
        rust_gate(ctx, profile, "test-ambient-fs-policy", ["-p", "xsh", "--test", "ambient_fs_policy"], debug: true)?,
        rust_gate(ctx, profile, "test-symbol-plateau", ["-p", "xsh", "--test", "symbol_plateau"])?,
        rust_gate(ctx, profile, "test-core-compat-boundaries", ["-p", "xsh", "--test", "core_compat_boundaries"])?,
        rust_gate(ctx, profile, "test-allocator-unit", ["-p", "xsh-allocator", "--lib"])?,
        rust_gate(ctx, profile, "test-allocator-raw", ["-p", "xsh-allocator", "--test", "allocator"])?,
        rust_gate(ctx, profile, "test-allocator-fork", ["-p", "xsh-allocator", "--test", "fork"])?,
        rust_gate(ctx, profile, "test-allocator-global", ["-p", "xsh-allocator", "--test", "global"])?,
        rust_gate(ctx, profile, "test-core-compat-extra", ["-p", "xsh", "--test", "core_compat_extra", "--", @skipping(["split::", "date_clock::test_date_set_valid", @tests.privileged_core_compat_filters])])?,
        rust_gate(ctx, profile, "test-ssh-unit", ["-p", "oxish-client", "--lib"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-fifo", ["-p", "oxish-client", "--test", "fifo"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-hash-wipe", ["-p", "oxish-client", "--test", "hash_wipe"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-policy", ["-p", "oxish-client", "--test", "policy"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-protocol", ["-p", "oxish-client", "--test", "protocol"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-hostile", ["-p", "oxish-client", "--test", "hostile"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-authentication", ["-p", "oxish-client", "--test", "authentication"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-descriptors", ["-p", "oxish-client", "--test", "descriptors"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-review-probes", ["-p", "oxish-client", "--test", "review_probes"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-wipe", ["-p", "oxish-client", "--test", "wipe"], debug: true)?,
        rust_gate(ctx, profile, "test-ssh-private-key-wipe", ["-p", "oxish-client", "--test", "private_key_wipe"], debug: true)?,
      ]
      compile_gates += [
        rust_gate(ctx, profile, "test-root-unit", ["-p", "xsh-root", "--lib"], debug: true)?,
        rust_gate(ctx, profile, "test-root-journal", ["-p", "xsh-root", "--test", "journal"], debug: true)?,
        rust_gate(ctx, profile, "test-root-thread-limit", ["-p", "xsh-root", "--test", "thread_limit"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-transfer", ["-p", "xsh", "--test", "fs_transfer"])?,
      ] when ctx.target.os == "linux"
      compile_gates += [
        rust_gate(ctx, profile, "test-root-security", ["-p", "xsh-root", "--test", "security"], debug: true)?,
        rust_gate(ctx, profile, "test-root-mutation", ["-p", "xsh-root", "--test", "mutation"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-unit", ["-p", "xsh-fs", "--lib"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-discover", ["-p", "xsh-fs", "--test", "discover"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-remove", ["-p", "xsh-fs", "--test", "remove"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-newest", ["-p", "xsh-fs", "--test", "newest"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-stale", ["-p", "xsh-fs", "--test", "stale"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-scan", ["-p", "xsh-fs", "--test", "indexed_scan"], debug: true)?,
        rust_gate(ctx, profile, "test-fs-engine-planned", ["-p", "xsh-fs", "--test", "planned"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-unit", ["-p", "xsh-archive", "--lib"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-create", ["-p", "xsh-archive", "--test", "create"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-extract", ["-p", "xsh-archive", "--test", "extract"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-files", ["-p", "xsh-archive", "--test", "files"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-reading", ["-p", "xsh-archive", "--test", "reading"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-publication", ["-p", "xsh-archive", "--test", "publication"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-rooted", ["-p", "xsh-archive", "--test", "rooted"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-interrupted", ["-p", "xsh-archive", "--test", "interrupted"], debug: true)?,
        rust_gate(ctx, profile, "test-archive-staging", ["-p", "xsh-archive", "--test", "staging"], debug: true)?,
      ]
      compile_gates
    }
    Syntax => [rust_gate(ctx, profile, "test-syntax-unit", [@root_lib, "syntax::", "--", @skipping(manual_syntax_writers)], debug: true)?]
    Checker => [
      rust_gate(ctx, profile, "test-loader-unit", [@root_lib, "loader::"], debug: true)?,
      rust_gate(ctx, profile, "test-sema-bundle-view", [@root_target, "sema_bundle_view::"])?,
    ]
    Runtime => [
      rust_gate(ctx, profile, "test-runtime-unit", [@root_lib, "runtime::", "--", @skipping([@manual_eval_tests, "runtime::process::tests::report_child_ignored_signals"])], debug: true)?,
      rust_gate(ctx, profile, "test-runner-unit", [@root_lib, "runner::"], debug: true)?,
      rust_gate(ctx, profile, "test-trace-unit", [@root_lib, "trace::", "--", "--skip", manual_runtime_codes_writer], debug: true)?,
      rust_gate(ctx, profile, "test-net-unit", ["-p", "xsh-net", "--lib"], debug: true)?,
      rust_gate(ctx, profile, "test-net-explicit-dns", ["-p", "xsh-net", "--test", "explicit_dns"], debug: true)?,
      rust_gate(ctx, profile, "test-graviola-cpu-unit", ["-p", "graviola-cpu", "--lib"], debug: true)?,
    ]
    Tooling => [
      rust_gate(ctx, profile, "test-tooling-unit", ["-p", "xsht", "--lib", "--", @skipping(["sugar_expansion_tests", "desugar_tests"])], debug: true)?,
    ]
    Api => [
      rust_gate(ctx, profile, "test-modules-unit", [@root_lib, "modules::", "--", "--skip", "modules::linux::real::netlink::tests::live_raw_reply_capture_or_replay_uses_the_network_decoder"], debug: true)?,
      rust_gate(ctx, profile, "test-registry-reference", ["-p", "xsh-registry", "--test", "api_reference"], debug: true)?,
      rust_gate(ctx, profile, "test-registry-module-contracts", ["-p", "xsh-registry", "--test", "standard_module_contracts"], debug: true)?,
      # `formal/Xsh/Runtime/Codes.lean` is generated from the error vocabulary in `errors.rs`.
      rust_gate(ctx, profile, "test-registry-runtime-codes", [@root_lib, "trace::lean::", "--", "--skip", manual_runtime_codes_writer], debug: true)?,
    ]
    Stdlib => [
      rust_gate(ctx, profile, "test-stdlib-unit", [@root_lib, "stdlib::", "--", "--skip", "stdlib::tests::cold_start_phase_profile"], debug: true)?,
      rust_gate(ctx, profile, "test-stdlib-port", [@root_target, "stdlib_port::"])?,
    ]
    Soundness => [
      rust_gate(ctx, profile, "test-fuzz-unit", ["-p", "xsh-fuzz", "--lib"], debug: true)?,
      rust_gate(ctx, profile, "test-effect-oracle", ["-p", "xsh-fuzz", "--test", "effect_oracle"], debug: true)?,
    ]
    Interactive => [
      rust_gate(ctx, profile, "test-xshi-unit", ["-p", "xshi", "--lib"], debug: true)?,
      rust_gate(ctx, profile, "test-xshi-cli", ["-p", "xsh", "--test", "xshi_cli"])?,
      rust_gate(ctx, profile, "test-xshi-parity", ["-p", "xsh", "--test", "xshi_parity", "--", "--test-threads=4"])?,
      rust_gate(ctx, profile, "test-xshi-preparation", ["-p", "xshi", "--test", "stdlib_preparation"])?,
    ]
    else => []
  }
}

# The focused gate binds receipt digests before preparing its Rust harnesses.
# An XSHT integration harness also builds the binary; prepare that product
# with the same package graph rather than unifying it with XSH's default features.
pure has_xsht_harness(profile: tests.TestProfile, commands: List[contract.CommandSpec]) -> Bool {
  for spec in commands {
    continue when spec.executable != "cargo" or spec.argv[1] != "test"
    let argv = harness_build_argv(spec.argv)
    var xsht = false
    var same_profile = false
    for index in range(2, argv.len() - 1) {
      xsht = true when argv[index] == "-p" and argv[index + 1] == "xsht"
      same_profile = true when argv[index] == "--profile" and argv[index + 1] == tests.profile_name(profile)
    }

    return true when xsht and same_profile
  }

  false
}

pure focused_product_builds(ctx: context.Context, profile: tests.TestProfile,
    products: List[tests.Product], commands: List[contract.CommandSpec]) -> Result[List[contract.CommandSpec], Error] {
  if tests.Xsht in products and has_xsht_harness(profile, commands) {
    let other = [product for product in products if product != .Xsht]
    let tools = tests.product_builds(ctx, profile, other)?
    let xsht = tests.product_builds(ctx, profile, [tests.Xsht])?
    return [@tools, @xsht]
  }

  tests.product_builds(ctx, profile, products)
}

## Maps each selected area to its focused compiler or Rust gate and native
## behavioral module. No area runs the whole native corpus.
export pure lane_plan(ctx: context.Context, profile: tests.TestProfile, selection: Selection) -> Result[List[contract.CommandSpec], Error] {
  let root_target = ["-p", "xsh", "--test", "integration"]
  let xsht_target = ["-p", "xsht", "--test", "integration"]
  let root_lib = ["-p", "xsh", "--lib"]
  let products = required_products(selection)
  let combined = tests.product_builds(ctx, profile, products)?
  var plan = combined
  for area in selection.areas {
    match area {
      Compile => plan += [stages.command("check-compile", ctx.target.triple, "cargo",
        ["cargo", "check", "--locked", "--target", ctx.target.triple, "-p", "xsh", "-p", "xsht", "-p", "xsh-fuzz", "--all-targets"],
        ctx.root, tests.cargo_environment(ctx)?)],
      Syntax => plan += [rust_gate(ctx, profile, "test-syntax", [@xsht_target, "syntax::", "--", @tests.sibling_syntax_exclusions])?, rust_gate(ctx, profile, "test-grammar-rust", [@root_target, "grammar::", "--", "--skip", "grammar::write_lean_grammar_corpus"])?, native_gate(ctx, profile, "tests/xsh/formatter.xsh")],
      Grammar => plan += [rust_gate(ctx, profile, "test-grammar", ["-p", "xsh-fuzz", "--test", "soundness", "generated_programs_are_grammar_sentences"])?, native_gate(ctx, profile, "tests/xsh/tooling-commands.xsh")],
      Checker => plan += [rust_gate(ctx, profile, "test-sema", [@root_target, "sema::"])?, rust_gate(ctx, profile, "test-sema-unit", [@root_lib, "sema::", "--", "--skip", "sema::check::resource::tests::w9_resource_scope_attribution"], debug: true)?, native_gate(ctx, profile, "tests/xsh/checker-")],
      Lowering => plan += [rust_gate(ctx, profile, "test-lowering", [@root_lib, "runtime::eval", "--", @skipping(manual_eval_tests)], debug: true)?, rust_gate(ctx, profile, "test-type-agreement", [@root_lib, "corpus_annotations_agree_with_binding_facts"], debug: true)?, native_gate(ctx, profile, "tests/xsh/lowering-coverage.xsh")],
      Runtime => plan += [rust_gate(ctx, profile, "test-runtime", [@root_target, "runtime::", "--", "--skip", "runtime::coverage::"])?, native_gate(ctx, profile, "tests/xsh/lowering-coverage.xsh")],
      RouteWitness => {
        plan += [rust_gate(ctx, profile, "test-route-witness-unit", [@root_lib, "runtime::eval::route_witness::tests"], debug: true)?]
        plan += [rust_gate(ctx, profile, "test-route-witness-inherited-env", [@root_lib, "runtime_env_route_witness_tests"], debug: true)?]
        plan += [rust_gate(ctx, profile, "test-route-witness-cli", [@xsht_target, "route_witness"])?] when Tooling not in selection.areas
        plan += [native_exact_gate(ctx, profile, "route-witness-env", "tests/xsh/stdlib/env.xsh::test_route_witness_prefix_names_are_ordinary_environment_entries")] when "tests/xsh/stdlib/env.xsh" not in selection.native_files
      },
      Sugar => plan += [rust_gate(ctx, profile, "test-sugar", ["-p", "xsht", "--lib", "sugar_expansion_tests"], debug: true)?, rust_gate(ctx, profile, "test-desugar-unit", ["-p", "xsht", "--lib", "desugar_tests"], debug: true)?, native_gate(ctx, profile, "tests/xsh/desugar.xsh")],
      Tooling => plan += [rust_gate(ctx, profile, "test-tooling", [@xsht_target, "--", @tests.sibling_syntax_exclusions, @tests.xsht_integration_exclusions, "--skip", lint_format_corpus_filter])?, rust_gate(ctx, profile, "test-lint-format-corpus", [@xsht_target, lint_format_corpus_filter, "--", "--skip", "lint_format_invariance::formatting_preserves_lints_on_laputa_corpus"])?, native_gate(ctx, profile, "tests/xsh/tooling-")],
      Api => plan += [rust_gate(ctx, profile, "test-libxsh-api", [@root_target, "libxsh_api"])?, rust_gate(ctx, profile, "test-registry", ["-p", "xsh-registry", "--lib"], debug: true)?, rust_gate(ctx, profile, "test-signatures", [@root_lib, "modules::signature"], debug: true)?, rust_gate(ctx, profile, "test-api", [@xsht_target, "api::"])?, native_gate(ctx, profile, "tests/xsh/api-tool.xsh"), stages.command("check-api-snippets", ctx.target.triple, tests.product_path(ctx, profile, tests.Xsht).display(), [tests.product_path(ctx, profile, tests.Xsht).display(), "check", "docs/snippets/api"], ctx.root, {})],
      Stdlib => plan += [rust_gate(ctx, profile, "test-stdlib-catalog", [@root_lib, "stdlib::tests::every_catalog_module_parses_checks_and_lowers"], debug: true)?, native_gate(ctx, profile, "tests/xsh/stdlib")],
      Memory => plan += [rust_gate(ctx, profile, "test-frontend-memory", [@root_lib, "frontend_stats::tests"], debug: true)?, stages.command("frontend-memory-report", ctx.target.triple, tests.product_path(ctx, profile, tests.Xsht).display(), [tests.product_path(ctx, profile, tests.Xsht).display(), "frontend-stats", "--json", "tests/fixtures/frontend-indexed"], ctx.root, {})],
      Docs => {},
      Examples => plan += [stages.command("check-examples", ctx.target.triple,
        tests.product_path(ctx, profile, tests.Xsht).display(),
        [tests.product_path(ctx, profile, tests.Xsht).display(), "check", "examples"], ctx.root, {})],
      Formal => plan += [
        rust_gate(ctx, profile, "test-formal-raw-export", [@root_lib, "lean_raw_ir_modules_are_generated_from_the_rust_schema_and_export"], debug: true)?,
        rust_gate(ctx, profile, "test-formal-grammar-export", [@root_lib, "syntax::grammar::lean::", "--", @skipping(manual_syntax_writers)], debug: true)?,
        rust_gate(ctx, profile, "test-formal-corpora", [@root_lib, "production_matches_lean_", "--", "lean_corpus::"], debug: true)?,
        rust_gate(ctx, profile, "test-formal-runtime-codes", [@root_lib, "trace::lean::", "--", "--skip", manual_runtime_codes_writer], debug: true)?,
        rust_gate(ctx, profile, "test-formal-connected", [@root_lib, "formal_bridge::raw_full::", "--", @skipping(manual_raw_full_tests)], debug: true)?,
        stages.command("check-formal-inventory", ctx.target.triple, tests.product_path(ctx, profile, tests.Xsh).display(),
          [tests.product_path(ctx, profile, tests.Xsh).display(), "formal/scripts/check-inventory.xsh"], ctx.root, {}),
        native_gate(ctx, profile, "formal/tests/scripts"),
      ],
      Automation => plan += [native_gate(ctx, profile, "dev/tests")],
      Core => plan += [native_gate(ctx, profile, "core/tests")],
      Showcase => plan += [native_gate(ctx, profile, "showcase/tests")],
      Soundness => plan += [rust_gate(ctx, profile, "test-soundness", ["-p", "xsh-fuzz", "--test", "soundness"]) ?],
      Interactive => {},
    }
    plan += unit_gates(ctx, profile, area)?
  }
  for file in selection.native_files {
    plan += [native_gate(ctx, profile, file)]
  }
  let commands = plan[combined.len()..]
  let preparation = focused_product_builds(ctx, profile, products, commands)?
  [@preparation, @commands]
}

proc docs_gate(ctx: context.Context, profile: tests.TestProfile) [fs, process, env, error, io] {
  documentation.check_repository(ctx.root, documentation.DocTools(
    xsh: tests.product_path(ctx, profile, tests.Xsh), xsht: tests.product_path(ctx, profile, tests.Xsht)))
}

## Automatic repository checks include the retained command contracts and
## the structural source ratchets recorded in `dev/ratchets.json`.
export pure batch_checks(ctx: context.Context, profile: tests.TestProfile) -> List[contract.CommandSpec] {
  let xsht = tests.product_path(ctx, profile, tests.Xsht).display()
  let xsh = tests.product_path(ctx, profile, tests.Xsh).display()
  [
    stages.command("batch-check", ctx.target.triple, xsht, [xsht, "check"], ctx.root, {}),
    stages.command("batch-lint", ctx.target.triple, xsht, [xsht, "lint"], ctx.root, {}),
    stages.command("batch-diff", ctx.target.triple, "git", ["git", "diff", "--check"], ctx.root, {}),
    stages.command("batch-ratchets", ctx.target.triple, xsh,
      [xsh, "dev/ratchets.xsh", "check", "--root", ctx.root.display(), "--report", ".work/gate/ratchets.json"], ctx.root, {}),
  ]
}

## Runs the complete sequence at an integration boundary without source-tree
## formatters or autofixers.
export proc batch(ctx: context.Context, request: GateRequest) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let profile = tests.execution_profile()?
  dispatch_catalogue(ctx, profile, request,
    catalogue(ctx, profile, Selection(areas: [], native_files: []), ["explicit Full request"])?)
}

## Dispatches live catalogue entries only with an opaque, separately parsed Full request.
export proc dispatch_catalogue(ctx: context.Context, profile: tests.TestProfile, request: GateRequest, entries: List[CatalogCase]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  present(dispatch_manual(ctx, profile, request, entries))
}

proc dispatch_manual(ctx: context.Context, profile: tests.TestProfile, request: GateRequest, entries: List[CatalogCase]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  match request {
    Full => {
      let plan = resolve_full(entries)?
      return execute_full(ctx, profile, plan)
    }
    Focused(_, _, _, _, _) => { return Err(PlanError.Invalid(detail: "manual dispatch requires the sole literal --full request")) }
  }
}

proc execute_full(ctx: context.Context, profile: tests.TestProfile, plan: CatalogPlan) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  full_evidence_path(ctx).remove()
  let source = try { bind_source(ctx, full_evidence_id, 30000000000)? }
  for entry in plan.cases {
    match entry.execution {
      ManualPreparation(preparation) => tests.run_commands([preparation.command])
      ManualCommand(spec) => tests.run_commands([spec])
      RunCommand(_) | DocumentationCheck => execute_plan(ctx, profile,
        CatalogPlan(tier: entry.tier, cases: [entry], products: [], unresolved: [], available_scenarios: []), [], null)
      ManualNative => tests.native(ctx, profile, [])
      ManualDocumentation => docs_gate(ctx, profile)
      ManualFull | Alias => {}
    }
  }
  match source {
    Ok(bound) => {
      match try { require_source(ctx, bound, full_evidence_id, 30000000000)? } {
        Ok(_) => store_evidence(full_evidence_path(ctx), full_evidence_id, bound, [], ctx.target.triple, tests.profile_name(profile))
        Err(_) => print "Full evidence not recorded: source changed during the run"
      }
    }
    Err(failure) => print f"Full evidence not recorded: {failure.message}"
  }
}

pure tier_name(tier: Tier) -> Str {
  match tier { Edit => "edit", Change => "change", Scenario => "scenario" }
}

pure scenario_seconds_for_stage(stage: Str) -> Int? {
  match stage {
    "test-soundness" => 1200
    "test-lint-format-corpus" => 1800
    "native-core/tests" => 3600
    "native-core/tests/test-awk.xsh" => 1800
    "native-core/tests/test-gnu-sort.xsh" => 1800
    else => null
  }
}

pure declared_case(spec: contract.CommandSpec, products: List[tests.Product], reasons: List[Str]) -> CatalogCase {
  let scenario_seconds = scenario_seconds_for_stage(spec.stage)
  {id: spec.stage, tier: if scenario_seconds != null { Scenario } else { Change },
    limit: RuntimeSeconds(scenario_seconds ?? 300), products: products,
    prerequisite_ids: [], reasons: reasons, execution: RunCommand(spec)}
}

const laputa_case_ids = [laputa_case_id, laputa_kbuild_case_id, laputa_kbuild_graph_case_id, laputa_kbuild_make_case_id, laputa_reuse_case_id, laputa_root_case_id, laputa_inventory_case_id, laputa_world_case_id]
const lane_scenario_ids = [root_native_case_id, namespace_native_case_id, cgroup_native_case_id]

## The products a Laputa case runs against, which its record binds.
export pure laputa_products(case_id: Str) -> List[tests.Product] {
  if case_id == laputa_reuse_case_id { [tests.Xsh, tests.Xsht, tests.Xshi] } else { [tests.Xsh, tests.Xsht] }
}

type ProductObservation = {digest: Str, mode: Int}

pure soundness_owners(areas: List[Area]) -> Bool {
  ! [area for area in areas if area in [Checker, Lowering, Runtime, RouteWitness, Syntax, Grammar, Soundness]].is_empty()
}

pure area_cases(ctx: context.Context, profile: tests.TestProfile, area: Area, reasons: List[Str]) -> Result[List[CatalogCase], Error] {
  let owner = Selection(areas: [area], native_files: [])
  var entries: List[CatalogCase] = []
  for spec in lane_plan(ctx, profile, owner)? {
    continue when spec.stage == "test-products"
    entries += [declared_case(spec, required_products(owner), reasons)] when spec.stage not in [entry.id for entry in entries]
  }
  if area == Docs {
    entries += [CatalogCase(id: "check-docs", tier: Change, limit: RuntimeSeconds(300),
      products: [tests.Xsh, tests.Xsht], prerequisite_ids: [], reasons:,
      execution: DocumentationCheck)]
  }
  entries
}

## Derives cases from the established owner plans without a second test registry.
export pure catalogue(ctx: context.Context, profile: tests.TestProfile, selection: Selection, reasons: List[Str]) -> Result[List[CatalogCase], Error] {
  var entries: List[CatalogCase] = []
  let selected_stages = [spec.stage for spec in lane_plan(ctx, profile, selection)?]
  for area in selection.areas {
    for entry in area_cases(ctx, profile, area, reasons)? {
      continue when entry.id != "check-docs" and entry.id not in selected_stages
      entries += [entry] when entry.id not in [known.id for known in entries]
    }
  }
  for file in selection.native_files {
    let owner = Selection(areas: [], native_files: [file])
    let spec = native_gate(ctx, profile, file)
    entries += [declared_case(spec, required_products(owner), reasons)] when spec.stage not in [entry.id for entry in entries]
  }
  entries += [CatalogCase(id: "showcase/tokei/correctness", tier: Edit,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["showcase/tokei.xsh output and classification contract"],
    execution: RunCommand(native_gate(ctx, profile, "showcase/tests/test-tokei.xsh")))]
  entries += [CatalogCase(id: "core/lsmem/correctness", tier: Edit,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["core/lsmem.xsh rooted memory inventory contract, without the 16 GiB layout that needs 20 CPU-seconds"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "core/lsmem/correctness", lsmem_edit_test_ids)))]
  entries += [CatalogCase(id: "core/lsmem/heavy-inventory", tier: Change,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["the 16 GiB upstream memory layout, which alone exceeds the Edit budget"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "core/lsmem/heavy-inventory", lsmem_heavy_test_ids)))]
  entries += [CatalogCase(id: "core/lsmem/consumers", tier: Change,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["native tests outside test-lsmem.xsh that run the lsmem applet"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "core/lsmem/consumers", lsmem_consumer_test_ids)))]
  entries += [CatalogCase(id: cat_byte_stream_case_id, tier: Edit,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["cat byte-preserving file/stdin streams, malformed input bytes, and operand errors"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, cat_byte_stream_case_id, cat_byte_stream_test_ids)))]
  entries += [CatalogCase(id: cat_full_module_case_id, tier: Change,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["full native core/cat.xsh behavior module"],
    execution: RunCommand(native_gate(ctx, profile, "core/tests/test-cat.xsh")))]
  entries += [CatalogCase(id: cat_external_consumers_case_id, tier: Change,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["exact native tests that exercise cat and its external consumers"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, cat_external_consumers_case_id, cat_external_consumer_test_ids)))]
  entries += [CatalogCase(id: root_native_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["native tests that need root in the default gate container; they skip for the unprivileged native user"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "lane/root-native", gate_lane.root_tests)))]
  entries += [CatalogCase(id: namespace_native_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["native tests that create user, mount and PID namespaces; the container swaps only the seccomp profile"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "lane/namespace-native", gate_lane.namespace_tests)))]
  entries += [CatalogCase(id: cgroup_native_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["native tests that divide their own cgroup; the container mounts its private cgroup tree writable"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "lane/cgroup-native", gate_lane.cgroup_tests)))]
  for case in source_edit_cases {
    entries += [CatalogCase(id: case.id, tier: Edit,
      limit: RuntimeSeconds(120), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
      reasons: [case.reason],
      execution: RunCommand(native_exact_ids_gate(ctx, profile, case.id, case.test_ids)))]
  }
  entries += [CatalogCase(id: "compiler/local-inference/correctness", tier: Edit,
    limit: RuntimeSeconds(120), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["local nullable and collection inference behavior and diagnostics"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "compiler/local-inference/correctness", local_inference_test_ids)))]
  entries += [CatalogCase(id: "compiler/imported-inference/correctness", tier: Edit,
    limit: RuntimeSeconds(120), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["imported callable instantiation, producer propagation, and module privacy"],
    execution: RunCommand(native_exact_ids_gate(ctx, profile, "compiler/imported-inference/correctness", imported_inference_test_ids)))]
  entries += [CatalogCase(id: "compiler/inference-work/correctness", tier: Edit,
    limit: RuntimeSeconds(120), products: [], prerequisite_ids: [],
    reasons: ["inference work collection isolation and instantiation counts"],
    execution: RunCommand(rust_gate(ctx, profile, "compiler/inference-work/correctness",
      ["-p", "xsh", "--lib", "frontend_stats::tests::inference_work_invocations_are_isolated_and_generic_calls_count_instantiations", "--", "--exact"], debug: true)?))]
  entries += [CatalogCase(id: "compiler/frontend-disposal/schemes", tier: Scenario,
    limit: RuntimeSeconds(120), products: [], prerequisite_ids: [],
    reasons: ["execute imported schemes on both runtime routes after frontend state is dropped"],
    execution: RunCommand(rust_gate(ctx, profile, "compiler/frontend-disposal/schemes",
      ["-p", "xsh", "--lib", "runtime::eval::indexed::full::tests::user_schemes_execute_after_frontend_drop_on_both_routes", "--", "--exact"], debug: true)?))]
  entries += [CatalogCase(id: "compiler/frontend-disposal/compact-entry", tier: Scenario,
    limit: RuntimeSeconds(120), products: [], prerequisite_ids: [],
    reasons: ["execute compact entry after frontend and adapter scratch is dropped"],
    execution: RunCommand(rust_gate(ctx, profile, "compiler/frontend-disposal/compact-entry",
      ["-p", "xsh", "--lib", "runtime::eval::indexed::full::tests::compact_entry_executes_after_all_frontend_and_adapter_scratch_is_dropped", "--", "--exact"], debug: true)?))]
  entries += [CatalogCase(id: "compiler/frontend-retention/correctness", tier: Edit,
    limit: RuntimeSeconds(120), products: [], prerequisite_ids: [],
    reasons: ["stable retained frontend measurement columns and reconciliation"],
    execution: RunCommand(rust_gate(ctx, profile, "compiler/frontend-retention/correctness",
      ["-p", "xsh", "--lib", "frontend_stats::tests::indexed_execution_retained_columns_are_stable", "--", "--exact"], debug: true)?))]
  entries += [CatalogCase(id: constraint_solver_case_id, tier: Edit,
    limit: RuntimeSeconds(120), products: [], prerequisite_ids: [],
    reasons: ["constraint trial rollback and row continuation against an independent oracle"],
    execution: RunCommand(rust_gate(ctx, profile, constraint_solver_case_id,
      ["-p", "xsh", "--lib", "sema::constraints::reference_tests::production_trials_restore_generalization_and_row_continuations", "--", "--exact"], debug: true)?))]
  for item in analysis_cases {
    let file = f"dev/tests/test-performance-{item.stem.replace("_", with: "-")}.xsh"
    entries += [CatalogCase(id: item.id, tier: Change, limit: RuntimeSeconds(item.seconds),
      products: [tests.Xsh, tests.Xsht], prerequisite_ids: [], reasons: [item.reason],
      execution: RunCommand(native_gate(ctx, profile, file)))]
  }
  for item in benchmark_cases {
    entries += [CatalogCase(id: item.id, tier: Change, limit: RuntimeSeconds(90),
      products: [tests.Xsh, tests.Xsht], prerequisite_ids: [], reasons: ["native benchmark contract"],
      execution: RunCommand(native_gate(ctx, profile, item.file)))]
  }
  entries += [CatalogCase(id: "verification/closure-rows", tier: Change,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["prepared-cache closure rows, oracle and cache-state contract"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-closure-rows.xsh")))]
  entries += [CatalogCase(id: "verification/worker-dag", tier: Change,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: ["verification/pinned-launch"],
    reasons: ["worker-graph oracle and cache-state evidence"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-worker-dag.xsh")))]
  entries += [CatalogCase(id: "verification/pinned-launch", tier: Change,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["pinned launcher contract"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-pinned-launch.xsh")))]
  entries += [CatalogCase(id: "verification/par-map", tier: Change,
    limit: RuntimeSeconds(30), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["par-map measurement contract"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-par-map.xsh")))]
  entries += [CatalogCase(id: "verification/frozen-witnesses", tier: Change,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["frozen inference witness tooling contracts"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-corpus-frozen-witnesses.xsh")))]
  entries += [CatalogCase(id: "verification/inference-workloads", tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["inference workload generation and measurement contracts"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-inference-workloads.xsh")))]
  entries += [CatalogCase(id: "verification/core-cases", tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["native core fixture contracts"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-core-cases.xsh")))]
  entries += [CatalogCase(id: "verification/frontend-cases", tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["frontend scenario contracts"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-frontend-cases.xsh")))]
  entries += [CatalogCase(id: "verification/inference-measurement", tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["inference measurement contracts"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-inference-measurement.xsh")))]
  entries += [CatalogCase(id: tokei_corpus_case_id, tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["pinned Tokei corpus projection and file-set reconciliation"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-tokei-corpus.xsh")))]
  entries += [CatalogCase(id: tokei_adapter_case_id, tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["Tokei scenario admission, bindings and reconciliation"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-tokei-scenario.xsh")))]
  entries += [CatalogCase(id: laputa_adapter_case_id, tier: Change,
    limit: RuntimeSeconds(90), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["Laputa host adapter contract"],
    execution: RunCommand(native_gate(ctx, profile, "dev/tests/test-performance-laputa-plan.xsh")))]
  entries += [CatalogCase(id: laputa_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_case_id), prerequisite_ids: [],
    reasons: ["Laputa pure PM task graph planning contract; explicit absolute Git root required"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_kbuild_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_kbuild_case_id), prerequisite_ids: [],
    reasons: ["Laputa synthetic Kbuild discovery and planning contract; explicit absolute Git root required"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_kbuild_graph_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_kbuild_graph_case_id), prerequisite_ids: [],
    reasons: ["synthetic Kbuild graph parity, cache invalidation and plan output"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_kbuild_make_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_kbuild_make_case_id), prerequisite_ids: [],
    reasons: ["Kbuild Make assignment, nested function and compile-flag contracts"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_reuse_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_reuse_case_id), prerequisite_ids: [],
    reasons: ["Laputa PM artifact reuse and invalidation contract; explicit absolute Git root required"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_root_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_root_case_id), prerequisite_ids: [],
    reasons: ["isolated Laputa root inventory, ownership, links and collision contracts"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_inventory_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_inventory_case_id), prerequisite_ids: [],
    reasons: ["isolated Laputa package graph, reuse and executor provenance contracts"],
    execution: Alias)]
  entries += [CatalogCase(id: laputa_world_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: laputa_products(laputa_world_case_id), prerequisite_ids: [],
    reasons: ["isolated world host-plan selection and mirror environment contract"],
    execution: Alias)]
  entries += [CatalogCase(id: focused_json_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: [tests.Xsh], prerequisite_ids: [],
    reasons: ["json-n output/status/state correctness only; product and source bound to gate preparation; performance not measured"],
    execution: Alias)]
  for item in focused_core_workloads {
    entries += [CatalogCase(id: item.id, tier: Scenario,
      limit: RuntimeSeconds(300), products: [tests.Xsh], prerequisite_ids: [],
      reasons: [f"{item.name} correctness; product and source bound to gate preparation; performance not measured"],
      execution: Alias)]
  }
  let frontend_xsh = tests.product_path(ctx, profile, tests.Xsh).display()
  entries += [CatalogCase(id: frontend_scenario_case_id, tier: Scenario,
    limit: RuntimeSeconds(300), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
    reasons: ["annotated and reduced frontend evidence and runtime output; scaling and disposal execution unqualified"],
    execution: RunCommand(stages.command(frontend_scenario_case_id, ctx.target.triple, frontend_xsh,
      [frontend_xsh, "dev/performance/frontend_scenario.xsh", "--", "--xsh", frontend_xsh, "--xsht",
        tests.product_path(ctx, profile, tests.Xsht).display(), "--scratch", fp"{ctx.root}/.work/tmp".display()], ctx.root,
      {TMPDIR: fp"{ctx.root}/.work/tmp", XSH_MODULE_PATH: fp"{ctx.root}/dev"})))]
  for item in core_standalone_trace_cases {
    entries += [CatalogCase(id: item.id, tier: Scenario,
      limit: RuntimeSeconds(120), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
      reasons: [f"{item.name} exact output, syscall summary, and completed-helper trace; performance not measured"],
      execution: RunCommand(stages.command(item.id, ctx.target.triple, frontend_xsh,
        [frontend_xsh, "dev/performance/core_trace.xsh", "--", "--xsht",
          tests.product_path(ctx, profile, tests.Xsht).display(), "--scratch", fp"{ctx.root}/.work/tmp".display(),
          "--case", item.name], ctx.root, {TMPDIR: fp"{ctx.root}/.work/tmp", XSH_MODULE_PATH: fp"{ctx.root}/dev"})))]
  }
  for item in core_pipeline_cases {
    entries += [CatalogCase(id: item.id, tier: Scenario,
      limit: RuntimeSeconds(120), products: [tests.Xsh, tests.Xsht], prerequisite_ids: [],
      reasons: ["core pipeline output and completed-helper trace; performance not measured"],
      execution: RunCommand(stages.command(item.id, ctx.target.triple, frontend_xsh,
        [frontend_xsh, "dev/performance/core_trace.xsh", "--", "--xsht",
          tests.product_path(ctx, profile, tests.Xsht).display(), "--scratch", fp"{ctx.root}/.work/tmp".display(),
          "--case", f"core-pipeline-{item.shape}"], ctx.root, {TMPDIR: fp"{ctx.root}/.work/tmp", XSH_MODULE_PATH: fp"{ctx.root}/dev"})))]
  }
  entries += [CatalogCase(id: tokei_scenario_case_id, tier: Scenario,
    limit: RuntimeSeconds(360), products: [tests.Xsh], prerequisite_ids: [],
    reasons: ["exact XSH and Tokei v14.0.0 Rust file sets on pinned uutils source; Tokei provenance unqualified"],
    execution: Alias)]
  entries += manual_cases(ctx, profile)?
  entries
}

pure manual_cases(ctx: context.Context, profile: tests.TestProfile) -> Result[List[CatalogCase], Error] {
  let rust = tests.rust_plan(ctx, profile, privileged: ctx.target.os == "linux")?
  return Err(PlanError.Invalid(detail: "the Full Rust owner omitted product preparation")) when rust.is_empty() or rust[0].stage != "test-products"
  let preparation_id = "full/products"
  var cases = [CatalogCase(id: preparation_id, tier: Change, limit: ManualOwner,
    products: [], prerequisite_ids: [], reasons: ["Full product preparation"],
    execution: ManualPreparation(ManualProducts(products: tests.all_products(), command: rust[0])))]
  var root_ids = [preparation_id]
  var index = 1
  for spec in rust |> drop(1) {
    let id = f"full/rust/{index}/{spec.stage}"
    cases += [CatalogCase(id:, tier: Change, limit: ManualOwner,
      products: tests.all_products(), prerequisite_ids: [preparation_id],
      reasons: ["Full Rust owner"], execution: ManualCommand(spec))]
    root_ids += [id]
    index += 1
  }
  cases += [CatalogCase(id: "full/native", tier: Change, limit: ManualOwner,
    products: tests.all_products(), prerequisite_ids: [preparation_id],
    reasons: ["Full native owner with retained admission policy"], execution: ManualNative)]
  root_ids += ["full/native"]
  for spec in batch_checks(ctx, profile) {
    let id = f"full/checks/{spec.stage}"
    let products = match spec.stage {
      "batch-diff" => []
      "batch-ratchets" => [tests.Xsh]
      else => [tests.Xsht]
    }
    cases += [CatalogCase(id:, tier: Change, limit: ManualOwner,
      products:, prerequisite_ids: [preparation_id],
      reasons: ["Full repository check owner"], execution: ManualCommand(spec))]
    root_ids += [id]
  }
  cases += [CatalogCase(id: "full/docs", tier: Change, limit: ManualOwner,
    products: [tests.Xsh, tests.Xsht], prerequisite_ids: [preparation_id],
    reasons: ["Full documentation owner"], execution: ManualDocumentation)]
  root_ids += ["full/docs"]
  cases += [CatalogCase(id: "full", tier: Change, limit: ManualOwner,
    products: [], prerequisite_ids: root_ids,
    reasons: ["explicit comprehensive verification"], execution: ManualFull)]
  cases
}

## Resolves the manual root and its complete dependency and product closure without effects.
export pure resolve_full(entries: List[CatalogCase]) -> Result[CatalogPlan, Error] {
  validate_cases(entries)
  let roots = [entry for entry in entries |> where .id == "full"]
  return Err(PlanError.Invalid(detail: "Full requires exactly one manual root")) when roots.len() != 1 or roots[0].execution != ManualFull
  return Err(PlanError.Invalid(detail: "Full root has no declared verification dependencies")) when roots[0].prerequisite_ids.is_empty()
  let cases = resolve_case(entries, "full", [], [], [], FullAuthority)?
  var available: List[tests.Product] = []
  for entry in cases {
    for product in entry.products {
      return Err(PlanError.Invalid(detail: f"Full case {entry.id} requires an unprepared product")) when product not in available
    }
    match entry.execution {
      ManualPreparation(preparation) => {
        for product in preparation.products { available += [product] when product not in available }
      }
      RunCommand(_) | DocumentationCheck | Alias | ManualFull | ManualCommand(_) | ManualNative | ManualDocumentation => {}
    }
  }
  {tier: Change, cases: cases, products: available, unresolved: [], available_scenarios: []}
}

## Constructs Full from the same catalogue and the retained batch owners before dispatch.
export pure full_plan(ctx: context.Context, profile: tests.TestProfile) -> Result[CatalogPlan, Error] {
  resolve_full(catalogue(ctx, profile, Selection(areas: [], native_files: []), ["explicit Full request"])?)
}

pure all_areas() -> List[Area] {
  [Compile, Syntax, Grammar, Checker, Lowering, Runtime, RouteWitness, Sugar, Tooling, Api, Stdlib, Memory, Docs, Formal, Automation, Core, Showcase, Soundness, Interactive]
}

## Plans known ownership, discovers owned native-file IDs, and records unknown scope.
export proc plan_paths(ctx: context.Context, profile: tests.TestProfile, paths: List[Str], explicit_ids: List[Str], tier: Tier) [fs, error] -> Result[CatalogPlan, Error] {
  var chosen: List[CatalogCase] = []
  var unresolved: List[Str] = []
  var selected_ids = explicit_ids
  var known_paths: List[Str] = []
  var lane_scenarios: List[Str] = []
  for changed_path in paths {
    if changed_path.starts_with("/") or ".." in changed_path.split("/") {
      unresolved += [f"path outside repository scope: {changed_path}"]
      continue
    }
    let analysis = [item.id for item in analysis_cases if changed_path in [
      f"dev/performance/{item.stem}.xsh", f"dev/performance/cli/{item.stem}.xsh",
      f"dev/tests/test-performance-{item.stem.replace("_", with: "-")}.xsh",
    ] or changed_path.starts_with(f"dev/performance/{item.stem}/")
      or (item.stem in ["abstraction", "census", "fingerprint", "matrix", "rank", "stats_shape"] and changed_path in [
        f"dev/performance/{item.stem}.py", f"dev/performance/test_{item.stem}.py",
      ])
      or (item.stem == "fingerprint" and changed_path in ["dev/performance/fingerprint_oracle.xsh", "dev/performance/fingerprint_oracle.py"])
      or (item.stem == "matrix" and (changed_path == "dev/performance/MATRIX.md"
        or changed_path.starts_with("dev/performance/oracle_mutants/")))
      or (item.stem == "m1" and changed_path == "dev/performance/m1_expected.xsh")
      or (item.stem == "rank" and changed_path == "dev/performance/results.xsh")
      or (item.stem in ["abstraction", "stats_shape"] and changed_path == "dev/performance/m1.xsh")]
    if ! analysis.is_empty() {
      for id in analysis { selected_ids += [id] when id not in selected_ids }
      continue
    }
    let benchmarks = [item.id for item in benchmark_cases if changed_path == item.file or changed_path in item.sources]
    if ! benchmarks.is_empty() {
      for id in benchmarks { selected_ids += [id] when id not in selected_ids }
      if changed_path == "dev/performance/measure.xsh" {
        for id in ["verification/closure-rows", "verification/worker-dag", "verification/par-map"] {
          selected_ids += [id] when id not in selected_ids
        }
      }
      continue
    }
    if changed_path in ["dev/performance/closure_fixture.py", "dev/performance/closure_rows.py", "dev/performance/test_closure_rows.py", "dev/performance/closure_fixture.xsh", "dev/performance/closure_rows.xsh", "dev/tests/test-performance-closure-rows.xsh"] {
      selected_ids += ["verification/closure-rows"] when "verification/closure-rows" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/worker_dag.py", "dev/performance/pinned_launch.py", "dev/performance/test_worker_dag.py", "dev/performance/test_pinned_launch.py", "dev/performance/worker_dag.xsh", "dev/performance/worker_dag/driver.xsh", "dev/performance/worker_dag/worker.xsh", "dev/tests/test-performance-worker-dag.xsh", "dev/performance/pinned_launch.xsh", "dev/performance/pinned_launch/launch.sh", "dev/tests/test-performance-pinned-launch.xsh"] {
      selected_ids += ["verification/worker-dag"] when "verification/worker-dag" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/par_map.py", "dev/performance/test_par_map.py", "dev/performance/par_map.xsh", "dev/tests/test-performance-par-map.xsh"] or changed_path.starts_with("dev/performance/par_map/") {
      selected_ids += ["verification/par-map"] when "verification/par-map" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/corpus/frozen_witnesses.xsh", "dev/performance/corpus/frozen_witness_corpus.xsh", "dev/performance/corpus/trees.xsh", "dev/performance/corpus/tsv.xsh", "dev/performance/corpus/arguments.xsh", "dev/tests/test-performance-corpus-frozen-witnesses.xsh"] {
      selected_ids += ["verification/frozen-witnesses"] when "verification/frozen-witnesses" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/inference_workloads.xsh", "dev/performance/inference_workloads.py"] {
      selected_ids += ["verification/inference-workloads"] when "verification/inference-workloads" not in selected_ids
      selected_ids += ["verification/inference-measurement"] when "verification/inference-measurement" not in selected_ids
      selected_ids += ["verification/frontend-cases"] when "verification/frontend-cases" not in selected_ids
      continue
    }
    if changed_path in ["dev/tests/test-inference-workloads.xsh", "dev/performance/test_inference_workloads.py"] {
      selected_ids += ["verification/inference-workloads"] when "verification/inference-workloads" not in selected_ids
      continue
    }
    if changed_path == "dev/performance/inference_measurement.xsh" {
      selected_ids += ["verification/inference-measurement"] when "verification/inference-measurement" not in selected_ids
      selected_ids += ["verification/frontend-cases"] when "verification/frontend-cases" not in selected_ids
      continue
    }
    if changed_path in ["dev/tests/test-inference-measurement.xsh", "dev/performance/test_inference_measurement.py"] {
      selected_ids += ["verification/inference-measurement"] when "verification/inference-measurement" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/frontend_cases.py", "dev/performance/frontend_scenario.py", "dev/performance/test_frontend_cases.py", "dev/performance/frontend_cases.xsh", "dev/performance/frontend_run.xsh", "dev/performance/frontend_scenario.xsh", "dev/tests/test-frontend-cases.xsh"] {
      selected_ids += ["verification/frontend-cases"] when "verification/frontend-cases" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/tokei_corpus.xsh", "dev/performance/tokei_corpus.py"] {
      selected_ids += [tokei_corpus_case_id] when tokei_corpus_case_id not in selected_ids
      selected_ids += [tokei_adapter_case_id] when tokei_adapter_case_id not in selected_ids
      continue
    }
    if changed_path in ["dev/tests/test-tokei-corpus.xsh", "dev/performance/test_tokei_corpus.py"] {
      selected_ids += [tokei_corpus_case_id] when tokei_corpus_case_id not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/tokei_scenario.py", "dev/performance/test_tokei_scenario.py", "dev/performance/tokei_scenario.xsh", "dev/performance/tokei_case.xsh", "dev/performance/tokei_driver.xsh", "dev/tests/test-tokei-scenario.xsh"] {
      selected_ids += [tokei_adapter_case_id] when tokei_adapter_case_id not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/core_cases.xsh", "dev/performance/core-cases.xsh", "dev/tests/test-core-cases.xsh"] {
      selected_ids += ["verification/core-cases"] when "verification/core-cases" not in selected_ids
      continue
    }
    if changed_path.starts_with("dev/performance/corpus/") {
      unresolved += [f"inference corpus verification requires explicit external inputs: {changed_path}"]
      continue
    }
    if changed_path.starts_with("dev/performance/fixtures/core-cases/") {
      selected_ids += ["verification/core-cases"] when "verification/core-cases" not in selected_ids
      continue
    }
    if changed_path in ["dev/performance/laputa_plan.py", "dev/performance/test_laputa_plan.py", "dev/performance/laputa_plan.xsh", "dev/tests/test-performance-laputa-plan.xsh"] {
      selected_ids += [laputa_adapter_case_id] when laputa_adapter_case_id not in selected_ids
      continue
    }
    if changed_path in ["showcase/tokei.xsh", "core/lsmem.xsh"] {
      let id = if changed_path == "showcase/tokei.xsh" { "showcase/tokei/correctness" } else { "core/lsmem/correctness" }
      selected_ids += [id] when id not in selected_ids
      if changed_path == "core/lsmem.xsh" and tier == Change {
        selected_ids += ["core/lsmem/heavy-inventory"] when "core/lsmem/heavy-inventory" not in selected_ids
        selected_ids += ["core/lsmem/consumers"] when "core/lsmem/consumers" not in selected_ids
      }
      continue
    }
    if changed_path == "core/cat.xsh" {
      if tier == Change {
        selected_ids += [cat_full_module_case_id] when cat_full_module_case_id not in selected_ids
        selected_ids += [cat_external_consumers_case_id] when cat_external_consumers_case_id not in selected_ids
      } else {
        selected_ids += [cat_byte_stream_case_id] when cat_byte_stream_case_id not in selected_ids
      }
      continue
    }
    let matching_source_edit_cases = [case for case in source_edit_cases if case.source == changed_path]
    if tier == Edit and ! matching_source_edit_cases.is_empty() {
      for case in matching_source_edit_cases { selected_ids += [case.id] when case.id not in selected_ids }
      continue
    }
    if changed_path == "src/sema/check/local_inference.rs" {
      selected_ids += ["compiler/local-inference/correctness"] when "compiler/local-inference/correctness" not in selected_ids
      continue when tier == Edit
    }
    if changed_path == "src/sema/schemes.rs" {
      selected_ids += ["compiler/imported-inference/correctness"] when "compiler/imported-inference/correctness" not in selected_ids
      continue when tier == Edit
    }
    if changed_path == "src/sema/inference_work.rs" {
      selected_ids += ["compiler/inference-work/correctness"] when "compiler/inference-work/correctness" not in selected_ids
      continue when tier == Edit
    }
    if changed_path == "src/frontend_stats.rs" and tier == Edit {
      selected_ids += ["compiler/frontend-retention/correctness"] when "compiler/frontend-retention/correctness" not in selected_ids
      continue
    }
    if tier == Edit and (changed_path == "src/sema/constraints.rs" or (changed_path.starts_with("src/sema/constraints/") and ! changed_path.ends_with("_tests.rs"))) {
      selected_ids += [constraint_solver_case_id] when constraint_solver_case_id not in selected_ids
      continue
    }
    if changed_path.starts_with("core/") and changed_path.ends_with(".xsh") and changed_path.split("/").len() == 2 {
      let applet_tests = f"core/tests/test-{changed_path[5..changed_path.byte_len() - 4]}.xsh"
      if fp"{ctx.root}/{applet_tests}".exists() {
        let note = lane_note(ctx, applet_tests)?
        unresolved += note.unresolved
        for scenario in note.scenarios { lane_scenarios += [scenario] when scenario not in lane_scenarios }
        known_paths += [applet_tests] when note.keep
        if scenario_seconds_for_stage(f"native-{applet_tests}") != null {
          let edit_cases = [case for case in source_edit_cases if case.source == changed_path]
          for case in edit_cases { selected_ids += [case.id] when case.id not in selected_ids }
          unresolved += [f"no Change case owns {changed_path}; its module is the explicit native-{applet_tests} scenario"] when edit_cases.is_empty()
        }
        continue
      }
    }
    if let Ok(owned) = select([changed_path]) {
      let note = if owned.native_files == [changed_path] {
        lane_note(ctx, changed_path)?
      } else {
        LaneNote(keep: true, unresolved: [], scenarios: [])
      }
      unresolved += note.unresolved
      for scenario in note.scenarios { lane_scenarios += [scenario] when scenario not in lane_scenarios }
      if note.keep {
        known_paths += [changed_path]
        unresolved += [
          f"no Change case owns {changed_path}; its shared core coverage is the explicit {core_suite_scenario_id} scenario",
        ] when Core in owned.areas
      }
    } else {
      unresolved += [f"unknown verification owner: {changed_path}"]
    }
  }
  let selection = select(known_paths)?
  for entry in catalogue(ctx, profile, selection, [f"changed {changed_path}" for changed_path in known_paths])? {
    match entry.execution {
      ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => continue
      RunCommand(_) | DocumentationCheck | Alias => {}
    }
    continue when entry.id in ["showcase/tokei/correctness", "core/lsmem/correctness", "core/lsmem/heavy-inventory", "core/lsmem/consumers", cat_byte_stream_case_id, cat_full_module_case_id, cat_external_consumers_case_id,
      "compiler/local-inference/correctness", "compiler/imported-inference/correctness", "compiler/inference-work/correctness", "compiler/frontend-retention/correctness", constraint_solver_case_id, "verification/closure-rows", "verification/worker-dag", "verification/pinned-launch", "verification/par-map", "verification/core-cases", "verification/frontend-cases", "verification/inference-measurement", "verification/inference-workloads", "verification/frozen-witnesses", tokei_corpus_case_id, tokei_adapter_case_id, laputa_adapter_case_id]
    continue when entry.id in [item.id for item in analysis_cases] or entry.id in [item.id for item in benchmark_cases]
    continue when entry.id in [case.id for case in source_edit_cases]
    continue when entry.tier == Scenario
    chosen += [entry]
    selected_ids += [entry.id] when entry.id not in selected_ids
  }
  let inventory_paths = [source_path for source_path in paths if tier == Change and source_path in formal_inventory_rust_paths]
  if (! inventory_paths.is_empty() or formal_inventory_case_id in explicit_ids) and formal_inventory_case_id not in [entry.id for entry in chosen] {
    let reasons = if inventory_paths.is_empty() { ["explicit case selection"] } else { [f"changed {source_path}" for source_path in inventory_paths] }
    chosen += [entry for entry in area_cases(ctx, profile, Formal, reasons)? if entry.id == formal_inventory_case_id]
    selected_ids += [formal_inventory_case_id] when formal_inventory_case_id not in selected_ids
  }
  let explicit_reasons = ["explicit case selection"]
  let common_entries = catalogue(ctx, profile, Selection(areas: [], native_files: []), explicit_reasons)?
  for area in all_areas() {
    for entry in area_cases(ctx, profile, area, explicit_reasons)?.extend(common_entries) {
      chosen += [entry] when entry.id not in [known.id for known in chosen]
    }
  }
  var seen_ids: List[Str] = []
  for id in explicit_ids {
    return Err(PlanError.Invalid(detail: f"duplicate case ID {id}")) when id in seen_ids
    seen_ids += [id]
    continue when ! id.starts_with("native-") or ! id.ends_with(".xsh")
    let file = id[7..]
    return Err(PlanError.Invalid(detail: f"invalid native case path {file}")) when file.starts_with("/") or ".." in file.split("/")
    let owner = select([file]) ?? { |_| return Err(PlanError.Invalid(detail: f"native case {id} has no file owner")) }
    return Err(PlanError.Invalid(detail: f"native case {id} has no file owner")) when file not in owner.native_files
    let native_path = fp"{ctx.root}/{file}"
    return Err(PlanError.Invalid(detail: f"native case {id} is missing")) when ! native_path.exists()
    let resolved_path = native_path.resolve()?
    let owned_root = ctx.root.resolve()?.display() + "/"
    return Err(PlanError.Invalid(detail: f"native case {id} escapes the owned source root")) when ! resolved_path.display().starts_with(owned_root)
    return Err(PlanError.Invalid(detail: f"native case {id} is not a file")) when ! resolved_path.is_file()
    let note = lane_note(ctx, file)?
    return Err(PlanError.Invalid(detail: unprivileged_lane_gap(file))) when ! note.keep
    for gap in note.unresolved { unresolved += [gap] when gap not in unresolved }
    for scenario in note.scenarios { lane_scenarios += [scenario] when scenario not in lane_scenarios }
    if id not in [entry.id for entry in chosen] {
      for entry in catalogue(ctx, profile, Selection(areas: [], native_files: [file]), ["explicit native file selection"])? {
        chosen += [entry] when entry.id == id
      }
    }
  }
  let resolved = resolve_selection(chosen, selected_ids, explicit_ids, tier)?
  var scenarios: List[Str] = if soundness_owners(selection.areas) and soundness_scenario_id not in explicit_ids { [soundness_scenario_id] } else { [] }
  for scenario in lane_scenarios { scenarios += [scenario] when scenario not in scenarios and scenario not in explicit_ids }
  for spec in lane_plan(ctx, profile, selection)? {
    scenarios += [spec.stage] when scenario_seconds_for_stage(spec.stage) != null and spec.stage not in explicit_ids and spec.stage not in scenarios
  }
  {...resolved, unresolved: unresolved, available_scenarios: scenarios}
}

pure product_name(product: tests.Product) -> Str {
  match product { tests.Xsh => "xsh", tests.Xsht => "xsht", tests.Xshi => "xshi" }
}

pure case_argv(execution: CaseExecution) -> List[Str] {
  match execution { RunCommand(spec) => spec.argv, DocumentationCheck => [], Alias => [], ManualFull => [], ManualPreparation(preparation) => preparation.command.argv, ManualCommand(spec) => spec.argv, ManualNative => [], ManualDocumentation => [] }
}

pure runtime_seconds(limit: CaseLimit) -> Int? {
  match limit { RuntimeSeconds(seconds) => seconds, ManualOwner => null }
}

pure limit_owner(limit: CaseLimit) -> Str {
  match limit { RuntimeSeconds(_) => "runtime", ManualOwner => "manual_owner" }
}

pure required_runtime_seconds(limit: CaseLimit) -> Result[Int, Error] {
  match limit {
    RuntimeSeconds(seconds) => seconds
    ManualOwner => Err(PlanError.Invalid(detail: "automatic command cannot use manual lifecycle policy"))
  }
}

pure compiles_only(execution: CaseExecution) -> Bool {
  match execution {
    RunCommand(spec) => spec.executable == "cargo" and spec.argv[1] in ["build", "check"]
    DocumentationCheck | Alias | ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => false
  }
}

## What a plan reports as a case's limit.
export type LimitReport = {timeout_seconds: Int?, limit_owner: Str}

## A case that only compiles runs outside every runtime budget.
export pure limit_report(entry: CatalogCase) -> LimitReport {
  if compiles_only(entry.execution) {
    {timeout_seconds: null, limit_owner: "compilation"}
  } else {
    {timeout_seconds: runtime_seconds(entry.limit), limit_owner: limit_owner(entry.limit)}
  }
}

proc inspect_plan(plan: CatalogPlan, machine: Bool) [error, io] {
  let cases = [
    {id: entry.id, tier: tier_name(entry.tier), timeout_seconds: limit_report(entry).timeout_seconds, limit_owner: limit_report(entry).limit_owner,
      reasons: entry.reasons, prerequisite_ids: entry.prerequisite_ids,
      products: [product_name(product) for product in entry.products], argv: case_argv(entry.execution)}
    for entry in plan.cases
  ]
  if machine {
    print json.encode({schema_version: 1, kind: "verification_plan", tier: tier_name(plan.tier),
      selection_complete: plan.unresolved.is_empty(), cases: cases, unresolved: plan.unresolved,
      available_scenarios: plan.available_scenarios,
      products: [product_name(product) for product in plan.products],
      full: "not_run", execution_authority: false}, pretty: true)?
    return
  }
  print f"selected {tier_name(plan.tier)} scope: {plan.cases.len()} cases; Full not run"
  for entry in plan.cases { print f"{entry.id}: {entry.reasons.join("; ")}" }
  for gap in plan.unresolved { print f"incomplete: {gap}" }
  for id in plan.available_scenarios { print f"scenario {id} not selected; request it with --case {id}" }
}

proc changed_paths(ctx: context.Context) [fs, process, env, error] -> Result[List[Str], Error] {
  let discovered = try {
    let paths = gate_source.changed_paths(ctx.root)?.utf8()?
    paths.split("\0") |> where . != ""
  }
  match discovered {
    Ok(paths) => paths
    Err(cause) => match cause {
      else => Err(PlanError.Invalid(detail: f"changed path discovery failed: {cause.message}"))
    }
  }
}

proc bind_laputa_source(ctx: context.Context, root: Str, case_id: Str) [fs, process, env, time, error, io] -> Result[Str, Error] {
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let output = fp"{scratch.host_path()?}/digest"
  let driver = applet.current_exe()?.display()
  let command = stages.command("laputa-source", ctx.target.triple, driver,
    [driver, "dev/performance/laputa_plan.xsh", "--", "--owner", ctx.root.display(), "--observe", root,
      "--observer", driver], ctx.root, {})
  match gate_execution.execute(command, 30000, output:)? {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id:, raw_status: raw)) when raw == 130
      return Err(ExecutionError.SourceUnavailable(detail: f"Laputa source inspection exited {raw}")) when raw != 0
      let digest = output.read_text()?.trim()
      return Err(ExecutionError.SourceUnavailable(detail: "invalid Laputa source digest")) when digest.byte_len() != 64
      for digit in digest {
        return Err(ExecutionError.SourceUnavailable(detail: "invalid Laputa source digest")) when digit not in "0123456789abcdef"
      }
      digest
    }
    gate_execution.TimedOut(cause) => Err(ExecutionError.TimedOut(case_id:, cause:))
    gate_execution.CouldNotExecute(cause) => Err(ExecutionError.SourceUnavailable(detail: cause.message))
  }
}

proc gate_image(ctx: context.Context, case_id: Str) [fs, process, env, time, error, io] -> Result[Str, Error] {
  let resolved = try { docker.resolve_image(ctx)? }
  match resolved {
    Ok(identity) => identity
    Err(docker.ImageError.Cancelled {raw_status: raw}) => Err(ExecutionError.Cancelled(case_id:, raw_status: raw))
    Err(stages.StageError.Failed {detail: detail, ..}) => {
      return Err(ExecutionError.Cancelled(case_id:, raw_status: 130)) when detail == "exit 130" or detail == "signal 2"
      Err(ExecutionError.Incomplete(case_id:, raw_status: 0))
    }
    Err(docker.ImageError.Unavailable {raw_status: raw}) => Err(ExecutionError.Incomplete(case_id:, raw_status: raw))
    Err(_) => Err(ExecutionError.Incomplete(case_id:, raw_status: 0))
  }
}

proc require_laputa_source(ctx: context.Context, root: Str, case_id: Str, expected: Str) [fs, process, env, time, error, io] {
  return Err(ExecutionError.SourceChanged(case_id:)) when bind_laputa_source(ctx, root, case_id)? != expected
}

proc run_laputa(ctx: context.Context, profile: tests.TestProfile, case_id: Str, root: Str, source: Str, laputa_source: Str, image: Str) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  return Err(ExecutionError.Incomplete(case_id:, raw_status: 0)) when ctx.target.os != "linux"
  let scratch = fp"{ctx.root}/.work/tmp"
  let driver = applet.current_exe()?.display()
  let command = stages.command(case_id, ctx.target.triple, driver, [
    driver, "dev/performance/laputa_plan.xsh", "--", "--case", case_id, "--owner", ctx.root.display(), "--observe", root,
    "--xsh", tests.product_path(ctx, profile, tests.Xsh).display(), "--observer", driver,
    "--xsht", tests.product_path(ctx, profile, tests.Xsht).display(), "--scratch", scratch.display(),
    @if case_id == laputa_reuse_case_id { ["--xshi", tests.product_path(ctx, profile, tests.Xshi).display()] } else { [] },
    "--image", image, "--platform", ctx.target.docker_platform,
    "--xsh-source", source, "--laputa-source", laputa_source,
  ], ctx.root, {})
  match gate_execution.execute(command, 330000)? {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id:, raw_status: raw)) when workload_cancelled(raw)
      return Err(ExecutionError.Incomplete(case_id:, raw_status: raw)) when raw == 2
      return Err(ExecutionError.Failed(case_id:, raw_status: raw)) when raw != 0
      let bindings = bind_products(ctx, profile, laputa_products(case_id), case_id, 30000000000)?
      require_source(ctx, source, case_id, 30000000000)
      require_laputa_source(ctx, root, case_id, laputa_source)
      return store_evidence(case_evidence_path(ctx, case_id), case_id, source,
        [evidence_product(ctx, tests.product_path(ctx, profile, binding.product).display(), binding.digest, binding.mode) for binding in bindings],
        ctx.target.triple, tests.profile_name(profile), laputa: {root: root, source: laputa_source})
    }
    gate_execution.TimedOut(cause) => Err(ExecutionError.TimedOut(case_id:, cause:))
    gate_execution.CouldNotExecute(cause) => Err(ExecutionError.SourceUnavailable(detail: cause.message))
  }
}

proc run_focused_workload(ctx: context.Context, profile: tests.TestProfile, source: Str,
    product: ProductObservation, image: Str, case_id: Str, case_name: Str) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  return Err(ExecutionError.Incomplete(case_id:, raw_status: 0)) when ctx.target.os != "linux"
  let xsh = tests.product_path(ctx, profile, tests.Xsh)
  let commit = gate_source.object_id(ctx.root, "HEAD")?
  let tree = gate_source.object_id(ctx.root, "HEAD^{tree}")?
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let scratch_path = scratch.host_path()?
  let output = fp"{scratch_path}/report.json"
  let config_path = fp"{scratch_path}/config.json"
  let fixtures = fp"{scratch_path}/fixtures"
  fixtures.mkdir()
  let fixture_args = if case_name == "json-n" {
    [xsh.display(), "dev/performance/consolidation-fixtures.xsh", "--", fp"{fixtures}/2048".display()]
  } else {
    [xsh.display(), "dev/performance/core-cases.xsh", "--", "--fixtures", fixtures.display(), "--case", case_name]
  }
  let fixture_command = stages.command(f"{case_id}-fixtures", ctx.target.triple, fixture_args[0], fixture_args, ctx.root, {XSH_MODULE_PATH: fp"{ctx.root}/dev"})
  match gate_execution.execute(fixture_command, 30000)? {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id:, raw_status: raw)) when raw == 130
      return Err(ExecutionError.Incomplete(case_id:, raw_status: raw)) when raw == 2
      return Err(ExecutionError.Failed(case_id:, raw_status: raw)) when raw != 0
    }
    gate_execution.TimedOut(cause) => { return Err(ExecutionError.TimedOut(case_id:, cause:)) }
    gate_execution.CouldNotExecute(cause) => { return Err(ExecutionError.ProcessFailed(case_id:, cause:)) }
  }
  let config = {
    schema: 1,
    image_id: image,
    platform: ctx.target.docker_platform,
    source_root: ctx.root.display(),
    commit: commit,
    tree: tree,
    xsh: xsh.display(),
    scratch: scratch_path.display(),
    measurement: {fixtures: fixtures.display(), output: output.display()},
    gate_binding: {source_digest: source, product_digest: product.digest, product_mode: product.mode},
  }
  config_path.write(json.encode(config)?)
  let command = stages.command(case_id, ctx.target.triple, xsh.display(), [
    xsh.display(), "dev/performance/focused.xsh", "--", "--config", config_path.display(), "--case", case_name,
  ], ctx.root, {XSH_MODULE_PATH: fp"{ctx.root}/dev"})
  match gate_execution.execute(command, 330000)? {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id:, raw_status: raw)) when workload_cancelled(raw)
      return Err(ExecutionError.Incomplete(case_id:, raw_status: raw)) when raw == 2
      return Err(ExecutionError.Failed(case_id:, raw_status: raw)) when raw != 0
      let report = try {
        let decoded = json.decode(output.read_text()?)?
        let record = decoded.require(Record)?
        let binding = record.get("gate_binding")?.require(Record)?
        let product_record = record.get("product")?.require(Record)?
        record.get("case")?.require(Str)? == case_name
          and record.get("correctness_complete")?.require(Bool)?
          and record.get("cleanup_complete")?.require(Bool)?
          and ! record.get("full_cohort_run")?.require(Bool)?
          and ! record.get("performance_complete")?.require(Bool)?
          and ! record.get("timing_complete")?.require(Bool)?
          and record.get("performance_status")?.require(Str)? == "not-measured"
          and record.get("product_source_binding")?.require(Str)? == "gate-prepared-product-bound-to-source-snapshot"
          and record.get("image_id")?.require(Str)? == image
          and binding.get("source_digest")?.require(Str)? == source
          and binding.get("product_digest")?.require(Str)? == product.digest
          and binding.get("product_mode")?.require(Int)? == product.mode
          and product_record.get("sha256")?.require(Str)? == product.digest
          and product_record.get("mode")?.require(Int)? == product.mode
      }
      match report {
        Ok(true) => {}
        Ok(false) => { return Err(ExecutionError.ResultsUnavailable(case_id:,
          detail: f"focused report did not qualify {case_name} correctness")) }
        Err(cause) => { return Err(ExecutionError.ResultsUnavailable(case_id:,
          detail: cause.message)) }
      }
      require_source(ctx, source, case_id, 30000000000)
      let current = bind_product(ctx, xsh.display(), "xsh", case_id, 30000000000)?
      return Err(ExecutionError.ProductChanged(case_id:, product: "xsh")) when current != product
      let resource_report = try {
        let decoded = json.decode(output.read_text()?)?
        let record = decoded.require(Record)?
        json.encode(record.get("resource_diagnostics")?.require(Record)?)?
      }
      let resource_text = resource_report ?? { |_|
        "unavailable"
      }
      print f"Selected scope: {case_name} correctness passed"
      print "Product source binding: gate-prepared product bound to selected source"
      print f"Resource diagnostics (diagnostic only): {resource_text}"
      print "Performance: not measured"
      print "Full cohort: not run"
      return store_evidence(case_evidence_path(ctx, case_id), case_id, source,
        [evidence_product(ctx, xsh.display(), product.digest, product.mode)], ctx.target.triple, tests.profile_name(profile))
    }
    gate_execution.TimedOut(cause) => { return Err(ExecutionError.TimedOut(case_id:, cause:)) }
    gate_execution.CouldNotExecute(cause) => { return Err(ExecutionError.ProcessFailed(case_id:, cause:)) }
  }
}

proc run_tokei_rust(ctx: context.Context, profile: tests.TestProfile, source: Str,
    xsh_product: ProductObservation, tokei_path: Str, corpus_root: Str, image: Str) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let xsh = tests.product_path(ctx, profile, tests.Xsh)
  let commit = gate_source.object_id(ctx.root, "HEAD")?
  let tree = gate_source.object_id(ctx.root, "HEAD^{tree}")?
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let scratch_path = scratch.host_path()?
  let output = fp"{scratch_path}/report.json"
  let config_path = fp"{scratch_path}/config.json"
  let tokei_product = bind_product(ctx, tokei_path, "tokei-14.0.0", tokei_scenario_case_id, 30000000000)?
  let config = {
    schema: 1,
    image_id: image,
    platform: ctx.target.docker_platform,
    source_root: ctx.root.display(),
    corpus_root: corpus_root,
    commit: commit,
    tree: tree,
    xsh: xsh.display(),
    tokei: tokei_path,
    scratch: scratch_path.display(),
    output: output.display(),
    gate_binding: {
      source_digest: source,
      xsh_digest: xsh_product.digest,
      xsh_mode: xsh_product.mode,
      tokei_digest: tokei_product.digest,
      tokei_mode: tokei_product.mode,
    },
  }
  config_path.write(json.encode(config)?)
  let command = stages.command(tokei_scenario_case_id, ctx.target.triple, xsh.display(), [
    xsh.display(), "dev/performance/tokei_scenario.xsh", "--", "--config", config_path.display(),
  ], ctx.root, {TMPDIR: fp"{ctx.root}/.work/tmp", XSH_MODULE_PATH: fp"{ctx.root}/dev"})
  match gate_execution.execute(command, 330000)? {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id: tokei_scenario_case_id, raw_status: raw)) when workload_cancelled(raw)
      return Err(ExecutionError.Incomplete(case_id: tokei_scenario_case_id, raw_status: raw)) when raw == 2
      return Err(ExecutionError.Failed(case_id: tokei_scenario_case_id, raw_status: raw)) when raw != 0
      var count_summary = ""
      let qualified = try {
        let record = json.decode(output.read_text()?)?.require(Record)?
        let binding = record.get("products")?.require(Record)?
        let xsh_record = binding.get("xsh")?.require(Record)?
        let tokei_record = binding.get("tokei")?.require(Record)?
        let corpus = record.get("corpus")?.require(Record)?
        let reference = record.get("tokei_reference")?.require(Record)?
        let reconciliation = record.get("reconciliation")?.require(Record)?
        let counts = record.get("rust_line_counts")?.require(Record)?
        let xsh_counts = counts.get("xsh")?.require(Record)?
        let tokei_counts = counts.get("tokei")?.require(Record)?
        let differences = counts.get("xsh_minus_tokei")?.require(Record)?
        var counts_valid = true
        for key in ["code", "comments", "blanks"] {
          let xsh_count = xsh_counts.get(key)?.require(Int)?
          let tokei_count = tokei_counts.get(key)?.require(Int)?
          let difference = differences.get(key)?.require(Int)?
          counts_valid = counts_valid and xsh_count >= 0 and tokei_count >= 0 and difference == xsh_count - tokei_count
        }
        count_summary = json.encode(counts)?
        record.get("case")?.require(Str)? == "tokei-rust-correctness"
          and counts_valid
          and record.get("correctness_complete")?.require(Bool)?
          and record.get("cleanup_complete")?.require(Bool)?
          and ! record.get("full_cohort_run")?.require(Bool)?
          and ! record.get("performance_complete")?.require(Bool)?
          and ! record.get("timing_complete")?.require(Bool)?
          and record.get("performance_status")?.require(Str)? == "not-measured"
          and record.get("product_bindings")?.require(Record)?.get("xsh")?.require(Str)? == "gate-prepared-and-bound-to-selected-source-snapshot"
          and record.get("product_bindings")?.require(Record)?.get("tokei")?.require(Str)? == "version-checked-binary-digest-and-mode-snapshot"
          and record.get("image_id")?.require(Str)? == image
          and record.get("source_digest")?.require(Str)? == source
          and xsh_record.get("sha256")?.require(Str)? == xsh_product.digest
          and xsh_record.get("mode")?.require(Int)? == xsh_product.mode
          and tokei_record.get("sha256")?.require(Str)? == tokei_product.digest
          and tokei_record.get("mode")?.require(Int)? == tokei_product.mode
          and corpus.get("revision")?.require(Str)? == "e7c9f3194280835c4487c2945c68d5f01ccacc8d"
          and corpus.get("files")?.require(Int)? >= 500
          and reference.get("version")?.require(Str)? == "tokei 14.0.0 compiled with serialization support: json"
          and reference.get("expected_source_commit")?.require(Str)? == "8cdd6fa3a54f8cd69442d2f00effb29aa3110353"
          and reference.get("source_provenance")?.require(Str)? == "unqualified"
          and reference.get("binary_sha256")?.require(Str)? == tokei_product.digest
          and record.get("p0_qualification")?.require(Str)? == "unqualified"
          and reconciliation.get("exact")?.require(Bool)?
      }
      match qualified {
        Ok(true) => {}
        Ok(false) => { return Err(ExecutionError.ResultsUnavailable(case_id: tokei_scenario_case_id,
          detail: "Tokei report did not qualify exact pinned-corpus correctness")) }
        Err(cause) => { return Err(ExecutionError.ResultsUnavailable(case_id: tokei_scenario_case_id,
          detail: cause.message)) }
      }
      require_source(ctx, source, tokei_scenario_case_id, 30000000000)
      let current_xsh = bind_product(ctx, xsh.display(), "xsh", tokei_scenario_case_id, 30000000000)?
      return Err(ExecutionError.ProductChanged(case_id: tokei_scenario_case_id, product: "xsh")) when current_xsh != xsh_product
      let current_tokei = bind_product(ctx, tokei_path, "tokei-14.0.0", tokei_scenario_case_id, 30000000000)?
      return Err(ExecutionError.ProductChanged(case_id: tokei_scenario_case_id, product: "tokei-14.0.0")) when current_tokei != tokei_product
      print "Selected scope: Tokei Rust corpus file sets passed"
      print f"Rust line counts: {count_summary}"
      print "Product binding: XSH gate-prepared; Tokei digest stable during this run"
      print "Tokei source provenance: unqualified; P0: not qualified"
      print "Performance: not measured"
      print "Full cohort: not run"
      return store_evidence(case_evidence_path(ctx, tokei_scenario_case_id), tokei_scenario_case_id, source,
        [evidence_product(ctx, xsh.display(), xsh_product.digest, xsh_product.mode),
          evidence_product(ctx, tokei_path, tokei_product.digest, tokei_product.mode)], ctx.target.triple, tests.profile_name(profile))
    }
    gate_execution.TimedOut(cause) => Err(ExecutionError.TimedOut(case_id: tokei_scenario_case_id, cause:))
    gate_execution.CouldNotExecute(cause) => Err(ExecutionError.ProcessFailed(case_id: tokei_scenario_case_id, cause:))
  }
}

proc focused(ctx: context.Context, tier: Tier, supplied: List[Str], ids: List[Str], output: OutputMode, laputa_root: Str?) [fs, process, env, time, error, io] {
  let source = if output == Execute { automatic_budget_ns(tier) |> bind_source(ctx, "selection", _)? } else { null }
  let selected_laputa_ids = [id for id in ids if id in laputa_case_ids]
  return Err(PlanError.Invalid(detail: "Laputa root requires an explicit case")) when laputa_root != null and selected_laputa_ids.is_empty()
  let laputa_id = if selected_laputa_ids.is_empty() { laputa_case_id } else { selected_laputa_ids[0] }
  let laputa_source = if output == Execute and laputa_root != null { bind_laputa_source(ctx, laputa_root, laputa_id)? } else { null }
  let paths = if supplied.is_empty() and ids.is_empty() { changed_paths(ctx)? } else { supplied }
  let profile = tests.execution_profile()?
  let plan = plan_paths(ctx, profile, paths, ids, tier)?
  if output == InspectStatus {
    inspect_evidence(ctx, profile, plan, laputa_root)
    if ! plan.unresolved.is_empty() { exit 2 }
    return
  }
  inspect_plan(plan, output == InspectJson)
  if ! plan.unresolved.is_empty() { exit 2 }
  return when output != Execute
  return Err(ExecutionError.Incomplete(case_id: "selection", raw_status: 0)) when plan.cases.is_empty()
  if let root = laputa_root {
    return Err(ExecutionError.Incomplete(case_id: laputa_id, raw_status: 0)) when ctx.target.os != "linux"
    let image = gate_image(ctx, laputa_id)?
    let regular_ids = [id for id in ids if id not in laputa_case_ids]
    let preparation = ["--source-digest", source ?? "", "--laputa-preparation", laputa_id, "--tier", tier_name(tier)]
    env ({XSH_TEST_IMAGE: image, XSH_TEST_IMAGE_BUILD: "0"}) {
      container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-lane", false, preparation)?)
    }
    var regular_incomplete = false
    if ! paths.is_empty() or ! regular_ids.is_empty() {
      var forwarded = ["--source-digest", source ?? "", "--tier", tier_name(tier), @paths]
      for id in regular_ids { forwarded += ["--case", id] }
      let regular = try {
        env ({XSH_TEST_IMAGE: image, XSH_TEST_IMAGE_BUILD: "0"}) {
          container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-lane", false, forwarded)?)?
        }
      }
      match regular {
        Ok(_) => {}
        Err(ExecutionError.Incomplete {..}) => regular_incomplete = true
        Err(cause) => { return Err(cause) }
      }
    }
    let external = try { run_laputa(ctx, profile, laputa_id, root, source ?? "", laputa_source ?? "", image)? }
    external?
    return Err(ExecutionError.Incomplete(case_id: "container", raw_status: 2)) when regular_incomplete
    return
  }
  let selected_core_workloads = [item for item in focused_core_workloads if item.id in ids]
  if focused_json_case_id in ids or ! selected_core_workloads.is_empty() {
    let focused_case_id = if focused_json_case_id in ids { focused_json_case_id } else { selected_core_workloads[0].id }
    let focused_case_name = if focused_case_id == focused_json_case_id { "json-n" } else { selected_core_workloads[0].name }
    return Err(PlanError.Invalid(detail: f"{focused_case_id} must run alone")) when ! paths.is_empty() or ids.len() != 1
    return Err(ExecutionError.Incomplete(case_id: focused_case_id, raw_status: 0)) when ctx.target.os != "linux"
    let image = gate_image(ctx, focused_case_id)?
    let preparation = ["--source-digest", source ?? "", "--tier", tier_name(tier), "--case", focused_case_id]
    env ({XSH_TEST_IMAGE: image, XSH_TEST_IMAGE_BUILD: "0"}) {
      container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-lane", false, preparation)?)
    }
    require_source(ctx, source ?? "", focused_case_id, 30000000000)
    let xsh = tests.product_path(ctx, profile, tests.Xsh)
    let product = bind_product(ctx, xsh.display(), "xsh", focused_case_id, 30000000000)?
    return run_focused_workload(ctx, profile, source ?? "", product, image, focused_case_id, focused_case_name)
  }
  if tokei_scenario_case_id in ids {
    return Err(PlanError.Invalid(detail: f"{tokei_scenario_case_id} must run alone")) when ! paths.is_empty() or ids.len() != 1
    return Err(ExecutionError.Incomplete(case_id: tokei_scenario_case_id, raw_status: 0)) when ctx.target.os != "linux"
    let tokei_path = env.get_or("XSH_TOKEI_REFERENCE", "")?.trim()
    let corpus_root = env.get_or("XSH_TOKEI_CORPUS_ROOT", "")?.trim()
    return Err(ExecutionError.Incomplete(case_id: tokei_scenario_case_id, raw_status: 0)) when tokei_path == "" or corpus_root == ""
    var image = ""
    env ({XSH_TEST_IMAGE_BUILD: "0"}) {
      image = gate_image(ctx, tokei_scenario_case_id)?
    }
    let preparation = ["--source-digest", source ?? "", "--tier", tier_name(tier), "--case", tokei_scenario_case_id]
    env ({XSH_TEST_IMAGE: image, XSH_TEST_IMAGE_BUILD: "0"}) {
      container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-lane", false, preparation)?)
    }
    require_source(ctx, source ?? "", tokei_scenario_case_id, 30000000000)
    let xsh = tests.product_path(ctx, profile, tests.Xsh)
    let xsh_product = bind_product(ctx, xsh.display(), "xsh", tokei_scenario_case_id, 30000000000)?
    return run_tokei_rust(ctx, profile, source ?? "", xsh_product, tokei_path, corpus_root, image)
  }
  if ctx.target.os == "linux" {
    var forwarded = ["--source-digest", source ?? "", "--tier", tier_name(tier), @paths]
    for id in ids { forwarded += ["--case", id] }
    let confinement = lane_confinement(ids)
    return container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-lane", false, forwarded, confinement:)?)
  }
  execute_plan(ctx, profile, plan, paths, source)
}

## Runs from the INT and TERM hooks while the runtime still holds the primary signal, which the hook's pre-cancel budget
## defers. It forwards the signal to the process groups this run started, so a docker client hands it to the
## container's own hook, and waits up to grace_ms for them to exit. The runtime would kill a child group 150 ms after
## forwarding, which is too soon for the Python adapters to remove their containers and release the shared leases.
## It then repairs the ownership of the mounted outputs, which the deferred repair cannot do once cancellation has begun,
## and last removes the containers this run started and verifies each removal, as a backstop that kills nothing that
## could still clean up. The host grace must exceed the grace of the hook inside the container.
export proc cancel_owned_work(ctx: context.Context, signal: Str, grace_ms = 30000) [fs, process, error, io, time] {
  let me = process.current_pid()?
  let owned = [entry for entry in process.list()? if entry.parent_pid == me and entry.status != "Z"]
  for entry in owned {
    let group_id = entry.pgrp ?? process.group_id(entry.pid) ?? 0
    let signalled = if group_id == entry.pid { process.kill_group(entry.pid, signal:) } else { process.kill(entry.pid, signal:) }
    match signalled {
      Ok(_) => {}
      Err(cause) => print f"could not signal process {entry.pid}: {cause.message}" when (cause.errno ?? 0) != 3
    }
  }
  let owned_pids = [entry.pid for entry in owned]
  let deadline = time.monotonic()? + grace_ms * 1000000
  while time.monotonic()? < deadline {
    let alive = [entry.pid for entry in process.list()? if entry.pid in owned_pids and entry.status != "Z"]
    break when alive.is_empty()
    time.sleep(100ms)
  }
  match docker.repair_mounted_outputs(ctx, after_cancellation: true) {
    Ok(_) => {}
    Err(docker.OwnershipError.Unrepaired {..}) => {}
    Err(cause) => print f"ownership repair could not run: {cause.message}"
  }
  match docker.remove_owned_containers(ctx) {
    Ok(_) => {}
    Err(cause) => print f"cancelled run could not verify its container cleanup: {cause.message}"
  }
}

## The container a request runs in. The root lane needs no network, the namespace lane swaps only its
## seccomp profile, and the cgroup lane only makes the container's own cgroup tree writable.
export pure lane_confinement(ids: List[Str]) -> docker.Confinement {
  if root_native_case_id in ids { docker.Isolated } else if namespace_native_case_id in ids { docker.Namespaces } else if cgroup_native_case_id in ids { docker.Cgroups } else { docker.Default }
}

## An adapter that stops on SIGINT exits 130 and on SIGTERM exits 143; both are cancellation, not failure.
export pure workload_cancelled(raw: Int) -> Bool {
  raw == 130 or raw == 143
}

pure automatic_budget_ns(tier: Tier) -> Int {
  match tier { Edit => 30000000000, Change => 300000000000, Scenario => 0 }
}

pure case_budget_ns(tier: Tier, seconds: Int, remaining_ns: Int, binding_ns: Int) -> Int {
  let case_ns = seconds * 1000000000 - binding_ns
  if tier == Scenario or case_ns < remaining_ns { case_ns } else { remaining_ns }
}

proc leaf_adapter(ctx: context.Context, profile: tests.TestProfile, action: Str, id: Str, paths: List[Str]) [process, error] -> Result[contract.CommandSpec, Error] {
  let xsh = applet.current_exe()?.display()
  stages.command(f"case-{action}-{id}", ctx.target.triple, xsh,
    [xsh, "dev/gate_case.xsh", "--", action, id, @paths], ctx.root,
    {TARGET: ctx.target.triple, DIST_PROFILE: tests.profile_name(profile), CARGO_TARGET_DIR: ctx.target_dir.display()})
}

## Revalidates the full selected closure, then prepares or executes only one leaf.
export proc run_case(ctx: context.Context, action: CaseAction, id: Str, paths: List[Str]) [fs, process, env, error, io] -> Result[Unit, Error] {
  let profile = tests.execution_profile()?
  let plan = plan_paths(ctx, profile, paths, [id], Change)?
  return Err(PlanError.Invalid(detail: "unresolved leaf scope")) when ! plan.unresolved.is_empty()
  let entries = [entry for entry in plan.cases |> where .id == id]
  return Err(PlanError.Invalid(detail: f"case {id} is not uniquely selected")) when entries.len() != 1
  let entry = entries[0]
  match entry.execution {
    RunCommand(spec) => {
      guard action == Prepare and spec.executable == "cargo" and spec.argv[1] == "test" else {
        return Err(PlanError.Invalid(detail: "only Cargo test harnesses require leaf preparation"))
      }
      let argv = harness_build_argv(spec.argv)
      return cargo_steps.run_build({...spec, stage: f"{spec.stage}-compile", argv: [@argv, "--message-format=json-render-diagnostics"]})
    }
    DocumentationCheck => {
      return Err(PlanError.Invalid(detail: "documentation is not a Cargo harness")) when action == Prepare
      return docs_gate(ctx, profile)
    }
    Alias | ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => { return Err(PlanError.Invalid(detail: "only a Cargo harness or the documentation check runs through a leaf adapter")) }
  }
}

## Derives the Cargo build command that compiles a harness case's test executable.
export pure harness_build_argv(argv: List[Str]) -> List[Str] {
  var build = ["cargo", "test"]
  var index = 2
  while index < argv.len() {
    let word = argv[index]
    break when word == "--"
    if word in cargo_valued_options {
      build += [word, argv[index + 1]]
      index += 2
      continue
    }
    build += [word] when word.starts_with("-")
    index += 1
  }
  cargo_steps.test_build_argv(build)
}

## Derives the arguments a harness case passes to its compiled test executable.
export pure harness_arguments(argv: List[Str]) -> List[Str] {
  var arguments: List[Str] = []
  var index = 2
  while index < argv.len() {
    let word = argv[index]
    if word == "--" {
      let literal_arguments = argv |> drop(index + 1)
      return [@arguments, @literal_arguments]
    }
    if word in cargo_valued_options {
      index += 2
      continue
    }
    arguments += [word] when ! word.starts_with("-")
    index += 1
  }
  arguments
}

## Reports whether a Rust test harness run with `argv` selects the test `id`.
## Like libtest, any positional filter can match; skips still take precedence.
## Unknown options make the run unselectable.
export pure harness_selects(id: Str, argv: List[Str]) -> Bool {
  var filters: List[Str] = []
  var exact = false
  var index = 1
  let skips: List[Str] = collect {
    while index < argv.len() {
      let word = argv[index]
      if word == "--skip" {
        return false when index + 1 >= argv.len()
        yield argv[index + 1]
        index += 2
        continue
      }
      if word == "--test-threads" {
        return false when index + 1 >= argv.len()
        index += 2
        continue
      }
      if word == "--exact" {
        exact = true
      } else if word.starts_with("--test-threads=") {
      } else if word.starts_with("-") {
        return false
      } else {
        filters += [word]
      }
      index += 1
    }
  }
  if ! filters.is_empty() {
    var matched = false
    for required in filters {
      matched = true when if exact { id == required } else { required in id }
    }
    return false when ! matched
  }
  for skipped in skips {
    return false when if exact { id == skipped } else { skipped in id }
  }
  true
}

proc prepared_harness(spec: contract.CommandSpec, output: Path, target_dir: Path) [fs, error] -> Result[contract.CommandSpec, Error] {
  var executable: Str? = null
  var finished = false
  for line in output.read_lines()? {
    continue when line.starts_with("[")
    let record = json.decode(line)?.require(Record)?
    let reason = record.get("reason")?.require(Str)?
    if reason == "build-finished" {
      return Err(PlanError.Invalid(detail: "duplicate Cargo build completion")) when finished
      finished = record.get("success")?.require(Bool)?
      return Err(PlanError.Invalid(detail: "Cargo preparation did not succeed")) when ! finished
    }
    if reason == "compiler-artifact" {
      let profile = record.get("profile")?.require(Record)?
      if profile.get("test")?.require(Bool) {
        let candidate = record.get("executable")?.require(Str?)?
        if candidate != null {
          return Err(PlanError.Invalid(detail: "multiple Cargo test harnesses selected")) when executable != null
          executable = candidate
        }
      }
    }
  }
  return Err(PlanError.Invalid(detail: "Cargo preparation omitted its test executable or completion")) when executable == null or ! finished
  let executable_path = fp"{executable}".resolve()?
  let owned = target_dir.resolve()?.display() + "/"
  return Err(PlanError.Invalid(detail: "Cargo test executable escapes owned products")) when ! executable_path.display().starts_with(owned)
  let evidence = owned + ".gate-evidence"
  if executable_path.display() == evidence or executable_path.display().starts_with(evidence + "/") {
    return Err(PlanError.Invalid(detail: "Cargo test executable uses reserved gate evidence directory"))
  }
  {...spec, executable: executable_path.display(), argv: [executable_path.display(), @harness_arguments(spec.argv)]}
}

type ProductBinding = {product: tests.Product, digest: Str, mode: Int}
type InputObservation = {output: Str, diagnostics: Str, status: Int}
enum InputObserver { ProductObserver, SourceObserver }

## Launch path for the running product observer even if Cargo relinks the on-disk binary.
export proc product_observer_program() [process, env, error] -> Result[Path, Error] {
  if system.uname()?.sysname == "Linux" { p"/proc/self/exe" } else { applet.current_exe()? }
}

proc observe_input(ctx: context.Context, observer: InputObserver, arguments: List[Str], case_id: Str, available_ns: Int) [fs, process, env, time, error, io] -> Result[InputObservation, Error] {
  return Err(ExecutionError.BudgetExpired(case_id:)) when available_ns < 1000000
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let output = fp"{scratch.host_path()?}/output"
  let diagnostics = fp"{scratch.host_path()?}/stderr"
  let executable = product_observer_program()?.display()
  let argv = match observer {
    ProductObserver => [executable, fp"{ctx.root}/dev/gate_product.xsh".display(), "--", @arguments]
    SourceObserver => [executable, fp"{ctx.root}/dev/gate_source.xsh".display(), "--", @arguments]
  }
  let command = process.command_argv(executable, argv,
    cwd: ctx.root, stdout: output, stderr: diagnostics, timeout: time.millis(available_ns / 1000000))
  let status = process.run(command) ?? { |cause|
    match cause {
      ProcessError.Timeout {..} => { return Err(ExecutionError.TimedOut(case_id:, cause:)) }
      else => { return Err(ExecutionError.ProcessFailed(case_id:, cause:)) }
    }
  }
  if ! status.exited() and ! status.signaled() {
    let message = if status.segments.is_empty() { "" } else { status.segments[0].error_message.require(Str?)? ?? "" }
    let detail = if message == "" { f"could not start {executable}" } else { message }
    match observer {
      SourceObserver => { return Err(ExecutionError.SourceUnavailable(detail:)) }
      ProductObserver => { return Err(ExecutionError.ProductUnavailable(product: arguments[0], detail:)) }
    }
  }
  let raw = status.shell_code()?
  return Err(ExecutionError.Cancelled(case_id:, raw_status: raw)) when raw == 130
  {output: output.read_text()?, diagnostics: diagnostics.read_text()?.trim(), status: raw}
}

proc bind_product(ctx: context.Context, product_path: Str, product: Str, case_id: Str, available_ns: Int) [fs, process, env, time, error, io] -> Result[ProductObservation, Error] {
  let observed = observe_input(ctx, ProductObserver, [product_path], case_id, available_ns)?
  if observed.status != 0 {
    let detail = observed.diagnostics
    return Err(ExecutionError.ProductUnavailable(product:,
      detail: if detail == "" { f"inspection exited {observed.status}" } else { detail }))
  }
  let decoded = match json.decode(observed.output) {
    Ok(value) => value
    Err(cause) => { return Err(ExecutionError.ProductUnavailable(product:, detail: cause.message)) }
  }
  let observation = decoded.require(ProductObservation) ?? { |cause| return Err(ExecutionError.ProductUnavailable(product:, detail: cause.message)) }
  return Err(ExecutionError.ProductUnavailable(product:, detail: "invalid digest")) when observation.digest.byte_len() != 64
  for digit in observation.digest {
    return Err(ExecutionError.ProductUnavailable(product:, detail: "invalid digest")) when digit not in "0123456789abcdef"
  }
  observation
}

proc bind_products(ctx: context.Context, profile: tests.TestProfile, products: List[tests.Product], case_id: Str, available_ns: Int) [fs, process, env, time, error, io] -> Result[List[ProductBinding], Error] {
  let started = time.monotonic()?
  let bindings: List[ProductBinding] = collect {
    for product in products {
      let remaining = available_ns - (time.monotonic()? - started)
      return Err(ExecutionError.BudgetExpired(case_id:)) when remaining < 1000000
      let product_path = tests.product_path(ctx, profile, product)
      let observation = bind_product(ctx, product_path.display(), product_name(product), case_id, remaining)?
      yield {product: product, digest: observation.digest, mode: observation.mode}
    }
  }
  bindings
}

proc require_products(ctx: context.Context, profile: tests.TestProfile, bindings: List[ProductBinding], case_id: Str, available_ns: Int) [fs, process, env, time, error, io] {
  let current = bind_products(ctx, profile, [binding.product for binding in bindings], case_id, available_ns)?
  var index = 0
  while index < bindings.len() {
    return Err(ExecutionError.ProductChanged(case_id:, product: product_name(bindings[index].product))) when bindings[index] != current[index]
    index += 1
  }
}

proc bind_source(ctx: context.Context, case_id: Str, available_ns: Int) [fs, process, env, time, error, io] -> Result[Str, Error] {
  let observed = observe_input(ctx, SourceObserver, [], case_id, available_ns)?
  if observed.status != 0 {
    return Err(ExecutionError.SourceUnavailable(detail:
      if observed.diagnostics == "" { f"inspection exited {observed.status}" } else { observed.diagnostics }))
  }
  let digest = observed.output.trim()
  return Err(ExecutionError.SourceUnavailable(detail: "invalid digest")) when digest.byte_len() != 64
  for digit in digest {
    return Err(ExecutionError.SourceUnavailable(detail: "invalid digest")) when digit not in "0123456789abcdef"
  }
  digest
}

proc require_source(ctx: context.Context, source: Str, case_id: Str, available_ns: Int) [fs, process, env, time, error, io] {
  return Err(ExecutionError.SourceChanged(case_id:)) when bind_source(ctx, case_id, available_ns)? != source
}

## A product a case ran against. Paths under the target directory are stored relative to it, because the
## container and the host mount that directory at different absolute paths.
export type EvidenceProduct = {path: Str, digest: Str, mode: Int, under_target: Bool}
## The Laputa checkout a case ran against.
export type LaputaBinding = {root: Str, source: Str}
type EvidenceRecord = {case: Str, source: Str, target: Str, profile: Str, products: List[EvidenceProduct], recorded_ms: Int, outside_lane: Int, laputa: LaputaBinding?}

## The verdict line of a run that left tests outside the unprivileged lane, so it cannot be read as full coverage.
export pure reduced_verdict(outside: Int) -> Str {
  f"Selected scope: passed, reduced ({outside} tests outside the lane; see {lane_scenario_ids.join(", ")})"
}

## What the recorded evidence for a case says about the current source and products.
export enum EvidenceState { Current(Int), Reduced(Int), Stale(Str), NotRun }

pure case_evidence_name(id: Str) -> Str {
  id.replace("%", with: "%25").replace("/", with: "%2F")
}

## The record a case writes when it passes.
export pure case_evidence_path(ctx: context.Context, id: Str) -> Path {
  fp"{ctx.root}/.work/gate/cases/{case_evidence_name(id)}.json"
}

# The local marker follows the checkout into a container even when every
# checkout is mounted at /work. Creation never replaces another run's marker.
proc cargo_evidence_directory(ctx: context.Context, create = false) [fs, error] -> Result[Path?, Error] {
  let marker = fp"{ctx.root}/.work/gate/cargo-owner"
  if ! marker.exists(follow_symlinks: false) {
    return null unless create
    stages.ensure_dir(marker.parent())
    let scratch = fs.tempdir_in(marker.parent())?
    let directory = scratch.host_path()?
    let pending = fp"{directory}/owner"
    pending.write(hash.sha256(directory.bytes()).hex())
    match pending.rename(to: marker, overwrite: false) {
      Ok(_) => {}
      Err(cause) => { return Err(cause) when (cause.errno ?? 0) != 17 }
    }
  }
  guard fs.stat(marker, follow_symlinks: false)?.kind == "file" else { fail "invalid Cargo evidence owner file" }
  let owner = marker.read_text()?
  guard owner.byte_len() == 64 and owner.delete("0123456789abcdef") == "" else {
    fail "invalid Cargo evidence owner ID"
  }
  # Same filesystem as Cargo's artifacts, outside the collected profiles.
  let base = fp"{ctx.target_dir}/.gate-evidence"
  let directory = fp"{base}/{owner}"
  for folder in [base, directory] {
    if folder.exists(follow_symlinks: false) {
      guard fs.stat(folder, follow_symlinks: false)?.kind == "dir" else { fail f"invalid Cargo evidence directory: {folder}" }
    } else if create {
      stages.ensure_dir(folder)
    }
  }
  directory
}

proc unlink_cargo_evidence(file: Path) [fs, error] {
  if file.exists(follow_symlinks: false) { file.unlink() }
}

proc prune_cargo_evidence(ctx: context.Context, profile: tests.TestProfile, directory: Path, plan: CatalogPlan) [fs, error] {
  let known = catalogue(ctx, profile, Selection(areas: all_areas(), native_files: []), [])?
  let names = [case_evidence_name(entry.id) for entry in known + plan.cases]
  for held in directory.glob("*")? {
    # No recursive deletes, symlink traversal, or lookups outside this owner.
    if held.name() not in names and fs.stat(held, follow_symlinks: false)?.kind == "file" {
      held.unlink()
    }
  }
}

pure full_evidence_path(ctx: context.Context) -> Path {
  fp"{ctx.root}/.work/gate/full.json"
}

## Binds an observed product to where either side of the container boundary can find it again.
export pure evidence_product(ctx: context.Context, location: Str, digest: Str, mode: Int) -> EvidenceProduct {
  let prefix = ctx.target_dir.display() + "/"
  if location.starts_with(prefix) {
    {path: location[prefix.byte_len()..], digest: digest, mode: mode, under_target: true}
  } else {
    {path: location, digest: digest, mode: mode, under_target: false}
  }
}

pure evidence_product_path(ctx: context.Context, product: EvidenceProduct) -> Str {
  if product.under_target { f"{ctx.target_dir}/{product.path}" } else { product.path }
}

## Writes the record for a case that passed.
export proc store_evidence(record_path: Path, id: Str, source: Str, products: List[EvidenceProduct], target: Str, profile: Str, outside_lane = 0, laputa: LaputaBinding? = null, cargo_original: EvidenceProduct? = null) [fs, time, error] -> Result[Unit, Error] {
  let directory = record_path.parent()
  if ! directory.exists() { directory.mkdir() }
  let record: EvidenceRecord = EvidenceRecord(case: id, source:, target:, profile:, products:, recorded_ms: time.now(), outside_lane:, laputa:)
  let encoded = if let original = cargo_original {
    json.encode({...record, cargo_original: original})?
  } else {
    json.encode(record)?
  }
  record_path.write_atomic(encoded)
}

## Compares a stored record with the current source and products.
export proc evidence_state(ctx: context.Context, record_path: Path, id: Str, current_source: Result[Str, Error], profile: Str, laputa: LaputaBinding? = null) [fs, process, env, time, error, io] -> Result[EvidenceState, Error] {
  return NotRun when ! record_path.exists()
  let loaded = try { json.decode(record_path.read_text()?)? }
  let data = loaded ?? { |cause| return Stale(f"unreadable record: {cause.message}") }
  let record = data.require(EvidenceRecord) ?? { |cause| return Stale(f"unreadable record: {cause.message}") }
  let cargo_original = (data.require(Record)?.get("cargo_original") ?? null).require(EvidenceProduct?) ?? {
    |cause| return Stale(f"unreadable Cargo product: {cause.message}")
  }
  return Stale("record belongs to another case") when record.case != id
  return Stale(f"target changed: {record.target} to {ctx.target.triple}") when record.target != ctx.target.triple
  return Stale(f"profile changed: {record.profile} to {profile}") when record.profile != profile
  match current_source {
    Ok(digest) => { return Stale("source changed") when digest != record.source }
    Err(cause) => { return Stale(f"source unavailable: {cause.message}") }
  }
  if let ran = record.laputa {
    guard let seen = laputa else { return Stale("Laputa checkout not observed; pass --laputa-root") }
    return Stale("Laputa root changed") when seen.root != ran.root
    return Stale("Laputa source changed") when seen.source != ran.source
  }
  var required = record.products
  if let original = cargo_original {
    let owner = cargo_evidence_directory(ctx) ?? { |cause| return Stale(f"Cargo evidence unavailable: {cause.message}") }
    guard let directory = owner else { return Stale("missing Cargo evidence owner") }
    let retained = evidence_product(ctx, fp"{directory}/{case_evidence_name(id)}".display(), original.digest, original.mode)
    return Stale("missing retained Cargo harness binding") when retained not in record.products
    let location = evidence_product_path(ctx, original)
    # Only an absent transient artifact is allowed; a replacement at the
    # original path must still match what actually executed.
    let available = try { fp"{location}".exists(follow_symlinks: false)? }
    match available {
      Ok(true) => { required = [original, @required] }
      Ok(false) => {}
      Err(cause) => { return Stale(f"product unavailable: {location}: {cause.message}") }
    }
  }
  for product in required {
    let location = evidence_product_path(ctx, product)
    let observed = try { bind_product(ctx, location, location, id, 30000000000)? }
    match observed {
      Ok(value) => { return Stale(f"product changed: {location}") when value.digest != product.digest or value.mode != product.mode }
      Err(cause) => { return Stale(f"product unavailable: {location}: {cause.message}") }
    }
  }
  return Reduced(record.outside_lane) when record.outside_lane > 0
  Current(record.recorded_ms)
}

## Renders an evidence state for the status view.
export proc evidence_label(state: EvidenceState) [time, error] -> Result[Str, Error] {
  match state {
    Current(recorded_ms) => f"current (passed {time.format(recorded_ms * 1000000, "%Y-%m-%d %H:%M:%S", utc: true)?} UTC)"
    Reduced(outside) => f"reduced (passed with {outside} tests outside the lane)"
    Stale(reason) => f"stale ({reason})"
    NotRun => "not run"
  }
}

proc inspect_evidence(ctx: context.Context, profile: tests.TestProfile, plan: CatalogPlan, laputa_root: Str?) [fs, process, env, time, error, io] {
  let source = try { bind_source(ctx, "status", 30000000000)? }
  for entry in plan.cases {
    var observed: LaputaBinding? = null
    if entry.id in laputa_case_ids and laputa_root != null {
      let digest = try { bind_laputa_source(ctx, laputa_root, entry.id)? }
      match digest {
        Ok(value) => observed = {root: laputa_root, source: value}
        Err(cause) => { print f"{entry.id}: stale (Laputa source unavailable: {cause.message})"; continue }
      }
    }
    let state = evidence_state(ctx, case_evidence_path(ctx, entry.id), entry.id, source, tests.profile_name(profile), laputa: observed)?
    print f"{entry.id}: {evidence_label(state)?}"
  }
  for gap in plan.unresolved { print f"incomplete: {gap}" }
  let full = evidence_state(ctx, full_evidence_path(ctx), full_evidence_id, source, tests.profile_name(profile))?
  print f"Full: {evidence_label(full)?}"
}

## The host account native tests run as inside the gate container, with its private home and temporary directory.
export type NativeUser = {uid: Int, gid: Int, home: Path, temp: Path}

## Creates the private scratch of the host account named by `HOST_UID` and `HOST_GID`; `null` when the gate does not run as root on Linux.
export proc native_user(ctx: context.Context) [fs, process, env, error, io] -> Result[NativeUser?, Error] {
  return null when ctx.target.os != "linux" or unix.id()?.euid != 0
  let uid = env.get("HOST_UID")?.trim() as Int
  let gid = env.get("HOST_GID")?.trim() as Int
  guard uid > 0 and gid >= 0 else {
    return Err(stages.StageError.Failed(stage: "native-user", target: ctx.target.triple,
      detail: "native tests require a non-root host UID and GID"))
  }
  let scratch = fp"{ctx.root}/.work/tmp/native-tests-{uid}-{gid}"
  let home = fp"{scratch}/home"
  let temp = fp"{scratch}/tmp"
  stages.execute(stages.command("native-user-scratch", ctx.target.triple, "setpriv",
    ["setpriv", f"--reuid={uid}", f"--regid={gid}", "--clear-groups", "/bin/mkdir", "-p",
      scratch.display(), home.display(), temp.display()], ctx.root, {}))
  stages.execute(stages.command("native-user-scratch-mode", ctx.target.triple, "setpriv",
    ["setpriv", f"--reuid={uid}", f"--regid={gid}", "--clear-groups", "/bin/chmod", "u=rwx,go=,g-s",
      scratch.display(), home.display(), temp.display()], ctx.root, {}))
  stages.execute(stages.command("native-user-config-root", ctx.target.triple, "setpriv",
    ["setpriv", f"--reuid={uid}", f"--regid={gid}", "--clear-groups", "/bin/touch", fp"{scratch}/xsht-config.ini".display()], ctx.root, {}))
  NativeUser(uid:, gid:, home:, temp:)
}

pure lane_excluded_tests() -> List[Str] {
  var excluded: List[Str] = [@gate_lane.root_tests, @gate_lane.namespace_tests, @gate_lane.cgroup_tests]
  for exclusion in gate_lane.lane_exclusions {
    excluded += exclusion.tests
  }
  excluded
}

type LaneNote = {keep: Bool, unresolved: List[Str], scenarios: List[Str]}

pure other_platform_tests() -> List[Str] {
  let ids: List[Str] = collect {
    for exclusion in gate_lane.lane_exclusions {
      yield @exclusion.tests when exclusion.missing == gate_lane.other_platform
    }
  }
  ids
}

proc lane_note(ctx: context.Context, file: Str) [fs, error] -> Result[LaneNote, Error] {
  let untouched = LaneNote(keep: true, unresolved: [], scenarios: [])
  return untouched when ctx.target.os != "linux"
  let excluded = [id for id in lane_excluded_tests() if id.starts_with(f"{file}::") and id not in other_platform_tests()]
  return untouched when excluded.is_empty()
  let not_applicable = [id for id in other_platform_tests() if id.starts_with(f"{file}::")].len()
  let declared = [line for line in fp"{ctx.root}/{file}".read_text()?.split("\n") if line.starts_with("test ")].len() - not_applicable
  var scenarios: List[Str] = []
  scenarios += [root_native_case_id] when ! [id for id in excluded if id in gate_lane.root_tests].is_empty()
  scenarios += [namespace_native_case_id] when ! [id for id in excluded if id in gate_lane.namespace_tests].is_empty()
  scenarios += [cgroup_native_case_id] when ! [id for id in excluded if id in gate_lane.cgroup_tests].is_empty()
  return LaneNote(keep: false, unresolved: [unprivileged_lane_gap(file)], scenarios:) when declared == excluded.len()
  let remaining = declared - excluded.len()
  let routes = if scenarios.is_empty() { "" } else { f"; {scenarios.join(" and ")} cover the ones that need root, namespaces or a cgroup of their own" }
  LaneNote(keep: true, unresolved: [f"{file}: {excluded.len()} of {declared} native tests are outside the unprivileged Linux lane, so the case runs only the other {remaining}{routes}"], scenarios:)
}

pure unprivileged_lane_gap(file: Str) -> Str {
  f"{file} has no test the unprivileged Linux lane can run; {lane_scenario_ids.join(", ")} run the ones that need root, namespaces or a cgroup of their own"
}

pure as_native_user(account: NativeUser?, spec: contract.CommandSpec) -> contract.CommandSpec {
  if let owner = account {
    {...spec, executable: "setpriv",
      argv: ["setpriv", f"--reuid={owner.uid}", f"--regid={owner.gid}", "--clear-groups", @spec.argv],
      environment: {HOME: owner.home.display(), TMPDIR: owner.temp.display(),
        XDG_CACHE_HOME: fp"{owner.home}/.cache".display()}}
  } else {
    spec
  }
}

# Gives the native user the container's own cgroup tree. A cgroup with processes cannot pass controllers on, so they
# all move to a leaf first. A listed process may have ended; if one stays, the kernel refuses the controllers.
proc delegate_cgroup(ctx: context.Context, account: NativeUser?) [fs, process, error, io] {
  guard let owner = account else {
    return Err(stages.StageError.Failed(stage: "native-user-cgroup", target: ctx.target.triple,
      detail: "only the gate container can delegate its cgroup"))
  }
  let root = p"/sys/fs/cgroup"
  let leaf = fp"{root}/gate"
  leaf.mkdir(parents: false)
  for pid in fp"{root}/cgroup.procs".read_lines()? {
    let _ = fp"{leaf}/cgroup.procs".write(pid)
  }
  fp"{root}/cgroup.subtree_control".write("+cpu +memory")
  stages.execute(stages.command("native-user-cgroup", ctx.target.triple, "chown",
    ["chown", f"{owner.uid}:{owner.gid}", root.display(), fp"{root}/cgroup.procs".display(),
      leaf.display(), fp"{leaf}/cgroup.procs".display()], ctx.root, {}))
}

proc hand_to_native_user(ctx: context.Context, account: NativeUser?, directory: Path) [process, error, io] {
  if let owner = account {
    stages.execute(stages.command("native-user-scratch-owner", ctx.target.triple, "chown",
      ["chown", f"{owner.uid}:{owner.gid}", directory.display()], ctx.root, {}))
  }
}

proc execute_case_command(ctx: context.Context, profile: tests.TestProfile, entry: CatalogCase, command: contract.CommandSpec,
    reader_argv: List[Str], source: Str, products: List[ProductBinding], harness: Str?, harness_binding: ProductObservation?,
    retained_path: Path?, native: NativeUser?, case_started: Int, available_ns: Int) [fs, process, env, time, error, io] -> Result[Int, Error] {
  let reader_xsh = reader_argv[0]
  let seconds = required_runtime_seconds(entry.limit)?
  var outside_lane = 0
  var selected_command = command
  var selected_ids: List[Str] = []
  var result_runner: Str? = null
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let events = fp"{scratch.host_path()?}/native-events.jsonl"
  let cases_file = fp"{scratch.host_path()?}/selected-cases.json"
  let xsht = tests.product_path(ctx, profile, tests.Xsht).display()
  let native_command = command.executable == xsht
  if native_command { hand_to_native_user(ctx, native, scratch.host_path()?) }
  if command.executable == xsht and command.argv.len() == 3 and command.argv[1] == "test" {
    let output = fp"{scratch.host_path()?}/native-ids"
    let discovery_ns = available_ns - (time.monotonic()? - case_started)
    return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when discovery_ns < 1000000
    let listing = as_native_user(native, {...command, argv: [command.executable, "test", "--list-json", command.argv[2]]})
    let discovery = process.command_argv(listing.executable, listing.argv, cwd: listing.cwd,
      env: listing.environment, stdout: output, timeout: time.millis(gate_execution.limit_ms(seconds, discovery_ns)?))
    let status = process.run(discovery) ?? { |cause|
      match cause {
        ProcessError.Timeout {..} => { return Err(ExecutionError.TimedOut(case_id: entry.id, cause:)) }
        else => { return Err(ExecutionError.ProcessFailed(case_id: entry.id, cause:)) }
      }
    }
    let raw = status.shell_code()?
    return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when raw == 130
    return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
    return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when ! status.ok
    require_products(ctx, profile, products, entry.id, available_ns - (time.monotonic()? - case_started))
    require_source(ctx, source, entry.id, available_ns - (time.monotonic()? - case_started))
    let text = output.read_text() ?? { |cause| return Err(ExecutionError.DiscoveryUnavailable(case_id: entry.id, detail: cause.message)) }
    let decoded = match json.decode(text) {
      Ok(value) => value
      Err(cause) => { return Err(ExecutionError.DiscoveryUnavailable(case_id: entry.id, detail: cause.message)) }
    }
    let ids = decoded.require(List[Str]) ?? { |cause| return Err(ExecutionError.DiscoveryUnavailable(case_id: entry.id, detail: cause.message)) }
    return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when ids.is_empty()
    var seen: List[Str] = []
    for id in ids {
      if "::" not in id {
        if id.starts_with(command.argv[2]) and id.ends_with(".xsh") {
          let remaining = available_ns - (time.monotonic()? - case_started)
          if remaining >= 1000000 {
            let check = as_native_user(native, {...command, argv: [command.executable, "check", id]})
            let _ = gate_execution.execute(check, gate_execution.limit_ms(seconds, remaining)?)?
          }
        }
        return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0))
      }
      return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when command.argv[2] not in id or id in seen
      seen += [id]
    }
    let in_lane = if ctx.target.os == "linux" { [id for id in seen if id not in lane_excluded_tests()] } else { seen }
    let not_applicable = if ctx.target.os == "linux" { [id for id in seen if id in other_platform_tests()].len() } else { 0 }
    let outside = seen.len() - in_lane.len() - not_applicable
    outside_lane = outside
    print f"lane scope: {outside} of {seen.len() - not_applicable} native tests need a capability the unprivileged Linux lane lacks; they are not selected" when outside > 0
    if in_lane.is_empty() and ! seen.is_empty() {
      print f"lane scope: every selected native test is outside the unprivileged Linux lane; request one of {lane_scenario_ids.join(", ")} for the ones a container can run"
    }
    return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when in_lane.is_empty()
    selected_ids = in_lane
    result_runner = "xsht"
  } else if command.executable == xsht and command.argv.len() == 4 and command.argv[1] == "test" and command.argv[2] == "--exact" {
    selected_ids = [command.argv[3]]
    result_runner = "xsht"
  } else if command.executable == xsht and command.argv.len() > 2 and command.argv[1] == "test" {
    var index = 2
    while index < command.argv.len() {
      return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when command.argv[index] != "--exact-id" or index + 1 >= command.argv.len()
      selected_ids += [command.argv[index + 1]]
      index += 2
    }
    result_runner = "xsht"
  }
  if let executable = harness {
    let discovery_output = fp"{scratch.host_path()?}/cargo-discovery.jsonl"
    let discovery_ns = available_ns - (time.monotonic()? - case_started)
    return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when discovery_ns < 1000000
    let discovery = {...command, stage: f"{entry.id}-discovery",
      argv: [@command.argv, "--list", "--format", "json", "-Z", "unstable-options"]}
    match gate_execution.execute(discovery, gate_execution.limit_ms(seconds, discovery_ns)?, output: discovery_output)? {
      gate_execution.Finished(status) => {
        let raw = status.shell_code()?
        return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when raw == 130
        return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when ! status.ok
      }
      gate_execution.TimedOut(cause) => { return Err(ExecutionError.TimedOut(case_id: entry.id, cause:)) }
      gate_execution.CouldNotExecute(cause) => { return Err(ExecutionError.ProcessFailed(case_id: entry.id, cause:)) }
    }
    let current = bind_product(ctx, executable, executable, entry.id, available_ns - (time.monotonic()? - case_started))?
    return Err(ExecutionError.ProductChanged(case_id: entry.id, product: executable)) when current != harness_binding
    require_products(ctx, profile, products, entry.id, available_ns - (time.monotonic()? - case_started))
    require_source(ctx, source, entry.id, available_ns - (time.monotonic()? - case_started))
    let names_output = fp"{scratch.host_path()?}/cargo-ids"
    let discovery_reader = {...command, stage: f"{entry.id}-discovery-results", executable: reader_xsh,
      argv: [@reader_argv, "--runner", "cargo",
        "--events", discovery_output.display(), "--discover-cargo"]}
    let remaining = available_ns - (time.monotonic()? - case_started)
    return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when remaining < 1000000
    match gate_execution.execute(discovery_reader, gate_execution.limit_ms(seconds, remaining)?, output: names_output)? {
      gate_execution.Finished(status) => {
        return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when ! status.exited() and ! status.signaled()
        let raw = status.shell_code()?
        return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when raw == 130
        return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when ! status.ok
      }
      gate_execution.TimedOut(cause) => { return Err(ExecutionError.TimedOut(case_id: entry.id, cause:)) }
      gate_execution.CouldNotExecute(cause) => { return Err(ExecutionError.ResultsUnavailable(case_id: entry.id, detail: cause.message)) }
    }
    selected_ids = names_output.read_lines() ?? { |cause| return Err(ExecutionError.DiscoveryUnavailable(case_id: entry.id, detail: cause.message)) }
    return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when selected_ids.is_empty()
    for id in selected_ids {
      return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: 0)) when ! harness_selects(id, command.argv)
    }
    result_runner = "cargo"
    selected_command = {...command, argv: [@command.argv, "--format", "json", "-Z", "unstable-options", "--report-time"]}
  }
  if ! selected_ids.is_empty() {
    match cases_file.write(json.encode(selected_ids)?) {
      Ok(_) => {}
      Err(cause) => { return Err(ExecutionError.DiscoveryUnavailable(case_id: entry.id, detail: cause.message)) }
    }
    if result_runner == "xsht" {
      selected_command = {...command, argv: [command.executable, "test", "--exact-ids-file", cases_file.display(), "--events-jsonl", events.display()]}
    }
  }
  let execution_ns = available_ns - (time.monotonic()? - case_started)
  return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when execution_ns < 1000000
  let limit = gate_execution.limit_ms(seconds, execution_ns)?
  if entry.id == cgroup_native_case_id { delegate_cgroup(ctx, native) }
  let launched = if native_command and entry.id != root_native_case_id { as_native_user(native, selected_command) } else { selected_command }
  let outcome = gate_execution.execute(launched, limit, output: if result_runner == "cargo" { events } else { null })?
  match outcome {
    gate_execution.Finished(status) => {
      let raw = status.shell_code()?
      return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when raw == 130
      return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when (entry.id in [item.id for item in core_pipeline_cases] or entry.id in [item.id for item in core_standalone_trace_cases] or entry.id == frontend_scenario_case_id) and raw == 143
      return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when (entry.id in [item.id for item in core_pipeline_cases] or entry.id in [item.id for item in core_standalone_trace_cases] or entry.id == frontend_scenario_case_id) and raw == 2
      let failed_child = raw != 0 and (raw != 2 or result_runner == "cargo")
      if ! selected_ids.is_empty() {
        let arguments = [@reader_argv,
          "--runner", result_runner ?? "", "--events", events.display(), "--child-status", f"{raw}",
          "--cases-json", cases_file.display(), @if outside_lane > 0 { ["--outside-lane", f"{outside_lane}"] } else { [] }]
        let remaining = available_ns - (time.monotonic()? - case_started)
        if remaining < 1000000 {
          return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when failed_child
          return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
          return Err(ExecutionError.BudgetExpired(case_id: entry.id))
        }
        let reconcile = {...command, stage: f"{entry.id}-results", executable: reader_xsh, argv: arguments}
        match gate_execution.execute(reconcile, gate_execution.limit_ms(seconds, remaining)?)? {
          gate_execution.Finished(result) => {
            if ! result.exited() and ! result.signaled() {
              return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when failed_child
              return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
              let message = if result.segments.is_empty() { "could not start result reconciliation" } else { result.segments[0].error_message.require(Str?)? ?? "could not start result reconciliation" }
              return Err(ExecutionError.ResultsUnavailable(case_id: entry.id, detail: message))
            }
            let result_raw = result.shell_code()?
            return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: result_raw)) when result_raw == 130
            return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when failed_child
            return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
            return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: result_raw)) when ! result.ok
          }
          gate_execution.TimedOut(cause) => {
            return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when failed_child
            return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
            return Err(ExecutionError.TimedOut(case_id: entry.id, cause:))
          }
          gate_execution.CouldNotExecute(cause) => {
            return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when failed_child
            return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2
            return Err(ExecutionError.ResultsUnavailable(case_id: entry.id, detail: cause.message))
          }
        }
      }
      return Err(ExecutionError.Incomplete(case_id: entry.id, raw_status: raw)) when raw == 2 and command.executable == xsht and command.argv[1] == "test"
      return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw)) when ! status.ok
      if let executable = harness {
        guard let retained = retained_path else {
          return Err(ExecutionError.ProductUnavailable(product: executable, detail: "missing Cargo evidence directory"))
        }
        match fp"{executable}".hardlink(at: retained) {
          Ok(_) => {}
          Err(cause) => {
            return Err(ExecutionError.ProductUnavailable(product: executable,
              detail: f"Cargo evidence requires hard links in the target filesystem: {cause.message}"))
          }
        }
        let current = bind_product(ctx, retained.display(), executable, entry.id, available_ns - (time.monotonic()? - case_started))?
        return Err(ExecutionError.ProductChanged(case_id: entry.id, product: executable)) when current != harness_binding
      }
      require_products(ctx, profile, products, entry.id, available_ns - (time.monotonic()? - case_started))
      require_source(ctx, source, entry.id, available_ns - (time.monotonic()? - case_started))
    }
    gate_execution.TimedOut(cause) => { return Err(ExecutionError.TimedOut(case_id: entry.id, cause:)) }
    gate_execution.CouldNotExecute(cause) => { return Err(ExecutionError.ProcessFailed(case_id: entry.id, cause:)) }
  }
  outside_lane
}

# Kache's `cargo` collects unused build output after every Cargo command, and a
# harness it removes can link to other bytes later, which makes the evidence of
# the cases that ran it stale. The first harness step of a run still collects.
pure collection_environment(prepared: Map[Str]) -> Map[Str] {
  return {} when prepared.is_empty()

  {KACHE_CARGO_GC: "0"}
}

## Executes a selected plan under its declared runtime limits. An incomplete case does not stop the cases after it.
export proc execute_plan(ctx: context.Context, profile: tests.TestProfile, plan: CatalogPlan, paths: List[Str], expected_source: Str?) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let reader_xsh = applet.current_exe()?.display()
  let reader_argv = [reader_xsh, fp"{ctx.root}/dev/performance/cli/results.xsh".display(), "--"]
  var first_limit_ns = automatic_budget_ns(plan.tier)
  for entry in plan.cases {
    match entry.execution {
      RunCommand(_) | DocumentationCheck => {
        first_limit_ns = required_runtime_seconds(entry.limit)? * 1000000000
        break
      }
      Alias | ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => {}
    }
  }
  let initial_ns = if plan.tier == Scenario or first_limit_ns < automatic_budget_ns(plan.tier) { first_limit_ns } else { automatic_budget_ns(plan.tier) }
  let source_started = time.monotonic()?
  let source = bind_source(ctx, "source", initial_ns)?
  if let expected = expected_source {
    return Err(ExecutionError.SourceChanged(case_id: "selection")) when source != expected
  }
  let source_ns = time.monotonic()? - source_started
  print "compilation: preparing selected executable products outside the runtime budget"
  let planned_commands: List[contract.CommandSpec] = collect {
    for entry in plan.cases {
      if let .RunCommand(spec) = entry.execution { yield spec }
    }
  }
  tests.run_commands(focused_product_builds(ctx, profile, plan.products, planned_commands)?)
  let prepare_cargo = ![spec for spec in planned_commands if spec.executable == "cargo" and spec.argv[1] == "test"].is_empty()
  let cargo_evidence = if prepare_cargo { cargo_evidence_directory(ctx, create: true)? } else { null }
  if let owner = cargo_evidence { prune_cargo_evidence(ctx, profile, owner, plan) }
  var native: NativeUser? = null
  var native_prepared = false
  let binding_started = time.monotonic()?
  let products = bind_products(ctx, profile, plan.products, "products", initial_ns - source_ns)?
  var binding_ns = source_ns + time.monotonic()? - binding_started
  var remaining_ns = automatic_budget_ns(plan.tier) - (if plan.tier == Scenario { 0 } else { binding_ns })
  var harnesses: Map[Str] = {}
  var harness_bindings: Map[ProductObservation] = {}
  var incomplete_ids = []
  var incomplete_status = 0
  for entry in plan.cases {
    case_evidence_path(ctx, entry.id).remove()
    let retained_path = if let owner = cargo_evidence { fp"{owner}/{case_evidence_name(entry.id)}" } else { null }
    if let retained = retained_path { unlink_cargo_evidence(retained) }
    var recorded = false
    defer {
      if ! recorded {
        if let retained = retained_path { unlink_cargo_evidence(retained) }
      }
    }
    var commands: List[contract.CommandSpec] = []
    var outside_lane = 0
    var compiled = false
    var harness: Str? = null
    match entry.execution {
      RunCommand(spec) => {
        if spec.executable == "cargo" and spec.argv[1] == "test" {
          let key = harness_build_argv(spec.argv).join("\0")
          var reusable = null
          if let Ok(executable) = harnesses.get(key) {
            if fp"{executable}".exists(follow_symlinks: false) {
              reusable = executable
            } else {
              # Pruned artifacts must be prepared by Cargo again. Never run
              # the evidence link or treat a present changed binary as a hit.
              harness_bindings = {cached_path: value for {key: cached_path, value} in harness_bindings if cached_path != executable}
            }
          }
          if let executable = reusable {
            commands = [{...spec, executable: executable, argv: [executable, @harness_arguments(spec.argv)]}]
            harness = executable
          } else {
            stages.ensure_dir(fp"{ctx.root}/.work/tmp")
            let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
            let output = fp"{scratch.host_path()?}/cargo.jsonl"
            print f"compilation: preparing {entry.id} outside the runtime budget"
            let prepare = leaf_adapter(ctx, profile, "prepare", entry.id, paths)?
            let status = env (collection_environment(harnesses)) {
              process.run(process.command_argv(prepare.executable, prepare.argv,
                cwd: prepare.cwd, env: prepare.environment, stdout: output))?
            }
            let raw = status.shell_code()?
            return Err(ExecutionError.Cancelled(case_id: entry.id, raw_status: raw)) when raw == 130
            if ! status.ok {
              print f"cargo preparation failed: {entry.id} raw_status={raw}"
              let reader = stages.command("cargo-diagnostics", ctx.target.triple, reader_xsh,
                [@reader_argv, "--runner", "cargo", "--events", output.display(), "--cargo-diagnostics"], ctx.root, {})
              match gate_execution.execute(reader, 5000) {
                Ok(.Finished(reader_status)) => {
                  print "Cargo diagnostics could not be read" when ! reader_status.ok
                }
                Ok(.TimedOut(_)) => print "Cargo diagnostics could not be read: reader timed out"
                Ok(.CouldNotExecute(_)) | Err(_) => print "Cargo diagnostics could not be read"
              }
              return Err(ExecutionError.Failed(case_id: entry.id, raw_status: raw))
            }
            let prepared = prepared_harness(spec, output, ctx.target_dir)?
            harnesses[key] = prepared.executable
            commands = [prepared]
            harness = prepared.executable
          }
        } else if spec.executable == "cargo" and spec.argv[1] in ["build", "check"] {
          print f"compilation: {entry.id} outside the runtime budget"
          env (collection_environment(harnesses)) { tests.run_commands([spec]) }
          compiled = true
        } else {
          commands = [spec]
        }
      }
      DocumentationCheck => commands = [leaf_adapter(ctx, profile, "execute", entry.id, paths)?]
      Alias => {}
      ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => { return Err(PlanError.Invalid(detail: "manual request in focused execution")) }
    }
    if compiled {
      let started = time.monotonic()?
      let available_ns = required_runtime_seconds(entry.limit)? |> case_budget_ns(entry.tier, _, remaining_ns, binding_ns)
      binding_ns = 0
      require_products(ctx, profile, products, entry.id, available_ns)
      require_source(ctx, source, entry.id, available_ns - (time.monotonic()? - started))
      let elapsed = time.monotonic()? - started
      return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when elapsed > available_ns
      remaining_ns -= elapsed when entry.tier != Scenario
    }
    for command in commands {
      let case_started = time.monotonic()?
      let available_ns = case_budget_ns(entry.tier, required_runtime_seconds(entry.limit)?, remaining_ns, binding_ns)
      binding_ns = 0
      return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when available_ns < 1000000
      require_products(ctx, profile, products, entry.id, available_ns)
      require_source(ctx, source, entry.id, available_ns - (time.monotonic()? - case_started))
      var harness_binding: ProductObservation? = null
      if let executable = harness {
        let observed = bind_product(ctx, executable, executable, entry.id, available_ns - (time.monotonic()? - case_started))?
        harness_binding = observed
        if let Ok(previous) = harness_bindings.get(executable) {
          return Err(ExecutionError.ProductChanged(case_id: entry.id, product: executable)) when previous != observed
        } else {
          harness_bindings[executable] = observed
        }
      }
      if command.executable == tests.product_path(ctx, profile, tests.Xsht).display() and ! native_prepared {
        native = native_user(ctx)?
        native_prepared = true
      }
      let result = execute_case_command(ctx, profile, entry, command, reader_argv, source, products, harness, harness_binding,
        retained_path, native, case_started, available_ns)
      let case_elapsed = time.monotonic()? - case_started
      remaining_ns -= case_elapsed when entry.tier != Scenario
      match result {
        Ok(outside) => {
          return Err(ExecutionError.BudgetExpired(case_id: entry.id)) when case_elapsed > available_ns
          outside_lane = outside
        }
        Err(ExecutionError.Incomplete {case_id: id, raw_status: raw}) => {
          print f"incomplete: {id} raw_status={raw}"
          incomplete_status = raw when incomplete_ids.is_empty()
          incomplete_ids += [id]
        }
        Err(cause) => { return Err(cause) }
      }
    }
    continue when entry.id in incomplete_ids
    match entry.execution {
      RunCommand(_) | DocumentationCheck => {
        print reduced_verdict(outside_lane) when outside_lane > 0
        var bound = [evidence_product(ctx, tests.product_path(ctx, profile, binding.product).display(), binding.digest, binding.mode) for binding in products]
        var cargo_original: EvidenceProduct? = null
        if let executable = harness {
          let observed = harness_bindings.get(executable)?
          guard let retained = retained_path else {
            return Err(ExecutionError.ProductUnavailable(product: executable, detail: "missing Cargo evidence path"))
          }
          bound += [evidence_product(ctx, retained.display(), observed.digest, observed.mode)]
          cargo_original = evidence_product(ctx, executable, observed.digest, observed.mode)
        }
        store_evidence(case_evidence_path(ctx, entry.id), entry.id, source, bound, ctx.target.triple, tests.profile_name(profile), outside_lane:, cargo_original:)
        recorded = true
      }
      Alias | ManualFull | ManualPreparation(_) | ManualCommand(_) | ManualNative | ManualDocumentation => {}
    }
  }
  return Err(ExecutionError.Incomplete(case_id: incomplete_ids.join(", "), raw_status: incomplete_status)) when ! incomplete_ids.is_empty()
}

## Parses authority before entering Docker or launching any verification command.
export proc execute(ctx: context.Context, requested: List[Str]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  present(execute_request(ctx, requested))
}

proc present(result: Result[Unit, Error]) [error, io] -> Result[Unit, Error] {
  match result {
    Ok(_) => return
    Err(PlanError.Invalid {detail: detail}) => { print f"invalid gate plan: {detail}"; exit 2 }
    Err(ExecutionError.Failed {case_id: id, raw_status: raw}) => { print f"failed: {id} raw_status={raw}"; exit 1 }
    Err(ExecutionError.TimedOut {case_id: id, cause: cause}) => { print f"incomplete: {id} timed out: {cause.message}"; exit 2 }
    Err(ExecutionError.BudgetExpired {case_id: id}) => { print f"incomplete: runtime budget exhausted before {id}"; exit 2 }
    Err(ExecutionError.Cancelled {case_id: id, raw_status: raw}) => { print f"cancelled: {id} raw_status={raw}"; exit 130 }
    Err(ExecutionError.Incomplete {case_id: id, raw_status: raw}) => { print f"incomplete: {id} raw_status={raw}"; exit 2 }
    Err(ExecutionError.DiscoveryUnavailable {case_id: id, detail: detail}) => { print f"incomplete: {id} discovery unavailable: {detail}"; exit 2 }
    Err(ExecutionError.ResultsUnavailable {case_id: id, detail: detail}) => { print f"incomplete: {id} results unavailable: {detail}"; exit 2 }
    Err(ExecutionError.ProductChanged {case_id: id, product: product}) => { print f"incomplete: {id} product changed: {product}"; exit 2 }
    Err(ExecutionError.ProductUnavailable {product: product, detail: detail}) => { print f"incomplete: product {product} unavailable: {detail}"; exit 2 }
    Err(ExecutionError.SourceChanged {case_id: id}) => { print f"incomplete: {id} source changed"; exit 2 }
    Err(ExecutionError.SourceUnavailable {detail: detail}) => { print f"incomplete: source unavailable: {detail}"; exit 2 }
    Err(docker.ImageError.InvalidIdentity {detail: detail}) => { print f"incomplete: image unavailable: {detail}"; exit 2 }
    Err(docker.ImageError.Unavailable {raw_status: raw}) => { print f"incomplete: image unavailable: raw_status={raw}"; exit 2 }
    Err(docker.ImageError.Cancelled {raw_status: raw}) => { print f"cancelled: image inspection raw_status={raw}"; exit 130 }
    Err(ExecutionError.ProcessFailed {case_id: id, cause: cause}) => { print f"failed: {id} execution_error={cause.message}"; exit 1 }
    Err(stages.StageError.Failed {stage: stage, target: target, detail: detail}) => { print f"failed: {stage} target={target} execution_error={detail}"; exit 1 }
    Err(stages.StageError.MissingTool {tool: tool}) => { print f"failed: missing tool {tool}"; exit 1 }
    Err(cause) => { print f"failed: {cause.message}"; exit 1 }
  }
}

## Maps a container exit status to the corresponding gate result.
export proc container_status(status: Status) [error] -> Result[Unit, Error] {
  let raw = status.shell_code()?
  return Err(ExecutionError.Cancelled(case_id: "container", raw_status: raw)) when raw == 130
  return Err(ExecutionError.Incomplete(case_id: "container", raw_status: raw)) when raw == 2
  return Err(ExecutionError.Failed(case_id: "container", raw_status: raw)) when ! status.ok
}

## Executes a gate request and returns its failure to the caller.
export proc execute_request(ctx: context.Context, requested: List[Str]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let request = parse_request(requested)?
  match request {
    Full => {
      let profile = tests.execution_profile()?
      let _ = full_plan(ctx, profile)?
      if ctx.target.os == "linux" {
        return container_status(docker.run_internal_status({...ctx, profile: tests.profile_name(profile)}, "gate-full", true, [])?)
      }
      return batch(ctx, request)
    }
    Focused(tier, paths, ids, output, laputa_root) => return focused(ctx, tier, paths, ids, output, laputa_root)
  }
}

## Internal focused execution validates the same request and closure before effects.
export proc lane(ctx: context.Context, requested: List[Str]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  present(lane_request(ctx, requested))
}

proc lane_request(ctx: context.Context, requested: List[Str]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let expected_source = if ! requested.is_empty() and requested[0] == "--source-digest" {
    return Err(PlanError.Invalid(detail: "missing source digest")) when requested.len() < 2
    requested[1]
  } else { null }
  let incoming = if expected_source != null { requested[2..] } else { requested }
  let laputa_preparation = ! incoming.is_empty() and incoming[0] == "--laputa-preparation"
  return Err(PlanError.Invalid(detail: "Laputa preparation requires a case ID")) when laputa_preparation and incoming.len() < 2
  let arguments = if laputa_preparation { incoming[2..] } else { incoming }
  match parse_request(arguments)? {
    Full => { return Err(PlanError.Invalid(detail: "focused dispatch cannot request Full")) }
    Focused(tier, supplied, ids, output, laputa_root) => {
      return Err(PlanError.Invalid(detail: "Laputa case must run through host dispatch")) when laputa_root != null
      let paths = if supplied.is_empty() and ids.is_empty() and ! laputa_preparation { changed_paths(ctx)? } else { supplied }
      let profile = tests.execution_profile()?
      if laputa_preparation {
        let prep_case_id = incoming[1]
        return Err(PlanError.Invalid(detail: "Laputa preparation requires a known case ID")) when prep_case_id not in laputa_case_ids
        return Err(PlanError.Invalid(detail: "Laputa preparation accepts only its case ID and tier")) when ! paths.is_empty() or ! ids.is_empty()
      }
      let selected_ids = if laputa_preparation { [incoming[1]] } else { ids }
      let plan = plan_paths(ctx, profile, paths, selected_ids, tier)?
      inspect_plan(plan, output == InspectJson)
      if ! plan.unresolved.is_empty() { exit 2 }
      return when output != Execute
      return Err(ExecutionError.Incomplete(case_id: "selection", raw_status: 0)) when plan.cases.is_empty()
      return execute_plan(ctx, profile, plan, paths, expected_source)
    }
  }
}
