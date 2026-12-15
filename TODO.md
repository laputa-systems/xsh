Prefix: XSH
Next: 497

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

### XSH-149 · P2 · The whole-project paranoid kernel recheck exceeds its time cap

- **Area:** Formal
- **Where:** `formal/scripts/fresh.xsh:5-7` (`WALL_LIMIT_MS`, `PARANOID_WALL_LIMIT_MS = 1620000`), run log from the EFF-LATTICE integration on 2026-11-21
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
- **Problem:** A scalar helper call still costs far more than the inline expression; the 1.25x helper/inline target is unmet. Lane 90 (item 17, `perf/lane90-call-rows`, landed at `a8af81e72`) runs an assigned procedure call as a driver `Call` row in place instead of handing the statement to frames, but the call itself still goes through frames' call machinery. `perf stat -e instructions:u` on the "assign a procedure call" loop, verification profile, at the end of lane 90 round 2 (`3b4f49ced`): 11,078 to 10,716 instructions per iteration (-3.3%) against base `4b3a975b5`; not remeasured at `a8af81e72`. Earlier cycle counts (2026-11-24, master `e343441e1`): `inline-a` 1.595e9 instructions and 0.541e9 cycles, `inline-b` 5.530e9 and 1.907e9, so a helper call cost about 19.7k instructions over the inline loop body. The helper body `value * 2 + 1` lowers to the generic `ExprBinary` (scheduled, never in-place) while the inline assignment lowers to typed `IntBinary`: no expression tag carries a typed integer value, so a function's value or return position cannot use the typed operand path; a function-level "reads only slots" flag to skip caller publication never fires for that reason and was dropped. Boxing frame continuations (2026-11-24, `258b41f75` and follow-up) cut `inline-a` cycles 19.4% and `inline-b` 11.9% with memcpy from 15.6% to 2.5% of self cycles; the inline path gained more, so the helper/inline cycle ratio rose from 1.77x to 1.94x. A worker attempt at a typed value form (parked on `lane/typed-tail` at `c697e30c3`) fails `slot_past_the_owner_is_rejected` and `absent_driver_location_is_rejected` in `Certificate.lean` and 42 `runtime::eval` tests.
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
- **Problem:** The gate excludes deadlines, retained process handles, live process streams and network jobs, as well as observers and pending cancellation. The registered-signal-hook exclusion is gone since `6cb41a7d6`: a hook reads the bindings captured when it was armed (SPEC 12.2), so an idle hook never needed live publication, and hooked rows now cost what unhooked rows cost. Operational scripts such as Laputa's concurrent executor keep computing while they own children, so the measured abstraction gains may not reach them. The size of the gap is unmeasured. Measured 2026-12-05 (`.work/evidence/lane49r/`): with the exclusions lifted, a helper loop costs 39% to 40% fewer instructions under a deadline or with an owned child, and an integer pipeline 91% fewer under a hook, a deadline or an owned child. Lifting them safely needed one work budget on every route, which cost +0.9% to +2.3% with no live context and +0.68% on the Laputa world plan, so the exclusions stay until the statement-driver rewrite (roadmap item 17, slice (a)); the parked branch `perf/lane49-live-contexts` holds the trial (`53a7ce328`, `25d15b2cf`) and the measurement harness is on master (`dev/performance/abstraction.xsh` contexts). XSH-274 holds the liveness gaps found on the way.
- **Recommendation:** Run one existing direct/helper pair and one loop/map-filter-fold pair with no context, under an unfired signal hook, under a nonexpiring deadline, and while owning an idle ready child; compare absolute times and exact results, with route evidence that does not itself force a route (XSH-234). Add untimed witnesses that deliver the signal, expire the deadline and cancel the child during computation. If the gap is material, prefer shared typed execution with safe polling; never drop a liveness guard.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-256 · P2 · Breaking out of a `run.stream` loop intermittently hangs on Linux arm64

- **Area:** Runtime, process streams, cancellation
- **Where:** `impl Drop for ProcessStream` in `src/runtime/process.rs`, which runs when a `for` loop over `run.stream` leaves early
- **Problem:** A `for` loop over `run.stream` that `break`s on its first row sometimes never exits on Linux arm64. The reproduction at the end of this entry exits in about 0.2 s when it works. In 40-run batches with each run under `timeout 20`, the release `xsh` (`--release`, features `xsh/net xsh/ssh xsh/tools`) hung at both revisions in the pinned test image (`--platform linux/arm64`) on a macOS host at load 65 to 77. `40151e2be` hung 16, 0, 0, 0 and 0 times out of 40 (16/200), and `4c98de932` hung 0, 6, 0 and 0 times (6/160). Hangs came in bursts, so the rate depends on host load. The same `40151e2be` build hung 0 times out of 40 on Linux x86-64 (Alpine, 8 CPUs, load about 25) and 0 out of 40 on macOS arm64. Separately, on macOS, `40151e2be` hung about 4 times in 14 under load, while its parent hung 0 times in 30. A loop that stopped at the first run still alive after 15 s and dumped `/proc` state ran 300 times on arm64 without a hang, so no stack, wait channel or fd state has been captured, and the cause is unproven. usr sync and buildlib's XSH library do not use `run.stream`, but any script that stops reading a producer early can hang. Reproduction: save `proc main() [process, error] -> Result[Unit, Error] { for row in run.stream --text sh -c "while :; do echo row; sleep 0.01; done" { break } }` as `repro.xsh` and run `i=0; hang=0; while [ $i -lt 40 ]; do i=$((i+1)); timeout 20 xsh repro.xsh >/dev/null 2>&1; [ $? -eq 124 ] && hang=$((hang+1)); done; echo "hang=$hang/40"`.
- **Recommendation:** Capture a hung run before changing code: on the arm64 host, loop the reproduction under load and, when a run passes 15 s, record every thread's `/proc/<pid>/task/*/{wchan,syscall,stack}`, the child's state and both processes' open fds (on macOS, `sample <pid>`). Then make the early drop of a process stream bounded: close the read end, signal the producer and reap it without any wait that depends on the producer making progress, and add a native test that loops the early `break` against a producer that never stops.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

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

### XSH-346 · P2 · Investigate a live descendant after run.capture cancellation on the pinned usr runtime

- **Area:** Runtime · process capture and cancellation
- **Where:** run.capture cancellation; Stuff #317 Cloud preflight probe using usr XSH release 5cafd2c0ba162a51e526c248c71a4af969303784
- **Problem:** On controlled Linux x86-64 with the usr-pinned 5cafd2c0 executable (SHA-256 5ba7b2e8a5eadfd5e9da28a4b0c489ac2c4b418a2cbc2f091147c6751d33547a), SIGINT during a live run.capture returned status 3 without stdout; the immediate Git child exited while its sleep grandchild remained running and was manually terminated. In a separate SIGTERM probe the runtime returned 3 without stdout and the observed grandchild was an orphaned zombie. This is distinct from XSH-254's post-main cleanup and XSH-339's process-group test race. Whether master ede6cf82acd9550975dd2c7d0a25fb984504d3da has the defect is unproven; no master product was run.
- **Recommendation:** Reproduce using a locally owned inert process tree and an actual pinned runtime. Add a bounded regression for SIGINT and SIGTERM requiring nonzero failure without complete success output and termination or reaping of the descendants. Diagnose the observed cleanup before changing runtime behavior; qualify the current master product separately.
- **Fix with:** root-cause
- **Effort:** M

### XSH-362 · P2 · A forged image can make the driver's operand decode exponential before verification refuses it

- **Area:** Runtime, IR verifier
- **Where:** `FullDecoder::decoded_operand` and the lazy recursion in `immediate_operand_within` in src/runtime/eval/indexed/full.rs
- **Problem:** The operand decode runs when a statement is entered, before the walk checks that each instruction has one parent and no cycle. It keeps no visited set and no total budget; only the depth is capped at HEIGHT_LIMIT (128). A forged image whose binary nodes name the same child twice doubles the work at every level and records a node per visit (about 2^40 nodes for a 40-term chain) before the walk would report `owned by multiple parents`. Lane 90's lazy `and`/`or` recursion has the same shape. Not a soundness break (a refused image installs nothing), but verification of a forged image is unbounded. Found by the lane 92 slice 1 review (argued from code; no forged store built).
- **Recommendation:** Cap nodes and lazy rows per operand at the owner's instruction count and give up the decode when the cap is hit, or decode in `finish` after the walk has proved the subtree. Add a DAG forged-store test for both paths.
- **Fix with:** none
- **Effort:** S

### XSH-370 · P2 · `.require` on a statically imported module's value checks callable exports by type alone

- **Area:** Runtime, modules
- **Where:** `value_callable_schema_requirement` and `module_export_schema_requirement` in `src/runtime/eval/lowered_run/module_utils.rs`; the entry image carries no checked declaration for a static module's functions (`indexed_dynamic_functions` holds them only for `module.load`)
- **Problem:** `use settings; use tuner; type C = module { export pure tune(s: settings.Bare) -> settings.Bare }; let raw: Any = tuner; raw.require(C)` succeeds at run time, while `module.load(Path("tuner.xsh"))?.require(C)` refuses (`tune` takes `settings.Settings`, which has a default). The runtime finds an export's checked declaration through `indexed_dynamic_functions`, which only `module.load` fills, so a static namespace's callable has no declaration, `keeps_schemas_of(None)` is false for a plain contract schema, and the entry is compared by ground type alone. The static check refuses `let m: C = tuner`; only the `Any` route admits the wrong schema. Base `a8af81e72` behaves the same (review-scratch-95 `f/req.xsh`, `f/req2.xsh`).
- **Recommendation:** Carry the checked declaration contract of each exported function of a statically imported module in the entry's prepared program (keyed like `indexed_dynamic_functions`) and look it up in `value_callable_schema_requirement` when the identity is static. Failing test first in `tests/xsh/module-contract-types.xsh`: the two programs above must agree.
- **Fix with:** single-source-of-truth
- **Effort:** M

### XSH-376 · P2 · A join of two static modules keeps only the first module's identity at a contract position

- **Area:** Sema, modules
- **Where:** `defer_joined_static_module_contracts` in src/sema/check/callable_contract.rs; the checker's join wrappers `merge_checked_branches` and `merge_list_item`
- **Problem:** With `goodtuner` meeting contract `C` and `tuner` not (`.require(C)` refuses it), `[goodtuner, tuner][1]`, `match 2 { 1 => goodtuner else => tuner }`, an `if` over records holding each, nested lists, and union or optional selection (`let u: Union[C, Str] = [goodtuner, tuner][1]`) all pass `tuner` to a `C` parameter statically. The two module types are equal once origin is ignored, so the merged type keeps `Static(goodtuner)` and a pair is recorded only when the merged type carries a contract. Master behaves the same. Found by the lane 95 round-three review (fixtures k02, k33, k39, k41, k50, k56 to k58 in .work/tmp/review-scratch-95/f/).
- **Recommendation:** Record a pending pair for every static module joined into a merged type, not only when the merged type is a contract, and compare each at the contract position the merged value reaches.
- **Fix with:** none
- **Effort:** M

### XSH-380 · P2 · Stream.collect() on an inferred parameter panics: verified registered method has executable pure receiver domain

