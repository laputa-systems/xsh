Prefix: XSH
Next: 337

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-225 · P1 · Binding publication copies whole values, so top-level collection growth can be quadratic

- **Area:** Runtime, performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (`step_statements` publication before a statement) and `assign_binding_identity` in `src/runtime/eval.rs`
- **Problem:** Appends to a list variable are linear inside procedures and at top level when the loop body's statements read only slots (`items = items.push(i)`, `.extend`, `+`, `+=`: -99% instructions at 8,000 and 16,000 appends). A top-level loop statement that may read published bindings (a call such as `items.push(line.trim())` or `x = x + f(i)`, a method other than `push`/`extend`, `print`, `run`, a pipeline or a `match`) still publishes the changed list first, and publishing converts and copies the whole list, so such loops stay quadratic (8,000 appends with a `match` in the body: 11.0 G instructions).
- **Recommendation:** Owner steering (2026-12-05) makes this a primary architecture task: remove the synchronization and conversion between indexed slots and published bindings instead of adding more guarded fast paths. Compare three designs: selective publication from verified read sets; collection representations shared across both sides so publication does not rebuild lists and records; and one canonical binding representation with indexed access. The third is the most promising and the hardest to integrate. Preserve aliasing, captured writes, resource ownership, context-scope checks, signal observations, failed-assignment atomicity (`29cdb0153`) and cleanup. Acceptance: ordinary collection construction scales linearly with calls, branches, `match` and transformations in the loop body. Keep `tests/xsh/list-append-top-level-aliasing.xsh` passing and add those scaling cases. Top-level maps and sets grow linearly since `6327463e8` (`table = table.set(k, v)`, `table[k] = v`, `seen = seen.add(x)` and path assignments write through the binding store); a map spread `table = {...table, [k]: v}` still copies by its semantics, and a map or set that holds callables still copies on each write. Hooked top-level growth is linear since `6cb41a7d6`; growth under trace or inside a context scope still copies. Acceptance (2026-12-05 supplement): a generated inventory at N, 2N and 4N rows (N = 2,000): each row has an ID, a kind, a whitespace-padded label and a value; the loop trims, calls a typed helper, branches or matches on kind, appends the transformed record, and keeps one midway snapshot used after completion. Top-level, procedure, callback and stream forms; exact records, order, count, digest and snapshot; absolute CPU and allocation growth must be linear in the mixed form, not only in a `push`-only loop. Existing aliasing, capture, failed-assignment atomicity and scope tests stay the semantic guardrails.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-253 · P1 · A pipeline lets a stream's failure leave a Result function under the wrong error type

- **Area:** Checker, error model, streams
- **Where:** `check_iteration_propagation_arena` in `src/sema/check/stmt.rs`, which requires a `for` loop or comprehension over a stream that may fail to fit the enclosing function's error type through `check_propagation`; `check_structured_pipeline_arena` in `src/sema/check/stream.rs` and the `.collect()` method, which make no such check when they drain a stream
- **Problem:** XSH-226 made a failed stream pull leave the nearest propagation boundary as `?` would, so a function returning `Result[T, E]` returns the failure as its `Err`. The checker requires that failure to fit `E` only when a `for` loop or comprehension pulls the stream. A pipeline consumer (`|> collect()`, `.collect()`, `|> count()`, or `for x in s |> map { ... }`) pulls it unchecked, so the function returns an `Err` whose value is not an `E`. Before XSH-226 the same programs aborted at the pull with exit 3. The script at the end of this entry passes the checker. It then fails with `match-no-arm` (exit 3) on a match the checker treats as exhaustive. With an `Err(e)` arm instead, the parse error is handled as a `Narrow` and the script exits 0; `.collect()`, `|> count()` and `for x in numbers() |> map { |v| v + 1 }` behave the same. Writing `for x in numbers() { ... }` in `total` is rejected with `check.try-error: cannot propagate Error from function returning Narrow`.
- **Recommendation:** Apply the iteration rule to every consumer that drains a stream: when a pipeline or `.collect()` pulls a stream that may fail, call `check_propagation` with `Result[Unit, Error]` at the consuming span, as `check_iteration_propagation_arena` does. Add checker tests for each consumer form, and a native test that the script above is rejected with `check.try-error` and accepted when `total` returns `Result[Int, Error]`.
- **Fix with:** none
- **Effort:** S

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

```xsh
error Narrow = Bad

stream numbers() [error] -> Stream[Int] {
  yield "x".parse_int()?
}

proc total() -> Result[Int, Narrow] {
  Ok(numbers() |> collect() |> len())
}

match total() {
  Ok(n) => print f"ok {n}"
  Err(Narrow.Bad) => print "narrow"
}
```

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

### XSH-232 · P2 · Path.exists reports a dangling symlink as existing

- **Area:** Standard library, filesystem
- **Where:** `Path.exists` (documented in `docs/reference/stdlib.md` as "Checks a filesystem property for a path")
- **Problem:** `Path("dang").exists()?` returns `true` when `dang` is a symlink to a missing path, so it tests the entry (`lstat`), not the target. POSIX `test -e`, Python's `Path.exists` and Rust's `Path::exists` all follow the link and return false. The reference does not say which applies, and scripts ported from Python or shell inherit the wrong answer silently. Reproduced with the `e1b2e08b6` release build on macOS arm64. Found through usr sync (2026-12-05): the doctor port missed dangling owned paths, and the ffmpeg link check accepted a launcher whose target was gone. usr now uses `fs.stat(path, follow_symlinks: true)` at those sites.
- **Recommendation:** Make `Path.exists` follow symlinks like `test -e`, or keep entry semantics and rename or document it explicitly with a `follow_symlinks:` parameter. Either way, state the choice in the reference and add a dangling-symlink test.
- **Fix with:** none
- **Effort:** S

### XSH-233 · P2 · Dynamic module loads prepare functions the caller never calls

- **Area:** Runtime modules, language contract
- **Where:** `module.load`, `prepare_dynamic_module` in `src/runtime/eval/lowered_run.rs`; docs/SPEC.md module loading
- **Problem:** Recipe preparation is 58% of the Laputa catalog's instructions and about 42% of the world plan's. Laputa loads many recipe modules to read their metadata without calling most of their functions, but each load lowers and verifies every reachable function. `perf/neon-s4a-lazy-module` (`6d6975aa5`) lowered functions on first use: catalog -18.6%, world plan -12.5% instructions. It also moved build failures of deferred functions from a catchable `module.load` error to an uncatchable first-call failure. Exact detection at load time costs the whole win.
- **Recommendation:** Keep the current error contract (owner, 2026-12-05): every build failure of a loaded module stays a catchable `module.load` error, reported at load time. Operational tools such as usr sync depend on precise failure handling and recovery. The lazy-module branch is rejected as designed, and no deferred or data-only preparation mode that moves failure timing is authorized. Reduce repeated preparation through the prepared-program cache, extended to `module.load` preparations, and exact reuse of checked, lowered and verified imports instead. Deferred lowering is acceptable only if a cheap load-time check reports exactly the same failures with the same text.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-235 · P2 · Verified payload and store provenance is a debug assertion, not a type invariant

- **Area:** Runtime, indexed IR, safety
- **Where:** instruction and driver payload views in `src/runtime/eval/indexed/full/schema.rs` (`decode`, `DriverPayloadView::decode`); unchecked verified field reads from `1a1e65888`..`de0e16492`
- **Problem:** Verified string and span fields are read without bounds checks because the full IR verifier already checked them. That is sound only when the payload belongs to the exact store that was verified. `7d7e1a30d` checks this with `debug_assert!(payload.check_store(execution).is_ok())`, so release builds rely on every caller pairing them correctly, and nothing in the safe interfaces prevents a mismatched pair.
- **Recommendation:** Make the verified execution own or brand its payloads so a payload from another store cannot be constructed or passed through safe interfaces, then drop the debug assertion. Add a focused Lean model and production-correspondence test of that boundary; broad Lean expansion stays paused. Owner steering, 2026-12-05.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-240 · P2 · Live deadlines and child handles turn off the scalar fast paths

