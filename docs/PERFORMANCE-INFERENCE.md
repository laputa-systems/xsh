# Inference evidence

Reference for the inference completion contract, capability evidence, corpus
views, and retained annotations. Open residuals are tickets in [work/tickets](../work/tickets).
Earlier implementation notes remain in Git history.

## Completion contract

Complete one rank-1 type, row, and effect system across ordinary XSH programs.
The [SPEC](SPEC.md) owns language behavior. [Architecture](ARCHITECTURE.md)
owns the checker, scheme, verifier, and prepared-execution boundaries.

- Infer private and exported pure, proc, and stream interfaces independently
  of callers. Preserve parameter labels, defaults, rest arguments, schemas,
  visibility, callable kinds, and written capability bounds.
- Solve recursive components monomorphically before generalization. Reject
  infinite types and polymorphic recursion. Higher-rank inference is excluded.
- Support ordinary bodies through the same constraint and elaboration path.
  Branches, patterns, loops, mutation, containers, wrappers, comprehensions,
  resource scopes, cleanup, and delayed work cannot retain a generic whitelist.
- Preserve reusable schemes through immutable aliases, imports, callable
  selection, factories, and structural values where rank-1 typing permits them.
  Callback parameters remain monomorphic within each invocation.
- Generalize only variables independent of shared mutable or resource state.
  Fresh activation-local accumulators can use enclosing parameters. Live
  producer instances retain one monomorphic item type and one cleanup owner.
- Infer returns, yielded items, null joins, and empty payloads without choosing
  `Any`. Preserve proc completion envelopes, nested Results, Bool statement
  semantics, propagation destinations, and source-selected conversions.
- Compose callback and recursive effects. Preserve explicit bounds and the
  established charge sites for defaults, defers, signal hooks, and stream pulls.
  Capturing an error does not erase other effects or delayed obligations.
- Retain coherent builtin overload relationships as sealed requirements.
  Discharge them at concrete calls without rechecking bodies, caller training,
  open instance search, new coercions, or source-spelling exceptions.
- Preserve unique record labels, lacks constraints, container invariance,
  nominal domains, validated types, and flow-fact invalidation. External `Any`
  requires explicit schema validation and cannot invent a callable contract.
- Lower each generic body once. Prepared invocation carries checked evidence
  without solver state, frontend borrows, runtime overload search, or a second
  executor. Immutable exported schemes remain independent of clients.
- Independently verify binders, actual producers, substitutions, layouts,
  captures, effects, and ownership. Matching forged metadata cannot certify
  itself. Resource exhaustion remains deterministic and fails closed.
- Tooling consumes published checker facts. Source migration preserves
  elaboration, source order, bytes, errors, and cleanup, and is idempotent.
  Remove superseded restrictions and migration-only paths after caller checks.

No new public syntax, production dependency, persistent cache format, public
trait system, runtime inference fallback, native backend, or Lean proof campaign
is part of this completion scope.

### Required evidence

Every capability family below needs metadata checks, execution after frontend
disposal, and a negative control that fails for its intended reason. Cover both
ordinary and forced indexed execution. A malformed-IR control starts from a
valid fixture and changes the intended invariant.

Generate equivalent programs for alpha renaming, import order, independent
declaration order, aliases, named arguments, defaults, descriptors, helper
extraction, and explicit versus inferred types. Preserve actual source meaning
when an annotation selects a conversion, nominal domain, or public promise.

Extend the existing soundness/reference tests with an independent test-only
solver for the supported type, row, and effect core. Compare generated problems
at fixed seeds for success, failure, and schemes modulo renaming. Include
rollback, generalization, effect substitution, row constraints, and mutations
that demonstrate a wrong solver result is detected.

Classify each retained annotation by its actual cause. Intentional contracts,
source elaboration, missing information, genuine ambiguity, and excluded
higher-rank requirements can justify retention. Missing in-scope inference
remains open work. Reclassify the historical 758 Proc restrictions and compare
the 202 effect clauses by dependency component. Preserve the frozen and current
cohort denominators below.

Compare selected erasures jointly with meaningful core and isolated Laputa
behavior witnesses. Check interfaces, operations, errors, output, side-effect
order, stream pulls, and cleanup. The old concrete private contract must remain
a valid instance of its inferred scheme. Keep annotation-only erasure separate
from source rewrites. A targeted pass does not establish corpus equivalence.

Close correctness only after every required family and in-scope failure class
has current integrated-source evidence. Use the current verification owners in
[Testing](TESTING.md). Historical receipts do not qualify a changed compiler.

## Deferred performance qualification

All performance work and readiness checks are currently deferred. These
requirements remain for an owner-authorized resumption.

| Metric | Budget relative to the frozen reference |
|---|---|
| Unchanged annotated source, cold frontend/preparation median | Reference + max(5% of reference, 1 ms) |
| Cold frontend/preparation p95 | Reference + max(10% of reference, 2 ms) |
| Peak process memory and retained typing data, separately | Reference + max(10% of reference, 2 MiB) |
| Reduced versus annotated equivalent, median frontend cost | Annotated cost + max(20% of annotated cost, 2 ms) |
| Existing monomorphic runtime median | Reference + max(5% of reference, 1 ms) |

Use source-qualified baseline and candidate products in the same pinned
environment. Cold means a fresh process without an in-process frontend cache.
Record OS page-cache state separately and do not drop host caches.
Use at least 100 interleaved completed invocations per cold distribution and
five interleaved runs per runtime workload. Report median and p95 for cold
cost, and median, minimum, and range for runtime cost.

Keep phase CPU, wall time, preparation, runtime, retained data, allocation
traffic, peak process RSS, and cgroup peaks separate. Bracket measurements with
both readiness checks and reject contaminated windows. Differences within the
observed spread are inconclusive. Allow up to three independent admitted
windows for an unresolved budget before withholding qualification.

Use fixed 64, 128, 256, and 512-unit alias, dependency, row, composition,
producer, recursive-effect, module-diamond, and finite-overload families.
Retain the 400-alias and semantic-depth controls separately. For fixed-size
output per unit, normalized work must not exceed `3 * previous + 128` per
doubling. Normalize only by independently counted emitted type/evidence size.
Report raw work and growing output size too.

Count constraints, representative and occurs visits, level adjustments, row
labels, instantiations, candidate tests, watcher wakeups, effect edges, body
checks, evidence nodes, and diagnostic work. Bound repeated work per output
node rather than claiming the whole solver is linear from union-find alone.
Retain runtime and product-size accounting for both ground and generic code.

## G3 capability matrix