- **Area:** Runtime evaluation
- **Where:** src/runtime/eval/lowered_ops.rs:1693 (`unreachable!` for a registered method's receiver domain); reached from an unannotated parameter bound to a fallible stream
- **Problem:** With `stream numbers() [error] -> Stream[Int] { yield "x".parse_int()? }`, `proc g(xs) -> Result[Int, Narrow] { Ok(xs.collect().len()) }` and `proc total() -> Result[Int, Narrow] { g(numbers()) }`, running `match total() { ... }` panics (exit 101) with `internal error: entered unreachable code: verified registered method has executable pure receiver domain`, on master 52da94d90 with XSH_PREPARED_CACHE=off. The checker accepts the program; the verifier admits a registered pure method call whose receiver, inferred from the call site, is a stream.
- **Recommendation:** Reduce the reproduction to its smallest form, add it as a native regression test, and make either the checker or the verifier refuse the call (or lower it to the stream method) so the run never reaches the unreachable arm. Check whether XSH-381 (inferred pipeline inputs are not held to the pull rule) shares the cause.
- **Fix with:** root-cause
- **Effort:** M

### XSH-381 · P2 · Hold inferred pipeline inputs and inferred .collect() receivers to the stream pull rule

- **Area:** sema
- **Where:** src/sema/check/stream.rs check_pipeline_input_type (IterationPolicy::PipelineTransport); src/sema/check/method.rs Stream collect dispatch; src/sema/schemes.rs IterationPolicy; compact FullIterationPolicy and its verifier
- **Problem:** An inferred (generic) pipeline input keeps PipelineTransport, which imposes no error bound, and .collect() on an inferred receiver and a flat-map callback whose inferred result becomes a Stream are not checked. A generic Result[T, Narrow] function that drains a fallible stream can still return an Err that is not Narrow. Using the context policy refuses tests/fixtures/runtime/generic-pipeline-{shapes,table,aggregates}.xsh, which rely on transport for Result sources and infallible streams. Review reproduction (2026-12-12): `proc g(xs) -> Result[Int, Narrow] { Ok(xs |> count()) }` called as `g(numbers())` with a fallible `numbers()` passes the checker and the run fails with `match did not match any arm` when the caller matches `Err(Narrow.Bad)`; `zip(xs)` with an inferred `xs` is the same. The nearest existing policy, PipelinePropagates(E), would also force a Result source's own error to fit E and refuse `g(r)` for `r: Result[List[Int], Error]`; the policy is generalized into scheme contracts, encoded as a u8 in the indexed program, and re-derived by the verifier (iteration_contract in verify_schemes.rs, PipelineTransport refusals in verify_schemes/body.rs), so the change spans checker constraints, contract comparison, rendering, encoding and verifier. The bound sits on the stream type, which does not say whether its producer can fail, so an inferred input would lose the cannot-fail exemption (the for-loop path already refuses `g(steady())`).
- **Recommendation:** Add an iteration policy that holds a pull only where the boundary returns it as a value (matching check_stream_pull_failure), carry it through FullIterationPolicy and the verifier, and apply it to inferred pipeline inputs and inferred collect receivers.
- **Fix with:** none
- **Effort:** M

### XSH-428 · P2 · Optional narrowing survives a `defer` that writes null

- **Area:** Checker, soundness
- **Where:** optional narrowing in `src/sema/check` (flow facts after a block whose `defer` assigns the narrowed binding)
- **Problem:** After `if s == null { exit 2 }`, a nested block `{ defer { s = null } ... }` leaves `s` narrowed to `Str` past the block, so `s.upper()` type-checks; a plain `s = null` in the same place ends narrowing. Only the indexed verifier stands between this and a runtime `value violates Str constraint` (exit 3). Reproducer: `var s: Str? = "kept"`, `if s == null { exit 2 }`, `let t = { { defer { s = null }; print "in" }; s.upper() }`, `print $t`. Found by the soundness review of `fix/optional-field-receiver` (2026-12-13).
- **Recommendation:** Treat a `defer` body's writes as writes at its block's exit when computing narrowing, as plain assignments already are. Add the reproducer as a check-time rejection test.
- **Fix with:** root-cause
- **Effort:** S

### XSH-430 · P2 · A descriptor dup in a proc with an unannotated parameter fails to load

- **Area:** Runtime, lowering
- **Where:** compact indexed build of process words (`err[compact.indexed-build]`)
- **Problem:** `proc f(value) { run sh -c "echo hi" >&2; value }` fails to load with `err[compact.indexed-build]: … process word disagrees with its physical conversion role`. Any fd dup (`>&2`, `<&0`) fails the same way, in `run`, `run.text` and `run.status`. Annotating the parameter avoids it. Found on master and on `fix/run-timeout-redirect` (2026-12-13) by a soundness review.
- **Recommendation:** Find where the inferred-parameter specialization assigns the conversion role of a dup redirect word, make it agree with the role the checked form assigns, and add a native test for each process form with `>&2` and `<&0` in a proc with an unannotated parameter.
- **Fix with:** root-cause
- **Effort:** S

### XSH-442 · P2 · `xsht test` prints nothing while it discovers and checks the selected test files

- **Area:** Tooling, test runner
- **Where:** `discover_native_tests` in `crates/xsht/src/xsht/test.rs`, which runs before `running N tests` is written
- **Problem:** A full `xsht test` writes no output until every test file and its module closure is parsed and checked. With a debug `xsht` on macOS arm64 (2026-12-13), `xsht test --list` over the configured roots (17,118 IDs) takes 48.7 s wall and 254 s CPU; with stdout redirected, agents saw an empty file for over 20 s and assumed the run was buffered. Once tests start, each result line is written and flushed as the test finishes (checked with stdout redirected to a file: the line count grew every second).
- **Recommendation:** Either report discovery progress on stderr (files prepared out of the total), or start running a file's tests as soon as that file is checked and print the total at the end. Both change what consumers that parse the output or assert an empty stderr see (`crates/xsht/tests/cli.rs`, `dev/tests/test-util-linux-check.xsh`), so decide the output contract first.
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

### XSH-443 · P2 · One test that aborts the process ends the whole `xsht test` run

- **Area:** Tooling, test runner
- **Where:** `run_native_test_with_timeout` in `crates/xsht/src/xsht/test.rs`: native tests run on threads of the runner process
- **Problem:** An unwinding panic in a test is caught at `handle.join()` and reported as that test's failure, but a non-unwinding panic or an abort ends the runner: the misaligned `gr_mem` read fixed in `fix(group)` aborted every `xsht test` that reached core/tests on macOS arm64 with "thread caused non-unwinding panic. aborting.", with no result for any other test and no name for the one that crashed. Debug builds turn several kinds of undefined behavior into such aborts.
- **Recommendation:** Run each test file in a child `xsht` process (the runner already re-executes itself for some cases) and report a child that dies on a signal as a failure of the tests it was running, or at least record the running test IDs so a crash names them. Measure the per-file process cost against the shared prepared program first.
- **Fix with:** none
- **Effort:** L

### XSH-446 · P2 · A reassigned top-level or block-local `var` passed to a generic function fails to load

- **Area:** Runtime, lowering
- **Where:** `match_bind_initializer_for_use` and `checked_argument_type` in `src/runtime/eval/indexed/full.rs` and `src/runtime/eval/indexed/full/verify_schemes.rs` (compact indexed build)
- **Problem:** `pure identity(v) { v }` then `if true { var r = 1; r = 2; print ${identity(r)} }` fails to load with `err[compact.indexed-build]: … generic argument temporary is not bound on a unique path to its use`. The same program passes inside a `proc` and with `let r = 1`. In driver code a reassigned `var` is a temporary slot with no checked type the verifier trusts, so the generic argument has neither a hoisted match initializer nor a slot type. Found on `fix/ground-pattern-projection` (2026-12-13) by a soundness review, next to the match-statement binding case that branch fixes.
- **Recommendation:** Type the argument from the binding's writers. One option: a type derived from the initializer, accepted only if a Slot obligation proves every writer against it, as `derive_slot_context_type_for_binding` already does for scoped declarations. Add a native test for block-local and top-level `var` arguments, and a forged-writer test that must still fail.
- **Fix with:** root-cause
- **Effort:** M

### XSH-461 · P2 · `spawn` opens a FIFO redirect in the parent and ignores TERM while it waits

- **Area:** Runtime, process launch and signals
- **Where:** `spawn run ... > $fifo` (redirect targets opened before the fork)
- **Problem:** `spawn run sh -c "printf data; sleep 5" > p"/tmp/fifo"` blocks the script until some process opens the FIFO for reading, because the parent opens the redirect target itself. While it is blocked, a TERM from `timeout 3` neither runs the script's cancellation nor stops it: the script stays in `futex_do_wait` until it is killed. The Bun cleanup tests in `dev/tests/test-compression-bun.xsh` open each FIFO inside the child shell (`sh -c 'exec > "$1"; ...'`) to avoid it. Repro: `proc main() { let writer = spawn run sh -c "printf data; sleep 5" > p"/tmp/xsh-461.fifo" ?; print "spawned"; writer.cancel(signal: "TERM", kill_after: 1s) }`.
- **Recommendation:** Open redirect targets in the child after the fork (or open with `O_NONBLOCK` and clear it), and keep the parent's wait cancellable; add the repro as a native test with a deadline.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

### XSH-465 · P2 · Driver-code pattern bindings reach non-generic consumers without a type proof

- **Area:** runtime · indexed IR verifier
- **Where:** src/runtime/eval/indexed/full/verify_schemes (driver pattern bindings)
- **Problem:** In top-level (driver) code a forged IR that turns `Err(e) => print $e.message` into `Ok(e)` still verifies, so `$e.message` would run on a `Str`; pointing an f-string or field read at a slot of another type also verifies. Generic calls are checked (e4e63c05); field reads, interpolation and print are not. Found by an adversarial review that mutated driver IR (scratch repros in the review notes of fix/ground-pattern-projection). Present on 8ca6836 and after.
- **Recommendation:** Give driver pattern-binding consumers the same pattern-view proof generic arguments get, or prove the binding's slot type from its pattern for every read. Acceptance: a Rust test forging Err→Ok on a driver match whose arm reads `.message` is rejected.
- **Fix with:** root-cause
- **Effort:** M

### XSH-481 · P2 · An unannotated empty list inferred from a `List[Any]` field fails the indexed IR build

- **Area:** Compiler, checker
- **Where:** `xsht check` of a local `var records = []` whose element type comes only from `Turn(actions: records)` and an `Any`-typed append; found in `bench/codemode/harness_xsh/session.xsh` after `xsht lint --fix --only lint.needless-annotation`
- **Problem:** `type Skipped = {tool: Str}`, `type Turn = {actions: List[Any]}`, then `var records = []`, `let skipped: Any = Skipped(tool: "a")`, `records += [skipped]`, `let turn = Turn(actions: records)` passes the type check with no diagnostic, but `xsht check` and `xsh` report `err[compact.indexed-build]: indexed IR could not encode full_ir_verification: ground match expression has no subject contract ... ExprParam` at the first line of the file (an importing file reports it too). `lint.needless-annotation` proposes exactly this edit as safe, and its rule says a fix is declined when it adds checker diagnostics, so the fix is applied and breaks every importer. Impact: a lint autofix turns a passing module into one that does not build.
- **Recommendation:** Make the IR builder encode the match the checker accepted, or make the checker keep `var records = []` as an error (`check.local-inference`) when the only constraint is a `List[Any]` field. Make `needless-annotation` decline a fix whose rewrite fails the indexed-build stage. The repro is a 9-line file.
- **Fix with:** none
- **Effort:** M

### XSH-483 · P2 · Prepared-cache hits re-derive semantic proofs that are deterministic in the image bytes

- **Area:** Prepared cache, IR verifier, performance
- **Where:** `src/runtime/eval/indexed/full/program_image.rs` (`decode_verified_image`, `decode_verified_module_image`), `src/runtime/eval/lowered_run.rs` (`module.load`), `src/runtime/eval/lowered_run/units.rs` (unit images), `FullVerifier` in `src/runtime/eval/indexed/full.rs`
- **Problem:** Stages 0-2 landed in `cd3102f` (PR #263): entry images now run a structural verifier on every hit and trust a persisted, bounds-checked semantic proof. Module and unit images still run the full verifier on every hit, where a warm hit spends 60-80% of its load CPU above an empty script re-running the semantic proofs ([RFC](docs/rfc/XSH-483-proof-carrying-prepared-images.md)).
- **Recommendation:** Stage 3: the same promote-on-first-hit proof for `module.load` and unit images, with module and unit oracle sweeps cold and warm, after settling the RFC's open question 6 (`derived_ground_contract` binding). Stage 4: allocation work in `VerificationTables`, `MaterializedTypes` and `verify_schemes`, which helps cold preparation and first hits. Stage 5: decode cost (lazy or zero-copy sections), in its own RFC if needed. Qualify on native macOS arm64.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-494 · P2 · XSH has no filesystem change notifications, so Node dev-server scripts cannot be ported

- **Area:** stdlib · fs
- **Where:** fs module (no watch API); consumers: stuff crates/stuff-worker/scripts/dev.mjs, stats cloudflare/scripts/dev.ts, niceforge scripts/dev.mjs, tansu scripts/dev-hmr.mjs
- **Problem:** The TypeScript-to-XSH campaign (stuff docs/roadmap.md, approved 2026-12-15) cannot port development servers that rebuild on change. Stuff's stuff-worker dev.mjs watches crate source and asset trees recursively and selected files in parent directories, debounces events, queues changes received during a build, closes its watchers on shutdown and reports watcher errors. XSH a9b1734f rejects `fs.watch(p".")` with `check.unknown-module-api: unknown module API fs.watch`, and no other watcher exists. Found by the stuff-worker pilot port (2026-12-15).
- **Recommendation:** Add a watcher API backed by inotify on Linux and FSEvents or kqueue on macOS. It should report events, cover subtrees recursively, surface errors instead of dropping them, and release watchers when the scope ends. Test event delivery, recursive coverage, error reporting and cleanup, including changes made while a child process runs. Then document it in the TypeScript porting guide's fs.watch row.
- **Fix with:** architect
- **Effort:** L

### XSH-192 · P3 · Repeated par-map stages repeatedly create workers

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/pipeline.rs` (`eval_indexed_par_map_parallel`: per-stage shared state, slot clone and thread scope); `dev/performance/par_map/setup-{many,one}.xsh`; `dev/performance/par_map.xsh`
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

### XSH-234 · P3 · Coverage still sends four route families to frames

- **Area:** Profiler, runtime
- **Where:** `needs_frame_for_observation`, the `PatternIf` fast path and the stream fast-pattern loop in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; scalar plan eligibility under coverage in `src/runtime/eval/indexed/full/scalar_calls.rs`; pipeline scalar decode in `pipeline.rs` and `serial_pipeline.rs`
- **Problem:** The charter requires observation not to change execution routes. Profile (`721048842`) and trace (lane 74, `cb09e12f6`, `344c09682`) keep the unobserved routes. Since lane 79 (`8041e2f60`) coverage keeps the immediate statement driver, inline `if`, value-block and `try` expressions, straight-line scalar call plans and pipeline scalars, and reports what forced frames report (the lane's sweep: 434 of 434 files; the parent's independent check: 53 of 53). A covered run of `crates/xsht/tests/fixtures/profile/compute.xsh` costs 1.21x a plain run, down from 3.06x; the Laputa catalog 1.26x, down from 1.275x. Still sent to frames under coverage, because the route does not produce the decision events: (a) the single-arm regex pattern `if`, (b) the stream fast-pattern loop (a `for` whose body is only such an `if`), (c) scalar plans that branch, short-circuit or call another plan, and the prepared scalar route, which cannot say which statement failed, (d) pipeline value-block bodies.
- **Recommendation:** Give each of the four its decision events (arm outcomes, loop decisions, the failing statement) so it can stay on its route, in the order of what a covered Laputa run spends on frames; measure that first with `xsht profile` under coverage. Parity is checked with `.work/evidence/lane79/parity.py` (default route against forced frames).
- **Fix with:** make-it-fast
- **Effort:** M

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

### XSH-328 · P3 · Calling an export directly on a chained `.require` result fails to build

- **Area:** Lowering, IR
- **Where:** lowering of a typed callable call whose callee is a field of an unbound receiver (`src/runtime/eval/lower.rs`, `src/runtime/eval/lower/calls.rs`); the typed callee verifier in `src/runtime/eval/indexed/full.rs` (`typed callee receiver has no checked type`)
- **Problem:** Reproduced on `a8af81e72` and `ff77466be`, narrowed: only a contract's value entry that holds a callable fails. With `VALUE_PICK` from `tests/xsh/module-contract-parameters.xsh`, `print raw.require(Tunes)?.tune(value_pick.Settings(name: "a")).level` (a callable entry) works, and `print raw.require(Tunes)?.tuned(value_pick.Settings(name: "a")).level` (`export let tuned: pure(...)`) fails to build. `let tunes = raw.require(Tunes)?` then `tunes.tuned(...)` works. Lane 95 tried two fixes and withdrew both: recording a checked contract fact for every expression of a module type that holds a typed callable (the verifier refuses such facts, `checked expression type row is neither callable, a structured error, nor a With error source`, and accepting them in the two verifier sites was not enough), and recording the receiver's module type at the two `typed_callable_calls` lowering sites (`calls.rs` and the scheme path in `lower.rs`); the build still fails, so this call is lowered through another path.
- **Recommendation:** Find the lowering path that builds this `TypedCall` (trace `typed callee receiver has no checked type` back to the producing row), then record the unwrapped `.require` result's checked type there, as a binding's slot type does for the `let` form. Failing test first: add the `?.tuned(...)` line to `test_value_callable_export_takes_the_rule_of_a_callable_export`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-336 · P3 · The syscall trace spawn test's fixed 10 s bound fails on a busy host

- **Area:** Tests
- **Where:** `xsht_syscall_trace_subprocess_spawn_reaches_exec` in `tests/runtime/linux.rs`, which waits with `wait_child_status(&mut child, Duration::from_secs(10))` (`tests/runtime/common.rs`)
- **Problem:** The test runs `xsht trace --syscalls` on a script that spawns a subprocess, so every system call of the traced tree stops under ptrace. In gate batch 18 (2026-12-07, head `aaa03ed2d`, host at load 40 with five lanes building) it failed with `timed out waiting for canceled xsh process: signal: 9 (SIGKILL)` and stopped `test-runtime` and the rest of its chunk; the same eight cases passed when rerun alone minutes later. The bound cannot tell a hung trace from a slow one, as in XSH-255.
- **Recommendation:** Give the wait the progress-based liveness XSH-255 gives the signal storm (new trace output or a marker file counts as progress, with a generous hard cap), or share one helper between the two. Report the elapsed time in the failure detail.
- **Fix with:** root-cause
- **Effort:** S

### XSH-347 · P3 · net.download stages as NAME.tmp.PID.COUNT, not the .NAME.RANDOM.tmp form of the filesystem writers

- **Area:** Standard library, network, filesystem
- **Where:** temp_download_path in crates/xsh-net/src/lib.rs; the net.download paragraph of docs/templates/SPEC.md (documented as the exception)
- **Problem:** xsh-net sits below xsh and cannot reach atomic_temp_builder without a new tempfile dependency, so a download's staged file is visible (no leading dot) and a killed download needs its own cleanup pattern beside the one every other writer uses.
- **Recommendation:** Let xsh pass the staging name (or create the exclusive staged file and hand xsh-net the open file and its path), keeping exclusive creation, then remove the exception from the SPEC. Alternatively accept the exception and keep it documented.
- **Fix with:** none
- **Effort:** S

### XSH-352 · P3 · FsRoot.exists blocks on a FIFO that has no writer

- **Area:** Standard library, filesystem, rooted capability
- **Where:** rooted_exists in src/modules/fs.rs (root.open_file with follow_symlinks: true)
- **Problem:** FsRoot.exists(path) opens the entry for reading to test it, so a FIFO with no writer blocks the call forever (reproduced on the base binary 505fa50b6 and on this lane's build with a FIFO made by fs.mkfifo and fs.open_root(dir).exists(p"fifo")). A device that blocks on open does the same. FsRoot.exists(path, follow_symlinks: false) uses the rooted stat and does not block.
- **Recommendation:** Make the following lookup open without waiting (O_NONBLOCK or O_PATH through the existing open_stat_target) so an existing FIFO is true, keeping the ELOOP, EXDEV and absence results; add a native test with a FIFO.
- **Fix with:** none
- **Effort:** S

### XSH-354 · P3 · fs.copy_file blocks in open() on a FIFO with no peer

- **Area:** fs, signals
- **Where:** src/modules/fs/prims.rs copy_file_unnamed (source open without O_NONBLOCK; destination FIFO open)
- **Problem:** Copying from a FIFO that no writer has opened (or to a FIFO no reader has opened) blocks in open(2) before the cancelable read loop starts, so INT/TERM are recorded but the copy never ends (review program f1.xsh: `fs.copy_file(p"/tmp/nowriter", p"/tmp/out1", reflink: "never")?` with nowriter a fresh FIFO).
- **Recommendation:** Open FIFOs with O_NONBLOCK, then wait for a peer with poll on the descriptor and the signal wake pipe under the evaluator's wait gate, then clear O_NONBLOCK; apply the same to a FIFO destination.
- **Fix with:** XSH-252
- **Effort:** S

### XSH-355 · P3 · One statement's, function's or module's preparation passes run without a checkpoint

- **Area:** runner, sema, lowering, verification
- **Where:** src/syntax/parser.rs (inside one top-level statement), src/sema/check (inside one top-level statement or function; scope analysis, module fact publication and projection, public docs check), src/runtime/eval/lower.rs (per-expression work inside one function), src/runtime/eval/indexed/full verification of one function, program_image decode
- **Problem:** Checkpoints are per top-level statement, function and module. One huge top-level statement has no checkpoint inside its parse or check: 10 MB takes 2.2 s from signal to exit (review); a single 10 MB function takes 4.2 s. One generated module of 8000 procs showed gaps of 0.5 to 3 s under load in whole-module passes (fact publication, analyze_scope, compact projection) and in quadratic per-function work before the per-function check checkpoint (now median 28 ms, max 184 ms). Decoding a 17 MB cached image (about 60 to 100 ms under load) runs before any checkpoint; warm-cache latency reached 327 to 433 ms at signal delays near the end of a 0.38 s warm preparation.
- **Recommendation:** Add checkpoints inside the parser and checker per nested statement or expression list, at the per-item loops of the whole-module passes and in the image decoder; for one huge function, check once per lowered or verified block. Fix the quadratic work first; it is most of the remaining module gap.
- **Fix with:** XSH-320
- **Effort:** M

### XSH-357 · P3 · time.sleep in a defer ignores a signal and an escalation

- **Area:** signals, cleanup
- **Where:** time.sleep checkpoint during cleanup
- **Problem:** `defer { time.sleep(2s); print "slept" }` after the last statement: INT then a second INT 0.3 s later still sleeps the full 2 s and prints `slept` before exiting 3 (latency 1.7 s). unix.poll_fds in the same place ends on the escalation in 0.3 s. Pre-existing.
- **Recommendation:** Make the sleep wait consult the evaluator's wait gate (waits_outlive_primary): continue on the first signal in cleanup, end on escalation.
- **Fix with:** XSH-254
- **Effort:** S

### XSH-360 · P3 · Cleanup after a failure cancels its waits on the first signal; cleanup after a decided success does not

- **Area:** signals, cleanup
- **Where:** src/runtime/eval.rs waits_outlive_primary, service_pending_signal; SPEC 12.1
- **Problem:** Review program c3: an ordinary error starts cleanup, an errdefer runs `run sleep 1003`, a first INT kills the sleep and the errdefer fails (exit 3). After a decided success, or after a handled signal, the same wait runs to completion and only a second signal ends it. The wait rule covers a decided success and a handled signal but not a decided failure, because outcome_decided is recorded only for success and shutdown_complete is still false when the signal arrives in failure cleanup, so the first signal is handled as an ordinary cancellation of the running wait. Left as is in lane 93: the SPEC sentence covers cleanup after a handled signal or a decided outcome, a failure's outcome is already failure so status does not change (3 either way), and extending the rule needs a failure decision recorded at the same checkpoint, which the ruling did not ask for.
- **Recommendation:** Decide whether the wait rule covers all cleanup: if yes, record the outcome decision for failure as well at the scope's cleanup checkpoint and let waits_outlive_primary read it; state it in 12.1 and test with c3 for INT and TERM.
- **Fix with:** XSH-254
- **Effort:** S

### XSH-361 · P3 · Signal behavior untested: unix.poll_fds and network waits in cleanup, foreground job control, xshi

- **Area:** signals, tests
- **Where:** tests/runtime/signal_storm.rs; tests/xsh; xshi
- **Problem:** The lane 93 tests cover process and pipeline waits, run.capture, run.text, byte pipelines, fs.copy_file and par-map in cleanup and hooks. unix.poll_fds and network job waits in cleanup were checked only by hand (poll_fds: runs on after the first signal, ends on escalation in 0.3 s); network waits were not exercised. Ctrl-C from a foreground terminal (the terminal's process group receives INT, children included) and xshi were not tested by the review or the lane.
- **Recommendation:** Add storm cases for unix.poll_fds and a network job wait in cleanup after a handled signal and after the decided outcome; add a pty-driven test that sends Ctrl-C to a foreground xsh with a running child; add an xshi interrupt test.
- **Fix with:** XSH-254
- **Effort:** M

### XSH-365 · P3 · Lowering one large module is quadratic in its statement count

- **Area:** lowering, performance
- **Where:** src/runtime/eval/lower.rs lower_compact_function_units_into (pass_memo: Default per function) and lower/names.rs find_imported_module_owner; src/sema/check/infer_return.rs check_body_before_callers with BTreeMap ExtractIf in publish_function_generalization
- **Problem:** For one module of 8000 procs (2 MB, generated: each proc a comprehension, a loop and a record), lowering spends most samples in AstArena::stmt_kind under compact_imported_module_owner, because the memo is rebuilt per function and each miss scans every module statement; checking spends most samples in BTreeMap<Span, Type>::extract_if per function. Cold preparation of that module takes 3.6 to 4.4 s; 16 modules of 500 procs take about 2 s.
- **Recommendation:** Keep the imported-module-owner memo for the whole pass (it depends on namespace and alias only); replace the per-function extract_if over the module-wide fact map with a per-function range.
- **Fix with:** none
- **Effort:** M

### XSH-366 · P3 · Escalation's status 3, and a hook's nonzero exit after the outcome, come with no message

- **Area:** signals, diagnostics
- **Where:** src/runtime/eval.rs service_pending_signal escalation branch; run-end status selection
- **Problem:** A run that escalates (second signal) exits 3 with nothing on stderr, and a hook that runs `exit N` after the outcome was decided makes the run fail with status N (errdefer actions run) without saying a signal hook ended it. Pre-existing for escalation.
- **Recommendation:** Print one line naming the signal and that cleanup was escalated or ended by a hook, as cancellation does.
- **Fix with:** none
- **Effort:** S

### XSH-372 · P3 · A static module contract refuses an unannotated record-literal export holding a function that `.require` accepts

- **Area:** Sema, modules
- **Where:** the value-entry comparison in `module_export_mismatch` (`src/sema/types.rs`) against the inferred type of an unannotated record literal export
- **Problem:** An unannotated export whose initializer is a binding of declared type is now compared at its checked type (round three, `value_export_contracts` takes the binding's checked schema), so `let h: hs.H = {f: keep}; export let ua = h` agrees with `.require` for honest `hs.H` and forged `hs.G`. What still differs: `q.xsh` = `use rows; use hs; pure keep(r: rows.Row[Int]) -> rows.Row[Int] { r }; export let plain = {f: keep}` with `hs.H = {f: pure(r: rows.Row[Int]) -> rows.Row[Int]}`. `type K = module { export let plain: hs.H }; need(q)` is refused statically (`mismatched export `plain`: the value type is Record, the contract declares Record`) while `module.load(Path("q.xsh"))?.require(K)` accepts. Same on base `505fa50b6`, so this is not a regression. The note also names neither the field nor the differing types.
- **Recommendation:** Find why the inferred record type of the literal `{f: keep}` does not match `hs.H` at the type level (likely the field's inferred callable form), fix it, and name the first differing field in the note. Failing test first in `tests/xsh/module-generalized-exports.xsh` beside the `ua` cases, with honest `hs.H` and forged `hs.G`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-373 · P3 · A function returning a module contract from an `if` over a contract value and a static module fails to build

- **Area:** Lowering, IR
- **Where:** ground producer verification in `src/runtime/eval/indexed/full.rs` (`ground producer value disagrees with its checked contract`) for a branch join of module values
- **Problem:** Reproduced on master `505fa50b6` with honest modules: `settings.xsh` (`export type Bare = {name: Str, level: Int}`), `goodtuner.xsh` and a copy `second.xsh`, each `export pure tune(s: settings.Bare) -> settings.Bare { s }`, so both modules meet `type C = module { export pure tune(s: settings.Bare) -> settings.Bare }`. `let cv: C = goodtuner; pure need(x: C) -> Int { 1 }; pure pick(b: Bool) -> C { if b { cv } else { second } }; print need(pick(false))` fails with `err[compact.indexed-build]: indexed IR could not encode `full_ir_verification`: ground producer value disagrees with its checked contract`. The checker accepts the program.
- **Recommendation:** Trace which producer the verifier compares for the `if` tail of a contract-typed return, and give the static-module branch the checked contract type the join took (or record the join's checked type on both branches). Failing test first in `tests/xsh/module-contract-types.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-374 · P3 · Iterating a list that joins a contract value and a static module fails to build

- **Area:** Lowering, IR
- **Where:** temporary module slots in lowering (`temporary module slot has no unique local initializer`, verifier in `src/runtime/eval/indexed/full.rs`)
- **Problem:** Reproduced on master `505fa50b6` with honest modules: `settings.xsh` (`export type Bare = {name: Str, level: Int}`), `goodtuner.xsh` and a copy `second.xsh`, each `export pure tune(s: settings.Bare) -> settings.Bare { s }`, so both modules meet `type C = module { export pure tune(s: settings.Bare) -> settings.Bare }`. `let cv: C = goodtuner; pure need(x: C) -> Int { 1 }; let ms = [cv, second]; for m in ms { print need(m) }` fails with `err[compact.indexed-build]: indexed IR could not encode `full_ir_verification`: temporary module slot has no unique local initializer`. `need(ms[1])` works.
- **Recommendation:** Find the temporary slot the `for` lowering creates for a module item and give it one initializer (the loop's item binding). Failing test first in `tests/xsh/module-contract-types.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-375 · P3 · A nested module contract mismatch reports two errors at one span and its note names no differing parameter

- **Area:** Sema, diagnostics
- **Where:** `check_static_module_contracts` and the schema note in `static_module_contract_reasons` (`src/sema/check/callable_contract.rs`)
- **Problem:** With `Inner = module { export pure tune(s: settings.Settings) -> settings.Settings }`, `InnerC` the same over `settings.Bare`, `Good = module { export let sub: Inner }`, `C = module { export let sub: InnerC }`, the program `pure up(g: Good) -> C { g }` reports two `check.type-mismatch` errors at the same span (`expected InnerC, found Inner` and `expected C, found Good`). The verdict is right. Each note reads `the export does not satisfy the contract's schema declarations` without naming the first parameter or return whose schema differs (`s`: `settings.Settings` against `settings.Bare`). Reproduced on lane 95 head (review-scratch-95 `h/cc7.xsh`); base `505fa50b6` accepts the program.
- **Recommendation:** Report one error per refused binding at its outermost pair (drop pending pairs whose span and root are covered by an enclosing pair), and make the note name the export path and the first differing parameter or return with both schema names. Failing test first in `tests/xsh/module-contract-types.xsh` asserting one error and the named parameter.
- **Fix with:** root-cause
- **Effort:** S

### XSH-377 · P3 · An unannotated value export built from a schema-typed binding through a list or a join skips the contract comparison

- **Area:** Sema, modules
- **Where:** `value_export_contracts` in src/sema/check
- **Problem:** With `let h: hs.H = {f: keep}`, `export let ul = [h]` against `ul: List[hs.G]` and `export let uj = if true { h } else { mk() }` against `uj: hs.G` are accepted statically while `.require` refuses. The direct forms (`ua = h`, a call result, a field, a record) were fixed in lane 95; the binding's schema expectation is not carried through a list literal or a join. Master behaves the same.
- **Recommendation:** Carry the binding's schema expectation through list literals and joins when deriving an unannotated export's contract.
- **Fix with:** none
- **Effort:** S

### XSH-379 · P3 · cargo dev gate reports xsht integration cases incomplete because their build relinks the prepared xsht

- **Area:** Build tooling
- **Where:** `product_builds` in dev/test_workflows.xsh (one `cargo build -p xsh --bins -p xsht --bin xsht -p xshi --bin xshi`); `xsht_target` cases in dev/gates.xsh (`-p xsht --test integration`); product observation `ProductChanged` in dev/gates.xsh
- **Problem:** Every case built from `xsht_target` (test-syntax, test-tooling, test-api, test-lint-format-corpus) ends `incomplete: <case> product changed: xsht` in a local `cargo dev gate`, although its tests pass. Reproduced on origin/master 5b5c463dd with `cargo dev gate --case test-syntax` (rc=2) on 2026-12-12. Cause: the product step builds xsh in the same Cargo invocation as xsht, so feature unification adds xsh's `default` feature to the xsh library xsht links (`cargo tree -e normal -f '{p}|{f}'` shows `allocator-mimalloc,default,native-tests,net,ssh,tools` combined versus the same list without `default` for `-p xsht` alone). The case's `-p xsht --test integration` build drops `default`, recompiles xsh and relinks target/<triple>/<profile>/xsht, and the product guard sees a new digest.
- **Recommendation:** Build the xsht product in its own Cargo invocation (or with the exact package selection its cases use) so the prepared binary is the one the cases rebuild; keep one `test-products` stage and update the plan-shape tests in dev/tests/test-gates.xsh. Then confirm `cargo dev gate --case test-syntax --case test-api --case test-tooling` passes.
- **Fix with:** none
- **Effort:** S

### XSH-382 · P3 · Check a generic function passed to utils.cache through a piped `_` argument or an inferred parameter

- **Area:** sema
- **Where:** src/sema/check/method.rs check_host_callable_arguments; value-pipeline call lowering
- **Problem:** check_host_callable_arguments skips calls whose first argument comes from a value pipeline (checked_argument is Some), so `render |> utils.cache(_, args)` with a generic render still fails at runtime with 'generic callable has no checked invocation instance'. Likewise `proc k(f) { utils.cache(f, [1]) }` called as `k(render)` fails at runtime: inside `k`, `f` has an inferred type, so refusing it needs a must-be-instantiated constraint applied at the call.
- **Recommendation:** Run the same generic-callable check on the piped argument, and add a constraint on an inferred callable parameter that reaches utils.cache so its callers must pass an instantiated function.
- **Fix with:** none
- **Effort:** M

### XSH-383 · P3 · Decide whether non-loop stream pulls owe the error effect

- **Area:** sema
- **Where:** src/sema/check/stmt.rs check_stream_pull_failure; SPEC 8.3
- **Problem:** A for or comprehension source over a fallible stream needs the error effect and a Result context, but a pipeline, .collect(), zip, flat-map stream or archive stream argument over the same stream does not: a `[]` stream producer or a pure List function can pipe a fallible Stream parameter and fail its call. Tests pin the pipeline transport (lint2-recovery, effect-replay, lowering-coverage, checker-control-flow take(0) in try, and lib tests typed_pure_pipeline_collector_preserves_observed_stream_failure and in_place_methods_require_a_synchronous_receiver_and_operands).
- **Recommendation:** Pick one effect rule for every pull: either loops transport like pipelines, or pipelines owe `error` like loops, and migrate the pinned tests deliberately.
- **Fix with:** none
- **Effort:** M

### XSH-387 · P3 · Unit preparation is quadratic in import depth

- **Area:** Modules, performance
- **Where:** `Units::unit` in `src/runtime/eval/lowered_run/units.rs` (closure, `SourceMap::subset`, `ModuleImageLayout::for_unit`, digests) and the reachability pass in `src/runtime/eval/lower/reachable_imports.rs`
- **Problem:** Each unit build runs reachability, source subsetting, layout and digests over its whole import closure, so a chain of N stateless modules costs O(N^2) in the lower phase: with the cache off, N=200 0.07 s base against 0.10 s, N=400 0.31 s against 0.44 s, N=800 about 1.8 s against 2.2 s (lower phase 29 ms base against 495 ms at N=800; the check phase is equal). Measured by lane 89 in round three with the reviewer's `gen_chain.sh`.
- **Recommendation:** Share per-module reachability across one preparation, and scope a unit to its root module, the imports it copies, and the declarations its linked imports export, so a unit's cost does not grow with the depth below its linked imports.
- **Fix with:** none
- **Effort:** M

### XSH-388 · P3 · The non-type declaration content of a decoded unit is not held to its source

- **Area:** Modules, prepared cache, trust boundary
- **Where:** decoded unit acceptance in `Units::finish` with `Origin::Image` (`src/runtime/eval/lowered_run/units.rs`) and `derived_ground_contract` in `src/runtime/eval/lowered_run.rs`
- **Problem:** A unit decoded from an image is held to its source for each offered export's contract (kind, signature, effects, parameter and result schemas) and for the identities of the schemas it owns. Content that is not part of a type is not compared with the source: wire-enum texts, parameter default values, record defaults and function bodies come from the image as verified. A store that verifies but differs from what the source would lower to therefore runs different defaults, texts or bodies than the source says, within the contract.
- **Recommendation:** Decide by the ruling that a fact verified once is reused only where what it was verified against is identical: either derive and compare these from the digest-pinned source on decode (measure the warm cost), or key reuse on a digest of the lowered content that a decode recomputes. Add forged-store tests for a changed default, wire text and body.
- **Fix with:** none
- **Effort:** M

### XSH-390 · P3 · Imports named as a value stay copied into each importer

- **Area:** Modules, performance
- **Where:** `namespace_escapes` in `src/runtime/eval/lower/reachable_imports.rs`; `Units::calls` (`referenced`) in `src/runtime/eval/lowered_run/units.rs`
- **Problem:** An importer that names an import as a value keeps its own copy of that module instead of linking: a function value (`let f = lib.f`) makes the import unofferable, and a variant constructor (`lib.Slow`) is a field of the import that is not a function export, which the reachability pass treats as an escape. A variant is lowered against the module's binding and carries the enum's schema identity, which a linked module does not provide to the importer. On Laputa this keeps no call edge copied today (constructor uses such as `types.Bootstrap` sit only on edges that call no function of `types`), so it affects only other programs.
- **Recommendation:** Link variant constructors by lowering a qualified variant without the module binding, with the enum identity checked against the unit like a schema identity; link a function value by a callable handle owned by the unit. Measure on a workload that has such edges first.
- **Fix with:** none
- **Effort:** M

### XSH-391 · P3 · An inlined ground call's arguments are proved only in programs whose content demands the producer proof

- **Area:** verifier
- **Where:** src/runtime/eval/indexed/full/verify_schemes/producers.rs (GroundProducerIndex::new_with_types demand selection) and src/runtime/eval/lower.rs (compact_function_selection)
- **Problem:** Lane 99 made every call through a unit link demand the ground producer proof, so a forged linked argument is refused in any importer. A program with no condition, capture, generic call, link or other demanded operation still skips the whole proof, so a direct (inlined) ground call's arguments are not proved against the callee's parameters there. A bounded parameter is still checked by the callee at run time; whether every other parameter type is, for a forged demand-free image, is not established.
- **Recommendation:** Forge a demand-free image whose direct call passes a literal of another type to an unvalidated parameter and see what refuses it; if nothing does before run time, demand the proof for any ground call whose argument carries a bounded or schema-bearing type, on both the lowering and verifier sides, and measure the cost.
- **Fix with:** none
- **Effort:** M

### XSH-392 · P3 · The union bounded-literal fix costs about 0.7% on the static closure hit through codegen, not work

- **Area:** verifier performance
- **Where:** src/runtime/eval/indexed/full/verify_schemes/producers.rs (ProducerProof::verify_expression, bounded_literal)
- **Problem:** A control build of eaf717902's source in the lane 99 worktree matches the base binary exactly (static fx64 warm 278.19M instructions, 64-plugin warm 1682.8M). Adding only `fix(verifier): accept an in-range literal for a union's bounded member` (six lines) raises them to 280.07M (+0.68%) and 1687.3M (+0.27%). The closure static hit row reads +0.71% and the dynamic hit +0.28%. Moving the check into an `#[inline(never)]` helper and gating it on an integer literal view change nothing, so the cost is not the check's own work; it looks like a different inlining or layout of the very large `verify_expression`.
- **Recommendation:** Bisect at the LLVM level (compare `verify_expression`'s callees and its frame size between the two builds with `cargo asm` or `perf annotate`) and split `verify_expression`'s exception ladder into smaller functions so a local change cannot move the whole function's code generation.
- **Fix with:** none
- **Effort:** M

### XSH-395 · P3 · `set.from(collect { ... })` fails indexed IR lowering with no receiver contract for `to_set`

- **Area:** Lowering, indexed IR
- **Where:** indexed IR encoding of `set.from` when its argument is a `collect` block (`full_ir_verification`, method `to_set`)
- **Problem:** `set.from(collect { for name in names { yield name } })` passes the checker's type rules but fails in `xsh` and in `xsht check` with `err[compact.indexed-build]: indexed IR could not encode full_ir_verification: ground method has no receiver contract ... method to_set`. It fails at top level and inside a `proc` that returns `Set[Str]`. The error points at line 1 of the file, not at the call. When the collected list is bound first (`let listed = collect { ... }` and then `set.from(listed)`), it works. Found while porting the gate source observer to XSH; `capture` in `dev/gate_source.xsh` uses the workaround.
- **Recommendation:** Give the `to_set` receiver a contract when the receiver is the value of a `collect` block, or lower `collect` to a typed list before the call. Add a native test for `set.from(collect { ... })` at top level and in a `proc`, and point the diagnostic at the call when lowering fails.
- **Fix with:** root-cause
- **Effort:** S

### XSH-425 · P3 · A loop over a match on `Any` exceeds the checker's type nesting depth after seconds

- **Area:** checker
- **Where:** src/sema (local inference of a `var` reassigned in a loop from a `match` whose arms read `Record.get` and `List[Any]` items)
- **Problem:** `pure get(value: Any, keys: List[Str]) -> Any { var current: Any = value; for key in keys { current = match current { record is Record => record.get(key) ?? null; entries is List[Any] => { let index = key.parse_int() ?? -1; if index >= 0 and index < entries.len() { entries[index] } else { null } }; else => null } }; current }` (one statement per `;`) takes 9.6 s to check and then fails with `check.local-inference: type exceeds the supported nesting depth`, although `current` is declared `Any`. A test file with a few callers of such a function did not finish checking in four minutes. Moving the `match` into a helper with an explicit `-> Any` result checks in milliseconds; `formal/tests/scripts/test-check-inventory.xsh` (`get` and `step`) does that.
- **Recommendation:** Hold an annotated `var` to its declared type when an assignment's inferred type is wider or deeper, so the loop does not grow the type; add this function as a checker test with a time bound.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-426 · P3 · A decoded JSON object matches `Map[Any]` but cannot be changed as one

- **Area:** Runtime, stdlib JSON
- **Where:** `json.decode` object values (`Record`) against `is Map[Any]`, index assignment and `Map.remove`
- **Problem:** A decoded JSON object passes `is Map[Any]`, and the checker accepts it as a `var m: Map[Any]`. Then `m["c"] = "y"` fails at run time (`assignment path requires a compatible collection`), and `m = m.remove("c")` stops the build with `compact.indexed-build: ... checked value input disagrees with its contract`. `Record` has only `get` and `keys`, so a script cannot change a decoded document: the inventory tests write the changed document as JSON text and decode it again (`rewritten` in `formal/tests/scripts/test-check-inventory.xsh`). Repro: `let v = json.decode("{\"c\": \"x\"}")?; if v is Map[Any] { var m: Map[Any] = v; m["c"] = "y"; print json.encode(m)? }`.
- **Recommendation:** Decide whether a decoded object is a `Map[Any]`. If it is, make assignment and `remove` work on it; if it is not, make `is Map[Any]` false for it and add a `Record` update (`with`/`without`). Add a native test that edits a decoded document.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-431 · P3 · A list of Float cannot be sorted

- **Area:** Stdlib, checker
- **Where:** the `sort()` stage's `SortKey` bound (`err[check.stream-sort]`)
- **Problem:** `[3.5, 1.25] |> sort()` is rejected with "SortKey does not support Float", and there is no other Float sort. The code mode report port (`bench/codemode/harness_xsh/luna.xsh`) needed a hand-written merge sort to reproduce Python's `sorted()` over bootstrap means, and `dev/performance/core_bench.xsh` sorts timing samples with a hand-rolled insertion sort.
- **Recommendation:** Give Float a total order for sorting (IEEE 754 `totalOrder`, as Rust's `f64::total_cmp`, which places NaN deterministically) and admit it as a `SortKey`. Add native tests for negative zero, NaN and infinities next to the existing sort tests. Then replace the merge sort in the port and the insertion sort in `core_bench.xsh`.
- **Fix with:** none
- **Effort:** S

### XSH-433 · P3 · `require_exact` treats an optional field as required

- **Area:** Stdlib, schema
- **Where:** `require_exact` record schema checking
- **Problem:** With `type R = { a: Int, b: Str? }`, `json.decode("{\"a\": 1}")?.require_exact(R)?` fails with "missing required field b". A missing key for a `T?` field should read as null, as Python's `dict.get` readers assume.
- **Recommendation:** Accept a missing key for a field whose type is optional (binding null), keep rejecting unknown keys, and add a native test for both.
- **Fix with:** root-cause
- **Effort:** S

### XSH-434 · P3 · `fold([])` that concatenates lists fails to load

- **Area:** Lowering
- **Where:** compact indexed build of generic stage calls (`err[compact.indexed-build]`)
- **Problem:** `let lists = [["a"], ["b"]]` then `lists |> fold([]) { |all, mine| all + mine }` fails `xsht check` and `xsh` with "indexed IR could not encode `full_ir_verification`: generic call substitution contains dynamic type List[Any]". The empty seed is inferred as `List[Any]`. Found on master (2026-12-13) by the code mode judge port (`bench/codemode/harness_xsh/rejudge.xsh`), which flattens with a `for` loop instead.
- **Recommendation:** Infer the seed's element type from the block's result, or reject the program with a checker diagnostic that asks for an annotated seed, and add a native test for both forms.
- **Fix with:** root-cause
- **Effort:** S

### XSH-435 · P3 · The `lint.redundant-optional-fallback` fix leaves parentheses the checker rejects

- **Area:** Lint
- **Where:** the `lint.redundant-optional-fallback` fix
- **Problem:** `exit != null and (exit ?? 0) in codes` is fixed to `exit != null and (exit) in codes`, which fails `xsht check` with `check.redundant-parens`. Seen with `xsht lint --fix --only lint.redundant-optional-fallback` on master (2026-12-13) in the code mode judge port.
- **Recommendation:** Drop the parentheses with the fallback when they only grouped it, and add a fix test whose output must pass `xsht check`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-437 · P3 · A consumer defect test expects a stale rejection message

- **Area:** Runtime verifier tests
- **Where:** `consumer_defect_tests::named_populated_map_reaches_a_dynamic_map_only_through_a_map_contract` (the former `named_populated_map_source_must_stay_a_map_literal` was replaced in `13f41008b`, PR #196)
- **Problem:** The failing test was replaced rather than repaired: the replacement forges the parameter contract to `List[Any]` and asserts "ground producer value disagrees with its checked contract", so no forged store now passes function ownership to reach the map-literal rule. The rejection itself is covered; the map-literal rule's own message is still untested.
- **Recommendation:** Forge the IR so it passes the function-ownership check and reaches the map-literal rule, then assert that rule's message. Do not just update the expected text.
- **Fix with:** test-audit
- **Effort:** S

### XSH-438 · P3 · `.require(T)` on a `Map[Any]` value checks, then fails at run time

- **Area:** Stdlib, JSON, checker
- **Where:** `.require(T)` on a value statically typed `Map[Any]`
- **Problem:** `xsht check` accepts `.require(Row)` on a `Map[Any]`, but at run time the schema check fails with "schema check failed at $: expected Record, found Map" and exit 3. The same call on the decoded `Any` succeeds. Repro: `type Row = {id: Str}`; `let decoded = json.decode("{\"id\": \"a\"}")?`; `let fields: Map[Any] = decoded.require()?`; `print f"{decoded.require(Row)?.id}"` prints `a`; `print f"{fields.require(Row)?.id}"` fails the schema check with exit 3. The code mode port (`bench/codemode/harness_xsh/tasks.xsh`) calls `require` on the decoded value instead. Related: XSH-397.
- **Recommendation:** Let a `Map` value satisfy a record schema at run time, or reject the call in the checker; add a native test.
- **Fix with:** root-cause
- **Effort:** S
### XSH-441 · P3 · An unqualified payload pattern of an imported enum is reported as a Result pattern

- **Area:** Checker
- **Where:** constructor patterns in `src/sema/check/pattern.rs` (`check.pattern-type`, lines 536 and 895)
- **Problem:** `facts.xsh` exports `enum Facts { Found(Str), Missing(Str) }` and `pure lookup() -> Facts`. In another file, `use facts` then `match facts.lookup() { Found(text) => print $text  Missing(why) => print $why }` fails `xsh` with `check.pattern-type: constructor patterns require a Result value` on each arm and `check.unresolved-name` for `text` and `why`. The same match over a local enum runs, and `facts.Found(text)` works. The scrutinee's type is known to be `facts.Facts`, but the message names Result and gives no hint to qualify the variant. `if let Found(text) = facts.lookup()` fails the same way. Found on 2026-12-13 by the code mode harness port (`bench/codemode/harness_xsh/qualify.xsh`), which writes `prompts.Found(_)`.
- **Recommendation:** Resolve an unqualified constructor pattern against the scrutinee's enum when its type is known, as for a local enum. Otherwise name the qualified variant (`facts.Found`) in the diagnostic. Add the imported-enum match and `if let` to a checker test.
- **Fix with:** root-cause
- **Effort:** S

### XSH-444 · P3 · A debug `xsh` on macOS loses signals that arrive while they are blocked

- **Area:** Runtime, signals
- **Where:** `on_preparation_stack` in `src/runner.rs` and `SignalsRoutedToWorker` in `src/runtime/process.rs`; seen through `unix.signal_setup`
- **Problem:** `tests/xsh/stdlib/unix_daemon.xsh::test_daemon_start_forwards_startup_signals_the_worker_receives_after_setup` fails on macOS arm64 with a debug `xsh` and passes with a verification one. A worker that sends HUP and TERM to itself while both are blocked (inherited from `daemon_start`) and then calls `unix.signal_setup` sees none of them with a debug build and both with a verification build (reproduction: `main.xsh` calling `unix.daemon_start` on a worker that does `process.kill(process.current_pid()?, signal: "HUP")`, sleeps, then drains `unix.take_signals()`). Debug builds run the script on a worker thread while the main thread blocks every signal; XNU keeps a signal pending on one thread when every thread blocks it, so it stays pending on the main thread and the worker's later unblock never receives it. Linux keeps a process-wide pending set, so it is not affected.
- **Recommendation:** When the preparation thread is in use, have the main thread hand pending process-directed signals over (for example, re-raise to the process each signal `sigpending` reports once the worker has unblocked it), or keep the main thread's mask equal to the worker's for signals the script captures. Then run the daemon tests with a debug build on macOS.
- **Fix with:** root-cause
- **Effort:** M
### XSH-445 · P3 · Core tests assume Linux file and atime behavior

- **Area:** Tests, macOS
- **Where:** `core/tests/test-ls.xsh::test_ls_sorts_names_bytewise_whatever_the_collating_locale`, `core/tests/test-touch.xsh::test_touch_relative_reference_preserves_each_time`, `core/tests/test-gnu-test.xsh::test_gnu_test_test_N_log`
- **Problem:** On macOS arm64 (2026-12-13, debug build, after the resolved test temp root) three of these still fail at HEAD: `ls` lists `_x a b` without `B`, because the default APFS volume is case-insensitive and `B` and `b` are one file (open PR #271 renames the fixture); `touch` leaves `atime_ns` at the current time instead of the reference time; `test -N` returns 1 where GNU expects 0, an atime comparison as well. The fourth, the TUI terminal restore test's `PENDIN` assumption, was fixed in `1e2002f12` (PR #253).
- **Recommendation:** Decide whether the applets are wrong on macOS (touch and `test -N` atime handling) or the tests assume Linux, then fix the applets or skip the cases on hosts without the property, naming it in the skip reason. Land PR #271 or an equivalent change for the `ls` case.
- **Fix with:** none
- **Effort:** S

### XSH-460 · P3 · `run.capture` cannot feed bytes to a child's stdin

- **Area:** stdlib process
- **Where:** `run.capture` (stdin only from a path redirect, `< $path`); `process.command_argv(..., stdin: Bytes)`, whose run needs a `Path` for stdout
- **Problem:** A harness that pipes known bytes into a product and captures its stdout has no direct call. `dev/performance/compression/campaign.xsh` (`launch`) writes the input to a file, starts `dd` writing it into a FIFO and redirects the child's stdin from the FIFO, so the product still reads a pipe as it did under the Python driver. `<<<` is not a here-string, so there is no inline form either.
- **Recommendation:** Accept `stdin: Bytes` (or a `<<< $bytes` redirect) in `run.capture`, keeping stdin a pipe; add a native test that pipes 3 MB in and captures it back with `cat`.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S
```xsh
proc main() {
  let data = bytes.from_text("payload")
  # wanted: let out = run.capture --bytes cat <<< $data
  let out = run.capture --bytes cat < p"/dev/null"
  print f"{out.stdout.len()} of {data.len()}"
}
```
### XSH-462 · P3 · `try { call() }` around a `Result` call without `?` wraps the error, so `is Err(_)` is false

- **Area:** checker, lint
- **Where:** `try` blocks whose last expression is a `Result` value
- **Problem:** `assert try { reference.headers("gzip", bad) } is Err(_)` failed although `headers` returned `Err`: without `?` the block's value is the `Result` itself, so `try` produces `Ok(Err(...))`. The checker accepts it silently; the test only showed the mistake because it failed. The compression tests write `try { f()? }`.
- **Recommendation:** Warn when a `try` block's value is a `Result` that is never propagated with `?`, suggesting `try { f()? }` or dropping `try`.
- **Fix with:** none
- **Effort:** S

```xsh
pure fails() -> Result[Int, Error] { fail "no" }
proc main() {
  print f"{try { fails() } is Err(_)}"
}
```
### XSH-466 · P3 · The IR verifier overflows its stack on a self-referential temporary

- **Area:** runtime · indexed IR verifier
- **Where:** src/runtime/eval/indexed/full/verify_schemes
- **Problem:** For `for k in [0, 1] { let m = k |> identity(_); print f"{m + 1}" }`, forging the pipeline input read (instr 5, slot 0 to 2) to read `m`'s own slot makes the verifier recurse without bound; it aborts even with a 1 GiB stack. Reproduced on 8ca6836 and with e4e63c05. Only forged IR reaches it, but a verifier must reject, not crash.
- **Recommendation:** Track the slots under proof and reject a cycle. Acceptance: a Rust test with that forged instruction gets a verification error.
- **Fix with:** root-cause
- **Effort:** S
### XSH-469 · P3 · json.decode rejects big integers and keeps duplicate-key checks private, so Python JSON ports still need their own decoder

- **Area:** stdlib · json codec
- **Where:** stdlib json.decode; dev/performance/results.xsh `decode_json`
- **Problem:** `json.decode("[1.0, 1.5, 1e2]")?` now keeps `1.0` and `1e2` as Float (`3779e190f`, PR #264; native test `5b98b6680`), so that half is fixed. Integers beyond the i64 range still fail instead of decoding (`src/modules/codec.rs`), and the dev/performance ports also need Python's repeated-object-key detection, so `results.decode_json` keeps a private decoder that `check.xsh`, `workloads.xsh` and `inference_measurement.xsh` call.
- **Recommendation:** Decide how the codec reports a big integer beyond i64 (a bounded big-integer error, or decode as Float) and whether repeated-key detection belongs in it or stays in the private decoder; then delete `decode_json` where the native codec suffices. Acceptance: a native test pins the big-integer behavior and any remaining private decoder use is documented.
- **Fix with:** architect
- **Effort:** M

### XSH-472 · P3 · Three argparse-style option parsers live in dev/performance

- **Area:** dev tooling · performance harnesses
- **Where:** dev/performance/cli_options.xsh, dev/performance/corpus/pycompat.xsh, dev/performance/corpus/arguments.xsh
- **Problem:** The Python-to-XSH port of dev/performance needed argparse-compatible usage text, prefix abbreviations, `--` folding and error order. It produced three parsers: `cli_options.xsh` (abbreviations, int rules, negative numbers), `corpus/pycompat.xsh` (argparse emulator with no boolean flags or two-value options) and `corpus/arguments.xsh` (booleans and two-value options, no abbreviations). They overlap and drift.
- **Recommendation:** Merge them into one module (`cli_options.xsh`), cover the union of their features with the existing tests of the three, and switch the entries. Alternatively move the shared part to `cli` generation if the generated interface can match the old usage text.
- **Fix with:** single-source-of-truth
- **Effort:** M

### XSH-479 · P3 · Code mode orchestration paths have no native test after the Python unittests retired

- **Area:** Bench codemode, tests
- **Where:** `bench/codemode/harness_xsh/{evaluate,codemode,smoke,model,luna,feedback_replay}.xsh`; the retired `harness/test_context.py` (git history before the port) held the tests
- **Problem:** The Python unittests for `run_variant_once_more` (a boundary failure reruns a variant once and keeps its cause), `run_luna` (an unscored cell is rerun once, then excluded, resume skips it; three exclusions in a row stop the run), the smoke controls (hidden output, effects, three-program cap, provider drift, budget breach, missing output tokens) and the third unexplained interruption of `ask_pilot_with_backoff` have no XSH counterpart. The procs take no injected boundary, clock or delay, so a test would need real containers or a 60 s backoff. `luna.margin_reading` and `decision_rows` are private and covered only by `replay.xsh` on recorded runs, and `feedback_replay.xsh` needs a live provider. Impact: a regression in these paths shows only in a billable run or a replay that does not reach them.
- **Recommendation:** Give the author call, the backoff delay and the variant runner injectable seams (a `Boundary` record of procs, or fake `docker` and `pi` first on PATH as the port's parity runs did), then port each Python test as an `xsht` test in `harness_xsh/tests/`. Export `margin_reading` and `decision_rows` with doc comments and test them on small inputs.
- **Fix with:** test-audit
- **Effort:** M

### XSH-480 · P3 · The code mode report takes minutes in the debug build because the bootstrap runs in the interpreter

- **Area:** Bench codemode, performance
- **Where:** `bench/codemode/harness_xsh/luna.xsh` (`bootstrap`, `evaluate`) and `report.xsh`; `pyrandom.random_floats`
- **Problem:** `codemode report` and `luna-report` resample tasks 4,000 times per statistic. A 32-cell, four-condition run took 458 s in the debug build on a loaded machine; the single-condition test fixture takes 5.8 s, so the native tests cannot cover a multi-condition report. Python took seconds. The draws are fixed by `Random(7)`, so the cost is the interpreted resampling loop, not the random stream.
- **Recommendation:** Profile `bootstrap` with `xsht` timing on the 32-cell run, then batch the resampling (index lists built once per round, the mean over a slice) or move the loop to a pure helper the runtime optimizes. Keep the byte-identical goldens as the check.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-482 · P3 · test-sleep SEGV default-action case can miss its 2 s exit window on a loaded runner

- **Area:** core/tests
- **Where:** core/tests/test-sleep.xsh:88-121 (sleep_signal_exit_status, test_sleep_stops_on_default_signal_actions)
- **Problem:** On PR #246 Linux CI run 49272553772 (first attempt) the SEGV case returned -1: sleep was still alive 2000 ms after SIGSEGV, so the helper killed it. SEGV and BUS default actions dump core, which can take longer than 2 s on a loaded runner. The rerun passed. No earlier failure of this test was found in recent runs.
- **Recommendation:** Wait for the child without a fixed 2 s window (or a much larger bound, e.g. 30 s) so a slow core dump still yields 128 + 11, or run the child with RLIMIT_CORE 0 so no dump is written.
- **Fix with:** Reproduce under load in the pinned test image; confirm with the SEGV case repeated in a loop.
- **Effort:** S

### XSH-484 · P3 · Finish the native XSHT example corpus migration

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/tests/examples.rs; native ARM run 49571730167; agent-first XSHT roadmap
- **Problem:** Example runtime, trace and formatting/lint behavior still has a parallel Rust corpus driver during the migration.
- **Recommendation:** Use the in-flight dual run to reconcile every original case, prove exact fixture/stdout/status/trace parity, then remove the redundant Rust corpus path and confirm native discovery.
- **Fix with:** none
- **Effort:** M

### XSH-485 · P3 · Move the XSHT check-compare CLI contract tests to native XSH

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/tests/cli.rs, compare_fixture and xsht_check_compare_* tests
- **Problem:** The coherent check-compare black-box suite still authors synthetic fixtures and inspects CLI outcomes in Rust.
- **Recommendation:** Port the whole expressible family, including accept/reject cases, diagnostics, import and symlink boundaries where the native harness can express them. Prove old/new parity on the same binary and delete only redundant Rust tests.
- **Fix with:** none
- **Effort:** M

### XSH-486 · P3 · Move native XSHT selection policy behind the existing typed plan

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/src/xsht/test.rs, test_id_matches and exact_set_selects_file; #275 typed planning and sharding
- **Problem:** Rust still owns CLI filtering and file-selection policy alongside the typed planning introduced by #275.
- **Recommendation:** Reuse the typed inventory and runner. Prove listing/execution agree on selector union, missing and newline IDs, explicit files and diagnostics. Preserve file pre-pruning, exact manifest revalidation and bounded discovery. Delete genuinely replaced Rust policy; stop if a second predicate or discovery pass is needed.
- **Fix with:** none
- **Effort:** M

### XSH-487 · P3 · Render native XSHT text coverage reports in XSH

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/src/cli/coverage.rs, CoverageCollector::render and render_* helpers; tools/xsh-cov.xsh::render_text and tests/xsh/tooling-test.xsh
- **Problem:** Rust renders text coverage reports even though the collector already holds complete typed line and decision facts. This is distinct from #275 test planning and from runtime event delivery.
- **Recommendation:** Share and extend the existing tools/xsh-cov.xsh text renderer; retain collector and public forwarding/accessors, event lifecycle, and coverage JSON consumed by route_differential. Prove byte parity for both headings, differing per-test >=80 versus blended >80 truncation at 79/80/81, ordering and write errors; delete the Rust renderer.
- **Fix with:** none
- **Effort:** M

### XSH-488 · P3 · Move both prefer-text-pattern lint recognizers into XSH

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/src lint.prefer-text-pattern Rust implementation and its CLI fixtures; typed source tooling from #274
- **Problem:** Rust still implements two diagnostic-only recognizers: positional use after a typed split and the prefix-check/byte-slice idiom.
- **Recommendation:** Use only a narrow internal trusted lexer/checker projection, never a public AST expansion or second parser. Prove exact enabled/disabled diagnostic, span, suppression, escaping and Unicode parity before deleting both Rust recognizers. Stop without meaningful net Rust deletion or if enabled corpus wall time or peak RSS regresses materially.
- **Fix with:** none
- **Effort:** M

### XSH-496 · P3 · SQLite errors discard the engine's detailed message

- **Area:** stdlib · sqlite
- **Where:** `src/modules/sqlite.rs` (error conversion from `rusqlite::Error`)
- **Problem:** On release `a9b1734f`, executing `UPDATE meta SET value = ? WHERE key = ?` against a database that has no `meta` table fails with `sqlite.execute: Error code 1: SQL logic error`. Node's `node:sqlite` reports SQLite's own detail, `no such table: meta`. The XSH module drops the detail string that `rusqlite::Error::SqliteFailure` carries, so ported operations scripts cannot report which table, column or constraint failed. Found by the agentctl `scripts/ops` port (TypeScript-to-XSH campaign, 2026-12-15). That port accepted the different text as a recorded exception.
- **Recommendation:** Keep the engine's detailed message in the structured SQLite error, alongside its category and numeric primary and extended codes, and include it in the rendered message. Add regressions for a missing table and for a constraint violation, whose detail names the constraint. Then update the `node:sqlite` row of the TypeScript porting guide.
- **Fix with:** none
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
- **Problem:** Reproduced on `a8af81e72`: `mixed.xsh` exports `mix(payload, r: A) -> Int` (`A = {a: Int}`, `payload` generalized) and `mono(payload: Str, r: A) -> Int`; `.require` accepts `mono(payload: Str, r: Wide)` (`Wide = {a: Int, b: Int}`) and `mono(payload: Str, r: Any)` but refuses both for `mix` (`the export is generalized and has no instance for the contract's ...`, then `does not satisfy the contract's schema declarations`). Two causes: `CheckedCallableContract::instance_evidence_with` constrains each parameter of a generalized export to equal the contract's, and `specialize_module_callable` in `src/runtime/eval/lowered_run/module_utils.rs` both constrains each parameter to equal and declines any export whose parameter names a schema when no retained-schema requirement applies, so no instance exists to run. Lane 95 tried the comparison side (ground rule for a closed-ground parameter in `instance_evidence_with`); the runtime then still had no instance, and accepting statically alone would split the static and `.require` routes, so the change was withdrawn.
- **Recommendation:** Apply the callable export rule (`contract_parameter_fits`) to each closed-ground parameter of a generalized export in both `instance_evidence_with` and `specialize_module_callable`, and let `specialize_module_callable` build an instance whose closed-ground parameters keep the export's own schema when no requirement applies (the call checks the argument against it). Failing test first in `tests/xsh/module-contract-parameters.xsh` with the programs above, static and `.require` routes alike.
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
- **Problem:** A `selected-cli` run prepares the entry once for its interface and once for the chosen command, and stores both. The receipt has one entry lookup and one store field, written by the last preparation, so a run whose interface was reused and whose command missed reads the same as one where both missed. The cache tests therefore assert the stored entry kinds per file instead of the receipt for these runs, and `closure_rows.xsh` and `worker_dag.xsh` label a selected-command row from the second preparation alone.
- **Recommendation:** Report each preparation of the run in order, keyed by entry kind (interface, command, whole), and have the benchmark labels require every one to agree with the row. Keep the single-preparation line unchanged in shape.
- **Fix with:** none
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

### XSH-332 · P4 · An exported callable that captures a loaded module's stream passes `.require` and fails at the call

- **Area:** Modules
- **Where:** `module_value_matches_with_contracts` in `src/runtime/eval/lowered_run/module_utils.rs`; `validate_stream_owner` in `src/runtime/eval.rs`
- **Problem:** `s3.xsh`: `stream ints() [] -> Stream[Int] { yield 1\n yield 2 }; let held = ints(); export proc pull() -> Int { var n = 0; for x in held { n += x }; n }`. `module.load(Path("s3.xsh"))?.require(module { export proc pull() -> Int })` succeeds, and `m.pull()` then fails with `stream-owner: stream belongs to another evaluator` (`.work/tmp/review-scratch-91/t6/main3.xsh`). SPEC 4.9 states this limit; a stream reached through a capture or module binding is not in the callable's type, so `.require` cannot see it.
- **Recommendation:** Have the loaded module record, per exported callable, whether its body or captures reach a stream owned by that module's evaluator, and refuse such an entry at `.require` with a reason that names it; then replace the SPEC limit sentence with the rule.
- **Fix with:** root-cause
- **Effort:** M

### XSH-335 · P4 · Schema content identities are computed for every callable declaration though only module contract comparisons read them

- **Area:** Sema, prepared cache, performance
- **Where:** `schema_identities` in `src/sema/check/callable_contract.rs`, called from `publish_function_declaration` and `scheme_value_contract`; `SchemaSemantics::Content` encoding in `program_image.rs`
- **Problem:** Since `fix(modules)!: agree on a retained schema by its content`, each callable declaration instantiates every content schema it names and renders its defaults to canonical text, and images store that text. After the lane 91 round-four cuts it still costs about +1.8M instructions on a warm Laputa catalog check (1,375.50M to 1,377.27M, +0.13%, against `4b3a975b5`); cache off is unchanged.
- **Recommendation:** Store only that a schema is compared by content, and derive its type and defaults when a module contract comparison asks, from facts the verifier already checked rather than from stored text. Measure catalog warm and off against the base.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-338 · P4 · A residual 0.1 to 0.25 percent verifier cost from the first statement-driver slice is code placement

- **Area:** Runtime performance, checker
- **Where:** Commit `5e446a3fb`; the `verify_schemes` producers, the image codec and binding lookups (where the profile spreads the change)
- **Problem:** After round 3 at `a8af81e72` (base `4b3a975b5`, `perf stat -e instructions:u`, interleaved pairs, verification profile with codegen-units=64): static hit 274.91M to 275.56M instructions (+0.24%), dynamic hit 3,954.8M to 3,962.8M (+0.20%), startup-template +0.14%, core-wc +0.10 to +0.11%, Laputa forced-frames catalog +0.16% and plan +0.14%. Bisect: `5e446a3fb` alone adds +1.08M on the static hit; a master control build gives 274.97M, identical to the base binary. The hit program verifies 40,648 IR instructions and gets one row, so row work is negligible; a type-error run that only parses and checks and executes no lane code is already +0.10% (+74k on startup-template). Profiles spread the change over unrelated producers, the pattern of placement under codegen-units=64. Moving the statement proof out of line made the static hit worse and was reverted.
- **Recommendation:** Recheck on the release profile (codegen-units=1, LTO) before any work; close if the rows are within noise there. Otherwise bisect the hunks of `5e446a3fb` by function to find which change moves the shared verifier code.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-340 · P4 · The abs-branch-a row lost its statement-driver gain in round 3

- **Area:** Runtime performance
- **Where:** `dev/performance/abstraction/` (`abs-branch-a`); `run_immediate_rows` and `step_statement_rows` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`
- **Problem:** `abs-branch-a` was -1.52% instructions against base `4b3a975b5` at the end of round 2 (`3b4f49ced`) and is +0.08% at `a8af81e72` (`perf stat -e instructions:u`, interleaved pairs, verification profile), while `abs-above-limit-b` kept -3.07%. Round 3's commits (`567d1dd87` inline helpers, `ffa90cfc1` Frames-only loop bodies stay on frames, `9a61e3041` one decode, `a8af81e72` resume before the interruption check) were not bisected for this row.
- **Recommendation:** Lane 92 slice 1 found the cause: an `if` expression whose arms are value blocks is not admitted as a driver row, so abs-branch-a still runs its branch on frames (unchanged by slice 1: -0.00%). Admit an if-expression with value-block arms in the next driver slice, then remeasure the row.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-341 · P4 · The driver's return row resolves its return application after evaluating the value, frames before

- **Area:** Runtime, evaluator
- **Where:** `run_return_row` against the `StmtView::Return` arm of `step_statement` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`
- **Problem:** From the first review of lane 90, read against `a8af81e72` and still true; not run. Frames call `execution.program().application_return(instruction, applications)` while building the `FrameContinuation::Return`, before the returned expression is evaluated. The driver's `run_return_row` evaluates the immediate operand first and resolves the application afterwards. If `application_return` can fail, the two routes would report different errors or the driver would run the operand first; immediate operands have no effects, so no observable difference is known.
- **Recommendation:** Resolve the application before evaluating the operand in `run_return_row`, matching frames, or prove `application_return` cannot fail for an admitted return row and assert that in the verifier. Add a default-against-forced-frames test if a failing case exists.
- **Fix with:** reference-parity
- **Effort:** S

### XSH-342 · P4 · A driver let in a nested block records its slot under the enclosing scope

- **Area:** Runtime, evaluator, resources
- **Where:** `declare_slot` and `slot_outlives_context_scope` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; the `ImmediateRow::Let` arm of `run_immediate_rows` and the `CallStore::Let` arm of `run_call_row`
- **Problem:** From the first review of lane 90, read against `a8af81e72`; not run. `declare_slot` records `self.evaluator.current_scope_id()` as the slot's scope. A nested block the driver runs pushes no `FrameWork::Statements` record or scope, so a `let` in it is recorded under the enclosing block's scope, where frames record it under the nested block's. `slot_outlives_context_scope` compares that scope against the statement records above the latest context scope. Admission keeps context scopes and scope-owning work off the driver, so no wrong answer is known; the invariant is implicit.
- **Recommendation:** Either record the scope frames would (the nested block's) or state in `immediate_rows` that admitted bodies never contain a context scope, and add a verifier test that rejects one. Add a default-against-forced-frames test with a `let` in a nested driver block followed by a context scope in the enclosing block.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** S

### XSH-345 · P4 · The par-map early-exit test fails under heavy host load

- **Area:** Tests, concurrency
- **Where:** `test_leaving_a_work_list_early_stops_the_items_still_running` in `tests/xsh/par-map-work-list.xsh`
- **Problem:** In lane 90's coverage parity sweep at `a8af81e72` this was the only difference (516 the same, 1 DIFF), with the host under full native sweep load. Reruns gave 0 of 16 failures on master and 0 of 16 on the candidate, so it depends on load, not on the route. The failure output was not kept.
- **Recommendation:** Reproduce under load (run the file in a loop beside a full native sweep) and capture the failure; replace any timing assumption in the test with an explicit handshake.
- **Fix with:** root-cause
- **Effort:** S

### XSH-349 · P4 · Path.exists with an argument misses the PathExists row

- **Area:** Evaluator, performance
- **Where:** the name == "exists" && args_vec.is_empty() guards in src/runtime/eval/lower/calls.rs
- **Problem:** Only the no-argument call lowers to the checked PathExists row; exists(follow_symlinks: false) takes the generic host-method route. Unmeasured, and a rare spelling.
- **Recommendation:** Measure; if it matters, carry follow_symlinks in the row.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-350 · P4 · xshi -V is verified only by compiling, not by running

- **Area:** CLI, interactive shell
- **Where:** crates/xshi/src/app.rs Command::Version
- **Problem:** Without the laputa-asterinas feature xshi is a stub that prints 'disabled' and cannot print the version line, because xsh::version::version_line lives in the optional xsh dependency; the -V line is run only by crates/xshi/tests/cli.rs under the feature (version_and_help_need_no_terminal), which asserts the plain package version. Left open: letting the stub print it would make xshi depend on xsh without the feature, a product change.
- **Recommendation:** Run xshi -V in the Asterinas guest proof, or let the stub print the version line too.
- **Fix with:** none
- **Effort:** S

### XSH-353 · P4 · net.download and net.upload cannot truncate an oversize body

- **Area:** Standard library, net
- **Where:** truncate_body in crates/xsh-net/src/lib.rs (h12_collect_response, h12_write_download_response) and net_download_from_record, net_upload_from_record in src/runtime/eval/modules/net.rs
- **Problem:** XSH-237 gave net.request, net.request_many and net.start truncate_body, as the owner ruled for the request calls. net.download still fails an over-limit body as net-body-limit and keeps neither status nor headers, and net.upload fails the same way though it returns no body. The download response has no body field to hold a cut body and no truncated field.
- **Recommendation:** Decide whether net.download should write the first max_body_bytes to the destination and report truncated: true (a partial file under an atomic rename needs a ruling), and whether net.upload needs it at all; add the field to those responses only with the option.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-356 · P4 · A canceled preparation writes no prepared-cache receipt

- **Area:** prepared cache, signals
- **Where:** src/runtime/process.rs end_canceled_preparation (std::process::exit(3)); src/runner.rs receipt::write_if_requested
- **Problem:** When INT or TERM ends preparation, the process exits from the checkpoint and the receipt a caller requested is never written, so tooling that reads receipts sees no record of the run.
- **Recommendation:** Write the receipt (lookup outcome, store not attempted, canceled) before exiting, or unwind to the runner with a canceled attempt instead of exiting from the checkpoint.
- **Fix with:** XSH-320
- **Effort:** S

### XSH-358 · P4 · Reading stdin in cleanup aborts once any signal was handled

- **Area:** signals, io
- **Where:** src/runtime/eval/lowered_run.rs service_stdin_signal (`if self.signal_state.shutdown_complete`)
- **Problem:** By reading: the stdin read checkpoint aborts on shutdown_complete instead of consulting the wait gate, so a read in a defer after a handled signal or after the decided outcome fails where other waits continue.
- **Recommendation:** Use the evaluator's wait gate; make sure an escalation still ends the read.
- **Fix with:** XSH-254
- **Effort:** S

### XSH-359 · P4 · PREPARING is process-global, so one embedded preparation can end another thread's run

- **Area:** runner, signals, embedding
- **Where:** src/runtime/process.rs PREPARING, Preparation, end_canceled_preparation
- **Problem:** The preparation flag and the recorded signal are process-wide. An embedding host that prepares one run on one thread while another run executes on a second thread would exit the whole process with status 3 from the preparing thread when INT or TERM is recorded, ending the executing run without its cleanup. Not reachable from xsh (one run per process); xshi prepares in-process but records no INT or TERM; xsht test uses the test-fakes path.
- **Recommendation:** If concurrent in-process runs become supported, make preparation return a canceled outcome to its own runner instead of exiting the process, and scope the flag to the preparing run.
- **Fix with:** XSH-320
- **Effort:** S

### XSH-363 · P4 · The decoded-operand forged-store test forges only an IntSlot's slot word

- **Area:** Runtime, IR verifier, tests
- **Where:** `decoded_operands_come_from_the_verified_instructions_of_their_statement` in src/runtime/eval/indexed/full.rs
- **Problem:** The test does not cover a child index naming another statement's or function's instruction, a forward reference or cycle, a node kind that disagrees with its child's tag, `Param` on a slot that is not plain data, an `and`/`or`/`??` inside a `Binary`, truncation of a half-decoded operand after an earlier operand recorded nodes, rebasing across owners, or `IntByteAt` without a default after rebasing.
- **Recommendation:** Add one forged store per case beside the existing test.
- **Fix with:** none
- **Effort:** S

### XSH-364 · P4 · A hooked signal after the outcome runs its hook only after the current wait in a defer

- **Area:** signals, hooks
- **Where:** src/runtime/eval.rs check_process_group (waits_outlive_primary returns Continue before the hook branch)
- **Problem:** Before the outcome is decided a hooked signal runs its hook from inside a process wait; after it, the wait in the defer continues and the hook runs at the next statement checkpoint. Both satisfy 12.1, but hook latency differs by phase.
- **Recommendation:** If hook latency in cleanup matters, run a not-yet-started hook from the wait without forwarding the signal to the defer's children.
- **Fix with:** none
- **Effort:** S

### XSH-367 · P4 · A final top-level non-zero Int does not run errdefer while `exit N` does

- **Area:** language, cleanup
- **Where:** SPEC 8.7 (block leaves with an error), 12.3
- **Problem:** SPEC 8.7 lists `exit` with a nonzero status as leaving with an error but not a final top-level Int, so `errdefer` is skipped for `7` as the last statement and runs for `exit 7`. The outcome decision follows 8.7: a run whose last statement yields 7 is decided as leaving without an error, and a signal after that keeps status 7 with only `defer` actions run. Base behavior; the two ways to choose a status disagree.
- **Recommendation:** Decide whether a final nonzero Int is an error for 8.7; if so, add it to the 8.7 list and to the outcome decision.
- **Fix with:** none
- **Effort:** S

### XSH-368 · P4 · Shared module fact rows: later-import-wins and collect-yield removal have no reachable input

- **Area:** Checker, tests
- **Where:** `BodyFactRows`/`publish_rows` in src/sema/check/compact.rs; `cached_module_rows_replay_against_a_grown_arena_and_match_full_publication` in src/sema/check/module_record.rs
- **Problem:** XSH-236 asked for two imports that publish facts for the same row. The new test asserts every module record names spans of its own source only, so within one load no two imports name the same row (generic helpers called from two modules do not change that). The later-wins ordering and the `collect_yields` removal in `publish_rows` therefore have no test input and may be dead.
- **Recommendation:** Decide whether imports can ever overlap (for example one module checked under two args domains in one load). If not, simplify publish_rows to plain insertion and drop the removal; if so, add the input that reaches it.
- **Fix with:** none
- **Effort:** S

### XSH-369 · P4 · Three xshi parity scenarios fail on a busy host with an inherited signal mask

- **Area:** Tests, xshi
- **Where:** a_stopped_pipeline_continued_from_outside_waits_for_fg, fg_reports_a_stopped_pipeline_killed_from_outside, external_commands_restore_terminal_signals_in_every_context in crates/xshi/tests/parity/
- **Problem:** On this host (load 40, tests started from an agent shell) the first two time out waiting for 'stopped:' and the third sees SigIgn 0000000000000000 where the golden holds 0000000200000000; one passed on rerun. Not caused by XSH-351 and not in the container gate failures.
- **Recommendation:** Make the SigIgn scenario independent of the ignore mask it inherits from its parent, and give the stopped-pipeline scenarios a deadline that holds under load.
- **Fix with:** none
- **Effort:** M

### XSH-371 · P4 · A list built by `map` at a module contract type is refused as `expected List[Module], found List[Module]`

- **Area:** Sema, modules
- **Where:** expectation of a `map` callback result against a `List[Contract]` annotation in `src/sema/check`
- **Problem:** `type C = module { export pure value() -> Int }; use plugin; let ms: List[C] = [1] |> map { plugin }` is refused with `check.type-mismatch` `expected List[Module], found List[Module]`, though `plugin` exports `value() -> Int` and `let ms: List[C] = [plugin]` is accepted. The contract names no schema. Base `a8af81e72` behaves the same. The same holds for a generalized helper that builds a list, `pure wrap(x) { [x] }; let ms: List[C] = wrap(tuner)` (`inferred types disagree`, `expected List[Module], found List[Module]`), so such helpers are refused for honest modules too; no wrong-schema module gets through them.
- **Recommendation:** Check the callback's result against the list's item type as a list literal's items are, so the module's exact type meets the contract. Failing test first in `tests/xsh/module-contract-types.xsh`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-378 · P4 · SPEC 4.9 says a contract meets another only when every module it admits meets the other, but an `Any` parameter is an exception

- **Area:** Docs, modules
- **Where:** SPEC 4.9 in docs/templates/SPEC.md
- **Problem:** Contract-to-contract binding (lane 95) lets an `Any` parameter in the first contract meet any parameter of the second, checked at the call as XSH-334 rules for modules. So `let g: Good = xb; let m: C = g` is accepted though `.require(C)` on `xb` refuses; a wrong value stops at the export's own parameter check. The SPEC states both the general rule and the `Any` rule without saying the second is an exception to the first.
- **Recommendation:** State the `Any` parameter rule in 4.9 as an explicit exception to the 'every module it admits' sentence, with the run-time check it relies on, and run `make docs`.
- **Fix with:** none
- **Effort:** S

### XSH-384 · P4 · Give a stage block after an empty call in a loop or condition head a targeted hint

- **Area:** Checker diagnostics
- **Where:** src/syntax/parser/expr.rs head stage parsing (~2585); check.for-iterator and check.block-params diagnostics
- **Problem:** Since XSH-260, `for x in xs |> count() { |c| c > 1 } { n += 1 }` reads the first block as the loop body and reports check.for-iterator plus check.block-params at the block, which does not say that the `()` moved the block out of the stage.
- **Recommendation:** When a head's body block takes block parameters right after an empty stage call, suggest dropping the `()` (`count { |c| ... }`).
- **Fix with:** none
- **Effort:** S

### XSH-385 · P4 · With the cache on, a fresh unit export whose derived contract differs from the checker's is dropped; with the cache off it is offered

- **Area:** Modules, prepared cache
- **Where:** `Units::finish` with `Origin::Built { stored }` in `src/runtime/eval/lowered_run/units.rs`
- **Problem:** A unit lowered in the process takes each export's contract from the checker. When it will be stored, it also derives the contract from the verified program and keeps the export only where the two agree, and declines the store otherwise; with the cache off the derivation is skipped and every export is offered at the checker's contract. So, if the two ever differ, linking depends on the cache policy. No honest trigger was found (lane 89 review, round four); the difference is a latent policy dependence, not an observed failure.
- **Recommendation:** Either derive and compare in both policies (measure the cache-off cost; lane 89 measured about 4M instructions, 0.13%, on the Laputa catalog) or keep the checker's contract in both and prove derivation equals it where the store needs it; add a test that forces a difference.
- **Fix with:** none
- **Effort:** S

### XSH-386 · P4 · A unit is obtained for an import called only from unreachable code

- **Area:** Modules, prepared cache
- **Where:** `Units::calls` and `Units::linked` in `src/runtime/eval/lowered_run/units.rs`
- **Problem:** The calls an importer makes into an import are taken from all of the importer's checked calls, including calls in functions its reachable code never reaches, so a unit is built (and stored) for an import whose only calls are unreachable, although the importer's program then contains no call that uses it (lane 89 review, round four).
- **Recommendation:** Offer an import only when a call into it lies in a function the importer's reachability pass keeps; the pass that decides linking already computes the unreachable functions.
- **Fix with:** none
- **Effort:** S

### XSH-389 · P4 · list-argument-growth.xsh fails its wall-clock linearity check under host load

- **Area:** Tests
- **Where:** `tests/xsh/list-argument-growth.xsh::test_appending_to_a_record_list_binding_is_linear`
- **Problem:** The test asserts that 4x the iterations take less than 8x the time. In lane 89's warm sweep at load average about 35 it failed once (101 ms against a 57 ms bound); rerun five times on the same warm cache it passed every time.
- **Recommendation:** Compare a counted quantity (allocations, instructions or operations) instead of wall time, or take the minimum of several timed runs per size.
- **Fix with:** none
- **Effort:** S

### XSH-393 · P4 · The checker holds a literal for a union of two bounded types to the first member's range

- **Area:** checker
- **Where:** src/sema (bounded-literal check for a parameter whose type is a Union of validated Int types)
- **Problem:** With `type Small = Int range 1..=9`, `type Big = Int range 100..=200` and `describe(item: Union[Small, Big])`, `describe(150)` is rejected with 'outside the range of `Int range 1..=9`'; `describe(5)` prints `small 5`. The checker apparently compares the literal with only the first bounded member. Reproduction: the reviewer's `l99review/p6/two.xsh`.
- **Recommendation:** Accept a literal that lies in any bounded member's range and report all members' ranges when none holds it; add a native test with a literal in the second member's range and one outside both.
- **Fix with:** none
- **Effort:** S

### XSH-394 · P4 · lint.prefer-inferred-variant suggests a bare variant that does not resolve after `?` in a comparison

- **Area:** xsht lint
- **Where:** crates/xsht/src/lint.rs (prefer-inferred-variant)
- **Problem:** `assert test_workflows.test_part("all")? == test_workflows.All` draws prefer-inferred-variant, but the suggested `== All` fails to check with check.unresolved-name: the right side of `==` gets no expected type from the left side's `?` result. Found writing dev/tests/test-native-workflows.xsh::test_ci_test_part_names_select_one_half_and_reject_unknown_names, which now compares against `Ok(test_workflows.All)` instead.
- **Recommendation:** Fire the lint only where the checker actually supplies the expected type (or make `==` propagate the left operand type to a bare variant); add a lint test with the `?` comparison shape.
- **Fix with:** none
- **Effort:** S

```xsh
const boundary = rx"\bfoo"
const word = rx"^\w$"
const space = rx"^\s$"
print (json.encode([boundary.matches("éfoo"), word.matches("é"), space.matches("\u{a0}")])?)
```

### XSH-397 · P4 · `.require(T)` on a `Result` checks, then always fails at run time

- **Area:** checker
- **Where:** src/sema (method check for `require` on a `Result[Any, Error]` receiver)
- **Problem:** `m.get("a").require(Map[Any])` with `m: Map[Any]` passes `xsht check`, but `Map.get` returns a `Result`, so the call always fails with "schema check failed at $: expected Map, found Result". The intended form is `(m.get("a") ?? null).require(Map[Any])` or `m.get("a")?.require(Map[Any])`. Found porting `dev/check_workflows.py` to XSH, where every job read as missing its steps until the `Result` was unwrapped.
- **Recommendation:** Reject `require` on a receiver whose static type is `Result` with a help that suggests `?` or `?? fallback`; add a checker fixture with the `Map.get(...).require(T)` shape.
- **Fix with:** none
- **Effort:** S

### XSH-398 · P4 · `shlex` renders shell words but cannot split them

- **Area:** stdlib
- **Where:** src/modules (shlex)
- **Problem:** `shlex.join` and `shlex.quote` exist, but there is no `shlex.split`, and `process.argv_words` refuses shell operators and `$` (for example `a && b` or `echo "$X"`), so it cannot read a shell line that it does not run. `dev/check_workflows.xsh` keeps a local quote-aware splitter (`shell_words`) to read workflow `run:` lines, as Python's `shlex.split` did.
- **Recommendation:** Add `shlex.split(text) -> Result[List[Str], Error]` with POSIX quoting, no expansion, and operators kept inside words unless spaces separate them; replace `shell_words` with it.
- **Fix with:** none
- **Effort:** S

### XSH-400 · P4 · json.encode sorts record keys and has no option to keep field order or escape non-ASCII text

- **Area:** stdlib, JSON
- **Where:** `json.encode`, `json.write`, `json.write_lines` and `codec.encode("json", ...)`
- **Problem:** A port of a Python writer that must keep its bytes (`json.dump(rows, ensure_ascii=False, separators=(",", ":"))` in `core/tests/data/awk/regenerate.py`, `json.dumps(row)` in `core/tests/data/sed/regenerate.py`) cannot use these functions for records: they always sort record keys, and they have no ASCII-only mode. The P3 ports encode each field with `json.encode` and join the fields by hand (`encoded` in `core/tests/data/awk/regenerate.xsh`), and the sed port decodes UTF-8 by hand to write `\uXXXX` escapes (`ascii_json` in `core/tests/data/sed/regenerate.xsh`). Reproduction: with `type Row = {name: Str, args: List[Str], status: Int}`, `let row: Row = {name: "a", args: ["x"], status: 0}`, `let text = json.encode(row) ?? "err"` and `print $text`, the script prints `{"args":["x"],"name":"a","status":0}`; `codec.encode("json", row)` gives the same text.
- **Recommendation:** Add named options to `json.encode` (and the writers that call it): one that keeps record fields in declaration order, and one that escapes every non-ASCII scalar as `\uXXXX` with surrogate pairs, as Python's `ensure_ascii=True` does. Test both against Python's output for the same values. Then replace the hand-written encoders in the two P3 generators.
- **Fix with:** none
- **Effort:** S

### XSH-401 · P4 · Building a one-byte Bytes value costs 6 to 14 µs

- **Area:** runtime performance
- **Where:** `bytes.from_ints`, `bytes.from_text` and Bytes slicing in a loop
- **Problem:** With `xsh` 0.0.1 on Linux, a loop of 200,000 iterations that only does `total += 1` takes 0.15 s. The same loop takes 1.45 s when it adds `data[index..index + 1].len()`, 2.5 s with `bytes.from_text("A").len()`, and 3.1 s with `(bytes.from_ints([65]) ?? b"").len()`. A per-byte escaper in the sed generator port took 85 s for the transcript until it copied runs of plain bytes as one slice (37 s).
- **Recommendation:** Profile the three forms with `xsht profile` and remove the per-value cost (allocation, Result wrapping or list construction for `from_ints`). Add a benchmark row for a per-byte loop.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-402 · P4 · No byte-range or lease file locks: only whole-file `flock` through `fs.lock`

- **Area:** stdlib, Linux host boundary
- **Where:** `fs.lock` (src/modules/fs.rs, `rfs::flock`); no `fcntl` lock or lease operation exists
- **Problem:** `fs.lock(path, shared:, nonblocking:)` takes a whole-file `flock` on a descriptor that it opens itself. XSH has no POSIX record lock (`F_SETLK`/`F_SETLKW`), no open-file-description lock (`F_OFD_SETLK`/`F_OFD_SETLKW`) and no lease (`F_SETLEASE`), so it cannot lock a byte range or a range from an offset to EOF, and it cannot start a blocking wait whose kernel record another task observes before the lock is granted. The `lslocks` fixtures need all of these, so `core/tests/fixtures/util-linux/locks/keeper.py` (used by `test-lslocks.xsh`, `test-util-linux-support.xsh`, `test-util-linux-contexts.xsh` and `test-util-linux-race-boundaries.xsh`), `core/tests/data/lslocks-nondumpable.py` (which wraps it) and the `exited-acquirer.py` script that `test_lslocks_exited_flock_acquirer` writes stay Python after the Python-to-XSH slice P4. The keeper also creates its file exclusively with mode 0600 and holds the lock at descriptor 17, with a duplicate at 18; `unix.dup_fd` can place a descriptor, but `fs.lock` does not expose its own.
- **Recommendation:** Add a lock handle over a descriptor the script owns: `F_SETLK`/`F_SETLKW` and the OFD variants with a type, start and length, and `F_SETLEASE`, all released with their owning scope like `FsLock`. Give the blocking forms a cancellable wait that a script can start and observe, for example a handle that `unix.poll_fds` or a task can wait on. Then port `locks/keeper.py` and drop the Python wrappers around it.
- **Fix with:** none
- **Effort:** M

### XSH-403 · P4 · No prctl for the process name or the dumpable flag

- **Area:** stdlib, Linux host boundary
- **Where:** src/modules/linux (the capability and securebits functions use prctl; `PR_SET_NAME` and `PR_SET_DUMPABLE` are not exposed)
- **Problem:** A script cannot set its own `comm` (`PR_SET_NAME`) or make itself non-dumpable (`PR_SET_DUMPABLE` 0), which hides its `/proc/PID/fd` from other processes of the same user. `core/tests/data/lslocks-nondumpable.py` still makes its holder non-dumpable before `lslocks` reads it, and it wraps `core/tests/fixtures/util-linux/locks/keeper.py` (XSH-402). `lslocks-comm-keeper.xsh` and `lslocks-mount-keeper.xsh` now work around both calls: the first executes a link to the xsh binary named with the requested bytes, since the kernel takes `comm` from the executed file name (at most 15 bytes, no NUL or slash), and the second switches the effective UID to 65534 and back, which resets the dumpable flag to `fs.suid_dumpable`. Both workarounds are indirect, and a `comm` that holds a slash needs `prctl`.
- **Recommendation:** Add `process.set_name(name: Bytes)` (at most 15 bytes) and `process.set_dumpable(Bool)` on the calling process, with tests that read `/proc/self/comm` and `/proc/self/status`. Then replace the link and UID workarounds in the two keepers and port `lslocks-nondumpable.py` once XSH-402 lands.
- **Fix with:** none
- **Effort:** S

### XSH-404 · P4 · System V and POSIX IPC objects can be read but not created or used

- **Area:** stdlib, Linux host boundary
- **Where:** src/modules/linux/ipc.rs (`posix_semaphore_value`, `posix_message_queue_messages`, `system_v_semaphore_element` are read-only)
- **Problem:** XSH can read a POSIX semaphore's value, a POSIX queue's message count and a System V semaphore element, but cannot create, change or remove any IPC object: no `msgget`/`msgsnd`/`msgrcv`/`msgctl`, `shmget`/`shmat`/`shmdt`/`shmctl`, `semget`/`semop`/`semctl` (including `IPC_STAT`/`IPC_SET`/`IPC_RMID`), `mq_open`/`mq_send`/`mq_receive`/`mq_unlink`, `shm_open`/`shm_unlink` or `sem_open`/`sem_post`/`sem_unlink`. `ipcmk` exits after it creates an object, so it cannot keep the creator PID alive or seed activity. The `lsipc` fixtures therefore stay Python after the Python-to-XSH slice P4: `core/tests/fixtures/util-linux/ipc/keeper.py` (six object classes, ownership changes and snapshots), `core/tests/fixtures/util-linux/waiters/keeper.py` (System V semaphore waiters blocked in `semop`) and `core/tests/fixtures/util-linux/contexts/identity_ipc.py` (one shared-memory segment created by UID 10002). The keepers also switch only the effective UID and GID around each call (`seteuid`/`setegid`).
- **Recommendation:** Add owned IPC handles whose scope removes the object unless the script releases it, with create, send/receive, attach/detach, `semop` (including a blocking form a task can wait on) and `IPC_STAT`/`IPC_SET`. Check that `unix.set_resuid` and `unix.set_resgid` can change only the effective IDs and restore them. Then port the three keepers in the order identity_ipc, waiters, ipc.
- **Fix with:** none
- **Effort:** L

### XSH-406 · P4 · `linux.sendto` cannot send ancillary data such as SCM_RIGHTS

- **Area:** stdlib, sockets
- **Where:** `linux.sendto` (src/modules/linux/net_prims/sockets.rs); `linux.recvfrom` already returns `LinuxControlMessage` records; `net.udp_bind` is IP-only and cannot reach the syslog Unix socket
- **Problem:** A script can receive descriptors and credentials with `linux.recvfrom`, but it cannot send a control message, so it cannot pass descriptors over a Unix socket. `test-syslog-service.xsh` checks that `syslogd` closes descriptors that clients send with their datagrams. After the Python-to-XSH slice P4, `core/tests/support/syslog_sender.xsh` sends every other scenario, and `core/tests/support/syslog_sender.py` stays only for the `rights` scenario.
- **Recommendation:** Add a `control: List[LinuxControlMessage]` argument to `linux.sendto` (or a `linux.sendmsg`) for `SCM_RIGHTS` and `SCM_CREDENTIALS`, with the same limits as `recvfrom`. Then move the `rights` scenario into `syslog_sender.xsh` and delete the Python sender.
- **Fix with:** none
- **Effort:** S

### XSH-407 · P4 · The curl and wget TLS peer is still Python

- **Area:** tests
- **Where:** `core/tests/fixtures/http-tls/server.py`, started by `core/tests/support/http_tls.xsh`
- **Problem:** The curl and wget TLS tests need a local HTTPS peer, and theirs is a Python server that needs a Python whose `ssl` is backed by Rustls. XSH can serve it: `TcpConnection.tls_accept` takes the server side of a handshake on a connection from `net.listen`.
- **Recommendation:** Port `server.py` to XSH with `net.listen` and `tls_accept`, and drop the Rustls Python requirement that only this fixture needs.
- **Fix with:** none
- **Effort:** S

### XSH-420 · P4 · Files have no exclusive create

- **Area:** stdlib, filesystem
- **Where:** `Path.write`, `fs` module (no `O_CREAT | O_EXCL` form); found in `write_marker` in `dev/leases.xsh`
- **Problem:** A program cannot create a file only when no entry has its name. Python's `os.open(path, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW)` did this in one call for the util-linux cleanup marker. The XSH port writes a sibling from `fs.temp_sibling`, syncs it, publishes it with `fs.rename_noreplace` and syncs the directory, which costs a second name and a rename and leaves a temporary file behind if the process dies between the write and the rename.
- **Recommendation:** Add an exclusive mode to `Path.write` (for example `create: .New`) that fails with `EEXIST` when any entry, a dangling symlink included, has the name, and never follows a symlink. Test it against an existing file, a dangling symlink and a race between two writers; then use it in `write_marker`.
- **Fix with:** none
- **Effort:** S

### XSH-421 · P4 · Path kind tests fail on a missing path

- **Area:** stdlib, filesystem
- **Where:** `Path.is_dir`, `Path.is_file`, `Path.is_symlink` (contract: "A path that does not exist is an error"); `entry_kind` in `dev/leases.xsh`
- **Problem:** Python's `is_dir`, `is_file` and `is_symlink` answer `False` for a missing path, and ported code reads them that way. In XSH each one fails with `No such file or directory`, so a literal port such as `marker.exists()? or marker.is_symlink()?` fails on the common case where the marker is absent; the P5 port met this in its first differential run. `exists()` answers `false`, but it follows symlinks, so it cannot see a dangling one. Reproduction (XSH 0.0.1, `308d42e`): `p"/tmp/none".is_symlink()` returns `Err("/tmp/none: No such file or directory (os error 2)")`.
- **Recommendation:** Add one query that reports absence as a value, for example `Path.kind(follow: Bool = false) -> Result[Str?, Error]` that returns null for `ENOENT` and `ENOTDIR`, and point the porting guide at it. Keep the existing predicates strict. Then replace `leases.entry_kind`.
- **Fix with:** none
- **Effort:** S

### XSH-422 · P4 · A held FsLock cannot read or write the file it locks

- **Area:** stdlib, filesystem
- **Where:** `fs.lock` and `FsLock` (only `path` and `shared` are readable); `mark_cleanup_unresolved` in `dev/leases.xsh`
- **Problem:** The util-linux lease writes its cleanup fence into the lease file it holds. Python wrote through the locked descriptor (`os.pwrite`, `os.ftruncate`, `os.fsync`), so the text always reached the locked inode. XSH can only write by path, which opens the name again; if the name were replaced after the lock was taken, the fence would go to the new file while the old inode stays locked. The port checks the device and inode after it locks, but cannot close the window before the write.
- **Recommendation:** Give `FsLock` positional write, truncate and sync methods that act on its descriptor, or let `bytes.write_at` and `Path.truncate` take a held `FsLock`. Then make `mark_cleanup_unresolved` write through the lock.
- **Fix with:** none
- **Effort:** S

### XSH-436 · P4 · `json.declared_keys` cannot reach an object inside a list

- **Area:** Stdlib, JSON
- **Where:** `json.declared_keys(text, path:)`
- **Problem:** The path holds only object keys, so the declared order of `capabilities[i].input` in a code mode `task.json` is unreachable. Python reads it from insertion order. The judge port (`bench/codemode/harness_xsh/bindings.xsh`) reads the order from `yaml.compose`, since JSON is YAML.
- **Recommendation:** Accept Int list indexes in the path (`path: ["capabilities", 0, "input"]`) and add a native test.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-439 · P4 · Two module-shadow edges after the binding relaxation

- **Area:** Checker
- **Where:** `reads_standard_module` in `src/sema/check/scopecheck.rs`; `check.module-command-syntax` in `src/sema/check/command.rs`
- **Problem:** After bindings may take a standard module's name, two edges remain. `let csv = o; print f"{csv?.decode ?? 0}"` is accepted, because a null-safe field read is not counted as a module read. It runs correctly from the binding but goes unreported. `run json.encode foo` with `json` bound may still report `check.module-command-syntax`, which matches on spelling (read from the code, not run). Found by the soundness review of `feat/module-shadow` (2026-12-13).
- **Recommendation:** Count `name?.member` as a read in `reads_standard_module`, and make the command-syntax check skip a name that resolves to a binding. Add both cases to `tests/xsh/checker-modules.xsh`, together with the `time`, `system`, `group` and `linux` bindings that left the old rejection list.
- **Fix with:** root-cause
- **Effort:** S

### XSH-463 · P4 · `Bytes` has no `hex` or `repeat`, and `Str` has no `repeat`

- **Area:** stdlib bytes and strings
- **Where:** `Bytes` and `Str` methods
- **Problem:** `data.sha256().hex()` exists, but a plain `Bytes` value has no `hex()`, so `dev/performance/compression/reference.xsh` keeps a private `hex` helper for gzip CRC fields. Test fixtures that need `b"data" * 100` build the text in a loop (`repeated` in `dev/tests/test-compression-bun.xsh`), because neither `Bytes` nor `Str` has `repeat`.
- **Recommendation:** Add `Bytes.hex()`, `Bytes.repeat(count)` and `Str.repeat(count)`, with native tests.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-464 · P4 · A module cannot find files beside itself

- **Area:** stdlib process, modules
- **Where:** `process.script_path()` (the entry script, not the calling module)
- **Problem:** `dev/performance/compression/corpus.xsh` needs a manifest that used to sit beside it as `corpus.json`. `process.script_path()` names the entry script, which differs for a test or another harness importing the module, so the manifest moved into the module as the `PINNED` constant.
- **Recommendation:** Add a way to name the current module's own file (for example `module.path()`), so a module can read data files beside it; add a native test importing it from another directory.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-468 · P4 · Replace the ctypes kmod helpers once XSH can reach libcrypto and libkmod

- **Area:** dev tooling · Python port
- **Where:** support/kmod/generate-oid-table.py, support/kmod/install-signature-metadata.py, tests/kmod/signature-metadata.py
- **Problem:** The kmod helpers call libcrypto and libkmod through ctypes, XSH has no FFI, and the Docker stage that runs them ships no xsh. install-signature-metadata.py only patches files and could become a patch, but the stage keeps python3 for the other two anyway.
- **Recommendation:** Once the stage ships xsh and XSH has a way to reach these libraries (FFI or a native module), port all three and drop python3 from that stage. Until then they stay Python. Acceptance: the stage builds with no python3.
- **Fix with:** none
- **Effort:** M

### XSH-471 · P4 · Missing Str and Bytes helpers made the Python ports carry workarounds: lossy decode, trim_end, ord, float precision

- **Area:** stdlib · text
- **Where:** Str, Bytes and f-string format specs
- **Problem:** The dev/performance ports hit four gaps. `Bytes` has no lossy UTF-8 decode (`b"a\xffb".decode_lossy()` is unknown), `Str` has no `trim_end`, there is no `ord` (code point of a character), and `f"{x:.4f}"` is rejected (`expected :>N, :<N, or :0N`), so floats are formatted with `.format(precision: 4)`. Each is a small private helper in corpus/pycompat.xsh, corpus/inventory_support.xsh or core_bench.xsh.
- **Recommendation:** Add the four to the stdlib or document the canonical spelling in `xsht api`. Acceptance: each has an api entry and a test, and the private helpers go.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-473 · P4 · Container quarantine prepare and resolve is copied into four dev/performance modules

- **Area:** dev tooling · leases
- **Where:** dev/performance/tokei_case.xsh, laputa_plan.xsh, frontend_run.xsh, focused_case.xsh; dev/leases.xsh
- **Problem:** Each module carries its own private copy of the lease quarantine prepare and resolve steps around an owned container (cleanup marker, unresolved state, resolution after verified cleanup). `focused_case.xsh` passes its callback state through the environment variable `XSH_FOCUSED_QUARANTINE` because XSH has no anonymous procs.
- **Recommendation:** Hoist the two steps into `dev/leases.xsh` as exports with the lease file as argument, and make the four modules call them. Acceptance: one definition, the existing native tests of the four still pass.
- **Fix with:** single-source-of-truth
- **Effort:** S

### XSH-474 · P4 · dev/performance keeps two Python oracles by design: core_reference.py and oracle_mutants/service_oracle.py

- **Area:** dev tooling · performance harnesses
- **Where:** dev/performance/core_reference.py, dev/performance/oracle_mutants/service_oracle.py
- **Problem:** The port of dev/performance to XSH leaves two Python files on purpose. `core_reference.py` holds the standard-library Python rows that `core_bench --comparators` measures XSH against, so Python is the subject of the measurement. `oracle_mutants/service_oracle.py` is a verbatim excerpt of Laputa's Python service oracle (`bench/scenario.py`) that `matrix.xsh` compares byte for byte with its source and that the native matrix test mutates; its format is Python. Neither is glue called from XSH logic: `core_bench.xsh` also runs `python3 -I` once for the comparator's version string.
- **Recommendation:** Keep both. Revisit when Laputa's service oracle moves to XSH (the excerpt then follows it) and when the comparator set no longer includes Python.
- **Fix with:** dead-code-archaeology
- **Effort:** S

### XSH-475 · P4 · A module with `Any == false` on an optional Map value fails `check` with compact.indexed-build

- **Area:** compiler · indexed IR
- **Where:** `let verdict: Any = record.get("passed") ?? null` followed by `if verdict == false {...} else if verdict == null {...}`
- **Problem:** `xsht check` and `xsh` reject a program that is valid by the language: `err[compact.indexed-build]: indexed IR could not encode `full_ir_verification`: scalar condition source is not truth-convertible`. Minimal repro: `let record: Map[Any] = {passed: false, other: 1}`, `var failed: List[Str] = []`, `let verdict: Any = record.get("passed") ?? null`, `if verdict == false { failed += ["a"] } else if verdict == null { failed += ["b"] }`. Found while porting bench/stdlib-port/run.py (dev/performance/stdlib_run.xsh), which computes a typed `Bool?` instead.
- **Recommendation:** Encode a comparison of an `Any` with a Bool literal as a Bool condition, or reject it with a located check error. Add the repro to the compiler tests.
- **Fix with:** root-cause
- **Effort:** M

### XSH-476 · P4 · The dev/performance harnesses still report no child CPU time

- **Area:** stdlib · process
- **Where:** dev/performance/consolidation_harness.xsh (`cpu_ns`, `max_rss_bytes`, `resource_scope`); `Status.usage` from `5d9d9b32c`
- **Problem:** `Status.usage()` now returns `user_ns`, `system_ns` and `max_rss_bytes` for `run.status` and `wait handle` (`5d9d9b32c`, #229; `tests/xsh/stdlib/process_usage.xsh`), so a spawned handle's wait exposes rusage. The XSH ports (`dev/performance/consolidation_harness.xsh`, `stdlib_run.xsh`) still report `cpu_ns` as null, and the consolidation harness takes `max_rss_bytes` from `/usr/bin/time` instead of `Status.usage()`.
- **Recommendation:** Adopt `Status.usage()` in the consolidation and stdlib-port harnesses so `cpu_ns` and `max_rss_bytes` come from the child's wait; keep the native process-usage test as the guard.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-477 · P4 · Path.resolve fails for a path that does not exist, so a missing destination needs a helper

- **Area:** stdlib · path
- **Where:** `Path.resolve`
- **Problem:** `Path("/tmp/no-such/a/b").resolve()` returns `Err(No such file or directory (os error 2))`; Python's `Path.resolve()` (non-strict) resolves the existing prefix and appends the rest. bench/consolidation/prepare.py relied on that for a destination it creates later. dev/performance/consolidation_prepare.xsh carries a private helper that resolves the longest existing ancestor.
- **Recommendation:** Add `resolve_lenient` (or a `strict` flag defaulting to the current behavior) that resolves the existing prefix and appends the remaining components. Acceptance: an api entry, a test with symlinked and missing components, and the helper goes.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-478 · P4 · A command's `env:` only overlays the inherited environment, so a clean-environment child needs `env -i`

- **Area:** stdlib · process
- **Where:** `command_argv` `env:` option
- **Problem:** bench/consolidation/run.py launched the container runner with an exact environment. `env:` on `command_argv` adds to the parent's environment, so dev/performance/consolidation_harness.xsh runs `/usr/bin/env -i VAR=... xsh ...` to get a clean one. The clean environment is part of what the benchmark measures.
- **Recommendation:** Add an option that replaces the environment (for example `env_clear: true`). Acceptance: a native test shows that an unlisted parent variable is absent in the child, and the `env -i` wrapper goes.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-489 · P4 · Compression cannot read zlib-wrapped or raw DEFLATE streams

- **Area:** stdlib compression
- **Where:** `xsht api --details full api:compression.transform enum:archive.Compression`, `tests/xsh/stdlib/compression.xsh`
- **Problem:** Neither format list includes the data produced by Node's deflateSync or deflateRawSync. A gzip stream uses different framing, so substituting gzip breaks consumers.
- **Recommendation:** Support explicit zlib and raw DEFLATE formats in compression.transform. Check both directions with fixed vectors and reject mismatched framing.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-490 · P4 · A script cannot set the creation mask for a child

- **Area:** Process, filesystem
- **Where:** `xsht api --details full api:fs.umask api:process.command_argv`, `tests/xsh/stdlib/fs_prims.xsh`
- **Problem:** fs.umask() reads the mask. A Node launcher that calls process.umask(0o077) before creating a child cannot express that policy on the launch. Setting modes on the launcher's own files misses files the child creates.
- **Recommendation:** Evaluate a per-child mask on command launch. Test a child creating a file under a restrictive mask and verify that the parent mask stays unchanged.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-491 · P4 · A TCP listener leaves HTTP fixture scripts to parse requests by hand

- **Area:** stdlib net
- **Where:** `xsht api module:net`, `tests/xsh/stdlib/net_sockets.xsh`
- **Problem:** net.listen accepts TCP connections and net.request is a client. Porting a node:http createServer fixture needs request framing and response writing even for a loopback test.
- **Recommendation:** Identify the minimal HTTP fixture operations shared by existing loopback tests and expose a bounded helper. Test fragmented requests and oversized headers with a local client.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-492 · P4 · The change gate has no verification owner for README.md

- **Area:** Development tooling
- **Where:** `dev/gates.xsh` areas_for, `dev/tests/test-gates.xsh`
- **Problem:** At b8667321d, running `cargo dev gate README.md --plan` selects zero cases and exits 2 with `unknown verification owner: README.md`. A guide change that links from the README leaves the selection incomplete.
- **Recommendation:** Map the root README to Docs so the prose guard checks it. Test both README.md alone and alongside a docs path, keeping genuinely unknown paths unresolved.
- **Fix with:** none
- **Effort:** S

### XSH-493 · P4 · The formal corpus gate rejects its own two test filters

- **Area:** Development tooling
- **Where:** `dev/gates.xsh` test-formal-corpora, harness_selects and cargo discovery
- **Problem:** At b8667321d, `cargo dev gate --case test-formal-corpora` exits 2 with `incomplete: test-formal-corpora raw_status=0`. The gate supplies production_matches_lean_ and lean_corpus:: together. harness_selects rejects a second positional filter, so the gate stops after discovery.
- **Recommendation:** Split the selection into two single-filter cases or validate both filters with the same semantics as libtest. Test both groups and rejection of an unrelated case. Verify the gate executes its selected tests.
- **Fix with:** none
- **Effort:** S

### XSH-495 · P4 · XSH has no locale-aware string collation

- **Area:** stdlib · strings
- **Where:** string comparison and sort; TypeScript porting guide's `localeCompare` row
- **Problem:** XSH compares strings by code point only. `["ä", "z"]` sorts as `["z", "ä"]`, while Node's `localeCompare` and `Intl.Collator` sort it as `["ä", "z"]` and follow the locale: under `LC_ALL=da_DK.UTF-8`, Node orders `"aa"` after `"z"`. Scripts that sort human-facing text with `localeCompare` cannot be ported with identical output. The usr skills port (usr #196, 2026-12-15) worked around this by restricting IDs to `^[a-z0-9][a-z0-9-]*$`, where code-point and locale order agree.
- **Recommendation:** Decide whether XSH needs collation at all. Most fleet ports sort machine identifiers, where code-point order is the better contract. If it does, add an explicit collator (a locale argument and no dependence on ambient `LC_*`) backed by a vetted Unicode collation implementation, with tests for accents, the Danish `aa` rule and stability. Until then, the guide tells porters to pin code-point order and restrict the input alphabet.
- **Fix with:** architect
- **Effort:** M
