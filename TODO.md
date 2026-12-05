Prefix: XSH
Next: 221

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-149 · P2 · The whole-project paranoid kernel recheck exceeds its time cap

- **Area:** Formal
- **Where:** `formal/scripts/check-fresh.py:19-20` (`WALL_LIMIT_SECONDS`, `PARANOID_WALL_LIMIT_SECONDS = 1620`), run log from the EFF-LATTICE integration on 2026-11-21
- **Problem:** After a clean build (298 jobs), the bundled lean4lean paranoid check of all 35,093 project declarations ran past its 1,620-second cap on one 4-CPU Lean slot and was terminated. Several decode certificates take 1-4.5 s each in lean4lean (`actual_scoped_facts_are_checked` 4.0 s, `scoped_fixture_accepted` 4.6 s). The plan requires every production proof root to pass a separate fresh kernel recheck, and G10 runs it over the whole root import, so the fixed gate cannot pass as the project grows. An exceeded cap is inconclusive evidence, not a pass.
- **Recommendation:** Recheck each closed root's import closure (`leanchecker --fresh <module>`) as the per-closure gate. Size the whole-project paranoid run from a measured baseline: give it its own budget within the plan's 45-minute clean-room cap, or run the paranoid kernel with more threads in a dedicated slot. Record the measured time per run, and treat certificate-heavy modules as the first optimization target.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-188 · P2 · Dynamic module loads re-lower their static import closure