This table records evidence for the completion contract above. Every
test below is a native `tests/xsh/` test unless it names a Rust test. Names omit
the `test_full_inference_` prefix inside `tests/xsh/full-inference-*.xsh`. A row
lists a positive witness that executes after frontend disposal and a negative
that fails for its specific cause.

| Row | Positive witnesses | Negative witnesses | Recorded limits |
|---|---|---|---|
| Callable kinds | `callables`: `imported_generic_alias_instantiates_int_str_bool`, `private_generic_calls_infer_independent_instances`; `procedures`: `proc_branches_keep_one_int_or_str_result`; `producers`: `unannotated_generic_stream_infers_items_and_closes_early` | `callables`: `explicit_effect_bound_rejects_callback_laundering`; `producers`: `stream_rejects_incompatible_yield_types`; `typed-callables`: `test_typed_callable_fits_the_dynamic_handle_of_its_kind` | Malformed written annotations are covered by the parser and checker suites, not by a G3 witness. |
| Body composition | `bodies`: `body_patterns_guards_and_while`, `body_record_map_set_updates_and_comprehensions`, `body_try_retry_and_captured_error`, `managed_resource_scope_with_only_returns_releases_resources`, `captures_a_computed_lookup_table`; `callables`: `generic_bodies_compose_rows_results_optionals_and_loops`; `defaults`: `defaults_and_rest_parameters_keep_body_relationships` | `bodies`: `body_rejects_non_indexable_instance`, `body_rejects_incompatible_generic_branch`; `callables`: `ordering_rejects_operands_outside_its_domain`, `negation_rejects_operands_outside_its_domain`; `procedures`: `only_proc_completions_convert_error_payloads`; `diagnostic-cascades`: one diagnostic per rejected body | A `proc` statement call cannot use a `pure` callback that returns `Unit`; discard with `let _ =`. Generic negation does not accept `UInt`. A `pure` function has no proc-style `Err(Str)` conversion. |
| Callable values | `callables`: `callable_values_in_records_keep_the_outer_scheme`, `unannotated_conditional_selection_infers_one_callable`; `callable-lists`: `callable_list_generalizes_its_outer_relationship`; `captured-callables`: `returned_generic_callable_uses_immutable_capture`; `typing-imported-pure`: `test_imported_callables_pass_directly_as_arguments_to_generic_callees`, `test_imported_callable_arguments_keep_their_module_environment` | `callables`: `private_module_callables_remain_inaccessible`, `dynamic_callable_does_not_gain_a_signature`, `unannotated_callback_parameter_is_monomorphic_across_calls`; `callable-relays`: `conditional_selection_rejects_incompatible_callables`; `callable-lists`: `callable_list_rejects_an_incompatible_shared_contract`; `safety`: `mutable_callable_binding_keeps_one_instance`; `diagnostic-cascades`: `test_failed_callback_call_does_not_reject_later_valid_calls` | An exported callable alias needs an explicit contract (SPEC 9.4). A callback parameter is monomorphic within one call (rank-1). |
| Recursion | `recursive-components`: `self_recursive_scc_generalizes_after_checking`, `mutual_recursive_scc_is_declaration_order_independent`, `recursive_proc_preserves_independent_result_instances`, `recursive_pure_indexes_a_generic_receiver`; `producers`: `recursive_returns_are_inferred_monotype_per_component` | `safety`: `recursive_infinite_type_is_rejected`, `polymorphic_recursion_is_rejected`; `recursive-components`: `recursive_peer_callback_requirements_remain_independent` | Earlier forwarding-composition probes emitted quadratically growing output because each scheme retained its callee's applications. Current scaling remains unqualified; the reductions are in the Git history of `full-inference-campaign.md`. |
| Effects | `callables`: `callback_effects_flow_through_lazy_producers`; `effect-union`: `imported_effect_union_preserves_promised_bounds_and_independent_types`; `recursive-components`: `recursive_peer_retains_callback_effects`; `stream-effects`: `stream_effect_is_lazy_through_returned_alias`; `defaults`: `stream_default_effect_is_charged_at_creation` | `callables`: `explicit_effect_bound_rejects_callback_laundering`; `effect-union`: `imported_effect_union_keeps_unknown_dynamic_effects_rejected`, `imported_effect_union_reports_a_missing_capability`; `stream-effects`: `inferred_stream_effect_alias_rejects_empty_bound`; `bodies`: `body_retry_delay_requires_time_effect`; `safety`: `returned_callable_keeps_its_effect_obligation` | None recorded. |
| Streams | `producers`: `recursive_stream_keeps_independent_lazy_item_contexts`, `mutual_streams_share_yield_cells_before_generalizing`; `callable-relays`: `imported_generic_stream_alias_retains_its_scheme_and_lazy_order`; `defaults`: `stream_default_runs_at_first_pull_and_closes_on_stop`; `bodies`: `body_yield_delegation_closes_nested_streams` | `producers`: `live_producer_keeps_its_item_type_monomorphic`; `safety`: `live_producer_keeps_one_incompatible_item_type`, `generic_alias_does_not_duplicate_a_resource_handle`, `iteration_stream_failure_preserves_pull_order_and_cleanup` | None recorded. |
| Rows and locals | `defaults`: `nested_row_projection_preserves_open_fields`; `safety`: `activation_local_mutable_accumulator_is_generic`; `relational-constraints`: `nullable_target_preserves_source_presence`, `optional_guard_preserves_original_immutable_reads`; `callables`: `wrapper_fields_preserve_null_and_optional_field_idempotence` | `defaults`: `nested_row_projection_rejects_a_missing_field`; `callables`: `wrapper_fields_reject_a_second_optional_hop`; `safety`: `shared_mutable_capture_through_record_stays_monomorphic`; `relational-constraints`: `nullable_target_keeps_nullable_field_rejection` | `checker-records::test_checker_record_spreads_use_the_final_field_type` covers final-field selection. Rust `callable_scheme_rejects_record_fields_missing_from_row_lacks` authenticates lacks evidence. Unknown prefix spreads and generic field mutation remain separate cases requiring classification or repair. |
| Operation constraints | `callables`: `sealed_binary_arithmetic_instantiates_independent_domains`, `operator_relationships_reuse_per_instantiation`, `ordering_retains_its_domain_for_quantified_operands`, `negation_instantiates_independent_numeric_domains`; `membership`: `membership_preserves_container_domains`; `uint-arithmetic`: `test_inferred_uint_arithmetic_preserves_intrinsic_results` | `callables`: `sealed_binary_arithmetic_rejects_an_unsupported_tuple`, `operator_relationship_rejects_an_unsupported_instance`; `membership`: `membership_rejects_incompatible_domains`; Rust: `checked_dynamic_arguments_do_not_establish_generic_operation_domains` | Generic negation rejects `UInt`. |
| Dynamic boundaries | `inferred-require`: `test_require_infers_target_from_annotated_binding`, `test_require_uses_returns_branches_blocks_and_parameters`; `metamorphic`: `inline_and_named_descriptors_ground_the_same_fields`; `hidden-resources`: `scalar_extra_fields_survive_record_require` | `inferred-require`: `test_require_rejects_unanchored_targets`; `dynamic-error-boundary`: `test_dynamic_errors_require_validation_before_propagation`; `callables`: `dynamic_callable_does_not_gain_a_signature`; `diagnostic-cascades`: `test_dynamic_argument_for_a_field_reader_reports_one_diagnostic` | `inferred-require::test_require_imported_phantom_schema_needs_ground_target` covers explicit, contextual, and unresolved phantom arguments. |
| Prepared programs | Rust, in `runtime::eval::indexed::full`: `generic_pure_sequences_calls_and_captures_execute_after_frontend_drop`, `imported_generic_aliases_execute_after_frontend_drop_on_both_routes`, `generic_proc_imports_preserve_quantified_contract_after_frontend_disposal`, `imported_generic_callable_argument_is_bound_to_its_export_function`; `metamorphic`: `exported_proc_and_stream_schemes_are_client_independent` | Rust: `full_verifier_rejects_forged_generic_call_substitutions`, `full_verifier_rejects_forged_generic_rows_and_body_facts`, `full_verifier_rejects_forged_capture_type_as_generic_argument_evidence`, `full_verifier_rejects_forged_generic_module_exports`, `full_verifier_rejects_forged_statement_callback_result_fact`, `full_verifier_rejects_future_and_stale_visible_driver_slot_identities` | No test asserts that no solver runs at run time; the property is structural. |