- **Area:** Runtime, performance
- **Where:** `scalar_fast_path_ready` in `src/runtime/eval.rs`; its call, expression and integer-pipeline routes in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` and `serial_pipeline.rs`
- **Problem:** The gate excludes deadlines, retained process handles, live process streams and network jobs, as well as observers and pending cancellation. The registered-signal-hook exclusion is gone since `6cb41a7d6`: a hook reads the bindings captured when it was armed (SPEC 12.2), so an idle hook never needed live publication, and hooked rows now cost what unhooked rows cost. Operational scripts such as Laputa's concurrent executor keep computing while they own children, so the measured abstraction gains may not reach them. The size of the gap is unmeasured. Measured 2026-12-05 (`.work/evidence/lane49r/`): with the exclusions lifted, a helper loop costs 39% to 40% fewer instructions under a deadline or with an owned child, and an integer pipeline 91% fewer under a hook, a deadline or an owned child. Lifting them safely needed one work budget on every route, which cost +0.9% to +2.3% with no live context and +0.68% on the Laputa world plan, so the exclusions stay until the statement-driver rewrite (roadmap item 17, slice (a)); the parked branch `perf/lane49-live-contexts` holds the trial (`53a7ce328`, `25d15b2cf`) and the measurement harness is on master (`dev/performance/abstraction.py` contexts). XSH-274 holds the liveness gaps found on the way.
- **Recommendation:** Run one existing direct/helper pair and one loop/map-filter-fold pair with no context, under an unfired signal hook, under a nonexpiring deadline, and while owning an idle ready child; compare absolute times and exact results, with route evidence that does not itself force a route (XSH-234). Add untimed witnesses that deliver the signal, expire the deadline and cancel the child during computation. If the gap is material, prefer shared typed execution with safe polling; never drop a liveness guard.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-254 · P2 · A SIGTERM that lands as `main` finishes exits 3 with the error cleanup skipped

- **Area:** Runtime, signals, cleanup order; runtime integration tests
- **Where:** the `PipelineStatus` scenario of `signal_storm_leaves_no_orphans_and_runs_cleanup_once_in_order` in `tests/runtime/signal_storm.rs`, and `check_cleanup_sequence` there, which expects `["outer-err", "outer"]` from any run that exits 3
- **Problem:** When SIGTERM arrives after the body of `main` has completed (its stdout is complete), xsh exits 3 having run only the `outer` defer: the `errdefer` was already skipped because the body succeeded. The test rejects that outcome, so `test-runtime` fails intermittently; seeds 69 and 80 failed this way in two gate runs on 2026-12-05. It is not a regression: running the `PIPELINE_STATUS` script by hand and sending SIGTERM 262 to 287 ms after its `ready` marker appears reproduced it in 5 of 200 runs on `0a2154958` and 4 of 200 with the XSH-226 fix. The gate hits it more often under load, when the body finishes closer to the injected signal. Whether a signal observed after the body succeeds should fail the run is undecided; if it should, the skipped `errdefer` contradicts the cleanup order the test pins.
- **Recommendation:** Decide the contract for a signal observed after `main` returns successfully: either exit with the completed status and cleanup sequence, or fail the run before the defers start so `errdefer` runs. Then make `check_cleanup_sequence` accept exactly that outcome, and add a deterministic case that sends the signal from inside the `outer` defer.
- **Fix with:** root-cause
- **Effort:** S

### XSH-255 · P2 · The signal storm's fixed 10 s exit bound fails ordinary runs on a busy host

- **Area:** Runtime integration tests, signals, verification gates
- **Where:** `EXIT_BOUND` in `tests/runtime/signal_storm.rs`, used by `execute` (kill the run and panic with "did not exit within"), by `check_outcome` ("cancellation took") and by the escaped-descendant readiness wait
- **Problem:** The bound exists to catch a run that never exits: a cancellation that never completes, a cleanup that blocks, or a child that keeps xsh alive. It is one fixed wall-clock limit for the whole run, so it cannot tell a hung run from a slow one. At load 60 to 120, ordinary passing runs come close to it (up to 9.17 s for `LiveStream`, whose unloaded run takes about 0.6 s), and `SpawnSetup` seed 83 exceeded it with no signal injected, so `test-runtime` fails on a busy host without any defect. On 2026-12-05, `LiveStream` seed 19 timed out in a gate run and passed when rerun alone.
- **Recommendation:** Separate hung from slow. Fail a run only when it makes no progress for a bounded interval, counting stdout bytes, new marker files and changes to the live tagged process set as progress, and keep a generous hard cap (for example 60 s) for a run that keeps making progress without exiting. Report each run's elapsed time in the failure detail so slow hosts are visible without failing the case.
- **Fix with:** root-cause
- **Effort:** S

### XSH-256 · P2 · Breaking out of a `run.stream` loop intermittently hangs on Linux arm64

- **Area:** Runtime, process streams, cancellation
- **Where:** `impl Drop for ProcessStream` in `src/runtime/process.rs`, which runs when a `for` loop over `run.stream` leaves early
- **Problem:** A `for` loop over `run.stream` that `break`s on its first row sometimes never exits on Linux arm64. The reproduction at the end of this entry exits in about 0.2 s when it works. In 40-run batches with each run under `timeout 20`, the release `xsh` (`--release`, features `xsh/net xsh/ssh xsh/tools`) hung at both revisions in the pinned test image (`--platform linux/arm64`) on a macOS host at load 65 to 77. `40151e2be` hung 16, 0, 0, 0 and 0 times out of 40 (16/200), and `4c98de932` hung 0, 6, 0 and 0 times (6/160). Hangs came in bursts, so the rate depends on host load. The same `40151e2be` build hung 0 times out of 40 on Linux x86-64 (Alpine, 8 CPUs, load about 25) and 0 out of 40 on macOS arm64. Separately, on macOS, `40151e2be` hung about 4 times in 14 under load, while its parent hung 0 times in 30. A loop that stopped at the first run still alive after 15 s and dumped `/proc` state ran 300 times on arm64 without a hang, so no stack, wait channel or fd state has been captured, and the cause is unproven. usr sync and buildlib's XSH library do not use `run.stream`, but any script that stops reading a producer early can hang. Reproduction: save `proc main() [process, error] -> Result[Unit, Error] { for row in run.stream --text sh -c "while :; do echo row; sleep 0.01; done" { break } }` as `repro.xsh` and run `i=0; hang=0; while [ $i -lt 40 ]; do i=$((i+1)); timeout 20 xsh repro.xsh >/dev/null 2>&1; [ $? -eq 124 ] && hang=$((hang+1)); done; echo "hang=$hang/40"`.
- **Recommendation:** Capture a hung run before changing code: on the arm64 host, loop the reproduction under load and, when a run passes 15 s, record every thread's `/proc/<pid>/task/*/{wchan,syscall,stack}`, the child's state and both processes' open fds (on macOS, `sample <pid>`). Then make the early drop of a process stream bounded: close the read end, signal the producer and reap it without any wait that depends on the producer making progress, and add a native test that loops the early `break` against a producer that never stops.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

### XSH-257 · P2 · `xsh --version` does not report the source revision

- **Area:** CLI, release identity
- **Where:** the `--version` and `--help` output of the `xsh` binary
- **Problem:** The binary reports only `xsh 0.0.1`, so nothing on a host can check a binary against the `SOURCE_REVISION` column of usr's runtime lock (`bootstrap/xsh-runtime.lock`). usr's XS-5 qualification journey has to take the revision as a declared input (`XSH_QUALIFY_XSH_REVISION`) and report it as declared, not observed.
- **Recommendation:** Embed the 40-hex source revision at build time, plus a dirty marker when the tree was modified, and print it from `xsh --version`, for example `xsh 0.0.1 (4c98de932de01835eedbd06ab5de3f6b1b55f951)`. Keep reproducible builds byte-identical for the same revision. Acceptance: a release asset's `--version` names the revision in its release tag, and a test checks the format.
- **Fix with:** none
- **Effort:** S

### XSH-259 · P2 · `fs.children` fails the whole listing when an entry is renamed away mid-listing

- **Area:** Standard library, filesystem, directory listing
- **Where:** `direct_directory_entry_value` in `src/modules/fs.rs`, which calls `symlink_metadata` on each entry after `readdir` returned it and maps any error to `fs-ls`
- **Problem:** Listing a directory while another process replaces files in it fails with `fs-ls: DIR: No such file or directory`, naming the directory although it exists: the entry `readdir` returned was renamed before the per-entry stat. Reproduced by the usr sync campaign on macOS arm64 on 2026-12-05 with a 40151e2be build: 3000 `fs.children(dir)` calls beside a loop of create plus `os.replace` in that directory fail, while `FsRoot.children`, which does not stat entries, survives the same churn. usr sync hit it when one task listed `~/.local/bin` as a parallel task published a launcher there and now uses the rooted listing. Any caller that lists a directory with concurrent atomic writers gets a spurious failure it cannot distinguish from a missing directory.
- **Recommendation:** Treat ENOENT from the per-entry stat as that entry having left the directory and skip it; keep every other error, and make an error that does surface name the entry path, not the directory. Acceptance: the churn loop above completes, and a listing of a directory that is itself removed still fails.
- **Fix with:** root-cause
- **Effort:** S

### XSH-273 · P2 · Scalar and inline routes differ from frames in tracebacks, method observation and block scope

- **Area:** Runtime, evaluator, observation
- **Where:** `src/runtime/eval/indexed/full/scalar_calls.rs` (nested-call markers, `statement_spans`, `StrTrim`); `single_value_block_tail` in `src/runtime/eval/lowered_run/indexed_run/operands.rs` and the value-block shortcut in `explicit_run.rs`
- **Problem:** From the review of the effect replay fix (`0508484b3`; `.work/evidence/review-lane64-astra.md`), each read against the code, none yet run except where noted. A failure inside a scalar callee inlined into its caller loses the callee's traceback frame. `StrTrim` on the scalar route emits no method trace events and no profiler site. A single-expression value block whose tail acquires a resource and discards the handle (`{ (fs.lock(path, nonblocking: true) is Ok(_)) }`) runs without its block scope, so the resource lives until the enclosing procedure exits; forced frames release it at the block. A method receiver taken out of a local slot is not put back when dispatch fails after the take. A direct scalar call checks room for one call frame, so at the call depth limit a helper that inlines or forwards to another (`outer` calling `leaf` at depth 99,999, `.work/evidence/scalar-route/call-depth-boundary.xsh`) returns its value where forced frames report `stack-overflow`; run and confirmed. The review of the memoized preflight (`.work/evidence/review-lane64b-gemini.md`) lists the tests these routes still lack: a module loaded under the other argument kind with an inline `trim` child after an effectful sibling, typed integer stages at `i64` overflow and with `Bool` or `Status` items, and a profiled `trim` helper. Unproven: the decoder marks an `ExprResultFallback` with a wrapper site in place when both operands are, so an image whose right operand is not the scheduled value block the compiler always emits would evaluate `Result[T]? ?? fallback` without its wrapper mode (`.work/evidence/review-lane58c-gemini.md`, finding 2); three attempts to build such a program were each refused by the verifier (generic declaration disagreement, a child referenced twice, an instruction not owned by the body), so it may be unreachable. The coverage item (hits recorded ahead of execution on the prepared scalar route) was fixed by lane 79 in `8041e2f60` (`scalar_plan_coverage_stops_at_the_failing_statement`, `crates/xsht/tests/fixtures/coverage/routes.xsh`).
- **Recommendation:** Reproduce each with a default-against-forced-frames test first. Then: keep nested-call markers for error unwinding, record coverage as statements run, route observed runs to dispatch that emits the events, keep the block scope whenever the tail can acquire a scoped resource, and restore a taken receiver on dispatch failure.
- **Fix with:** root-cause
- **Effort:** M

### XSH-274 · P2 · A deadline or signal waits for a whole materialized stage or expression to finish

- **Area:** Runtime, liveness
- **Where:** materialized stages and standalone folds in `src/runtime/eval/lowered_run/indexed_run/serial_pipeline.rs` and `pipeline.rs`; `any`/`all`, expression-form `flat-map` and projected fields in `values.rs`; expression continuations in `explicit_run.rs`
- **Problem:** On master, on the default route and with forced frames alike, `within 1ms { xs |> sum() }` over a collected list of three million integers returns the sum instead of `Err(Timeout)`, and so does `within 10ms { [0] |> repeat(4000000) }`: a materialized stage is drained between polls, against SPEC 10.4. A record literal that sends its own process `USR1` and then divides by zero in a later field reports the division before the hook runs; `any` and `all` predicates, an expression-form `flat-map` and a projected-field fault likewise run ahead of a pending signal. Witnesses: `.work/evidence/lane49r/materialized-sum-deadline.xsh`, `materialized-repeat-deadline.xsh`, `signal-before-fault.xsh`. On the default route an integer pipeline also takes about 8 ms from a delivered hook or an unhooked SIGINT to process exit, against 1.7 ms with forced frames (measured at `6cb41a7d6`; cause not established).
- **Recommendation:** The parked branch `perf/lane49-live-contexts` (`7d5f629de`, `ac8edbe71`) fixes all but the short in-place record with one evaluator work budget charged on every route, proves each charge with a mutation, and adds the native witnesses in `tests/xsh/scalar-routes-live-contexts.xsh`; it costs +0.96% on an integer pipeline with no live context and +0.66% on the Laputa world plan, over the campaign limit, so it was not landed. Carry its tests and its route audit (`.work/evidence/lane49r/round2-route-audit.md`) into the statement-driver rewrite (roadmap item 17, slice (a)), where one checkpoint per statement and per loop turn can pay for the budget, and land the polls there.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

### XSH-305 · P2 · A warm module hit holds private copies of imported schemes and contracts per plugin

- **Area:** Prepared cache, modules, memory
- **Where:** the module image tail in `src/runtime/eval/indexed/full/program_image/module_tail.rs` and where it is installed in `prepare_dynamic_module` (`src/runtime/eval/lowered_run.rs`)
- **Problem:** A warm `module.load` installs the module's checked interface from its image tail instead of running the checker. Each plugin's tail carries the qualified schemes and checked contracts of every function in its import closure that the image contains, and decoding allocates them again for each plugin. Before the tail, the checker shared one `Arc` per imported function through the workspace's module records. Measured when the lane wrote the tail (2026-12-05, warm Laputa rows, measured alone): peak RSS about 70 MB without the tail and about 82 MB with it (catalog 68.4 to 82.4 MB, plan 75.0 to 82.9 MB); sharing within one tail recovered about 5 MB and the rest is duplication across plugins. Later interleaved samples under load were bimodal (about 70 and 95 MB) and showed no clear difference, so measure again before acting. Lane 89 measured the duplication on lane 87's build (2026-12-06): functions already decoded and verified for an earlier preparation in the same process are 80% of the rows and image bytes of the 64-plugin fixture and 54% and 52% of the warm Laputa catalog (1,466 functions in images, 400 unique; `make.xsh` is copied into 31 images, `util.xsh` into 41), and re-decoding, re-verifying and re-deriving them is 54.4% of the instructions of the 64-plugin hit, 27.5% of the warm catalog and 12.1% of the warm plan. Peak RSS on a loaded host: warm catalog 85.5 to 87.6 MB, warm plan 108.5 to 110.3 MB.
- **Recommendation:** Intern decoded schemes and contracts across preparations, scoped to the symbol owner (symbol identities can be owner-relative, so a process-wide map keyed only by name is unsafe). The unit images of roadmap item 13 remove the duplication instead, by loading each shared import closure once per process; prefer that if it lands first.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-320 · P2 · A signal that arrives while a program is checked waits for the checker, and SIGINT is then dropped

- **Area:** Runtime
- **Where:** signal handling between process start and the evaluator's first interruption check (`src/main.rs` startup, the checker in `src/sema/check`); compare XSH-254 and XSH-274
- **Problem:** With a program whose check takes about 11 s (the XSH-315 program at n = 22, master `623ebd33e`, verification build, cache off), `kill -TERM` sent 1 s after start is acted on only when checking ends, 10 s later, with exit status 3; `kill -INT` sent at the same point is not acted on at all: the program runs to its end and exits 0. At n = 30 a `timeout 60` wrapper did not stop the process, which ran 2,375 s until SIGKILL (lane 91, 2026-12-06). The handlers set a flag that only the evaluator polls, so no phase before evaluation (parse, check, lower, verify, prepared-cache work) can be interrupted, and an interrupt that lands there is lost once evaluation of a short program starts and ends without a poll.
- **Recommendation:** Until the evaluator owns signal service, leave SIGINT and SIGTERM at their default disposition (or exit from the handler with the conventional status when no evaluator has started), and make the first evaluator poll honor a flag set earlier. Test with a slow-checking fixture and with a signal sent before the first statement runs: exit 130 for SIGINT and the SIGTERM status the SPEC gives, within a bound.
- **Fix with:** root-cause
- **Effort:** S

### XSH-192 · P3 · Repeated par-map stages repeatedly create workers

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/pipeline.rs` (`eval_indexed_par_map_parallel`: per-stage shared state, slot clone and thread scope); `dev/performance/par_map/setup-{many,one}.xsh`; `dev/performance/par_map.py`
- **Problem:** At equal work, 20 stages of 100 trivial items created 80 workers instead of 4 and cost 1.58x the CPU (range 1.54–1.62, busy host: paired ratio). The in-thread worker setup the profile measures is small (1.21 versus 0.88 ms in total), so the original profile left per-stage parent work unattributed: building the shared lowered state, cloning base slots, spawning threads and merging results, roughly 1 ms per stage. `par-map` is meant for heavy items, and Laputa's stages run once per command, so this matters only for many small stages. 2026-11-24 attribution: One verification-profile run per workload on a busy 32-CPU host (load average 20.85, 20.22, 20.69): `setup-many` (20 executions, 2,000 items, 80 workers) summed parent setup 27,674 ns, parent spawn 746,992 ns, parent wait 5,021,446 ns and worker setup 477,448 ns; `setup-one` (1 execution, 2,000 items, 4 workers) recorded 100,772 ns, 82,347 ns, 1,730,834 ns and 742,814 ns respectively. Parent spawn dominates the setup measures for `setup-many`; summed worker setup dominates for `setup-one`. Worker setup overlaps parent time, and this single profiled sample is not a performance comparison. Both scripts returned 101000 and complete profiles.
- **Recommendation:** Decide between reusing threads across stages and making shared-state construction cheaper using the parent-side attribution. Preserve ordering, failure selection and cleanup.
- **Fix with:** make-it-fast, lifecycle-concurrency
- **Effort:** M

### XSH-214 · P3 · Native Linux cargo dev dist passes raw --defsym to the clang link driver

- **Area:** Build tooling
- **Where:** `native_dist` in dev/dist.xsh; `distribution_rustflags` in dev/targets.xsh (static-musl `link-arg=--defsym=...`); `mold_driver_rustflags` in dev/targets.xsh, applied only by dev/cargo_steps.xsh and dev/docker.xsh
- **Problem:** On this x86_64 Linux host (2026-12-04, master ac80e1354), `cargo dev dist` with the default auto Docker policy builds natively, links xshi through clang with `-B/usr/local/libexec/mold`, and fails with `clang: error: unknown argument: '--defsym=__isoc23_sscanf=sscanf'`. The native dist path adds the musl symbol aliases in linker form but never applies `mold_driver_rustflags`, which the other host-driver paths use. `cargo dev dist --docker always` avoids it.
- **Recommendation:** Apply the same driver-form conversion in native_dist when the host link driver is clang/mold, and add a dist flag test beside the existing cargo_steps flag tests.
- **Fix with:** root-cause
- **Effort:** S

### XSH-221 · P3 · cargo dev gate loses test binaries that earlier cases in the same run built

- **Area:** Build tooling
- **Where:** product observation in dev/gates.xsh (`ExecutionError.ProductUnavailable`); kache cargo-gc collection, which runs after each gate cargo step (`Collected N stale units ... in target/aarch64-apple-darwin/debug`)
- **Problem:** On macOS arm64 (2026-12-05, branch feat/callback-completion at d392ddcd8, worktree target dir), `cargo dev gate <changed paths> --status` after a full selected run reports cases that passed in that run as `stale (product unavailable: target/aarch64-apple-darwin/debug/build/<crate>/<hash>/out/<binary>: ExecutionError.ProductUnavailable)`, for example test-core-unit, test-ambient-fs-policy and test-ssh-unit, while their neighbours stay current. The gate's cargo steps print kache collections; one removed 427 units (870 MiB). A large change scope therefore cannot finish green in one run; the lane reran the stale cases separately.
- **Recommendation:** Reproduce with a scope of at least two Rust test cases that build distinct test binaries and confirm which collection removes the first binary. Keep products the run still needs alive until their status is recorded, or record status from the digest captured at execution.
- **Fix with:** root-cause
- **Effort:** M

### XSH-223 · P3 · A script error family named like an imported module's private family fails to compile with no cause

- **Area:** Checker diagnostics
- **Where:** `compact.indexed-build`; observed with the `cd30aa848` release build
- **Problem:** When module `mod` declares a non-exported `error SameName = Invalid` and a script that `use mod` declares its own `error SameName = Usage | Failed`, any `failure is SameName.Failed` test in the script fails `xsht check` and `xsh` with `err[compact.indexed-build]: this function cannot be compiled yet: statement \`if\``. Renaming either family fixes it. A private family should not be visible to the importer, and the message names neither the collision nor the fix.
- **Recommendation:** Keep a module's private error families out of the importer's namespace, or report the duplicate family name with both declaration sites.
- **Fix with:** root-cause
- **Effort:** S

### XSH-224 · P3 · A body limit hides a failing HTTP status

- **Area:** Network
- **Where:** `crates/xsh-net/src/lib.rs` `h12_collect_response` (body-limit check) before the `fail_status` check in the request path (around line 1283), and the matching path near line 1383
- **Problem:** `net.request({url, method: "GET", max_body_bytes: 2, fail_status: true})` against a URL that answers 404 with a larger body fails with `net-body-limit` ("response body exceeds 2 bytes") instead of `net-status` ("HTTP status 404"). The status is known from the headers before any body is read, so a caller that bounds the body to a pinned asset size reports a misleading cause for a missing release. Found while porting usr sync's usr-hook download (2026-12-04).
- **Recommendation:** When `fail_status` is set and the final status is outside 2xx, discard the body and return `NetError::http_status` before collecting it; add a regression test with a small `max_body_bytes` and a 404 body larger than it.
- **Fix with:** none
- **Effort:** S

### XSH-227 · P3 · No way to read a bounded prefix of a file

- **Area:** Standard library, filesystem
- **Where:** `Path.read_bytes()`, `Path.bytes_lines()`
- **Problem:** A script that needs the first few bytes of a file, such as a format's magic number, can only read the whole file (`Path.read_bytes()`) or the first line-delimited chunk (`Path.bytes_lines()`), and a binary file's first "line" has no bound. usr sync's archive installers (2026-12-04) detect zip by its `PK\x03\x04` prefix on a downloaded body. Streaming that body to disk to cap memory brings the whole file back into memory just for those four bytes.
- **Recommendation:** Add a bounded read, for example `Path.read_bytes(limit: Int)` or `Path.read_prefix(count: Int) -> Result[Bytes, Error]`, that opens with the same follow rules as `read_bytes` and returns at most `count` bytes. Test it on a short file, an exact-length file, a FIFO and a directory.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-234 · P3 · Coverage still sends four route families to frames

- **Area:** Profiler, runtime
- **Where:** `needs_frame_for_observation`, the `PatternIf` fast path and the stream fast-pattern loop in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; scalar plan eligibility under coverage in `src/runtime/eval/indexed/full/scalar_calls.rs`; pipeline scalar decode in `pipeline.rs` and `serial_pipeline.rs`
- **Problem:** The charter requires observation not to change execution routes. Profile (`721048842`) and trace (lane 74, `cb09e12f6`, `344c09682`) keep the unobserved routes. Since lane 79 (`8041e2f60`) coverage keeps the immediate statement driver, inline `if`, value-block and `try` expressions, straight-line scalar call plans and pipeline scalars, and reports what forced frames report (the lane's sweep: 434 of 434 files; the parent's independent check: 53 of 53). A covered run of `crates/xsht/tests/fixtures/profile/compute.xsh` costs 1.21x a plain run, down from 3.06x; the Laputa catalog 1.26x, down from 1.275x. Still sent to frames under coverage, because the route does not produce the decision events: (a) the single-arm regex pattern `if`, (b) the stream fast-pattern loop (a `for` whose body is only such an `if`), (c) scalar plans that branch, short-circuit or call another plan, and the prepared scalar route, which cannot say which statement failed, (d) pipeline value-block bodies.
- **Recommendation:** Give each of the four its decision events (arm outcomes, loop decisions, the failing statement) so it can stay on its route, in the order of what a covered Laputa run spends on frames; measure that first with `xsht profile` under coverage. Parity is checked with `.work/evidence/lane79/parity.py` (default route against forced frames).
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-236 · P3 · The shared module fact-row cache test never replays against a grown arena

- **Area:** Checker, tests
- **Where:** `loads_sharing_module_records_match_their_rows_once_and_match_full_publication` and `CompactImport::body_fact_rows` in `src/sema/check/module_record.rs`
- **Problem:** `301d3c28a` caches, per shared module record, the arena rows each imported module's body facts name, and replays them on later loads. Its safety argument is that the workspace arena only grows. The test parses both entries and both modules into one `ArenaProgram` up front, so the cache is never replayed against a later, larger arena; its reuse assertion cannot fail because a `OnceLock` cannot be set twice; and the two modules never write the same row, so later-import-wins and collect-yield removal go untested. The cache is also valid only if a module's checked output names spans in module sources alone, and nothing checks that. An independent review (2026-12-05) found no defect in the code itself.
- **Recommendation:** Replay the second load against an arena grown by a newly parsed entry and module, include two imports that publish facts for the same row, and compare with full publication fact by fact. Pass the module's source to `body_fact_rows` and assert that cached rows name only module sources.
- **Fix with:** test-audit
- **Effort:** S

### XSH-237 · P3 · net.request cannot return the headers of a response whose body exceeds the limit

- **Area:** Standard library, net
- **Where:** `max_body_bytes` handling in `src/modules/net.rs` and `src/runtime/eval/modules/net.rs`
- **Problem:** A response whose body exceeds `max_body_bytes` fails as `NetError.Other` and its status and headers are discarded; neither `net.request` nor `net.download` can keep the headers and a truncated body. usr's `sync` asset-identity probe (2026-12-05) asks for `Range: bytes=0-0` to read an ETag; a server that ignores `Range` and sends a large body makes the probe fail, so the XSH executor repeats the request as HEAD, while the Python reference reads the headers and the first 64 KiB of the body. A host that rejects HEAD on signed URLs would give the two executors different identities.
- **Recommendation:** Add an option, such as `truncate_body: true`, under which a body over `max_body_bytes` is cut at the limit and the response reports the truncation, with its status and headers kept. Add a loopback test against a server that ignores `Range`.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-252 · P3 · SIGTERM and SIGINT do not cancel `fs.copy_file` while it is blocked reading a FIFO

- **Area:** Runtime, signals, filesystem
- **Where:** cancellation of blocking host filesystem reads, observed in `fs.copy_file`
- **Problem:** On macOS arm64 at `4c98de932`, a script running `fs.copy_file(p"in.fifo", p"out.bin", reflink: "never")` whose writer has written some bytes and then stalls ignores SIGTERM and SIGINT until the writer closes, then exits 3. SIGHUP kills it at once. The same signals cancel a stalled `net.download` promptly (`canceled: process work was canceled by signal 15`, exit 3). A parent that sends TERM to stop an XSH child cannot stop one blocked on a pipe or slow device. Found by usr's sync library-acquisition interruption tests (usr `tools/sync/test_xsh_acquire.py`), which now stall an HTTPS loopback download instead. Reproduce: `mkfifo in.fifo`, start the script, open the FIFO for writing, write `abc`, send SIGTERM to the xsh process, and observe that it stays alive until the writer closes.
- **Recommendation:** Let a pending cancellation interrupt a blocking read in host filesystem operations, for example by reading in bounded slices that check cancellation or by polling a non-regular source, and add a native test that cancels a copy from a stalled FIFO with SIGTERM and SIGINT.
- **Fix with:** none
- **Effort:** M

### XSH-258 · P3 · `process.list()` fails with ENOMEM on macOS while processes start

- **Area:** Runtime, process listing, macOS
- **Where:** `macos_process_records` in `src/modules/process.rs`, which sizes the `KERN_PROC_ALL` buffer from a first `sysctl` call and adds room for one process
- **Problem:** A script that called `process.list()` failed with `process-list: Cannot allocate memory (os error 12)` in 1 of 3 runs on macOS arm64 at load about 60 (debug build of `18768e616`). `sysctl` returns ENOMEM when the buffer is too small, and the fetch has room for only one process more than the sizing call counted, so the inferred cause is more than one process starting between the two calls; no run has captured the sizes. Nothing retries, so a test or script that lists processes on a busy macOS host fails without a defect in the caller. The argv[0] tests avoid it by reading their own record with `process.threads(pid)`, which queries one pid.
- **Recommendation:** Size the fetch with proportional slack (for example a quarter of the reported size) and repeat the size-and-fetch pair while the fetch returns ENOMEM, up to a small bound, then fail with the last error. Acceptance: a loop of `process.list()` calls beside a fork storm completes without ENOMEM on macOS.
- **Fix with:** root-cause
- **Effort:** S

### XSH-260 · P3 · A `for` header cannot end its iterable with a call that takes no arguments before the block

- **Area:** Parser, statements, pipelines
- **Where:** `for` statement parsing of the iterable expression before the body block; unproven beyond the one form below
- **Problem:** `for item in [1, 2] |> collect() {` is rejected with "expected `{` to start block", while binding the same pipeline with `let` first and iterating the local parses. Observed by the usr sync campaign on 2026-12-05 with a 40151e2be build; the cause in the parser was not investigated, so whether the empty call, the pipeline, or their combination triggers it is unproven. The message points at a brace that is present, so the author gets no hint about what to change.
- **Recommendation:** Reproduce with the three variants (pipeline without the call, call without the pipeline, both) to find the construct the header parser stops at, then either accept the form or report the real restriction at the offending token. Add a parser test for whichever is chosen.
- **Fix with:** root-cause
- **Effort:** S

### XSH-261 · P3 · The SPEC says `fs.temp_sibling` names its file as `write_atomic` does, and the three names differ

- **Area:** Documentation, filesystem
- **Where:** `docs/SPEC.md` near line 3961 (and `docs/templates/SPEC.md`), which gives `.NAME.RANDOM.tmp` "the way `write_atomic` names its own temporary file"; `rooted_write_atomic` in `src/modules/fs.rs` formats `.NAME.tmp.PID.NANOS`; `write_atomic_unnamed` there uses tempfile's default `.tmpXXXXXX`
- **Problem:** A consumer that sweeps temporaries a killed writer left behind must match their names, and the SPEC's sentence sends it to one pattern while the runtime produces three. Found by reading the source during the usr sync recovery work on 2026-12-05, where stale-stage cleanup had to match each form separately; not observed as a runtime failure.
- **Recommendation:** Either give the three writers one documented temporary-name form, or correct the SPEC sentence and document each form where its writer is specified, so cleanup code has a contract to match.
- **Fix with:** none
- **Effort:** S

### XSH-262 · P3 · `durability: .Barrier` fails where macOS refuses F_BARRIERFSYNC instead of issuing F_FULLFSYNC

- **Area:** Standard library, filesystem, durability
- **Where:** `Durability::sync_once` (macOS branch) in `src/modules/fs.rs`, reached from `fs.fsync`, `FsRoot.fsync`, `Path.write_atomic` and `FsRoot.write_atomic`; the durability paragraph of `docs/templates/SPEC.md`
- **Problem:** On macOS `.Barrier` issues `fcntl(F_BARRIERFSYNC)` and returns its errno unchanged, and the SPEC says neither option falls back. A filesystem that does not implement the barrier would fail the write even though `F_FULLFSYNC` there gives a stronger guarantee than the caller asked for. Unmeasured: no filesystem has yet been seen to refuse `F_BARRIERFSYNC`, and which ones refuse `F_FULLFSYNC` as well is also unknown.
- **Recommendation:** Record the errno each request returns on APFS, HFS+, exFAT, FAT32, SMB, NFS and one FUSE mount. If a filesystem refuses the barrier but accepts the full flush, retry with `F_FULLFSYNC` for that errno only, which strengthens and never weakens the guarantee; state it in the SPEC, and test it with the DYLD interposer in `tests/xsh/stdlib/fs_durability.xsh` returning that errno for `F_BARRIERFSYNC`.
- **Fix with:** none
- **Effort:** S

### XSH-265 · P3 · A record whose field symbol was recycled before a missed boundary loses that field's name

- **Area:** Runtime, symbols
- **Where:** `RecordMap::from_name_values` and `try_from_name_values` in `src/runtime/value.rs`, `foreign_spellings` in `src/symbol.rs`; the boundary conversions (`own_cross_program_record_keys`) in `explicit_run.rs`, `producer.rs`, `lowered_run.rs` and `module_utils.rs`
- **Problem:** A vector-backed record whose dynamic field names belong to another program is re-keyed by spelling at each program boundary. A boundary that is missed no longer aborts the process: when the active owner does not hold a name, the record is keyed by spelling if the name's slot is live and has never held another symbol. A name whose slot is vacant or was recycled may have meant another spelling, so `LoweredValue::into_value` keys that field `<invalid-symbol:ID>` (a read reports a missing field, never another field's value) and `lowered_record_arg` returns an `indexed-ir` error. Reaching that case still needs a missed boundary and a reload that recycles the slot; the lane 70 hunt (the crossing cases in `tests/xsh/record-symbol-boundaries.xsh`) found no missed boundary. The owner is still not part of the type, so nothing proves the boundary list complete, and the infallible conversion cannot report the recycled case as an error.
- **Recommendation:** Make `LoweredValue::RecordVec` carry its producer's owner (or an owner-checked field list built only from a frame's program), so conversion never depends on the active owner and a missed boundary cannot drop a name. Price the owner clone per record against the record rows and both Laputa oracles first.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-267 · P3 · The gate has no verification owner for the Lean sources under `formal/`

- **Area:** Tooling, gates, formal models
- **Where:** the component catalogue in `dev/gates.xsh`; `formal/README.md`
- **Problem:** `cargo dev gate PATH...` with a changed file under `formal/` (seen with `formal/Xsh/IR/Raw/Certificate.lean`, `FeaturesCertificate.lean`, `Conformance/Connected/RawRows.lean` and `RawRecordDocuments.lean`) stops at planning with "incomplete: unknown verification owner" and exits 2, so a change set that touches a Lean file cannot be gated by path at all; the batch gate of 2026-12-06 had to drop those paths and rely on a separate `lake build`. Twice in this campaign a Rust change shifted preloaded symbol IDs that a Lean document or certificate names, and only a manual `lake build` or a Rust conformance test found it.
- **Recommendation:** Give `formal/` an owner whose Change case runs the lake build that `formal/README.md` documents (or the connected conformance tests that read those files, if the toolchain cannot be in the gate image), and select the same case for the Rust files whose constants the Lean documents mirror.
- **Fix with:** none
- **Effort:** S

### XSH-270 · P3 · The IR verifier accepts a path literal of the wrong path type in a positional argument

- **Area:** Runtime, IR verifier
- **Where:** argument and export type checks in `src/runtime/eval/indexed/full.rs`; found through a resealed module image in `tests/runtime/prepared_cache.rs` on `perf/lane40-module-load-cache`
- **Problem:** A stored image whose path literal was changed so that a `Path` reaches a positional `RelPath` parameter, or a typed `RelPath` export, passes verification and fails at run time with "lowered call expected RelPath, found Path". The same literal passed as a named argument is refused by the verifier. The run-time check catches it, so nothing unchecked is reached, and only a writer of the user's own 0700 cache directory can produce such an image; entry images are probably exposed the same way. Lane 82 narrowed it (2026-12-06): the gap exists only when the call's result is not demanded. A forged `RelPath` positional literal passes when the result goes to a `let`; the named form, and the same call inside `assert`, are refused, because the producer proof follows demanded values (the same cause as XSH-313). The reduced test `positional_relative_path_arguments_preserve_their_literal_origins` was written and left out of the lane.
- **Recommendation:** Add a proof demand at each ground call argument whose parameter is a validated type, or give positional arguments the checked-type fact named ones get; take it with XSH-313. Land the reduced test with the fix.
- **Fix with:** root-cause
- **Effort:** S

### XSH-282 · P3 · The IR verifier refuses a callable result whose type names its own callee's enum

- **Area:** Runtime, IR verifier
- **Where:** the `TypedCall` arm of `producer_target_walk` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs` (the error "typed callable result depends on its own callee")
- **Problem:** A valid program that calls a callable taken out of a recursive enum and feeds the result back to the same match (`enum Step { Next(pure(x: Int) -> Step), Done }` walked by a recursive `walk(f(1))` or by a loop that assigns `cur = f(1)`) fails to build with `err[compact.indexed-build]`. Before the XSH-266 fix it failed the same way with "ground callable has no resolved lexical function identity for ExprTypedCall", so this is a missing acceptance, not a regression; `test_recursive_enum_callable_result_is_refused_by_the_verifier` in `tests/xsh/module-returned-callables.xsh` pins the current diagnostic. The same review suspected that the nested producer-demand decoder inherited by `checked_binding_identity_writer_type` could skip a needed proof; it concluded the demand cannot reach an unchecked access, and no reproducer exists. Review: `.work/evidence/review-lane68-gemini.md`.
- **Recommendation:** Accept the cycle co-inductively: assume the enum payload's declared callable type while proving the walk, and refuse a cycle whose producers disagree with that declaration. Land it with a forged-cycle test that the verifier must refuse, and turn the pinned test into an accepting one.
- **Fix with:** root-cause
- **Effort:** M

### XSH-301 · P3 · Lowering records no contextual type for a `Result` constructor that contains `Any`

- **Area:** Runtime, lowering, IR verifier
- **Where:** `records_contract` in `src/runtime/eval/lower.rs` (skips any constructor with `ty.contains_any()` because `authenticates_result_constructor` refuses `Any` in that record); `derived_only_from_uncontracted_success` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** For `proc f() -> Result[List[Any]] { Ok([7]) }` the lowering stores no checked type for the `Ok`, so the verifier derives one from the payload alone and used to refuse the program (CI run 47650124606, the fuzz soundness test). Lane 80 (`bf383e998`) makes the verifier accept a value whose every branch tail is an `Ok` with no checked type, relying on each payload being checked against the declared success type on its own. That helper must walk the same block tails and branch arms as the code that derives the type (`derive_checked_block_tail_expression`, `checked_branch_value_instruction`); if one walk changes, the other must.
- **Recommendation:** Record a separate contextual type for such constructors that the verifier checks with `ensure_closed_type`, then delete the fallback helper. Keep lane 80's forged-store tests in `consumer_defect_tests.rs` passing.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-303 · P3 · Typed-callable containment ignores modules inside records and optionals

- **Area:** Runtime, IR verifier
- **Where:** `checked_type_contains_typed_callable` in `src/runtime/eval/indexed/full.rs`
- **Problem:** The test sees a module only at the top level of a type. Lane 81 tried widening it to `contains_typed_callable() || reaches_module_callable_export()` for XSH-288 and reverted: it refuses the valid `let box = {m: a}` in a top-level `if` body with "temporary driver slot has no writer", because temporary record slots have no recorded initializer. The driver-step overwrite check (`385cb3758` on the lane, landed with lane 81) closes the forgery XSH-288 showed, so this is defense in depth.
- **Recommendation:** Record the structural initializer of a temporary record slot, then widen the containment test and keep `driver_step_local_writers_cannot_overwrite_an_active_local_slot` passing.
- **Fix with:** root-cause
- **Effort:** M

### XSH-306 · P3 · A module loaded through a `..` directory that is later removed initializes again

- **Area:** Modules, path resolution
- **Where:** `ImportResolutionSnapshot::unchanged` in `src/loader.rs`; the importer path that `EntryOperand::for_module` stores for a loaded module
- **Problem:** `module.load(p"/root/nested/../plugin.xsh")` records the import candidates of `plugin.xsh` under the importer as spelled, so `use helper` is stored as `/root/nested/../helper.xsh`. If `/root/nested` is removed and `/root/plugin.xsh` is then loaded, the reuse check cannot stat the stored candidate, treats the import as changed, and runs the module's initializers a second time although neither file changed. Older than the module image tail: the counter fixture printed `1 2` on master `35a43e64b` with the cache off, cold and warm. Removing `..` lexically is not a fix, because it names a different file when `nested` is a symbolic link.
- **Recommendation:** Store the importer as the directory the operating system resolved when the module was loaded, and resolve import candidates against it. Add the removed-directory case to `prepared_cache_initializes_a_module_once_under_every_spelling`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-307 · P3 · Module preparation keys follow the path spelling, and the tail oracle differs from production

- **Area:** Prepared cache, modules, test oracle
- **Where:** `module_key` in `src/loader.rs`; the preparation key and the tail oracle in `prepare_dynamic_module` (`src/runtime/eval/lowered_run.rs`)
- **Problem:** Three edges the warm-hit reviews left open, each read against the code. (1) On a case-folding Linux mount (ext4 `casefold`, vfat, CIFS) `canonicalize` keeps the requested casing, so `Plugin.xsh` and `plugin.xsh` get two preparation keys and the module initializes twice, with the cache off as well. (2) `module_key` ends in `to_string_lossy`, so two different files whose canonical paths differ only in bytes that are not UTF-8 share one key. (3) The tail oracle (`XSH_PREPARED_CACHE_ORACLE=1`) is not the production path: it runs the checker, which fills the workspace's shared module records that a production tail hit leaves untouched; a checker error returns a load failure instead of failing the assertion; and it compares tails with structural equality, so tails that bind identically (a vacuous schema expectation against none, `Unknown` against an empty known effect set on a pure function, two scheme spellings of one ground type, any strictly ordered `tag_variants` or `error_families`, which nothing at run time reads) fail the oracle.
- **Recommendation:** Key module preparations by file identity (device and inode) with the path kept as bytes. Run the oracle's check against a private copy of the module records, make a checker error fail the assertion, and either canonicalize the tail before it is stored or compare what binding compares. Drop `tag_variants` and `error_families` from the image state if they stay unread.
- **Fix with:** root-cause
- **Effort:** M

### XSH-309 · P3 · A module hit skips generic exports, and an alias takes its contract by name alone

- **Area:** Prepared cache, modules
- **Where:** `exports_run_under_verified_signatures`, `checked_module_interface` and the `export let` alias installation in `load_dynamic_module_inner` (`src/runtime/eval/lowered_run.rs`)
- **Problem:** From the last review of the module hit (`.work/evidence/review-lane57f-gemini.md`, findings 4 and 6), read against the code. Neither gives the host a value at a wrong type, because `.require` and each call check the verified program again; they are misses that should happen earlier. (1) A generic export has no checked signature, so `exports_run_under_verified_signatures` skips it: a resealed image without the generic function still hits and fails later at `.require` with `callable signature target is absent` instead of missing and rebuilding. (2) On a hit with no bound tail, an `export let` alias takes its checked contract and scheme from the checker by name and kind, without comparing them with the decoded target, and the scheme lookup does not compare the kind.
- **Recommendation:** Require every exported generic function to be present in the decoded program with a quantified scheme, and compare an alias's contract with the decoded target's verified signature before installing it. Add a resealed-image test for each.
- **Fix with:** none
- **Effort:** S

### XSH-313 · P3 · Slot type facts of ground functions and driver temporaries are not checked against their writers

- **Area:** Runtime, IR verifier
- **Where:** `slot_type_fact`, `verify_callable_slot_initializer`, `verify_temporary_driver_slot_types` and `verify_local_let_annotation` in `src/runtime/eval/indexed/full.rs`; `GroundProducerIndex::new_with_types` and `verify` in `full/producers.rs`; `slot_holds_plain_data` and `declare_slot` readers
- **Problem:** From the review of lane 86 (`.work/evidence/review-lane86-gemini.md`, findings 1 and 3), read against the code, not run; not reachable from checked XSH. In a generic function every slot type fact is checked against its verified writer. In a ground function or a driver step a fact that names no typed callable is not: the callable and annotation checks return early, and the producer proof is skipped when nothing demands producers and otherwise follows only demanded values. The verifier now reads the fact to admit a plain-data `let` to the driver, so a forged fact admits a `let` of a stream or callable, and a forged assignment to a slot outside its scope finds a different owner scope on the driver than on frames (a lock released at function exit instead of loop exit). The second case also holds for the scalar `let` rows that came before. No operand a row evaluates can create an owned host resource, and a forged image that runs a different valid program is outside the cache trust boundary, so these are equivalence and hygiene debts, not safety defects.
- **Recommendation:** Check every non-callable slot fact of a ground function and of a temporary driver slot against the verified type of each writer, as `verify_schemes` does for generic functions, and refuse a write to a slot outside its declaring block. Measure the verification cost on the Laputa rows; if it is not free, derive `let` admission from the verified type of the value operand instead of the fact.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-319 · P3 · Binding a warm module's interface spends as much outside contract derivation as inside it

- **Area:** Prepared cache, modules
- **Where:** `module_tail_binding`, `source_function_definition` and the function identity lookups around `derived_ground_contract` in `src/runtime/eval/lowered_run.rs`
- **Problem:** Measured by lane 89 with per-phase instruction counters on lane 87's build (2026-12-06, warm, all hits): the 64-plugin fixture spends 399M instructions in tail binding, of which 201M is `derived_ground_contract`; the Laputa catalog 106M, of which 83M. The rest, about 5% of the 64-plugin run and 1.7% of the warm catalog, is per-function lookup around the derivation, not derivation. Unit images (roadmap item 13) remove the repeats across importers but not the per-function overhead. The review of lane 87's delta (2026-12-06) showed the cost is quadratic: `source_function_definition` in `src/runtime/eval/lowered_run.rs` is called once per image function from `module_tail_binding` and each call collects and scans every top-level statement of the module. A generated plugin of N one-line pure exports loads warm and bound in 0.05 s at N = 2,000, 0.54 s at 8,000 and 1.98 s at 16,000, against 0.58 s with no cache at 16,000; with a `test` declaration first (so the loop stops at once and the checker runs) the warm load takes 0.58 s.
- **Recommendation:** Index the source's top-level definitions by namespace, name and kind once per binding, and the function identities once per module, instead of searching per function. Test that a 16,000-function module binds warm in less time than it loads with the cache off. Measure the 64-plugin hit and the warm catalog.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-322 · P3 · A `test` declaration in a loaded module makes every warm load of it run the checker

- **Area:** Prepared cache
- **Where:** `module_tail_binding` in `src/runtime/eval/lowered_run.rs` (returns `Unbound` at a `test` declaration or an image function with no source definition)
- **Problem:** A warm `module.load` binds the module's interface from the verified program only when every image function is a top-level source definition the derivation covers. A module that declares a `test` itself is `hit_checked`: the image verifies and then the checker runs anyway. Lane 87 counted 544 of 954 loadable modules under `core/` in that state; in Laputa 12 of 342 exporting files have tests and all are test files, so the oracles do not show it. Tests in imports are pruned from the image and do not prevent binding.
- **Recommendation:** Leave `test` bodies out of a module image the way imported tests are pruned, or bind the non-test functions and treat a test as absent from the interface. Assert through the receipt that a module with a test is `hit`, and that `xsht test` of that module still runs its tests.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-326 · P3 · The static module contract check holds a module to the contract's retained schemas only in `let m: C = ident`

- **Area:** Sema, modules
- **Where:** `check_static_module_schemas` in `src/sema/check/callable_contract.rs`, called only from `check_binding_arena`; `ModuleType::unmet_by` and `module_export_mismatch` in `src/sema/types.rs`
- **Problem:** With `rows.xsh` exporting `type Row[T] = {value: Int}` and `p.xsh` exporting `pure r(x: Int) -> rows.Row[Int]`, the contract `type C = module { export pure r(x: Int) -> rows.Row[Str] }` refuses `let m: C = p` statically and refuses `.require(C)`, but these are all accepted and print `accepted`: `need(p)` with `proc need(m: C)`, `let ms: List[C] = [p]`, `let box: {m: C} = {m: p}`, `let q = p; let m: C = q`, `let n: C = if true { p } else { p }`, and `pure give() -> C { p }`. A nested entry is also accepted statically where `.require` refuses: `let m: B = fwd` with `type B = module { export let sub: T }` (reviewer programs in `.work/tmp/review-scratch-91/t2/form*.xsh` and `t3/st2.xsh`). The assignability check is a pure function of two `Type`s and lacks three facts: the contract's `SchemaExpectation` (built from the annotation, not part of `Type::Module`); the exporting module's identity or each export's checked `TypeScheme` with its schema identities, which `Type::Module` loses once the value flows through a binding, `if`, return, field, item or nested entry; and the checker's `record_constructors`/`wire_enums` to build schema identities.
- **Recommendation:** Carry an `Arc` of the annotation's schema context on contract `ModuleType`s that name retained schemas, and carry per-export checked contracts (or the namespace) on module types produced from a static import, keeping both through inference; then call the `.require` comparison from `unmet_by` and delete the statement-form hook. Add one test per form listed above.
- **Fix with:** single-source-of-truth
- **Effort:** L

### XSH-327 · P3 · A static value-callable export and `.require` disagree on a module contract

- **Area:** Sema, modules
- **Where:** `module_export_mismatch` in `src/sema/types.rs` (value entries use only `Type::matches_expected`); `check_static_module_schemas` in `src/sema/check/callable_contract.rs` skips every entry that is not `ModuleExportType::Callable`
- **Problem:** With `pure tune(s: shared.Settings) -> shared.Settings` (`Settings = {name: Str, level: Int = 1}`) and `export let tunev = tune`, a static `let m: C = plugin` is accepted where `C` names `export let tunev: pure(s: shared.Other) -> shared.Other` (`Other` has the same fields without the default), while `.require(C)` refuses it by content. In the other direction a value callable taking `NonEmpty[Int]` is refused statically at a `List[Int]` contract while `.require` accepts it by the callable widening rule. Observed on the round-two head `e60b0034c`; no later commit changes the static value-entry path, which still skips value entries.
- **Recommendation:** Route static value entries that hold callables through the same comparison `.require` uses; this falls out of the plumbing for the static-contract ticket above, so fix both together. Test both directions in `tests/xsh/module-contract-parameters.xsh`.
- **Fix with:** single-source-of-truth
- **Effort:** M

### XSH-328 · P3 · Calling an export directly on a chained `.require` result fails to build

- **Area:** Lowering, IR
- **Where:** typed callee receiver typing in `src/runtime/eval/lower.rs` for a `?` on a `.require` call
- **Problem:** `use settings; type C = module { export pure tune(s: settings.Settings) -> settings.Settings }; let raw = module.load(Path(args[0]))?; print raw.require(C)?.tune({name: "a"}).level` fails with `err[compact.indexed-build]: indexed IR could not encode `full_ir_verification`: typed callee receiver has no checked type`. `let m = raw.require(C)?; print m.tune({name: "a"}).level` works. It needs a callable export with a schema parameter in `C`. Observed on the round-two head `e60b0034c`; not rechecked on the final head.
- **Recommendation:** Record the checked type of the unwrapped `.require` result as the typed callee receiver, as the `let` form does. Failing test first in `tests/xsh/module-contract-parameters.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-336 · P3 · The syscall trace spawn test's fixed 10 s bound fails on a busy host

- **Area:** Tests
- **Where:** `xsht_syscall_trace_subprocess_spawn_reaches_exec` in `tests/runtime/linux.rs`, which waits with `wait_child_status(&mut child, Duration::from_secs(10))` (`tests/runtime/common.rs`)
- **Problem:** The test runs `xsht trace --syscalls` on a script that spawns a subprocess, so every system call of the traced tree stops under ptrace. In gate batch 18 (2026-12-07, head `aaa03ed2d`, host at load 40 with five lanes building) it failed with `timed out waiting for canceled xsh process: signal: 9 (SIGKILL)` and stopped `test-runtime` and the rest of its chunk; the same eight cases passed when rerun alone minutes later. The bound cannot tell a hung trace from a slow one, as in XSH-255.
- **Recommendation:** Give the wait the progress-based liveness XSH-255 gives the signal storm (new trace output or a marker file counts as progress, with a generous hard cap), or share one helper between the two. Report the elapsed time in the failure detail.
- **Fix with:** root-cause
- **Effort:** S

### XSH-281 · P4 · The SPEC does not say that a signal hook's writes to top-level bindings are discarded

- **Area:** Docs, signal hooks
- **Where:** `docs/templates/SPEC.md` section 12.2; `execute_signal_hook` in `src/runtime/eval.rs`; `tests/xsh/signal-hook-publication.xsh`
- **Problem:** SPEC 12.2 says a hook sees top-level values captured when it is armed. It does not say what happens to a top-level binding the hook assigns. The implementation runs the hook against its captured copy, so the write is visible to the rest of the hook and its helper calls and never reaches the script's own bindings or its `defer` actions. That behaviour is pinned by a test since `9dc9d3456` but is not a stated contract.
- **Recommendation:** State the rule in SPEC 12.2 (edit the template, then `make docs`), or decide that such an assignment should be a check error and say that instead.
- **Fix with:** technical-writing
- **Effort:** S

### XSH-293 · P4 · An export mixing a generic schema parameter with a plain record parameter loses parameter widening on the plain one

- **Area:** Modules
- **Where:** `checked_callable_matches` and `specialize_module_callable` in `src/runtime/eval/lowered_run/module_utils.rs`; `export_callable_aliases` in `lowered_run.rs`; `schema_invocation_matches` in `full.rs`
- **Problem:** From review, not reproduced. Cases 1 and 3 are fixed (`fix(modules): hold a callable value export to the callable export rule`, `fix(modules): keep a retained schema requirement on callable values`). Left: case 2. An export whose parameters mix a generic schema parameter (such as `x: rows.Row[T]` inferred generic) with a plain record parameter is matched through `specialize_module_callable`, so the plain record parameter does not get SPEC 4.9 parameter widening: a contract naming a narrower record or `Any` for it is refused where a monomorphic callable export with the same parameter is accepted.
- **Recommendation:** Apply the SPEC 4.9 parameter widening to each plain parameter of a generic export in `specialize_module_callable`, as `module_export_schema_requirement` does for callable exports. Failing test first in `tests/xsh/module-contract-parameters.xsh`.
- **Fix with:** single-source-of-truth
- **Effort:** S

### XSH-304 · P4 · The temporary-writer and module-pattern-cycle guards have no test that reaches them

- **Area:** Runtime, IR verifier, tests
- **Where:** `typed_callable_driver_module_receiver_rejects_a_second_writer` and `module_pattern_subject_cannot_prove_its_own_slot` in `src/runtime/eval/indexed/full.rs`; the guards "temporary driver slot has a writer besides its structural initializer" and "temporary module pattern subjects form a cycle" in `verify_schemes/producers.rs`
- **Problem:** Since lane 81 the driver overwrite check refuses both tests' forgeries first ("overwrites active lexical slot"), so the two later guards are no longer exercised.
- **Recommendation:** Write forgeries that pass the overwrite check and reach each guard, or show the guards are unreachable and delete them.
- **Fix with:** test-audit
- **Effort:** S

### XSH-310 · P4 · A refused module hit is profiled as an accepted lower phase, and an entry hit parses the entry

- **Area:** Prepared cache, profile
- **Where:** `profile_accepted_prepare_phase` and `prepare_dynamic_module` in `src/runtime/eval/lowered_run.rs`; `ProfileState::record_completed` in `src/runtime/profile.rs`; the entry hit in `src/runtime/eval/prepared_image.rs`
- **Problem:** (1) When a module image decodes and verifies but its exports do not agree with the checked signatures, the load falls back to a fresh preparation, yet the profile has already recorded the decode as a completed `PrepareLower` phase, so `xsht profile` shows two lower phases for one module load. A phase is recorded when its operation returns, and the export comparison needs the check that runs after it. (2) An entry hit parses the entry source to derive the script driver and compare each step with its statement. That parse is the largest remaining cost of an entry hit and has not been measured on its own. Measured on the worker DAG application-hit row (a warm driver that launches no worker): 11.34M to 11.69M user instructions (+3.1%) against the master before the closure manifest.
- **Recommendation:** Give the profile phase an explicit end that names its outcome, and record a refused hit as such. Measure the entry parse on the warm Laputa rows before deciding whether a cheaper binding (a hash of the driver-relevant source ranges) is worth its trust argument.
- **Fix with:** none
- **Effort:** S

### XSH-311 · P4 · A `selected-cli` run prepares twice and its cache receipt reports only the second

- **Area:** Prepared cache, receipt
- **Where:** `src/prepared_cache/receipt.rs`; the two preparations of a `# xsh: selected-cli` entry in `src/runner.rs`
- **Problem:** A `selected-cli` run prepares the entry once for its interface and once for the chosen command, and stores both. The receipt has one entry lookup and one store field, written by the last preparation, so a run whose interface was reused and whose command missed reads the same as one where both missed. The cache tests therefore assert the stored entry kinds per file instead of the receipt for these runs, and `closure_rows.py` and `worker_dag.py` label a selected-command row from the second preparation alone.
- **Recommendation:** Report each preparation of the run in order, keyed by entry kind (interface, command, whole), and have the benchmark labels require every one to agree with the row. Keep the single-preparation line unchanged in shape.
- **Fix with:** none
- **Effort:** S

### XSH-316 · P4 · A command group's usage listing pads every line to the longest path

- **Area:** CLI
- **Where:** `PreparedSignatureCommands::group_usage` in `src/modules/cli.rs`; `PreparedCliIndex::selection` in `src/runtime/eval/prepared_image.rs`
- **Problem:** The listing pads each line to the width of the longest remaining command path, so N entries with one W-byte path cost N times W bytes per listing. A `.cli-index` builds the listing during selection, before any program is verified, even when the error it belongs to is discarded. A fresh build does the same work for `--help`, so this is a cost of the listing, not of the cache (review of lane 82, `.work/evidence/review-lane82b-gemini.md`, finding 4; read, not run).
- **Recommendation:** Build the listing only when it is shown, and cap the padding width.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-318 · P4 · A generic function passed to `utils.cache` as a value passes the checker and fails when called

- **Area:** Sema, runtime
- **Where:** `step_utils_cache_after_trace` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; the checker's handling of the `fn` parameter of `utils.cache`
- **Problem:** `let f = render; utils.cache(f, [null])` with a generic `render` checks, because the parameter is `Any`, and fails at run time. Since lane 82 it fails with "generic callable has no checked invocation instance" instead of running the scheme body with empty bindings.
- **Recommendation:** Have the checker instantiate the callable at the call or refuse a generic callable where the parameter type gives no instance.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** S

### XSH-321 · P4 · A failed slot read deep in a right operand is blamed on the statement on the driver and on the operator on frames

- **Area:** Evaluator
- **Where:** `eval_typed_int_tree`, `right_operand_failure` and `TypedScalarWork::IntRight` in `src/runtime/eval/lowered_run/indexed_run/values.rs`
- **Problem:** Frames evaluate a right child with its operator's span and a left child with its parent's, so a slot read anywhere in a right subtree reports at the deepest operator it sits to the right of. The driver remaps the span only when the direct right child is an `IntSlot` (lane 88, `0bd8c10a5`). On a forged image that verifies (XSH-313: slot facts of undemanded values are unchecked), `x = a + (b + c)` with `b` pointed at a Str slot, or `x = a + s.byte_at(k)` with `k` forged, raises the same error kind at different spans on the two routes. No honest program reaches it. From the review of lane 88 on 2026-12-06 (finding 3), by reading; not reproduced with a forged store.
- **Recommendation:** Pass the effective span down the tree (a left child inherits, a right child gets the operator's span) instead of remapping after the failure, with forged-store tests for the nested and `byte_at` index forms in `arith_route_tests.rs`. Closing XSH-313 makes the images unverifiable and this ticket moot; check that first.
- **Fix with:** reference-parity
- **Effort:** S

### XSH-323 · P4 · Three honest signature shapes keep a warm module hit on the checker

- **Area:** Prepared cache
- **Where:** `derived_ground_contract` and `SourceSchemas::identities` in `src/runtime/eval/lowered_run.rs`
- **Problem:** A warm module hit falls back to the checker (`hit_checked`) for: (1) an unannotated return whose inferred schema is not vacuous; (2) a signature that names an imported error facet, because the source spells it `errhelper.Timeout` and the verified program `Timeout`; (3) any wire enum in the closure whose value is a `const` and not a literal, even one no requested schema reaches. Each is correct and only loses the speed of a bound hit. From lane 87 and the review of its delta (2026-12-06).
- **Recommendation:** Count how many modules of `core/` and Laputa each shape keeps unbound before doing anything. For (2) canonicalize the facet spelling on one side; for (3) limit the refusal to enums the requested schemas reach, or evaluate the constant; for (1) derive the schema with the checker's own inference helper if it can be shared without running the checker.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-324 · P4 · The module image tail still stores tag variants and error families nothing reads

- **Area:** Prepared cache
- **Where:** `ModuleImageTail` in `src/runtime/eval/indexed/full/program_image/module_tail.rs`
- **Problem:** Since lane 87 a warm hit derives the interface from the verified program and the parsed source; the tail's two remaining fields, `tag_variants` and `error_families`, are written and decoded but have no reader that affects a result (lane 87's report, 2026-12-06).
- **Recommendation:** Confirm there is no reader, delete the tail and its codec, and bump the module image magic. Cache bytes and decode instructions should fall slightly; the oracle sweeps cold and warm must stay clean.
- **Fix with:** delete
- **Effort:** S

### XSH-325 · P4 · The prepared-cache oracle does not compare a contract's symbol owner

- **Area:** Prepared cache
- **Where:** `impl PartialEq for CheckedCallableContract` in `src/sema/check/callable_contract.rs`; the oracle comparison in `src/runtime/eval/lowered_run.rs`
- **Problem:** `XSH_PREPARED_CACHE_ORACLE=1` compares a derived contract with the checker's through `PartialEq`, which leaves out `symbol_owner`. A derived contract takes it from the source's owner, so a difference would only change how names are spelled when a contract is rendered, and the oracle would not see it. No difference was found (review of lane 87's delta, 2026-12-06).
- **Recommendation:** Compare `symbol_owner` in the oracle (not in `PartialEq`, whose other users may rely on it), or render both contracts and compare the text.
- **Fix with:** test-audit
- **Effort:** S

### XSH-329 · P4 · A main program image's schema content identities are checked only against the same image, not against source

- **Area:** Prepared cache, IR verifier
- **Where:** `schema_identities` stored by the image builder in `src/runtime/eval/indexed/full.rs` (`builder.store.schema_identities`); compare `SourceSchemas::identities` in `src/runtime/eval/lowered_run.rs`, which rederives module-tail identities from source
- **Problem:** Low confidence, from review, not reproduced. A module tail's schema identities are rederived from source and compared on a warm hit (the `forged schema defaults` test), but a main program image's `SchemaSemantics::Content` (checked type and canonical defaults text) appears to be compared only with identities read from the same image, so a forged image could change a schema's content without a source check. No program that shows a behaviour change is known.
- **Recommendation:** Confirm whether any main-program comparison reads a stored identity without rederiving it. If one does, rederive it from source on the warm hit as module tails do, and add a forged-store test that changes a main program identity's defaults.
- **Fix with:** root-cause
- **Effort:** S

### XSH-330 · P4 · Module type diagnostics say "expected Module, found Module" and print full file paths

- **Area:** Diagnostics
- **Where:** `Type` display for `Type::Module` in `src/sema/types.rs`; module identity text in `.require` and module contract messages
- **Problem:** `use rows; use p; type S = module { export pure s(x: Int) -> Union[rows.Row[Int], Str] }; let m: S = p` with `p` exporting `s(x: Int) -> Str` reports `err[check.type-mismatch]` with the label `expected Module, found Module`; only the note says which export differs. The review also found module contract messages that name a module by its full file path rather than its module name (not reproduced here).
- **Recommendation:** Render a module type by its contract or module name (for example `module S` and `module p`), and name modules by their module name in contract messages, keeping the path only where it disambiguates.
- **Fix with:** root-cause
- **Effort:** S

### XSH-331 · P4 · A declaration that reuses a builtin error family name is accepted but can never be named

- **Area:** Sema
- **Where:** declaration checking of `type` and record schema names; `is_builtin_error_family` in `src/sema/constants.rs` gives the builtin family precedence in every resolution
- **Problem:** `type NetError = {code: Int}` is accepted, but every later `NetError` means the builtin error family, so `let n: NetError = {code: 1}` fails with `check.type-mismatch` and `Box[NetError]` no longer takes the record (since `fix(sema)!: resolve a builtin error family name alike in applications`). The declaration is dead and nothing says so.
- **Recommendation:** Refuse a type declaration whose name is a builtin error family, with a diagnostic that names the family and asks for another name; add the case to `tests/xsh/checker-boundaries.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-332 · P4 · An exported callable that captures a loaded module's stream passes `.require` and fails at the call

- **Area:** Modules
- **Where:** `module_value_matches_with_contracts` in `src/runtime/eval/lowered_run/module_utils.rs`; `validate_stream_owner` in `src/runtime/eval.rs`
- **Problem:** `s3.xsh`: `stream ints() [] -> Stream[Int] { yield 1\n yield 2 }; let held = ints(); export proc pull() -> Int { var n = 0; for x in held { n += x }; n }`. `module.load(Path("s3.xsh"))?.require(module { export proc pull() -> Int })` succeeds, and `m.pull()` then fails with `stream-owner: stream belongs to another evaluator` (`.work/tmp/review-scratch-91/t6/main3.xsh`). SPEC 4.9 states this limit; a stream reached through a capture or module binding is not in the callable's type, so `.require` cannot see it.
- **Recommendation:** Have the loaded module record, per exported callable, whether its body or captures reach a stream owned by that module's evaluator, and refuse such an entry at `.require` with a reason that names it; then replace the SPEC limit sentence with the rule.
- **Fix with:** root-cause
- **Effort:** M

### XSH-333 · P4 · An export whose parameter is a union containing the contract's retained schema is refused

- **Area:** Modules
- **Where:** union member comparison in `BoundEquivalence::schema` and `module_export_schema_requirement` in `src/runtime/eval/lowered_run/module_utils.rs`
- **Problem:** `p.xsh` exports `pure w(x: Union[rows.Row[Int], Str]) -> Int { 1 }`; `module.load(Path("p.xsh"))?.require(module { export pure w(x: rows.Row[Int]) -> Int })` is refused, though the export admits every value the contract's parameter admits (`.work/tmp/review-scratch-91/t2/main.xsh`, case `W`). The base refuses it too, so this is a missing acceptance, not a regression.
- **Recommendation:** Let a parameter widening match the contract's retained schema against the union member that holds it, as the return rule already does for a single member. Failing test first in `tests/xsh/module-generalized-exports.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-334 · P4 · A static module contract refuses an export parameter of `Any` that `.require` accepts

- **Area:** Sema, modules
- **Where:** the `check.dynamic-boundary` rule applied to module export parameters in `module_export_mismatch` (`src/sema/types.rs`)
- **Problem:** With `wide.xsh` exporting `pure show(s: Any) -> Str`, `let m: T = wide` where `T = module { export pure show(s: tokens.Token) -> Str }` fails with `check.dynamic-boundary`, while `module.load(...)?.require(T)` accepts it; SPEC 4.9 therefore says `Any` admits a nominal `Token` only "at `.require`". The base behaves the same.
- **Recommendation:** Decide whether a static binding should accept a wider `Any` parameter as `.require` does. If so, apply SPEC 4.9 parameter widening in the static check; if not, state the difference in SPEC 4.9 with this program.
- **Fix with:** root-cause
- **Effort:** S

### XSH-335 · P4 · Schema content identities are computed for every callable declaration though only module contract comparisons read them

- **Area:** Sema, prepared cache, performance
- **Where:** `schema_identities` in `src/sema/check/callable_contract.rs`, called from `publish_function_declaration` and `scheme_value_contract`; `SchemaSemantics::Content` encoding in `program_image.rs`
- **Problem:** Since `fix(modules)!: agree on a retained schema by its content`, each callable declaration instantiates every content schema it names and renders its defaults to canonical text, and images store that text. After the lane 91 round-four cuts it still costs about +1.8M instructions on a warm Laputa catalog check (1,375.50M to 1,377.27M, +0.13%, against `4b3a975b5`); cache off is unchanged.
- **Recommendation:** Store only that a schema is compared by content, and derive its type and defaults when a module contract comparison asks, from facts the verifier already checked rather than from stored text. Measure catalog warm and off against the base.
- **Fix with:** make-it-fast
- **Effort:** M

