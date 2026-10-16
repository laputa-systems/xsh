# Rank-1 pure composition acceptance

The implementation is isolated at code commit `18df5d9b3186fc6f1f5afa1be024210fae5d0543`, tree `f75cd00757922ddf57b3812a3975e80adad34d54`, based on `8475984a9ce1e8dbc987a8cf409f0747583c4878`.

A quantified pure body may now compose a parameter read or required field projection through direct calls to statically selected quantified pure functions. Each call has one required parameter and one positional argument. The body still has one expression tail and cannot use a monomorphic or dynamic call. [`SPEC.md`](../../../../../docs/SPEC.md) records this rule.

The checker generalizes call substitutions with callable and body facts, then rejects call-only type or row binders. The verifier checks callee substitution keys in the callee scope and symbolic evidence in the caller scope. It checks substituted arguments and results against checked body facts. It also checks nested row-lacks requirements and charges cloned symbolic types against the materialization work budget. Ground calls keep their existing materialization path.

The native witness in [`rank1-inference.xsh`](../../../../../tests/xsh/rank1-inference.xsh) composes `identity(name_of(value))` through exported pure helpers. It exercises both import orders, independent `Int` and `Str` instantiations, and a missing-field error. The baseline log at `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/logs/composition-native/stdout` records unresolved type and row evidence. That initial fixture also lacked required module documentation. The checked fixture includes it.

## Verification

Checks ran in the pinned Linux musl image `sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`, offline, with kache and mold. Debug and warning-denied builds used four CPUs and 8 GiB. Native tests used four CPUs, 8 GiB, no network, and the shared native-suite lock.

- The focused Rust runner is `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/run-focused-rust-group.sh`. It passed 27 `full_verifier_` tests and seven focused sema, verifier, and layout tests. The selectors and outputs are in `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/logs/focused-rust-group/`.
- The additional Rust selectors were `generic_pure_module_exports_reject_payloads`, `callable_body_generalization_rejects_call_only_binders`, `generic_call_resolution_counts_fresh_evidence_separately_from_scheme_instantiation`, `row_evidence_rejects_any_and_call_instantiations_require_valid_evidence`, `call_instantiation_checks_nested_record_row_requirements`, `symbolic_substitution_charges_cloned_type_and_row_evidence`, and `full_indexed_layouts_keep_hot_rows_compact`.
- The native runner is `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/run-native-slice.sh`. Its four invocations passed 22 tests: seven capability tests, 13 rank-1 tests, and two size-literal controls. The summary and outputs are in `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/native-final/`.
- The warning-denied command was `cargo rustc --locked --offline --target x86_64-unknown-linux-musl -p xsh --lib -- -D warnings`. It exited successfully with no diagnostics. The runner is `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/run-production-warning-deny.sh`. Its output is `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/production-warning-deny/cargo.stderr.log`.
- The debug xsh and xsht products rebuilt without warnings. The build log is `/home/josh/d/laputa-systems/xsh/.work/tmp/typing-composition-debug/logs/debug-products/cargo.stderr.log`.
- The changed rule matches in `docs/templates/SPEC.md` and rendered `docs/SPEC.md`. The docs renderer was not run because `make docs` builds release products.

Qualification ran on the candidate diff atop base `8475984a9`. The tested diff was committed unchanged as `18df5d9b3`. No source edits followed. The worktree was clean after commit. The commit records the exact qualified source diff.

## Layout and limits

`FullRowArgument` grows by four bytes, from 12 to 16 bytes, to store a caller row-tail binder. `FullStore::retained_bytes` counts row-argument capacity using `size_of::<FullRowArgument>()`. No separate counter was added. The code commit changes 13 files by 1,929 additions and 208 deletions. The native fixture adds 52 lines.

This slice adds composition for one-argument direct calls to quantified pure functions. It does not add generic callable values, generic proc bodies, runtime inference, or broader solver behavior. No performance or corpus result was measured.