The native `metamorphic` suite has eight hand-written equivalence tests.
The four `generated` tests generate alpha-renamed aliases, import and declaration
orders, named arguments, defaults, descriptors, extracted helpers, cleanup, and
explicit or inferred Int, Str, Bool, and List[Int] instances. Mutation controls
change meaning and must fail equivalence.

The fuzz harness adds four `metamorphic::` tests. Forty fixed generated programs
run as original, reordered, renamed, and explicitly typed variants. Eight generic
families run through six equivalent rewrites. Two mutation controls confirm that
changed output is detected. All four pass on the accepted key-boundary product.
The final integrated compiler must replay them after producer changes.

The test-only independent reference solvers compare generated type and row
problems at 128 fixed seeds, and effect problems at 64 fixed seeds. Fourteen
reference tests cover success, conflict, schemes modulo renaming, rollback,
generalization, row lacks, and effect substitution. Their mutation controls
reject wrong solver outcomes. The capture owner rollback control also passes.
These solvers use the standard library and do not share the production solver.

Correctness-only replays of annotated and reduced 64-unit alias, higher-order
composition, recursive-effect, and module-diamond fixtures now pass checking
and execution on the key-boundary product. Their expected outputs are 42, 64,
42, and 128. These fixed-size witnesses establish neither scaling nor performance.

G3 completion still requires the remaining inference relationships and final
integrated-source evidence. Passing these equivalence and reference families
does not close the corpus or mutation obligations.

## Campaign close

The general-inference campaign closed on `8ee863b50`. Later repairs closed XSH-61, XSH-62, XSH-63, XSH-64, XSH-65 and XSH-67;
XSH-66 is resolved by the qualified measurement and profile below.

**Integrated acceptance.** Native suite 4,729 passed, 0 failed, 34 skipped
(verification build, 32 jobs). Gates `test-sema-unit` 959, `test-sema` 55,
`test-lowering` 1,652, `test-type-agreement` 1, `test-soundness` 18 (its fixed
1,500-seed generated set contains seed 866), `test-syntax` 58 and `check-docs`
3 passed in the pinned container; direct `runtime::eval` passed 1,652, and
`xsht check core` was clean over 929 files. Debug-only type agreement was not
run.

**Core parameter view.** The private core parameter view (250 files, 4,677
sites, Btop excluded) passes 4,670 sites alone after the later repairs (`namei`
`path_entries.parent` and `arp` `show.options` now erase). XSH-65 added
`expr` `parse_branch.state`, which erases with all 182 expr native tests
unchanged; the site counts were not remeasured. The per-file joint
view of each file's passing sites passes in 246 of 250 files (4,398 sites);
`iw`, `lsipc`, `mdev` and `pstree` fail jointly. Each passes once one retained
annotation below is kept. Btop's 39 sites remain unmeasured.

**Practical view.** The applied view (405 private parameter sites in `wc`,
`sort`, `awk` and Laputa `pm/generation.xsh`) passes every site alone and all
four joint views. Laputa's exported `write_generation_plan.path_value` stays.

Rerun on 2026-11-09 with an unqualified, interleaved rough measurement: joint-erased
`wc`, `sort` and `awk` print byte-identical output to the annotated sources. Erased `sort`
costs about 2.5 times the CPU because the checker solves the constraints of every generalized
private callable on each launch (`xsht check core/sort.xsh` 0.65 s to 2.7 s); the sort loop
itself is unchanged. `xsht check --compare-with` reports the generalized private callables
as contract mismatches. Subsequent qualification distinguishes the expected
generalizations, and the qualified checker measurement and profile are below.
The host-consumer guest drill has no written procedure.

**Retained source contracts.** Four sites keep their annotations because the
source gives the type no other anchor:

- `setfacl:12` passes a target-typed variant to an erased parameter whose body
  does not fix `kind` to the enum. Target-typed variants are deferred only for
  equality (`SealedOperation::TargetVariant`); deferring them in argument
  positions would be a new language rule.
- `date:8`: a `null` default establishes no parameter type.
- `smartctl:447` and `smartctl:468`: the `Any` payload leaves its empty list
  unanchored (`finish.session`).

**Retained joint annotations.** `pstree` keeps one of `print_user_roots.name`
and `has_same_named_user_parent.name`: erased together, the callee stays generic
over an equality with `Str`, and a generic body cannot capture the top-level
`List` of process records. `mdev` keeps `apply_rule`'s `Captures` because the
`values: []` argument in `handle_event_rules` has no other anchor. `lsipc` keeps
any one of `make_sysv_entry.record`, `make_sysv_entry.selection`,
`posix_entry.selection`, `posix_entries.selection`, `row_for.selection` and
`selected_rows.selection`; erased together, `main` fails callable
generalization with a recovery type. `iw` keeps its annotation pair, which
erasure turns into a check diagnostic. A generic `item.mark != null` or
`item.mark ?? d` over a plain `Int` field is the specified optional injection,
not a gap (`test_full_inference_null_test_over_a_plain_field_is_the_optional_injection_twin`).