- **Area:** Runtime modules, performance
- **Where:** `prepare_dynamic_module` in `src/runtime/eval/lowered_run.rs`
- **Problem:** Distinct `module.load` preparations reuse unchanged imports' parsed and checked forms, but still lower each import's top level and functions for every importing program. O4 measurement gate (2026-11-24, busy host): Verification build at `fadb38504`, temporary `Instant` instrumentation, one successful run per workload. `load3 with 10`: imported function lowering 0.021240 s of 0.092873 s total lower (22.9%); function index 0.000753 s, encoding 0.006767 s, top level 0.000340 s, driver encoding 0.000541 s, finish 0.054995 s. `load2 20 distinct`: imports 0.031572 s of 0.164049 s (19.2%); root functions 0.003128 s, index 0.001353 s, encoding 0.012529 s, top level 0.001371 s, driver encoding 0.001687 s, finish 0.096638 s. Other preparation, including selection, is in the unclassified remainder. M1 fetch completed with 104 of 104 dynamic loads having empty scheme-callable tables; its import lowering was 0.101004 s of 0.539133 s. Both probes miss the required 35% import-lowering gate, so O4 body caching was not implemented. Finish dominates these measurements; investigate its verifier and decoding work before revisiting the design. Measurements: docs/measurements/XSH-188.md. O4 scheme attribution (2026-11-24): At `f4357dc0`, a host verification build with temporary counters loaded `load3 with 10` successfully in five processes. Each of the 50 dynamic loads had 69 ground functions, **zero schemes, zero scheme instantiations, zero generic body facts and zero scheme callable relationships**. The earlier 56.693 µs per function is the enclosing `verify_schemes::verify` phase, not a cost per inferred scheme. The `pm/make.xsh` functions use concrete parameter types. Per load, the instrumented phase counted 43,244 charged work units, 726 charged type-clone traversals, 9,255 explicit `Arc::clone` calls in producer verification, four instrumented type-match calls, zero instrumented module signature-index lookups, and 6,028 decoder owner-range comparisons. These counts do not cover every type comparison, clone or signature lookup. In a further process, the first `ProducerProof::finish` obligation drain took 3.50–4.37 ms of 3.81–4.71 ms in `producers::verify` per load. Timings include instrumentation and host noise. The probe has no schemes to reverify; a per-scheme cost is undefined. Real-workload attribution (2026-11-24, master `9dab2ab3c` verification build): `xsht profile` of Laputa's offline `pm repo plan --all` charges 1.78 s of a 3.04 s critical path to `load_recipe_module`; its 104 `module.load` preparations spent 646 ms checking, 820 ms lowering and verifying and 86 ms parsing. Twenty one-constant probe modules that import `pm.make`, `pm.target`, `pm.types` and `pm.util` cost 6.6 ms checking and 21.3 ms lowering each, against 0.1 ms and 0.02 ms for the same modules without imports, so nearly all of a small recipe's preparation is its imports. A frame-pointer profile of eighty such loads puts 73% in `FullBuilder::build_compact`: 41% in verification (25% in `ProducerProof::finish`) and 29% in function lowering; checking is 22%. Reusing verified imports therefore needs to cover verification, not only import lowering. Progress (2026-11-24): `64f8d4040` lowers and verifies only the import functions a loaded module can reach (name words in reachable code, `alias.name` references, whole modules whose namespace escapes as a value), and keeps earlier entries out of the dynamic load workspace: Laputa world plan -20.4% instructions, 80-load probe -70.6%, identical plan. Linking imports to cached prepared programs is blocked by the verifier: `ExternalCall` accepts only stdlib-registry effects, and each import's callables must be functions of the same program.
- **Recommendation:** Remove the remaining per-load checking costs in `src/sema/check` (merging imported outputs in `module_driver.rs`, `infer_default_parameter_types` re-checking root statements, `CompactBodyFacts::collect` walking the whole program); then decide whether the verifier should accept cross-program user-function calls. Measure with the O4 load probe and the Laputa world plan.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-191 · P2 · Scalar pure helpers remain slower than inline expressions

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; `dev/performance/abstraction/inline-{a,b}.xsh`
- **Problem:** Before boxing frame continuations, caller-inclusive allocation traffic no longer scaled with scalar calls, but the helper still cost about 1.82x the inline expression in five verification-profile CPU pairs (busy host: paired ratio). Boxing return continuations adds an allocation for each stored continuation. Measurement (2026-11-24): Seven interleaved base/lane runs on a busy 32-core host (load 15.77/24.52/20.95 before and 6.85/15.07/17.95 after). Whole-process CPU helper/inline median ratio was 1.780x at base `86d33a4b6` and 1.776x after boxing; `inline-b` medians were 0.692 s (range 0.570–0.777) and 0.625 s (0.496–0.728), respectively. Instrumented execution CPU ratios were 1.570x and 1.813x; the wide ranges and busy host make the comparison inconclusive. The 1.25x target remains unmet. A separate 857-sample frame-pointer profile had `memcpy` at 15.59%, `ExplicitFrames::step` at 5.69%, `ExplicitFrames::eval_expr` at 3.07%, `sync_indexed_root_slots` at 2.91%, and `eval_indexed_expr` at 2.88% (self cycles). Measurement (2026-11-24): Seven interleaved base/lane runs of the abstraction suite on the busy 32-core host (load 24.67/23.90/21.76 before and 18.24/19.69/20.51 after) compared base `86d33a4b6` with boxed frame payloads at `258b41f75`. Whole-process CPU helper/inline ratio of medians was 1.827x at base and 2.203x on the lane. Base `inline-a` median was 0.771 s (range 0.500–1.427) and `inline-b` 1.409 s (0.928–2.389); lane `inline-a` was 0.665 s (0.376–1.085) and `inline-b` 1.465 s (0.932–1.956). All paired outputs matched. Instrumented execution CPU ratios were 2.048x and 2.136x. The busy host and wide ranges make the comparison inconclusive; the 1.25x target remains unmet. A separate frame-pointer profile captured 2,180 samples, with `memcpy` at 2.48% of self cycles. Cycle counts (2026-11-24): `perf stat -e instructions:u,cycles:u`, three runs per binary, verification profile, base `86d33a4b6` versus the lane (boxed `RuntimeError`, call-frame continuation, and large `FrameContinuation`/`FrameWork` payloads; 56 and 120 bytes, from 152 and 216). Spread under 1% in every cell. `inline-a` cycles 1.409e9 to 1.136e9 (-19.4%), `inline-b` 2.498e9 to 2.201e9 (-11.9%); instructions +0.5% and +1.3% (the boxes' allocations). memcpy fell from 15.6% to 2.5% of self cycles. The inline path gained more than the helper path, so the helper/inline cycle ratio rose from 1.77x to 1.94x; the remaining helper cost is call and frame work, not copying. Follow-up (2026-11-24): Hot work and continuation payloads stay inline; method arguments share the existing boxed successor with their metadata. Base `86d33a4b6`, boxed lane `258b41f75`, and follow-up sizes are 152/216, 56/120, and 112/152 bytes for continuation/work. Allocation slopes at 64/1,024 fields are map 6.08/6.00, 22.27/22.02, 6.08/6.00 and record 10.08/10.00, 31.27/31.02, 10.08/10.00 per read, respectively. Three interleaved verification-profile `perf stat` runs per binary produced `inline-a` median user cycles of 1.436e9, 1.134e9, 1.142e9 and instructions of 3.844e9, 3.864e9, 3.657e9; `inline-b` cycles were 2.508e9, 2.151e9, 2.140e9 and instructions 6.355e9, 6.439e9, 6.143e9. All runs returned `40000000000`; the shared 32-core host had background load (14.29/13.81/15.01 before measurement). The helper/inline target remains open. Cycle counts (2026-11-24, master `e343441e1`): `inline-a` 1.595e9 instructions, 0.541e9 cycles; `inline-b` 5.530e9 instructions, 1.907e9 cycles, so a helper call costs about 19.7k instructions over the inline loop body. The helper body `value * 2 + 1` lowers to the generic `ExprBinary` (scheduled, never in-place) while the inline assignment lowers to typed `IntBinary`: no expression tag carries a typed integer value, so a function's value or return position cannot use the typed operand path. A function-level "reads only slots" flag to skip caller publication around such calls never fires for that reason, and was dropped. A worker attempt (2026-11-24, parked on `lane/typed-tail` at `c697e30c3`) regenerated `formal/Xsh/IR/Raw/Exported.lean` without a new value form; the export fails `slot_past_the_owner_is_rejected` and `absent_driver_location_is_rejected` in `Certificate.lean`, and 42 `runtime::eval` tests (including `arith_route_tests` lowering assertions) fail.
- **Recommendation:** Add a typed integer and boolean value form for expression positions (a value or return statement, or an argument) so helper bodies over typed parameters lower to the typed in-place operands, updating the in-place proof and its formal model; then skip caller publication around calls whose bodies read only slots. Compare interleaved cycle counts on the abstraction suite and preserve call, pruning and traceback behavior.
- **Fix with:** make-it-fast, lifecycle-concurrency
- **Effort:** M

### XSH-198 · P2 · macOS child hooks still need descriptor isolation

- **Area:** Runtime processes, macOS
- **Where:** `Command::spawn` in `src/runtime/spawn.rs` (the macOS `pre_exec` + `execve` path); descriptor creation through the standard library and `src/modules/net`
- **Problem:** macOS has no atomic close-on-exec for `pipe` or `socket`, so a descriptor created on one thread is inheritable until its `FD_CLOEXEC` is set. A child forked on another thread in that window inherits it. Reproduced at `1f738519f` on macOS 27.2 arm64: running `core/tests/test-uu-sort-2.xsh::test_uu_sort_merge_batch_size_with_limit` (a `sort` under `ulimit -n 7`) beside the network tests with `xsht test --exact-ids-file` failed in one of three runs with `sort: cannot read: ...: Too many open files`, and in the full native suite in three of four runs; alone it passed 10 of 10, and beside 528 process tests without sockets 3 of 3. A diagnostic `ls -l /dev/fd` in that child showed an inherited socket at descriptor 12. Linux creates these descriptors with `O_CLOEXEC` and is unaffected.
- **Recommendation:** Hook-free absolute launches already use POSIX_SPAWN_CLOEXEC_DEFAULT; the leak is only the std fork route taken when child hooks exist. Translate the serializable hooks (signal defaults and mask, ordered stdio dup2, explicitly passed descriptors via addinherit_np, cwd via addchdir_np, process group) into posix_spawn actions so hooked launches also take the CLOEXEC_DEFAULT route, and keep a closure hook only for Linux-only steps. For any residual fork route, exec a fresh image first and close unrelated descriptors there, where enumeration and allocation are legal, reporting errors through a close-on-exec pipe. The rejected `roadmap/xsh-198` experiment called proc_pidinfo and allocated after fork; do not reuse it. The plan abstraction and ordered-stdio translation can be regression-tested on Linux, but closing requires the original macOS reproducer (sort under ulimit -n 7 beside the network tests) on a macOS host, which this campaign did not have.
- **Fix with:** root-cause
- **Effort:** M

### XSH-192 · P3 · Repeated par-map stages repeatedly create workers

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/pipeline.rs` (`eval_indexed_par_map_parallel`: per-stage shared state, slot clone and thread scope); `dev/performance/par_map/setup-{many,one}.xsh`; `dev/performance/par_map.py`
- **Problem:** At equal work, 20 stages of 100 trivial items created 80 workers instead of 4 and cost 1.58x the CPU (range 1.54–1.62, busy host: paired ratio). The in-thread worker setup the profile measures is small (1.21 versus 0.88 ms in total), so the original profile left per-stage parent work unattributed: building the shared lowered state, cloning base slots, spawning threads and merging results, roughly 1 ms per stage. `par-map` is meant for heavy items, and Laputa's stages run once per command, so this matters only for many small stages. 2026-11-24 attribution: One verification-profile run per workload on a busy 32-CPU host (load average 20.85, 20.22, 20.69): `setup-many` (20 executions, 2,000 items, 80 workers) summed parent setup 27,674 ns, parent spawn 746,992 ns, parent wait 5,021,446 ns and worker setup 477,448 ns; `setup-one` (1 execution, 2,000 items, 4 workers) recorded 100,772 ns, 82,347 ns, 1,730,834 ns and 742,814 ns respectively. Parent spawn dominates the setup measures for `setup-many`; summed worker setup dominates for `setup-one`. Worker setup overlaps parent time, and this single profiled sample is not a performance comparison. Both scripts returned 101000 and complete profiles.
- **Recommendation:** Decide between reusing threads across stages and making shared-state construction cheaper using the parent-side attribution. Preserve ordering, failure selection and cleanup.
- **Fix with:** make-it-fast, lifecycle-concurrency
- **Effort:** M

### XSH-220 · P2 · Indexed IR rejects `?` on a call whose record argument holds `set.empty()`

- **Area:** Compiler lowering
- **Where:** indexed IR build (`compact.indexed-build`, `full_ir_verification`) for the ground match that `?` lowers to
- **Problem:** `xsht check` and `xsh` reject this valid program with `indexed IR could not encode full_ir_verification: ground match expression has no subject contract ... ExprModuleCall`. Reproduced with release builds of master `beaf9c127` plus XSH-216 and an older checkout build, aarch64-apple-darwin:
  ```xsh
  type State = {seen: Set[Str]}
  proc step(state: State) -> Result[State, Error] {
    Ok(state)
  }
  proc drive() -> Result[Int, Error] {
    let state = step(State(seen: set.empty()))?
    Ok(state.seen.len())
  }
  let n = drive()?
  print $n
  ```
  Binding the record first still fails; `["a"].to_set()` in the field, or `let none: Set[Str] = set.empty()` passed as the field, compiles and prints `0`. laputa-systems/buildlib's work-list `check_graph.reconcile` hit it.
- **Recommendation:** Give the `?` match subject the call's checked result contract when the argument's element type is inferred from the record field rather than the expression; add the reproducer as a native test.
- **Fix with:** root-cause

### XSH-214 · P3 · Native Linux cargo dev dist passes raw --defsym to the clang link driver

- **Area:** Build tooling
- **Where:** `native_dist` in dev/dist.xsh; `distribution_rustflags` in dev/targets.xsh (static-musl `link-arg=--defsym=...`); `mold_driver_rustflags` in dev/targets.xsh, applied only by dev/cargo_steps.xsh and dev/docker.xsh
- **Problem:** On this x86_64 Linux host (2026-12-04, master ac80e1354), `cargo dev dist` with the default auto Docker policy builds natively, links xshi through clang with `-B/usr/local/libexec/mold`, and fails with `clang: error: unknown argument: '--defsym=__isoc23_sscanf=sscanf'`. The native dist path adds the musl symbol aliases in linker form but never applies `mold_driver_rustflags`, which the other host-driver paths use. `cargo dev dist --docker always` avoids it.
- **Recommendation:** Apply the same driver-form conversion in native_dist when the host link driver is clang/mold, and add a dist flag test beside the existing cargo_steps flag tests.
- **Fix with:** root-cause
- **Effort:** S

### XSH-216 · P3 · Concurrent callbacks cannot be dispatched as individual workers finish

- **Area:** Runtime concurrency
- **Where:** `par-map` stage engine and `process.wait_any`; the spec's parallelism section (13.5) and the no-futures note in 11.8
- **Problem:** A bounded scheduler over typed callbacks cannot fill a freed worker slot until a whole par-map batch ends: par-map is eager, and the language has no futures, channels or wait-any for callbacks (process.wait_any covers process handles only). laputa-systems/buildlib's check_graph.reconcile therefore dispatches resource-disjoint batches. Its rolling journey (benchmarks/reconcile_workload.py variant rolling, run by make test-xsh XSH_AREA=reconcile) shows the effect at jobs 2: tasks first (fails at once) and a-waiting (waits up to 2 s for a marker) form one batch; z-release, which writes that marker, cannot start until the batch ends, so a-waiting fails with a deadline. The Python reference (tests/test_dag.py::test_blocked_task_does_not_delay_independent_ready_task) runs z-release in the freed slot and all three apply. Observed at pin 66a1e397e on macOS arm64; the batch semantics are platform independent.
- **Recommendation:** Add one bounded primitive that runs typed callbacks on a worker pool and yields each result as it completes (for example a par-map option that emits in completion order with the input index, or a callback worker set with wait-any), keeping par-map's captured-write rule, deadline stop and cleanup semantics. Acceptance: buildlib's check_graph.reconcile rewritten to dispatch on each completion passes the rolling journey with the same receipt as Python.
- **Fix with:** lifecycle-concurrency
- **Effort:** M

