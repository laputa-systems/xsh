# Runtime alias verification repair

The review baseline is `ff5a21f81a55f4757e7deb9d17fe5a69625a4c06`, compared with
consolidation baseline `0dc9cff7c2b16e4c201adb3abca11d7ebda8e1f4`.
The repaired and compiled source pin is `fa01e77e0b01f3d4acd4f9432016d1fd76464873`.
The evidence-only descendant adds receipts without changing those compiled inputs.
The repair changes only indexed argument verification and its regression tests.
It changes no language type, API, module format, runtime lease, or execution route.

## Confirmed failure

A checked Bool value passed through 400 immutable aliases fails indexed preparation
before this repair. The final expression is `let result: Bool = identity(a400)`.
Every alias has a flat Bool type. The committed
`generic_calls_accept_flat_immutable_alias_chains` test generates the complete source.

The test failed before the production change with
`IrBuildError.construct = full_ir_verification` and detail
`generic call type materialization exceeds its work bound`.
Exactly one test was selected and failed.

`driver_local_let_source` scanned and charged every earlier step for each alias.
`checked_slot_type` separately repeated defining-writer proofs.
Recursive initializer traversal also counted aliases against the structural depth limit.

The repair searches backward to the nearest matching writer or invalidating barrier.
Argument verification follows immutable aliases iteratively and records declaration checks.
It proves the initializer independently before applying those checks in reverse order.
Driver annotations retain their slot-type and runtime-validation checks.
A visited set rejects repeated owner and instruction pairs.
Existing structural depth limits and aggregate materialization budgets remain unchanged.

The production delta is 157 added and 218 removed lines, net minus 61.
The two regression tests add 66 lines. These counts exclude this evidence document.
No timing, throughput, memory, or binary-size improvement is claimed.

## Verification

Verification uses pinned x86_64 Linux musl image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`.
The isolated build uses kache, mold, four Cargo jobs, four CPUs, and an 8 GiB limit.
Cargo runs offline with the locked dependencies and the repository musl target flags.
The build command is
`cargo test --locked --offline --target x86_64-unknown-linux-musl -p xsh --lib --no-run --message-format=json`.
The final build emits no compiler warnings or errors.
This is a debug test build, not a release or production warnings-denied gate.

The resulting library harness passes 49 distinct selected tests.
Overlapping selectors are counted once in that total.

| Selector | Passed |
|---|---:|
| `full_verifier_` | 28 |
| `generic --skip sema::` | 29 |
| `user_schemes_execute_after_frontend_drop_on_both_routes` | 1 |
| `builtin_templates_execute_checked_calls_after_frontend_drop_on_both_routes` | 1 |
| `symbolic_substitution_charges_cloned_type_and_row_evidence` | 1 |
| `substitutions_share_one_type_materialization_budget` | 1 |
| `runtime_captures_keep` | 1 |
| `full_indexed_layouts_keep_hot_rows_compact` | 1 |

The long-chain regression covers 400 annotated and unannotated aliases in drivers
and function bodies. Each program executes with both normal and forced-frame routes
and produces Bool false. The cycle regression changes an existing parameter-read slot,
preserves instruction ownership, and requires the alias-cycle diagnostic.

The verifier group includes forged driver-local evidence, initializer annotations,
unsigned runtime validation, stale slot identities, and cross-program identities.
All selectors select at least one test. `git diff --check` passes.

An initial broader `generic` selection also included a checker-owned failure in
`sema::check::call::generic_alias_call_tests::unresolved_generic_call_reports_its_inference_failure`.
It expects `generic call instantiation failed: argument contains a recovery type`
and receives `material type needs an annotation`. The checker owner receives that finding.
No checker code or expectation changes in this repair.
A temporary-module test initially lacked a writable `/work/.work/tmp` mount.
It passes with the repository scratch directory mounted writable.

## Review scope and limits

The review covers the inference lineage in Full IR schemes, schema encoding,
semantic pools, lowering, module exports, binding identities, and evaluator ownership.
It checks quantified evidence ownership, independent caller and callee scopes,
substitution budgets, nested row lacks, and generic body facts.
It also checks call target and argument evidence, exact module export types,
initialized-value identity under namespace collisions, frontend disposal,
erased parameter and return handling, retained-byte tables, and UInt route metadata.
The process operand path continues to use `LoweredRunOperands` from consolidation.
No additional soundness defect was confirmed by source inspection.

A suspected producer-lease retention cycle was ruled out for the proposed witness.
`owned_streams` already owns each producer until its resource scope ends.
`release_owned_streams` cancels the producer, and cancellation releases its namespace
lease before pruning binding values. Re-preparing with a still-owned unconsumed
stream does not establish a new retention defect. No lease changes are justified.

This review and the focused checks do not replace successor canonical, native,
corpus, resource, binary-size, platform, or performance acceptance.
Those gates remain with the integrator. No performance gate runs in this repair.

## Preserved receipts

The [source qualification](receipts/source-qualification.txt) records direct byte
comparisons with the repaired code pin, source timestamps, and the build completion result.
The preserved build command uses the original isolated worktree and scratch paths.
No build or test runs occur while preserving these receipts.

The raw receipts are retained without edits:

- [Initial failing alias regression](receipts/regression-red.log).
- [Successful build command](receipts/build-command.sh),
  [Cargo stdout](receipts/build.stdout.jsonl), and [Cargo stderr](receipts/build.stderr.log).
- [Final verifier group](receipts/final-full_verifier_.log),
  [runtime generic group](receipts/final-runtime-generic.log), and
  [long-chain execution regression](receipts/final-generic_calls_accept_flat_immutable_alias_chains.log).
- [User schemes after frontend disposal](receipts/final-user_schemes_execute_after_frontend_drop_on_both_routes.log)
  and [builtin templates after frontend disposal](receipts/final-builtin_templates_execute_checked_calls_after_frontend_drop_on_both_routes.log).
- [Symbolic clone budget](receipts/final-symbolic_substitution_charges_cloned_type_and_row_evidence.log)
  and [aggregate materialization budget](receipts/final-substitutions_share_one_type_materialization_budget.log).
- [Capture identity](receipts/final-runtime_captures_keep.log) and
  [hot-row layout](receipts/final-full_indexed_layouts_keep_hot_rows_compact.log).
- [Failed broad generic selection](receipts/failed-broad-generic.log) and
  [independently failing checker diagnostic](receipts/failed-checker-diagnostic-exact.log).

The initial red receipt uses the first unannotated-alias regression.
The final source pin contains the expanded regression and the cycle test.
The failed broad selection retains both its environment failure and checker failure.
The later runtime generic receipt records the successful writable-scratch run.