**Known limits.** Inferred `while let` still reaches `guard_source_duplicated`,
as the annotated baseline does. The ground verifier does not prove every record
literal against its checked type: a forged field of an unannotated local record
literal reaches a dynamic value check instead. A call through a receiver whose
type is unknown at a loop head, or not reachable by a name path, is not counted
as effectful for loop fact invalidation, matching the call-time invalidation.

## Annotation erasure

The dated counts below are historical snapshots. Reproduce their diagnostic
classes before treating them as current failures. [Campaign close](#campaign-close)
and the TODO tickets hold the current blockers.

`dev/performance/corpus/erase_sites.xsh` measures how many inventory sites a
compiler lets a source tree drop. It erases each site alone, then every site
that passed alone together, and prints counts and the first diagnostic of each
failure. It writes no state file. `inventory.sh` produces the input table.
Its test is `dev/tests/test-performance-corpus-erase-sites.xsh`, which the
`verification/erase-sites` gate case runs.

```sh
xsh dev/performance/corpus/erase_sites.xsh -- SITES.tsv \
  --root xsh=XSH_TREE --root laputa=LAPUTA_TREE --xsht XSHT \
  --scratch .work/tmp/erase --kind parameter --kind return --kind local
```

Measured 2026-10-28 on `master`. On the four practical files (`core/wc.xsh`,
`core/sort.xsh`, `core/awk.xsh`, Laputa `pm/generation.xsh`; 724 sites, 668 type
annotations) the compiler accepts 585 of the 668 type erasures alone. Jointly,
`wc.xsh` and `awk.xsh` accept every site that passed alone, while `sort.xsh` and
`pm/generation.xsh` still fail on interactions. Nine checker and verifier fixes
raised the single-site count from 572 to 585: collect-item predicate keys,
membership against a ground container with a generic loop item, `exit` in a
generic proc, `if let` over an unresolved subject, annotated empty `Set` and
`Map` locals, pattern captures, enum-typed row fields, null-tested optionals,
and a `loop` that cannot break. An intermediate run recorded 581, and the table
below is from that run.

| Remaining single-site failures | Count | Reading |
|---|---:|---|
| Proc return annotation that selects the plain value contract, so callers see `T` and not `Result[T, Error]` | 20 of 23 `check.type-mismatch` returns | Source meaning, not missing inference. The other three need individual review. |
| `check.ambiguous-overload` on a parameter | 22 | Cross-type overloads on an unresolved receiver (see Retained annotations) are section 9 work. All 22 are of that kind. |
| `compact.indexed-build` verification or lowering | 22 | Open implementation work; earlier reductions are in the Git history of `full-inference-campaign.md`. |

Private `proc` parameters are in the applied view as of 2026-10-31; exported
parameters, private `proc` returns, effect clauses, and `Map`/`.require()`
locals remain retained. The counts in this section measure every site and are
unchanged; only the view's eligible set changes. A fresh replay on the key-boundary product passes all 38 private Laputa
parameter sites (12 pure, 26 proc), both individually and jointly. Across all
57 parameter sites, 56 pass individually and jointly. The exported
`write_generation_plan.path_value` contract remains retained.
Regenerate the view site list before quoting an applied-view count.

Across every private parameter annotation in the 250 top-level `core/*.xsh`
commands (4,731 sites), the same tool shows 4,225 (89.3%) erasable alone on
2026-10-28 (4,141 before the latest verifier fixes). The 506 failures by first
diagnostic are 124 `check.ambiguous-overload`, 53 `check.type-mismatch`, 36
"registered method receiver needs an annotation", 25 "generic callable body
requires immutable bindings…" from the generic-body whitelist, 21 "generic call
argument has no closed checked type", 19 "ground index has no collection
contract", 16 `callable generalization failed: Build(RecoveryType)`, 16 "generic
body is outside the supported parameter projection", 15 "generic argument
temporary is not bound on a unique path", 14 "call argument has no checked
type", and a tail of smaller checker classes.

These snapshots also recorded a `Set[Str]` local from `set.empty()` passed to
a generic callee failing with "generic call argument has no closed checked type".
Candidate classes among the recorded `compact.indexed-build` failures include generic
argument temporaries without a unique path, incomplete storage contracts,
condition control roles, and stream return provenance. Two `check.conversion`
cases were also recorded. Their current status requires reproduction.

A fresh source-qualified scan uses XSH source `a13e7a226` and the accepted
key-boundary compiler. Of 4,680 private core parameter sites excluding Btop,
4,587 pass individually. Several per-file joint views still fail. The omitted
Btop file has 39 private sites. The scan is correctness evidence and contains
no timing or performance qualification. Later guarded-record repairs close the
two recorded `nc` verifier failures. Remaining failures require classification
and repair before current-corpus closure.

A closure replay on the private core parameter view repairs five classes and
raises the single-site count from 4,624 to 4,636 of 4,677. Generic call
arguments now close through `byte_at`, optional fallbacks and record fields that
name a mutated local. Plain assignments to an optional local accept a generic
value that carries the same known-argument relation as an initializer. Generic
bodies generalize past a match arm that returns. A forwarded Map read keyed by a
text literal no longer waits for its receiver. Comprehension filters over an
unresolved field constrain it to Bool. Repeated reads of one binding inside a
guard scope verify against the single recorded guard read, which closes the
`long_line` disagreement. The joint `ls` view then reaches `main`, where the verifier stopped at its
deterministic work bound for generic call type materialization. The cause was
repeated validation: each instantiated type re-validated the call's whole
binder pack, so a callee with 2,466 binders and thousands of operations cost
their product against a bound that scales linearly with the program. The
substitution is now validated once per call and instantiation re-checks only
that the scope has the validated binder pack and guard. The bound is
unchanged; a 256-binder fixture fails the previous verifier and passes now.

An inline record argument that holds an empty list now receives the same fresh
item variables as a `let`-bound one, so `core/lsipc.xsh` `row_for.entry` passes.
An item type that nothing determines is reported where the literal is written.

`core/smartctl.xsh` `finish.session` is a retained source contract. The record
carries `j.Member` values whose `value` field is `Any`, and an argument holding
`Any` establishes no generic operation domain, so the `notes: []` item type has
no anchor. The `let`-bound form of the same value fails identically.

`core/iw.xsh` `selected.words` and `help_text.words` each erase alone but not
together. With both erased, nothing but the empty-list arguments of
`help_text([], ...)` reaches the element variable, whose only requirement is an
equality with `Str`. Keep one of the two annotations, or type the empty lists,
as a source contract. The checker now rejects the program at the empty list
with "argument type needs an annotation" instead of failing in lowering.
The same diagnostic rejects `core/smartctl.xsh` `json_document.members` when
erased: its `[]` call arguments reach a list concatenation whose item type only
the annotation fixes. That site passed before the diagnostic and is now a
retained contract. Empty lists whose item type no operation constrains stay
accepted.

On `d8fd7ff5b` sources three more core sites erase alone (4,654 of 4,677): `unshare`
`persistent_file.opts`, `env` `print_environment.environment` and `lsipc`
`make_sysv_entry.record`. Two joint views keep one annotation as a source
contract. In `env`, `byte_prefix.arg` and `main.raw` erase alone, but together
nothing except a generic slice and equality with byte literals reaches the rest
list's element type, and equality does not choose a type, so keep either one.
In `lsipc`, `make_sysv_entry.record` and the `selection` parameters of
`make_sysv_entry`, `posix_entry`, `posix_entries`, `row_for` and `selected_rows`
erase alone but together fail `main`'s callable generalization with a recovery
type; keeping any one passes. A generic `item.mark != null` over a plain `Int`
field checks and matches the `Int?` field twin, so it is the specified optional
injection and not a gap.

## Frozen corpus

The frozen 1,040-removal view is the historical baseline. Do not change its
denominator or retained table, and do not mix it with practical-cohort results.

| Item | Value |
|---|---|
| Inventory | 9,194 AST sites in 48 loaded files from eleven roots: ten XSH roots and Laputa `pm/plan_json.xsh` |
| Eligible | 693 local annotations and 2,190 private parameter, return, and effect annotations |
| Accepted view | 499 locals and 541 internal annotations removed; 149 `Map[...] = {}` annotations and all 202 private effect clauses retained |
| Historical goals | 95% of locals and 85% of internal annotations, both unmet and unchanged |
| Retained table and recipe | `93617191c26012d89e6cfdc2a2fc0588ee69b865` (the retained table at that commit). The current `retained.tsv` and `witnesses.tsv` belong to a later 877-removal checkpoint and are not 1,040 evidence |
| Sources | XSH `bda41cd5d339053a7c2cc5a833d134c5b7b3cf77`, Laputa `ca658ce1da9d89c55209c25268dfdf687ff4fdc6` |
| View digests | Original `e3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899`, reduced `b67b498467a1dfe613573690288a8c514b9c03d0f895a4a3b20e4fd3b55968f9`, each 14,287 entries |
| Accepting compiler | `fe3b9249c77892024ebaa3af1fe6dde717f8aa59`, tree `79fdb956ee01e3bf4cced9b85ff109bcb8b7d662`. Products: `xsh` `38b848c828591d6aa46a902d0404dfe42298e36cc2a6c6512eb2af9c1f460736`, `xsht` `23ca0dd9ccb8b9723f41d199ab41d4a242c90c96277ce83e13b002e67b23a2b2` |
| Behavior witnesses | One paired truncated-source witness in the 1,038 checkpoint. The 1,040 checkpoint adds `tests/xsh/system-report.xsh::test_system_report_memory_reports_malformed_and_oversized_meminfo_fields`, which covers both removed `meminfo_issue` parameters |

**Status.** Both views reconstruct with matching digests. Rebuilt with the
current compiler, the original XSH view fails with 441 errors from later
language changes (validated `RelPath` literals, record field access, proc
`Result` inference). Checking the frozen views therefore needs a
source-qualified compiler pair built from the frozen revision, as the frozen
adapter requires. The frozen sources are not migrated.

Reconstruct the views from the exact recorded sources:

The checkpoint and accepting compiler are retained by the `typing-inference-1040`
and `typing-inference-1040-compiler` tags. If a single-branch or shallow clone
does not contain them, fetch both tags before reconstructing the views:

```sh
git fetch origin tag typing-inference-1040 tag typing-inference-1040-compiler
```

```sh
scratch="$PWD/.work/tmp/performance-inference-audit"
mkdir -p "$scratch/original/xsh" "$scratch/original/laputa"
git archive bda41cd5d339053a7c2cc5a833d134c5b7b3cf77 | tar -x -C "$scratch/original/xsh"
git -C "$LAPUTA_ROOT" archive ca658ce1da9d89c55209c25268dfdf687ff4fdc6 | tar -x -C "$scratch/original/laputa"
git show 93617191:dev/""consolidation/typing-corpus/retained.tsv > "$scratch/retained-1040.tsv"
xsh dev/performance/corpus/typing/cohort.xsh -- \
  "$scratch/original" --reduced "$scratch/reduced-1040" --retain "$scratch/retained-1040.tsv"
xsh dev/performance/corpus/typing/apply_witness_fixture.xsh -- \
  "$scratch/original/xsh" "$scratch/reduced-1040/xsh"
xsh dev/performance/corpus/typing/validate.xsh -- \
  "$scratch/original" "$scratch/reduced-1040" --retain "$scratch/retained-1040.tsv"
xsh dev/performance/corpus/typing/view_digest.xsh -- \
  "$scratch/original" "$scratch/reduced-1040"
```

Check them with the frozen adapter and an explicit compiler product pair:

```sh
bash dev/performance/corpus/check_views.sh --frozen \
  "$COMPILER_ROOT" "$COMPILER_REV" \
  "$XSH_ROOT" bda41cd5d339053a7c2cc5a833d134c5b7b3cf77 \
  "$LAPUTA_ROOT" ca658ce1da9d89c55209c25268dfdf687ff4fdc6 \
  "$XSH_PRODUCT" "$XSHT_PRODUCT" "$XSH_SHA256" "$XSHT_SHA256" \
  "$RETAINED" "$VIEWS" \
  --selector xsh 'core/tests/test-wc.xsh::test_wc_characters_and_invalid_bytes'
```

Repeat `--selector PROJECT SELECTOR` (`xsh` or `laputa`) for each affected
behavior. Each selector must pass exactly once with zero skips in each view.
All source roots must be clean checkouts at their revisions. Products must be
under the compiler checkout's `.work/`. The retained table and `VIEWS` must be
under the invoking checkout's `.work/tmp/`, and `VIEWS` holds
`original/{xsh,laputa}` and `reduced/{xsh,laputa}`.

The adapter checks the ten XSH roots and `pm/plan_json.xsh` in both views and
compares checked interfaces with `xsht check --compare-with ORIGINAL_ROOT
--candidate-root CANDIDATE_ROOT PATH...`. Each comparison must exit 0 with no
error diagnostic and print exactly one line, `xsht check interface
qualification: N callable, M CLI`, with at least one nonzero count. The
comparison covers callable and CLI parsing interfaces, registered-operation
selections, published elaborations, and concrete per-declaration effect
summaries. It does not capture built-in operator selections or symbolic
callback-effect relations. Source revisions, product hashes, and both view
trees are rechecked before and after execution.

## Retained annotations

The 1,843 retained eligible rows of the frozen inventory partition into these
classes. The exact rows are `retained.tsv` at `93617191`.

| Class | Rows | Reason | Status |
|---|---:|---|---|
| Local Map selector | 150 | 149 annotations select a Map for an empty literal, because `{}` is a Record. Site 3598 selects a Map for a nonempty literal | Purposeful. Source meaning |
| Cross-type overload | 2 `replace` controls | A `Str` receiver distinguishes string replacement from Regex replacement | Purposeful. Negative controls |
| Historical Proc inference frontier | 758 (549 parameter types, 209 explicit non-Unit returns) | The checker at `93617191` retained them | Open. Reclassify under the current system, separating intentional contracts from missing inference. Not a permanent floor |
| Joint effect proof pending | 202 | All clauses remain in the source. Individual lint suggestions do not prove joint removal | Open. Compare each dependency component jointly |
| Interpolation observation | 1 (site 2850) | The body only interpolates the parameter. A generalized display relationship may suffice | Open |
| Source-context observations | 17 | Ten nullable branch joins, and one each for an empty-list accumulator, later-produced nullable record state, schema projection with a typed call, a single visible variant spelling, and a shared variant spelling, plus two enum-membership operands | Open. Cause review pending |
| Historical diagnostics only | 713 | A diagnostic family shows where the old erasure failed, not which relationship was missing | Open. Needs source-level witnesses |

Two further classes come from the current practical cohort.

- **Plain-value Proc return.** An explicit non-Result return annotation on a
  proc selects the plain value contract, so callers see `T` and not
  `Result[T, Error]`. Thirty-nine frozen Proc returns are of this kind, and 20
  of the 23 current proc-return `check.type-mismatch` failures. This is source
  meaning, not missing inference.
- **Return schema.** Erasing the returns of `core/wc.xsh::byte_count`,
  `add_bytes`, `count_data` and `add_counts` turns UInt fields into inferred
  arithmetic results and loses their return schemas. Keep these four.

**Cross-type overloads.** Generic `byte_at`, `get`, and `replace` calls now
retain finite registry requirements and discharge them at concrete calls.
The private `data` parameter erasures in `wc.continuation`, `wc.within`,
`wc.byte_words`, and `wc.sequence_width` pass. Invalid List[Int] callers remain
rejected. Earlier ambiguous-overload diagnostics do not justify retaining these
annotations.

**Unsigned input boundaries.** A known `Map[UInt, Str]` receiver establishes a
`UInt` key parameter when its annotation is omitted. Its typed input boundary
rejects negative integers fatally, matching an explicit `UInt` parameter.
An explicit `Int` parameter instead keeps key validation at the method call.
An inferred-return proc can then report that failure through its completion.
Retain `Int` where erasure would move this failure across an error boundary.
`typed-map-keys::test_known_unsigned_map_infers_the_typed_key_boundary` compares
all three forms with positive and negative callers.

**Effect ceilings.** The 202 clauses split into 142 individual lint candidates
and 60 without a suggestion (ten Laputa helpers, 38 `compare_live_*` helpers,
twelve others). Source review finds no clause that is a generic callback
ceiling. The surplus declared permissions are fixed-body effect-summary
candidates. The `StageRunner` and `SystemReportModelEncoder` module contracts
are interface annotations outside this class. Erasing all 202 alone passes
`core/date.xsh` and `core/lib/system_report_live.xsh`, and adding fourteen Proc
erasures makes both fail with unresolved Proc contracts. Decide each clause by
a joint comparison, never by a lint result.

**Accounting ceilings.** If all 150 Map selectors remain, at most 543 of 693
locals (78.35%) can go. If all 758 Proc annotations remain, at most 1,432 of
2,190 internal sites (65.39%) can go, or 1,230 (56.16%) with all 202 effect
clauses. These are conditional accounting scenarios, not language limits.

**Core parameter sites, 2026-10-29.** After slice 23, 4,528 of 4,724 private
parameter annotations in `core/*.xsh` (95.8%) erase alone, and 196 do not. The
table groups those 196 by the first diagnostic of each failure, so it is a
heuristic grouping. The optional and nominal rows were read against about 40
sampled sites; the others were not read site by site.

| Group (first diagnostic) | Sites | Reading |
|---|---:|---|
| Verifier or lowering refusal (`compact.indexed-build`) | 69 | Missing inference. The program type-checks, and the indexed verifier or lowering cannot yet prove the generic body. Classes: record override remainder (12), generic call argument with no closed checked type (7), body expression disagreeing with its checked type (5), ground slice and comprehension contracts, duplicated argument requests |
| Other `check.type-mismatch` | 37 | Mixed. "No standard API overload matches" (9) and a generic record parameter against a concrete record (`T` against `Record`) are missing inference. A `Bytes` or `Str` parameter used where the callee expects `Path` is a body conversion the annotation selects |
| Callable generalization (`check.local-inference`) | 18 | Missing inference: `UnresolvedWrapper` (12), `RecoveryType` (3), and three others |
| Optional contract | 17 | Justified. An `Options`, `Entry?` or `Int?` annotation says a field may be absent. The body alone uses the value as present (`expected Path, found Path?`), so inference selects the narrower type. The annotation is the source contract |
| Nominal `Error` | 10 | Justified. A parameter annotated `Error` is the nominal error family, while the body supports only a row of the fields it reads, and error-variant patterns match on the family. Includes the `try` propagation cases |
| Operator on an unannotated numeric (`check.operator-type`) | 8 | Missing inference: `+=` or `*=` on a local whose type comes from the erased parameter |
| Assignment target (`check.assign-target`) | 8 | Missing inference: indexed or field assignment on a value with no closed record or collection type |
| Inferred variant (`check.inferred-variant`) | 6 | Missing inference: `.Variant` needs an expected type that the erased parameter would supply |
| Conversion (`check.conversion`) | 6 | Missing inference: a conversion from an unresolved value to `Str`, `Int` or `Path` |
| Checker panic (`call instantiation is recorded once`) | 6 | Defect, not an annotation question. `let x = generic_call(...).field` checked the call twice; fixed in slice 24, which erases four of the six (ptx `trim_span` and shuf `wide_add`) |
| `infer-param` default, ambiguous overload, result fallback, display conversion, CLI entry, callable mismatch | 11 | `check.cli-entry` (`dhcpc.xsh`) is justified, because a CLI parameter must be a supported scalar. The four `infer-param` cases need a concrete default or an annotation by rule. The rest are missing inference |

The five btop sites that fail with "generic body expression disagrees with
its checked type" (`limited_observations`, `limited_models`, and three
siblings) retain an `Int?` annotation for a parameter that is tested against
`null` and then used as a present `Int`. SPEC 5.4 narrows `T?` to `T` after a
null test and says that passing an inferred parameter to a known nullable
formal "does not make the parameter nullable"; nothing infers optionality from
a null test, so the annotation states the contract the callers rely on
(`null` means no limit) and is justified. A separate checker and verifier
limit is open: `count == null or count > 1` over an unannotated parameter is
accepted by the checker, but the verifier cannot authenticate the narrowed
read, because the read is an operand temporary whose initializer the prefix
proof does not follow.

