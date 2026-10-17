#!/bin/sh
set -eu
harness=/target/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
for selector in sema::check::module_driver::tests::module_index_distinguishes_concrete_generic_and_dynamic_keys sema::check::module_driver::tests::recursive_inferred_parameters_share_provisional_types_in_both_orders sema::check::module_driver::tests::recursive_parameters_are_solved_without_caller_evidence runtime::eval::indexed::full::tests::generic_calls_accept_flat_immutable_alias_chains runtime::eval::indexed::full::tests::full_verifier_rejects_cyclic_generic_argument_aliases; do
  "$harness" --exact "$selector" --nocapture
done
