# Concrete module error-return parity

Code checkpoint `5fade8ca13aec6cc5b9b10c01108003e23edc426`, tree
`487c25862b6da788ff2e3625befd115071ce4f12`, restores existing concrete exports.
The branch is `campaign/typing-dev-module-parity-20261016`, based on
`a808eb4d8cf630105f84ca66f1ac6a174401e85d`. The worktree is
`/home/josh/d/laputa-systems/xsh/.work/wt/typing-dev-module-parity`.
All candidate checks below used this code and test content before its commit.
The evidence commit adds no source or test changes.

## Failure and contract

`Err(...)` expressions represent their absent success arm as `Unknown`.
Callable finalization tried to generalize that ordinary body fact even when
the signature had no binders. Generalization rejected the fact as a recovery
type, so finalization omitted a valid exported function signature.
Importers then reported `check.unknown-method` for the missing export.

The repair collects symbolic body and tail facts only for quantified
signatures. Signature generalization and closed call substitutions keep their
existing checks. Quantified body failures still fail. The patch adds three
production lines and changes no API, type layout, dependency, or effect rule.
The existing layout test passes.

The existing SPEC already defines the restored behavior. In
[the module contract](../../../../../docs/templates/SPEC.md#33-modules),
“Exports are reached only through the namespace” includes exported functions.
[Error families](../../../../../docs/templates/SPEC.md#410-errors) preserve
family identity through imports. The repair introduces no SPEC change.

## Fail-first comparison

The exact new native selector is:

```text
tests/xsh/rank1-inference.xsh::rank1_concrete_module_error_branches_retain_callable_signatures
```

The test checks a concrete exported proc with success and error branches,
a concrete exported pure returning only `Err`, runtime error propagation,
and rejection of a string passed to an integer parameter.

The composition parser built from `18df5d9b3186fc6f1f5afa1be024210fae5d0543`
fails the new test with unknown-method errors for both exports.
The [old result](native-old.stdout) retains the failing diagnostics.
The [reference result](native-reference.stdout) passes the same test.

The reference products are the qualified process-source-order verification
build from `50f54522cfe512417dbe67665c6e70c9fb770d74`, tree
`d61c6ad1b50b21e9ddd4b0c86f9203d1655bd7fc`.
Their qualification is retained on main at
`dev/consolidation/evidence/process-source-order-50f54522c/README.md`.
The actual products used here match its hashes:

| Product | SHA-256 |
|---|---|
| xsh | `d817ed7e8e43e5b7db5670068eb6fe76186178416233360aa535a5d07b5917af` |
| xsht | `f2efdc4b440b3c12cfc79ad803c94fa9179164cde9563d3b74c856c0f10c8693` |

## Candidate checks

The [Rust outputs](rust/) retain 113 passing selections:

| Selector | Passed |
|---|---:|
| `full_verifier_` | 27 |
| `generic_pure_module_exports_reject_payloads` | 1 |
| `sema::constraints::tests::` | 49 |
| `sema::schemes::tests::` | 10 |
| `sema::check::module_driver::tests::` | 24 |
| `symbolic_substitution_charges_cloned_type_and_row_evidence` | 1 |
| `full_indexed_layouts_keep_hot_rows_compact` | 1 |

The new exact Rust selector is
`sema::constraints::tests::monomorphic_callable_does_not_generalize_absent_result_arms`.
The existing call-only-binder rejection also passes in the constraint group.

The existing lib harness is:

```text
.work/target-typing-dev-module-parity/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
```

Its SHA-256 is
`45ec11c4988cca0bfa6de85f086b5a4426a725c104e4830daf1715a8eb7b11e0`.
The path is relative to the parity worktree.
Root independently runs the new exact selector against this harness.
The [root result](root-review.stdout) records one pass with 879 filtered out.
Root accepts code checkpoint `5fade8ca1` in isolation after this check and source review.

The [capability file](native-capability.stdout) passes seven native tests.
The [rank-1 file](native-rank1.stdout) passes fourteen, including the new test.
Existing rejection of unresolved nongeneric material and unsupported quantified
bodies remains covered. These are 21 native tests, not the full native suite.

The [product build](products.stderr) builds the actual candidate xsh and xsht.
[Production warning denial](warning-denial.stderr) passes with
`cargo rustc --locked --offline --target x86_64-unknown-linux-musl -p xsh --lib -- -D warnings`.

The candidate parser runs [the direct docs.generate wrapper](render-docs.xsh)
with those same candidate tools and exits 0.
Its [stdout](docs.stdout) and [stderr](docs.stderr) are empty.
The generated documents remain unchanged, and the code worktree was clean
when the code commit was made. This closes the original dev/docs import failure.

## Reproduction

The retained scripts use the preserved worktree and disposable scratch under
its `.work/` directory. Run them with Bash from the parity worktree.
The pinned image is
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`.
Builds use kache, mold, four CPUs, 8 GiB, and the shared Cargo lock.
Native checks use the shared native lock. The comparison and docs wrapper use
two CPUs and 2 GiB. Every container disables network access.

```sh
proof=dev/consolidation/winddown/evidence/typing-dev-module-parity-5fade8ca1
bash "$proof/compare-native.sh"
bash "$proof/build-lib.sh"
bash "$proof/run-rust.sh"
bash "$proof/build-products.sh"
bash "$proof/warning-deny.sh"
bash "$proof/run-native.sh"
bash "$proof/run-docs.sh"
```

No release build, full-suite gate, or performance measurement ran for this
repair. Build and test durations in raw logs are ordinary command output,
not performance evidence. Root accepts this isolated repair. Main integration
waits for the campaign integration boundary.