On this reading 28 sites (optional contract and nominal `Error`) plus the CLI
entry are justified retained annotations, and `smartctl.xsh` `json_document
options` is a thirtieth, because substituting `Any` into a generic call is
forbidden. The other 166 are missing inference or implementation work (six of
them the checker panic), and none is a permanent floor.

## Practical cohort

The practical cohort is `core/wc.xsh`, `core/sort.xsh`, `core/awk.xsh`, and
Laputa `pm/generation.xsh`. It is separate from the frozen cohort. Its
inventory holds 724 spans: 668 type annotations and 56 effect clauses. Use
explicit clean revisions, a compiler checkout, and a product pair with their
digests:

```sh
INVENTORY="$PWD/.work/tmp/performance-practical-sites.tsv"
VIEWS="$PWD/.work/tmp/performance-practical-views"
bash dev/performance/corpus/inventory.sh \
  "$COMPILER_SOURCE" "$COMPILER_REV" \
  "$XSH_ROOT" "$XSH_REV" "$LAPUTA_ROOT" "$LAPUTA_REV" "$INVENTORY"
bash dev/performance/corpus/prepare_views.sh \
  "$XSH_ROOT" "$XSH_REV" "$LAPUTA_ROOT" "$LAPUTA_REV" \
  "$INVENTORY" "$SITE_IDS" "$VIEWS"
bash dev/performance/corpus/check_views.sh \
  "$COMPILER_SOURCE" "$COMPILER_REV" \
  "$XSH_ROOT" "$XSH_REV" "$LAPUTA_ROOT" "$LAPUTA_REV" \
  "$XSH_PRODUCT" "$XSHT_PRODUCT" "$XSH_SHA256" "$XSHT_SHA256" \
  "$INVENTORY" "$SITE_IDS" "$VIEWS"
```

`SITE_IDS` is a comma-separated list of exact `project|path|kind|line|owner`
selectors from the inventory. The scripts reject dirty or mismatched checkouts.
`apply_spans.xsh` rejects exported parameters, entry declarations, private proc
returns, effect clauses, Stream declarations, Map-typed locals, and `.require()`
target annotations; private proc parameters are eligible. `check_views.sh`
checks 12 XSH and three Laputa roots in both views, runs six exact behavior
selectors in each, and compares the revealed signatures of six callables.
Both views must reject List[Int] arguments to the three `wc` byte helpers.
Their parameter erasures now pass and are eligible for the reduced view. Set
`XSH_LAPUTA_CORPUS` to the isolated Laputa checkout. There is no implicit
fallback to the canonical checkout.

`check.sh` is the behavior-only boundary for the utility roots, `wc`, `sort`,
`awk`, and the Laputa plan and generation modules:

```sh
bash dev/performance/corpus/check.sh "$XSH_SOURCE" "$LAPUTA_SOURCE" \
  "$XSH_PRODUCT" "$XSHT_PRODUCT" "$XSH_SHA256" "$XSHT_SHA256" \
  "$XSH_ROOT" "$LAPUTA_ROOT"
```

Each exact test must report `1 passed; 0 failed; 0 skipped`. Run the adapter
tests with `XSH_LAPUTA_CORPUS="$LAPUTA_ROOT" xsht test dev/tests/test-performance-corpus-check.xsh`
and `dev/tests/test-performance-corpus-check-views.xsh` (Linux only), and the
witness tests with `xsht test dev/tests/test-performance-corpus-frozen-witnesses.xsh`.
The corpus scripts run the first `xsh` on `PATH`, or `XSH_TOOL`.
`frozen_witnesses.xsh` writes one minimal source record per retained site of the
frozen views and edits neither view.


## Qualified sort and scalar-read measurements

On 2026-11-16 at `cd2642117b72160154adafd94979bb6feea9313c`, a native
`cargo build --release -p xsh -p xsht` built into `.work/tmp/perf-qual/target`.
The host had 32 logical CPUs. Seven rotated rounds measured process user plus
system CPU using `wait4`, including startup and checking. Each round ran
`perf-gate-ready` before and `perf-gate-ready -1` immediately afterward; all
retained checks exited 0 with empty output. An initial seventh round was
discarded because its post-check reported another hot process tree even though
it exited 0; the replacement had empty readiness output. Every process exited
0, and the four accumulator kernels printed `7000000`, the empty loop `0`.

Each kernel below was a separate file. The empty version omits the marked
statement; the other four replace `EXPRESSION` with `m`, `K`, `info.m`, and
`xs[i]` respectively. The loop runs one million iterations.

```xsh
const K: Int = 7

pure kernel() -> Int {
  let m: Int = 7
  let info = {m: 7}
  let xs: List[Int] = [7]
  let i: Int = 0
  var acc: Int = 0
  var n: Int = 0
  while n < 1000000 {
    acc = acc + EXPRESSION
    n = n + 1
  }
  acc
}

print kernel()
```

The release `xsh` ran each file once per round. CPU values are median and
minimum–maximum over seven runs, in seconds. Statement cost subtracts the
empty-loop median, divides by one million, and is in nanoseconds. Ratios use
those median-subtracted costs; the paired per-round differences have the
indicated range.

| Kernel | CPU median (range), s | Statement cost, ns | Paired cost range, ns | Ratio to local |
|---|---:|---:|---:|---:|
| Empty | 0.920708 (0.904953–1.022900) | — | — | — |
| Local | 1.291634 (1.276084–1.437828) | 370.926 | 303.727–471.864 | 1.00 |
| Const | 1.281808 (1.227576–1.393697) | 361.100 | 322.623–382.316 | 0.97 |
| Field | 1.321618 (1.306026–1.417718) | 400.910 | 332.965–460.452 | 1.08 |
| Index | 1.345044 (1.299589–1.426065) | 424.336 | 383.224–442.751 | 1.14 |

Const and field reads meet the 2x local-read criterion. This microkernel
isolates read cost; it does not measure end-to-end application latency.

The same rounds ran `xsht check core/sort.xsh` and `xsht check
.work/tmp/perf-qual/sort-erased.xsh`. Annotated CPU median was 0.157849 s
(range 0.153114–0.159846); erased median was 0.377275 s (range
0.375306–0.385075), 2.39 times the annotated median. Both checks exited 0.
The erased candidate was generated reproducibly with this script, which checks
that exactly 298 private parameter annotations were removed and leaves the
`main` CLI signature intact:

```python
from pathlib import Path
import re
source = Path('core/sort.xsh').read_text()
count = 0
def erase(match):
    global count
    prefix, params = match.groups()
    if prefix.startswith('proc main('):
        return match.group(0)
    parts, start, depth = [], 0, 0
    for i, ch in enumerate(params):
        if ch == '[': depth += 1
        if ch == ']': depth -= 1
        if ch == ',' and depth == 0:
            parts.append(params[start:i]); start = i + 1
    parts.append(params[start:])
    for i, part in enumerate(parts):
        if ':' in part:
            assert '=' not in part, part
            parts[i] = part.split(':', 1)[0]
            count += 1
    return prefix + ','.join(parts) + ')'
result = re.sub(r'(?m)^((?:pure|proc)\s+\w+\()([^\n)]*)\)', erase, source)
assert count == 298, count
Path('.work/tmp/perf-qual/sort-erased.xsh').write_text(result)
```

A separate `xsht` release build with `CARGO_PROFILE_RELEASE_DEBUG=1` and
`RUSTFLAGS='-C force-frame-pointers=yes'` was sampled with `perf record -F 997
-e cycles:u --call-graph fp`, over 12 erased and 24 annotated checks. Both
profile windows passed the readiness checks with empty output; all checks and
`perf record` exited 0. In the erased profile (about 4,000 samples), inclusive
`generalize_pending_function` was 19.08% versus 12.45% annotated, and
`verify_schemes::verify` was 16.72% versus 9.49%. The erased profile also
shows `solve_callable_applications` (7.36%), `instantiate_requirement_pack`
(5.45%), and `instantiate_callable` (5.03%). These inclusive stacks overlap
and cannot be added. The remaining gap is distributed across generalizing and
instantiating the erased private signatures and verifying their schemes, as
well as the shared effect-probe/check and lowering work; it is not a single
self-time hotspot. The existing qualification work classifies the 67 callable
and 90 body differences as expected generalizations, with no body drift; that
classification does not establish runtime equivalence.

## AWK startup scope snapshots

On 2026-11-16, a pinned `xsh-test` image built base `e0597c9e6` and the
candidate with release O2, thin LTO and `x86_64-unknown-linux-musl`. Five
interleaved runs of `xsh core/awk.xsh -- 'BEGIN{print 1}'` each printed `1`.
Median user-mode instructions fell from 9,250,487,864 to 8,790,692,380
(4.97%; ranges 9,249,947,646–9,252,381,021 and
8,790,564,451–8,791,764,871). Median wall time was 2.25 s to 2.00 s
(ranges 2.22–2.44 s and 1.97–2.39 s); median peak RSS was 145,976 to
90,224 KiB. Readiness checks exited 0 before and after each run, although
another native suite was active on the host. Block exit snapshots now exist
only for branch joins, and cloned checker scopes share bindings until written.
The 40% instruction target remains unmet. The remaining profile is distributed
across arena access, copies, allocation and checker work; a persistent checked
module cache, with source and dependency invalidation, is a possible larger
change rather than part of this optimization.

A follow-up profile used the same image and target with release line tables and
frame pointers. `perf record --call-graph fp` captured 1,772 samples, with no
lost samples. Inclusive frames overlap: module effect/origin convergence was
83.94% of sampled cycles, function-body checking 66.22%, generalization
preparation 10.47%, compact preparation 9.14%, runtime verification 5.48%,
scheme verification 3.78%, and parse/load 1.75%. A debugger breakpoint at
the convergence loop observed six passes for `xsht check core/lib/awk.xsh`;
frontend counters recorded 1,146 body-check entries for 191 lowered functions.

Five interleaved standalone checks gave these median user instructions per
source line: sed 659,256 (2,032 lines), sort 595,173 (2,880), system report
619,660 (3,757), and awk 1,792,654 (4,880). Each check includes its imports and
lowering, and the programs differ, so this comparison does not prove a scaling
law. Readiness checks passed, while a profiling build and other host work were
active. Avoiding whole-module replay would require a dependency-driven
convergence design that preserves checked facts and invalidates affected
callers, recursive components, and loop headers when their summaries change.

## Stream origin transfer closure

On 2026-11-17, the pinned `xsh-test` image built base `61cff6503` and the
candidate with release O2, thin LTO and `x86_64-unknown-linux-musl`. Five
interleaved runs per side of `xsh core/awk.xsh -- 'BEGIN{print 1}'` ran under
`perf stat -e instructions:u` in the image. Every run printed `1` and exited
0; `perf-gate-ready` before and `perf-gate-ready -1` after each run exited 0.
Median user instructions fell from 8,779,719,911 to 4,341,541,422 (50.55%);
ranges were 8,779,701,587–8,779,745,724 and 4,341,460,277–4,341,617,745.

Debugger counters on `xsht check core/lib/awk.xsh` observed six program checks
and 2,310 function-check entries at base, versus two and 770 for the candidate.
The transfer closure advances stream origins between probes. Since
`58d320f12` the checked pass closes the transfers itself whenever effects are
settled, including when a widened loop header read no other declaration's
provisional summary, and on a fixpoint resolves every expression and
statement origin against the closed summaries in one sweep, so no confirming
round runs. Every origin-dependent decision in a recording pass either ignores
unresolved transfer parts or rejects the closure, so a fixpoint means the
first round already made the decisions a second would. The old rounds remain
when the closure reaches no fixpoint, an origin does not resolve, or the pass
reported a diagnostic. On Laputa's `pm --help` this removed the second round
from 5 of 36 module checks: 3.49G to 3.13G instructions (-10.3%), with
byte-identical diagnostics over 1,574 corpus files.
