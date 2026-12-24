Prefix: XSH
Next: 624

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
- **Where:** `formal/scripts/fresh.xsh:5-7` (`WALL_LIMIT_MS`, `PARANOID_WALL_LIMIT_MS = 1620000`), run log from the EFF-LATTICE integration on 2026-11-21
- **Problem:** After a clean build (298 jobs), the bundled lean4lean paranoid check of all 35,093 project declarations ran past its 1,620-second cap on one 4-CPU Lean slot and was terminated. Several decode certificates take 1-4.5 s each in lean4lean (`actual_scoped_facts_are_checked` 4.0 s, `scoped_fixture_accepted` 4.6 s). The plan requires every production proof root to pass a separate fresh kernel recheck, and G10 runs it over the whole root import, so the fixed gate cannot pass as the project grows. An exceeded cap is inconclusive evidence, not a pass.
- **Recommendation:** Recheck each closed root's import closure (`leanchecker --fresh <module>`) as the per-closure gate. Size the whole-project paranoid run from a measured baseline: give it its own budget within the plan's 45-minute clean-room cap, or run the paranoid kernel with more threads in a dedicated slot. Record the measured time per run, and treat certificate-heavy modules as the first optimization target.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-188 · P2 · Reprofile remaining dynamic imported-unit preparation

- **Area:** Runtime modules, performance
- **Where:** `prepare_dynamic_module` in `src/runtime/eval/lowered_run.rs`
- **Problem:** Historical measurements below predate eligible unit linking. Distinct `module.load` preparations reused unchanged imports' parsed and checked forms but still lowered each import's top level and functions for every importing program. O4 measurement gate (2026-11-24, busy host): Verification build at `fadb38504`, temporary `Instant` instrumentation, one successful run per workload. `load3 with 10`: imported function lowering 0.021240 s of 0.092873 s total lower (22.9%); function index 0.000753 s, encoding 0.006767 s, top level 0.000340 s, driver encoding 0.000541 s, finish 0.054995 s. `load2 20 distinct`: imports 0.031572 s of 0.164049 s (19.2%); root functions 0.003128 s, index 0.001353 s, encoding 0.012529 s, top level 0.001371 s, driver encoding 0.001687 s, finish 0.096638 s. Other preparation, including selection, is in the unclassified remainder. M1 fetch completed with 104 of 104 dynamic loads having empty scheme-callable tables; its import lowering was 0.101004 s of 0.539133 s. Both probes miss the required 35% import-lowering gate, so O4 body caching was not implemented. Finish dominates these measurements; investigate its verifier and decoding work before revisiting the design. Measurements: docs/measurements/XSH-188.md. O4 scheme attribution (2026-11-24): At `f4357dc0`, a host verification build with temporary counters loaded `load3 with 10` successfully in five processes. Each of the 50 dynamic loads had 69 ground functions, **zero schemes, zero scheme instantiations, zero generic body facts and zero scheme callable relationships**. The earlier 56.693 µs per function is the enclosing `verify_schemes::verify` phase, not a cost per inferred scheme. The `pm/make.xsh` functions use concrete parameter types. Per load, the instrumented phase counted 43,244 charged work units, 726 charged type-clone traversals, 9,255 explicit `Arc::clone` calls in producer verification, four instrumented type-match calls, zero instrumented module signature-index lookups, and 6,028 decoder owner-range comparisons. These counts do not cover every type comparison, clone or signature lookup. In a further process, the first `ProducerProof::finish` obligation drain took 3.50–4.37 ms of 3.81–4.71 ms in `producers::verify` per load. Timings include instrumentation and host noise. The probe has no schemes to reverify; a per-scheme cost is undefined. Real-workload attribution (2026-11-24, master `9dab2ab3c` verification build): `xsht profile` of Laputa's offline `pm repo plan --all` charges 1.78 s of a 3.04 s critical path to `load_recipe_module`; its 104 `module.load` preparations spent 646 ms checking, 820 ms lowering and verifying and 86 ms parsing. Twenty one-constant probe modules that import `pm.make`, `pm.target`, `pm.types` and `pm.util` cost 6.6 ms checking and 21.3 ms lowering each, against 0.1 ms and 0.02 ms for the same modules without imports, so nearly all of a small recipe's preparation is its imports. A frame-pointer profile of eighty such loads puts 73% in `FullBuilder::build_compact`: 41% in verification (25% in `ProducerProof::finish`) and 29% in function lowering; checking is 22%. Reusing verified imports therefore needs to cover verification, not only import lowering. Progress (2026-11-24): `64f8d4040` lowers and verifies only the import functions a loaded module can reach (name words in reachable code, `alias.name` references, whole modules whose namespace escapes as a value), and keeps earlier entries out of the dynamic load workspace: Laputa world plan -20.4% instructions, 80-load probe -70.6%, identical plan. Linking imports to cached prepared programs is blocked by the verifier: `ExternalCall` accepts only stdlib-registry effects, and each import's callables must be functions of the same program.
- **Recommendation:** Current units share eligible stateless import code once per workspace/process even with persistent cache off; the old blanket repeated-closure diagnosis is historical. Exact current Laputa catalog on fefd5975 loaded 99 recipes, default/forced identical; six repeated requests yielded three preparations with cache off. Historic 126 eligible edges link. Stateful, generic, escaping callable, stream/resource and contract-incompatible closures deliberately fall back. Reprofile actual remaining fallback costs and avoid altering cache identity or proof/admission assumptions without separately qualified work.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-191 · P2 · Scalar pure helpers remain slower than inline expressions

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; `dev/performance/abstraction/inline-{a,b}.xsh`
- **Problem:** The 1.25x helper/inline process-CPU target on `inline-a/b` is not yet qualified. The existing slot-only scalar plan admits the exact `inline-b` fixture (`scalar_calls.rs`, named ordinary-source test), executes its 200,000 helper calls without helper allocations, and precedes general frame fallback. A 32-block ABBA/BAAB comparison of sealed Linux x86_64 musl `2c2d92ae` gave paired CPU median 1.111x (range 0.854–1.639, about 17% steal); diagnostic only. #982 reduced the representative scalar/empty-loop instruction counts from 1,313/949 to 1,301/929 in matched optimized x86_64 builds, but this separate workload is not `inline-a/b` timing. Existing typed `LetInt`/`LetBool` temporary lowering already covers larger eligible returns. Boxed/non-scalar calls and record construction are XSH-558.
- **Recommendation:** Re-run unchanged `inline-a/b` on a quiet native Linux host with the same checksum-verified optimized artifact, cache off, alternating ABBA/BAAB process-CPU pairs and A/A noise control; require exact `40000000000` plus newline, empty stderr, status zero, confirmation of the ordinary scalar route in a separate profile, and stable paired CPU ratio at most 1.25x before retirement. If the target is repeatably missed, attribute residual costs on the existing route before changing representation. Preserve call, cleanup and traceback behavior. Do not revive the parked typed-expression redesign on current evidence.
- **Fix with:** make-it-fast, lifecycle-concurrency
- **Effort:** M

### XSH-233 · P2 · Dynamic module loads prepare functions the caller never calls

- **Area:** Runtime modules, language contract
- **Where:** `module.load`, `prepare_dynamic_module` in `src/runtime/eval/lowered_run.rs`; docs/SPEC.md module loading
- **Problem:** Recipe preparation is 58% of the Laputa catalog's instructions and about 42% of the world plan's. Laputa loads many recipe modules to read their metadata without calling most of their functions, but each load lowers and verifies every reachable function. `perf/neon-s4a-lazy-module` (`6d6975aa5`) lowered functions on first use: catalog -18.6%, world plan -12.5% instructions. It also moved build failures of deferred functions from a catchable `module.load` error to an uncatchable first-call failure. Exact detection at load time costs the whole win.
- **Recommendation:** Keep the current error contract (owner, 2026-12-05): every build failure of a loaded module stays a catchable `module.load` error, reported at load time. Operational tools such as usr sync depend on precise failure handling and recovery. The lazy-module branch is rejected as designed, and no deferred or data-only preparation mode that moves failure timing is authorized. Reduce repeated preparation through the prepared-program cache, extended to `module.load` preparations, and exact reuse of checked, lowered and verified imports instead. Deferred lowering is acceptable only if a cheap load-time check reports exactly the same failures with the same text.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-273 · P2 · Scalar and inline routes differ from frames in tracebacks, method observation and block scope

- **Area:** Runtime, evaluator, observation
- **Where:** `src/runtime/eval/indexed/full/scalar_calls.rs` (nested-call markers, `statement_spans`, `StrTrim`); `single_value_block_tail` in `src/runtime/eval/lowered_run/indexed_run/operands.rs` and the value-block shortcut in `explicit_run.rs`
- **Problem:** From the review of the effect replay fix (`0508484b3`; `.work/evidence/review-lane64-astra.md`), each read against the code, none yet run except where noted. A failure inside a scalar callee inlined into its caller loses the callee's traceback frame. `StrTrim` on the scalar route emits no method trace events and no profiler site. A single-expression value block whose tail acquires a resource and discards the handle (`{ (fs.lock(path, nonblocking: true) is Ok(_)) }`) runs without its block scope, so the resource lives until the enclosing procedure exits; forced frames release it at the block. A method receiver taken out of a local slot is not put back when dispatch fails after the take. A direct scalar call checks room for one call frame, so at the call depth limit a helper that inlines or forwards to another (`outer` calling `leaf` at depth 99,999, `.work/evidence/scalar-route/call-depth-boundary.xsh`) returns its value where forced frames report `stack-overflow`; run and confirmed. The review of the memoized preflight (`.work/evidence/review-lane64b-gemini.md`) lists the tests these routes still lack: a module loaded under the other argument kind with an inline `trim` child after an effectful sibling, typed integer stages at `i64` overflow and with `Bool` or `Status` items, and a profiled `trim` helper. Unproven: the decoder marks an `ExprResultFallback` with a wrapper site in place when both operands are, so an image whose right operand is not the scheduled value block the compiler always emits would evaluate `Result[T]? ?? fallback` without its wrapper mode (`.work/evidence/review-lane58c-gemini.md`, finding 2); three attempts to build such a program were each refused by the verifier (generic declaration disagreement, a child referenced twice, an instruction not owned by the body), so it may be unreachable. The coverage item (hits recorded ahead of execution on the prepared scalar route) was fixed by lane 79 in `8041e2f60` (`scalar_plan_coverage_stops_at_the_failing_statement`, `crates/xsht/tests/fixtures/coverage/routes.xsh`).
- **Recommendation:** Reproduce each with a default-against-forced-frames test first. Then: keep nested-call markers for error unwinding, record coverage as statements run, route observed runs to dispatch that emits the events, keep the block scope whenever the tail can acquire a scoped resource, and restore a taken receiver on dispatch failure.
- **Fix with:** root-cause
- **Effort:** M

### XSH-381 · P2 · Hold inferred pipeline inputs and inferred .collect() receivers to the stream pull rule

- **Area:** sema
- **Where:** src/sema/check/stream.rs check_pipeline_input_type (IterationPolicy::PipelineTransport); src/sema/check/method.rs Stream collect dispatch; src/sema/schemes.rs IterationPolicy; compact FullIterationPolicy and its verifier
- **Problem:** An inferred (generic) pipeline input keeps PipelineTransport, which imposes no error bound, and .collect() on an inferred receiver and a flat-map callback whose inferred result becomes a Stream are not checked. A generic Result[T, Narrow] function that drains a fallible stream can still return an Err that is not Narrow. Using the context policy refuses tests/fixtures/runtime/generic-pipeline-{shapes,table,aggregates}.xsh, which rely on transport for Result sources and infallible streams. Review reproduction (2026-12-12): `proc g(xs) -> Result[Int, Narrow] { Ok(xs |> count()) }` called as `g(numbers())` with a fallible `numbers()` passes the checker and the run fails with `match did not match any arm` when the caller matches `Err(Narrow.Bad)`; `zip(xs)` with an inferred `xs` is the same. The nearest existing policy, PipelinePropagates(E), would also force a Result source's own error to fit E and refuse `g(r)` for `r: Result[List[Int], Error]`; the policy is generalized into scheme contracts, encoded as a u8 in the indexed program, and re-derived by the verifier (iteration_contract in verify_schemes.rs, PipelineTransport refusals in verify_schemes/body.rs), so the change spans checker constraints, contract comparison, rendering, encoding and verifier. The bound sits on the stream type, which does not say whether its producer can fail, so an inferred input would lose the cannot-fail exemption (the for-loop path already refuses `g(steady())`).
- **Recommendation:** Add an iteration policy that holds a pull only where the boundary returns it as a value (matching check_stream_pull_failure), carry it through FullIterationPolicy and the verifier, and apply it to inferred pipeline inputs and inferred collect receivers.
- **Fix with:** none
- **Effort:** M

### XSH-461 · P2 · A redirect to an idle FIFO cannot be interrupted on macOS or in `xshi`

- **Area:** Runtime, process launch and signals
- **Where:** `open_redirection` in `src/runtime/process.rs` (the `not(target_os = "linux")` one); `InteractiveNoCancellation` in `crates/xshi/src/interactive/app.rs`
- **Problem:** The parent opens redirect targets before it starts the child. On Linux every launch (`run`, captures, streams, pipelines, `spawn`, `process.run`, `process.spawn`, `time.measure`, `unix.exec`) now waits for the other end of a FIFO in a way that a `within` deadline, a signal, `cancel` or a failed sibling ends. Two cases remain, both known from the source and not reproduced. On macOS the open is still a plain blocking one, so `run cat < $fifo` with no writer stays until it is killed. In `xshi`, on every platform, the launch policy never cancels and `xshi` records `SIGINT` itself, so Ctrl-C does not end the wait.
- **Recommendation:** On macOS, wait for a reader with the same `O_NONBLOCK` retry, which is portable. The wait for a writer needs its own probe, because `tee` is Linux only; it must not consume input and must tell a writer that came and left from none yet. Remove the platform skip from the `test_fifo_redirect_*` tests in `tests/xsh/stdlib/process.xsh` and qualify natively. In `xshi`, implement `launch_canceled` from its own signal record. Preserve blocking, append and cancellation semantics.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

### XSH-483 · P2 · Prepared-cache hits re-derive semantic proofs that are deterministic in the image bytes

- **Area:** Prepared cache, IR verifier, performance
- **Where:** `src/runtime/eval/indexed/full/program_image.rs` (`decode_verified_image`, `decode_verified_module_image`), `src/runtime/eval/lowered_run.rs` (`module.load`), `src/runtime/eval/lowered_run/units.rs` (unit images), `FullVerifier` in `src/runtime/eval/indexed/full.rs`
- **Problem:** Stages 0-2 landed in `cd3102f` (PR #263): entry images now run a structural verifier on every hit and trust a persisted, bounds-checked semantic proof. Module and unit images still run the full verifier on every hit, where a warm hit spends 60-80% of its load CPU above an empty script re-running the semantic proofs ([RFC](docs/rfc/XSH-483-proof-carrying-prepared-images.md)).
- **Recommendation:** Stage 3: the same promote-on-first-hit proof for `module.load` and unit images, with module and unit oracle sweeps cold and warm, after settling the RFC's open question 6 (`derived_ground_contract` binding). Stage 4: allocation work in `VerificationTables`, `MaterializedTypes` and `verify_schemes`, which helps cold preparation and first hits. Stage 5: decode cost (lazy or zero-copy sections), in its own RFC if needed. Qualify on native macOS arm64.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-513 · P2 · macOS inherited-descriptor identity check races with closes outside `unix.close_fd`

- **Area:** Runtime processes, macOS
- **Where:** `src/inherited_descriptors.rs` (`Registry`, `Snapshot`, `forget_and_close`), `src/modules/unix/tty.rs` (`close_fd`), descriptor-owning stdlib handles
- **Problem:** Registry entries now record the descriptor's fstat identity (device, inode, file type, generation) at mark and capture time, and spawn forgets entries whose number is closed, CLOEXEC, or has a different identity before adding `addinherit_np`; `unix.close_fd` and spawn hold the registry lock across remove/close and validation/`posix_spawn`. A close or replacement performed by a path that does not take the registry lock (for example an owning `File` or stream value dropped on another thread) can still close and reuse a registered number between snapshot validation and `posix_spawn`, and a non-CLOEXEC descriptor with the same fstat identity (such as a reopened file) passes the check. Without intercepting every descriptor close, that window remains.
- **Recommendation:** Coordinate owner closes with the registry: descriptor-owning stdlib values whose number is registered must close under the registry lock, and the identity check stays. Do not keep a registry-owned duplicate. Branch `fix/xsh-513-inherit-ownership` at `3d97a5341` tried that and was parked after review: a dropped pipe writer stays open until the next spawn, so a reader never sees EOF; registration can pin one description and dup2 another; and the private duplicate numbers are reachable through `unix.duplicate_fd`, explicit redirection and route-witness markers. Its regression test (`owner_drop_after_validation_cannot_redirect_inheritance`, which fails on master) is reusable. Retry when owner closes can be routed through the registry.
- **Fix with:** lifecycle-concurrency
- **Effort:** M

### XSH-558 · P2 · Calls whose bodies need the scheduler and record constructions cost 5 to 15 times a scalar call

- **Area:** Runtime · calls
- **Where:** the frame machine in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (`push_call_in_owner`, `close_call`, result delivery; `run_leaf` for bodies that need no scheduler); `FullProgram::leaf_row` in `src/runtime/eval/indexed/full.rs`; prepared call sites in `src/runtime/eval/indexed/full/static_calls.rs`; regression check `calls_and_record_constructions_allocate_only_their_values` in `tests/runtime/collections.rs`
- **Problem:** A function whose whole body runs in place on statement rows (`let`, assignment, `if`, `match` and `return` over in-place operands, no call or loop) now runs in one step with a frame that never reaches the scheduler. Guest instructions per iteration (callgrind, profiling profile, x86_64, N=20000 minus N=0) before and after: scalar 1,279 to 1,309; `pure f(m: Map[Any])` 7,634 to 4,973; `proc f(n) -> Result[Int]` with `?` 12,632 to 6,758; the same proc through a local binding 15,271 to 12,164, by name with the result kept 16,909 to 9,326, through a record field 22,227 to 19,860 (measured at #1197). A leaf call inside a larger expression (`total += f(x)?.len()`, `f(x) + 1`, `f(x).field`) now runs in place too when it is the expression's only call: `greet(call)?.len()` 14,462 to 9,311. A record constructor is now one in-place value, and its check answers a record that holds its type's own fields without searching them: five fields with two defaults 13,376 to 7,617, five fields 8,606 to 8,196, a three-field record 6,462 to 6,238. A `let` or `return` of a tree of operands now keeps its body a leaf, so a guard that returns `Err(error.failure(...))` costs 7,565 where it cost 11,325, `if` and `else` that give `Err` and `Ok` 7,627 (11,387), and a body that returns `bytes.unpack_le(d, 1, i)?` in `Ok` 9,702 (17,996). The target of three scalar calls (3,850) is unmet by all of them. A callee that calls or loops still pays the full frame, and a call through a value is resolved, checked and delivered on frames before its body runs.
- **Recommendation:** Let a body that contains calls start as a leaf and give it a scheduler record only at the first row that needs one. Resolve a call through a local or a record field on the row path as a static call is. For records, what remains is the per-field check and storage steps. Do not add argument types to the scalar plan. Native recursion is ruled out by the native stack depth.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-604 · P2 · `try { f() }` around a failing call that returns a Result is never `Err`

- **Area:** Checker, language
- **Where:** `try` block typing in `src/sema/check`, and the discarded-nested-Result check from #1029
- **Problem:** When `f` returns a Result, `try { f() }` has type `Result[Result[T]]`. Its outer value is `Ok` even when `f` failed, so the natural test for failure is silently false. With `proc failing() [error] -> Result[Int] { fail "no" }`, `let outcome = try { failing() }` makes `outcome is Err(_)` false, while `let outcome = failing()` makes it true. The checker accepts both, and #1029 does not cover this form.
- **Recommendation:** Do not reject every unpropagated Result at the end of a `try`. A prototype did, and it forbids nesting that SPEC 8.8, `formal/scripts/AuthoredTailCases.lean` and `tests/xsh/par-map-settle.xsh:103` keep on purpose; most other hits were a harmless `let _ = try { f() }`. Report the test instead: `is Err`, `if let Err` or a `match` on a `Result[Result[T]]` that came from `try`, when no arm looks at the inner Result. Offer `try { failing()? }` or `failing()`. Cover it in `tests/xsh/mistakes.xsh`.
- **Fix with:** none
- **Effort:** S

Known lost errors (read, not run): `core/cp.xsh:744` (attributes of parent directories), Stuff `xsh/repomod/clean.xsh:51` (removal), usr `tools/api-launchers/api_job.xsh:376` (writing the key), Laputa `installer/setup-laputa.xsh:361` (flushing the disk) and `system/backup.xsh:571` (final sync). Each tests only the outer Result. Fix them first, with `?` on the last call and a test that makes it fail.

### XSH-620 · P2 · `xsht check` panics on an unannotated function that returns the unwrapped result of another

- **Area:** Checker
- **Where:** `src/sema/check/module_driver.rs:639`, "a closed stream origin transfer fixpoint is the checked pass output"
- **Problem:** This module makes `xsht check` panic, so the other files of the same command get no result:
- **Recommendation:** Find why the published origin transfer differs from the checked pass, and fix it there. Do not replace the assertion with a retry.
- **Fix with:** root-cause
- **Effort:** M

```xsh
export pure text(entry, key)  {
  let value = entry.get(key)?.require(Str)?
  guard value != "" else { return Err(error.failure(f"{key} must be a nonempty string")) }
  value
}
export pure optional_text(entry, key)  {
  return Ok(text(entry, key)?) when key in entry
  null
}
```

### XSH-221 · P3 · cargo dev gate loses test binaries that earlier cases in the same run built

- **Area:** Build tooling
- **Where:** product observation in dev/gates.xsh (`ExecutionError.ProductUnavailable`); kache cargo-gc collection, which runs after each gate cargo step (`Collected N stale units ... in target/aarch64-apple-darwin/debug`)
- **Problem:** On macOS arm64 (2026-12-05, branch feat/callback-completion at d392ddcd8, worktree target dir), `cargo dev gate <changed paths> --status` after a full selected run reports cases that passed in that run as `stale (product unavailable: target/aarch64-apple-darwin/debug/build/<crate>/<hash>/out/<binary>: ExecutionError.ProductUnavailable)`, for example test-core-unit, test-ambient-fs-policy and test-ssh-unit, while their neighbours stay current. The gate's cargo steps print kache collections; one removed 427 units (870 MiB). A large change scope therefore cannot finish green in one run; the lane reran the stale cases separately. Landed: PR #555 retains a checkout-scoped hard link to each passed Cargo harness so status can verify its digest and mode after collection. A Linux fixture verifies that both cases stay current after simulated eviction and that changed evidence is still stale. It did not exercise Kache on macOS.
- **Recommendation:** Qualify macOS arm64 with normal Kache collection enabled. Run two Rust harness cases in one gate (for example, test-core-unit and test-ambient-fs-policy), verify that the later Cargo step evicts the first original executable, and confirm both cases show current in that scope's `--status`. A run without an observed eviction does not qualify the original incident.
- **Fix with:** root-cause
- **Effort:** M

### XSH-225 · P3 · Three ways of growing a collection still copy it on every step

- **Area:** Runtime, performance
- **Where:** `only_reader_is_owner` in `src/runtime/eval/indexed/full/hand_over.rs`; `take_root_value` and `update_root_container` in `src/runtime/eval/lowered_run/indexed_run/driver.rs`
- **Problem:** The binding store owns every script variable and ordinary growth is linear (`tests/xsh/script-variable-ownership.xsh`). Three forms still copy the collection on each step. (1) `s = f(s)` at script level when any function captures `s` or the script has a top-level `defer`: that code could read `s` while `f` holds it (4,000 record appends: 615 M instructions, 102 M without the capture). (2) `S(items: state.items.push(i))`, where the list is read from a field of a record that is still held (597 M). (3) A collection local to a function, grown inside an `env` or `cd` block of that function (891 M). A script list, map or set that holds callables also copies on each write.
- **Recommendation:** Measure whether fleet scripts use these forms before changing them. For (1), a proof that `f` calls nothing that captures `s` would be enough; do not leave the variable readable without a value.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-234 · P3 · Coverage still sends four route families to frames

- **Area:** Profiler, runtime
- **Where:** `needs_frame_for_observation`, the `PatternIf` fast path and the stream fast-pattern loop in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; scalar plan eligibility under coverage in `src/runtime/eval/indexed/full/scalar_calls.rs`; pipeline scalar decode in `pipeline.rs` and `serial_pipeline.rs`
- **Problem:** The charter requires observation not to change execution routes. Profile (`721048842`) and trace (lane 74, `cb09e12f6`, `344c09682`) keep the unobserved routes. Since lane 79 (`8041e2f60`) coverage keeps the immediate statement driver, inline `if`, value-block and `try` expressions, straight-line scalar call plans and pipeline scalars, and reports what forced frames report (the lane's sweep: 434 of 434 files; the parent's independent check: 53 of 53). A covered run of `crates/xsht/tests/fixtures/profile/compute.xsh` costs 1.21x a plain run, down from 3.06x; the Laputa catalog 1.26x, down from 1.275x. Still sent to frames under coverage, because the route does not produce the decision events: (a) the single-arm regex pattern `if`, (b) the stream fast-pattern loop (a `for` whose body is only such an `if`), (c) scalar plans that branch, short-circuit or call another plan, and the prepared scalar route, which cannot say which statement failed, (d) pipeline value-block bodies.
- **Recommendation:** Give each of the four its decision events (arm outcomes, loop decisions, the failing statement) so it can stay on its route, in the order of what a covered Laputa run spends on frames; measure that first with `xsht profile` under coverage. Parity is checked with `.work/evidence/lane79/parity.py` (default route against forced frames).
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-235 · P3 · Model which store an unchecked payload read indexes

- **Area:** Formal model, indexed IR, safety
- **Where:** `DecodeContext::for_payload` in `src/runtime/eval/indexed/full/decode.rs`; the raw-id functions `instruction_id`, `pattern` and `block_id` beside it
- **Problem:** Verified string and span fields are read without bounds checks. Every such read now indexes the payload's own store, and takes its proof flag from that payload, so a payload from another store can no longer index the wrong one. No model states this rule, and no test ties the code to it.
- **Recommendation:** State in a focused Lean model that an unchecked read decoding a payload indexes that payload's store, and that the proof flag comes only from a verified store. Add a production-correspondence test of that boundary, including the raw-id functions. Broad Lean expansion stays paused.
- **Fix with:** none
- **Effort:** M

### XSH-265 · P3 · A record whose field symbol was recycled before a missed boundary loses that field's name

- **Area:** Runtime, symbols
- **Where:** `RecordMap::from_name_values` and `try_from_name_values` in `src/runtime/value.rs`, `foreign_spellings` in `src/symbol.rs`; the boundary conversions (`own_cross_program_record_keys`) in `explicit_run.rs`, `producer.rs`, `lowered_run.rs` and `module_utils.rs`
- **Problem:** A vector-backed record whose dynamic field names belong to another program is re-keyed by spelling at each program boundary. A boundary that is missed no longer aborts the process: when the active owner does not hold a name, the record is keyed by spelling if the name's slot is live and has never held another symbol. A name whose slot is vacant or was recycled may have meant another spelling, so `LoweredValue::into_value` keys that field `<invalid-symbol:ID>` (a read reports a missing field, never another field's value) and `lowered_record_arg` returns an `indexed-ir` error. Reaching that case still needs a missed boundary and a reload that recycles the slot; the lane 70 hunt (the crossing cases in `tests/xsh/record-symbol-boundaries.xsh`) found no missed boundary. The owner is still not part of the type, so nothing proves the boundary list complete, and the infallible conversion cannot report the recycled case as an error.
- **Recommendation:** Make `LoweredValue::RecordVec` carry its producer's owner (or an owner-checked field list built only from a frame's program), so conversion never depends on the active owner and a missed boundary cannot drop a name. Price the owner clone per record against the record rows and both Laputa oracles first.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-274 · P3 · One long runtime call holds a deadline or signal until it returns

- **Area:** Runtime, liveness
- **Where:** string, bytes and regex methods, `json.encode`, `List.join` and list spread; `begin_error_unwind_traced` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`
- **Problem:** Stages, their input copies and comprehensions now end at a deadline or signal while they run, on the default route and with forced frames (`tests/xsh/stage-deadlines.xsh`). One call into the runtime still runs to its end, as SPEC 10.4 allows: over 92 MB of text `Regex.find` took 3.8 s, `Regex.replace` 3.2 s, `Str.replace` 0.7 s and `Str.split` 0.45 s, and `List.join` of 4 million strings 0.1 s, each past a 5 ms deadline. A signal from another process that arrives within 1,024 items before a stage's own fault still loses to that fault, because only a deadline is rechecked when a failure starts to unwind. With no deadline, hook or stage owner open, a sort polls every 1,048,576 items instead of every 8,192.
- **Recommendation:** Decide whether regular expression and text calls over large inputs should stop at a deadline. If so, give the matcher and the text builders the same bounded polling the stages use, and change SPEC 10.4 with them.
- **Fix with:** root-cause, lifecycle-concurrency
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

### XSH-307 · P3 · Module preparation keys follow the path spelling, and the tail oracle differs from production

- **Area:** Prepared cache, modules, test oracle
- **Where:** `module_key` in `src/loader.rs`; the preparation key and the tail oracle in `prepare_dynamic_module` (`src/runtime/eval/lowered_run.rs`)
- **Problem:** Three edges the warm-hit reviews left open, each read against the code. (1) On a case-folding Linux mount (ext4 `casefold`, vfat, CIFS) `canonicalize` keeps the requested casing, so `Plugin.xsh` and `plugin.xsh` get two preparation keys and the module initializes twice, with the cache off as well. (2) `module_key` ends in `to_string_lossy`, so two different files whose canonical paths differ only in bytes that are not UTF-8 share one key. (3) The tail oracle (`XSH_PREPARED_CACHE_ORACLE=1`) is not the production path: it runs the checker, which fills the workspace's shared module records that a production tail hit leaves untouched; a checker error returns a load failure instead of failing the assertion; and it compares tails with structural equality, so tails that bind identically (a vacuous schema expectation against none, `Unknown` against an empty known effect set on a pure function, two scheme spellings of one ground type, any strictly ordered `tag_variants` or `error_families`, which nothing at run time reads) fail the oracle.
- **Recommendation:** Key module preparations by file identity (device and inode) with the path kept as bytes. Run the oracle's check against a private copy of the module records, make a checker error fail the assertion, and either canonicalize the tail before it is stored or compare what binding compares. Drop `tag_variants` and `error_families` from the image state if they stay unread.
- **Fix with:** root-cause
- **Effort:** M

### XSH-313 · P3 · Forged cached IR passes the verifier in four places and is caught only at run time

- **Area:** Runtime, IR verifier
- **Where:** `slot_type_fact`, `verify_callable_slot_initializer`, `verify_temporary_driver_slot_types` and `verify_local_let_annotation` in `src/runtime/eval/indexed/full.rs`; `GroundProducerIndex::new_with_types` and `verify` in `full/producers.rs`; `slot_holds_plain_data` and `declare_slot` readers
- **Problem:** The verifier does not prove some facts of a stored image that no checked program can violate. A forged image can only be written by the owner of the 0700 cache directory, and every case below is caught by a later check or changes only a span or a scope, so these are gaps in the proof and not unsafe reads. (1) In a ground function or a driver step, a slot type fact that names no typed callable is not checked against its writers, so a forged fact admits a plain-data `let` of a stream or callable, and a write to a slot outside its scope finds another owner scope on the driver than on frames. (2) A positional argument with a path literal of the wrong path type is accepted when the call result is not demanded. (3) A program with no demanded operation skips the ground producer proof, so the arguments of an inlined call are not proved against its parameters. (4) `declare_slot` records a `let` in a nested driver block under the enclosing scope; admission keeps context scopes off the driver, so no wrong answer is known.
- **Recommendation:** Check every non-callable slot fact of a ground function and of a temporary driver slot against the verified type of each writer, demand the producer proof for a ground call argument whose parameter is validated, bounded or schema-bearing, and refuse a write to a slot outside its declaring block. Measure verification on the Laputa rows first. Add one forged-store test for each case.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-354 · P3 · Verify that non-Linux FIFO copies can cancel before the first peer opens

- **Area:** fs, signals
- **Where:** `src/modules/fs/prims.rs`, `copy_file_unnamed`, before transfer on non-Linux hosts.
- **Problem:** [#583](https://github.com/laputa-systems/xsh/pull/583) made Linux wait for the first FIFO peer without blocking signal cancellation. The source-built Linux test covers INT and TERM while either the writer or the reader is absent. The non-Linux open path is unchanged; the first-peer stall has not been reproduced or ruled out there.
- **Recommendation:** Reproduce on a supported non-Linux host with no source writer and no destination reader. Verify INT and TERM terminate the copy without replacing the destination; if necessary, make the first-peer wait interruptible while preserving empty-stream and ordinary transfer behavior. A write that blocks after a reader has already connected is outside this ticket.
- **Fix with:** XSH-252
- **Effort:** S

### XSH-355 · P3 · One statement's, function's or module's preparation passes run without a checkpoint

- **Area:** runner, sema, lowering, verification
- **Where:** src/syntax/parser.rs (inside one top-level statement), src/sema/check (inside one top-level statement or function; scope analysis, module fact publication and projection, public docs check), src/runtime/eval/lower.rs (per-expression work inside one function), src/runtime/eval/indexed/full verification of one function, program_image decode
- **Problem:** Checkpoints are per top-level statement, function and module. One huge top-level statement has no checkpoint inside its parse or check: 10 MB takes 2.2 s from signal to exit (review); a single 10 MB function takes 4.2 s. One generated module of 8000 procs showed gaps of 0.5 to 3 s under load in whole-module passes (fact publication, analyze_scope, compact projection) and in quadratic per-function work before the per-function check checkpoint (now median 28 ms, max 184 ms). Decoding a 17 MB cached image (about 60 to 100 ms under load) runs before any checkpoint; warm-cache latency reached 327 to 433 ms at signal delays near the end of a 0.38 s warm preparation.
- **Recommendation:** Add checkpoints inside the parser and checker per nested statement or expression list, at the per-item loops of the whole-module passes and in the image decoder; for one huge function, check once per lowered or verified block. Fix the quadratic work first; it is most of the remaining module gap.
- **Fix with:** XSH-320
- **Effort:** M

### XSH-365 · P3 · Lowering one large module is quadratic in its statement count

- **Area:** lowering, performance
- **Where:** src/runtime/eval/lower.rs lower_compact_function_units_into (pass_memo: Default per function) and lower/names.rs find_imported_module_owner; src/sema/check/infer_return.rs check_body_before_callers with BTreeMap ExtractIf in publish_function_generalization
- **Problem:** For one module of 8000 procs (2 MB, generated: each proc a comprehension, a loop and a record), lowering spends most samples in AstArena::stmt_kind under compact_imported_module_owner, because the memo is rebuilt per function and each miss scans every module statement; checking spends most samples in BTreeMap<Span, Type>::extract_if per function. Cold preparation of that module takes 3.6 to 4.4 s; 16 modules of 500 procs take about 2 s.
- **Recommendation:** Keep the imported-module-owner memo for the whole pass (it depends on namespace and alias only); replace the per-function extract_if over the module-wide fact map with a per-function range.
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

### XSH-388 · P3 · Some content of a decoded image is not compared with its source

- **Area:** Modules, prepared cache, trust boundary
- **Where:** decoded unit acceptance in `Units::finish` with `Origin::Image` (`src/runtime/eval/lowered_run/units.rs`) and `derived_ground_contract` in `src/runtime/eval/lowered_run.rs`
- **Problem:** A decoded unit is held to its source for the contract of each offered export and for the identities of the schemas it owns. Three kinds of content are not compared: enum wire texts, parameter and record defaults and function bodies of a unit; an exported generic function that is missing from the image, and the checked contract of an `export let` alias (both fail later, at `.require` or at the call, instead of missing and rebuilding); and, from review and not reproduced, the schema content identities of a main program image, which appear to be compared only with the same image. Only the owner of the 0700 cache directory can write such an image.
- **Recommendation:** Reuse a verified fact only where what it was verified against is identical: derive and compare this content from the digest-pinned source on decode, or key reuse on a digest of the lowered content that a decode recomputes. Measure the warm cost. Add a forged-store test for a default, a wire text, a body, a missing generic export and an alias contract.
- **Fix with:** none
- **Effort:** M

### XSH-437 · P3 · A consumer defect test expects a stale rejection message

- **Area:** Runtime verifier tests
- **Where:** `consumer_defect_tests::named_populated_map_reaches_a_dynamic_map_only_through_a_map_contract` (the former `named_populated_map_source_must_stay_a_map_literal` was replaced in `13f41008b`, PR #196)
- **Problem:** The failing test was replaced rather than repaired: the replacement forges the parameter contract to `List[Any]` and asserts "ground producer value disagrees with its checked contract", so no forged store now passes function ownership to reach the map-literal rule. The rejection itself is covered; the map-literal rule's own message is still untested.
- **Recommendation:** Forge the IR so it passes the function-ownership check and reaches the map-literal rule, then assert that rule's message. Do not just update the expected text.
- **Fix with:** test-audit
- **Effort:** S

### XSH-443 · P3 · A crash while preparing test files ends the whole `xsht test --isolate-files` run

- **Area:** Tooling, test runner
- **Where:** `discover_native_tests` in `crates/xsht/src/xsht/test.rs`; `run_files` in `crates/xsht/src/xsht/file_isolation.rs`
- **Problem:** `--isolate-files` runs each test file in its own process, so a test that aborts or is killed fails alone. The runner still parses, checks and lowers every selected file itself to list the tests, so an abort there (a debug assertion in the checker, for example) ends the run with no result for any test. It also prepares each file twice, which is nearly all of the cost of isolation: 6% more instructions over the 137 files of `tests/xsh/stdlib`, 31% for one test of one file. No such crash is known.
- **Recommendation:** List the tests without lowering, and let each file's process report its own preparation failure. Keep the diagnostics and exit status of an invalid file as they are.
- **Fix with:** none
- **Effort:** L

### XSH-466 · P3 · The IR verifier overflows its stack on a self-referential temporary

- **Area:** runtime · indexed IR verifier
- **Where:** src/runtime/eval/indexed/full/verify_schemes
- **Problem:** For `for k in [0, 1] { let m = k |> identity(_); print f"{m + 1}" }`, forging the pipeline input read (instr 5, slot 0 to 2) to read `m`'s own slot makes the verifier recurse without bound; it aborts even with a 1 GiB stack. Reproduced on 8ca6836 and with e4e63c05. Only forged IR reaches it, but a verifier must reject, not crash.
- **Recommendation:** Track the slots under proof and reject a cycle. Acceptance: a Rust test with that forged instruction gets a verification error.
- **Fix with:** root-cause
- **Effort:** S

### XSH-511 · P3 · Parallel Rust runtime gate exceeds both list append CPU ratios

- **Area:** Runtime qualification
- **Where:** tests/runtime/collections.rs::list_append_forms_scale_linearly_in_allocation_and_time and top_level_list_append_forms_scale_linearly_in_allocation_and_time
- **Problem:** At 57c2e10a0 on busy x86-64 threadripper, cargo dev gate tests/libc_hygiene.rs tests/core_compat_extra/cp.rs tests/linux_priv.rs tests/runtime/coverage.rs failed both push CPU ratios at 35.4× and 40.1× for 16× the input, above the 35× bound. The identical verification integration executable passed both with --test-threads=1, including a full serial runtime:: --skip runtime::coverage:: control (218/218). This does not isolate contention from a cost regression.
- **Recommendation:** Re-run the original same-executable verification-profile mixed runtime gate with interleaved parallel and isolated controls on the relevant quiet host, keeping both bounds. A fefd5975 release diagnostic found one serial plus CPU ratio of 66.56× with identical allocation ratios; pinned follow-up max 18.74×. Neither the release diagnostic nor the earlier serial pass establishes the original parallel-only cause.
- **Fix with:** root-cause
- **Effort:** S

### XSH-515 · P3 · Native skip conditions still branch on provider-dependent error and stderr text

- **Area:** Tests, provider independence
- **Where:** `core/tests/test-syslog-libc.xsh` (`run_scene`), `core/tests/test-fdu-scan.xsh` (mount-namespace and root user-namespace skips), `core/tests/test-unshare.xsh` (`-T` and `--mount-proc` skip checks), `core/tests/support/dhcp_scenario.xsh` (`run_scenario`), `core/tests/test-lsns.xsh` (bind-mount skip), `core/tests/test-ping.xsh`, `core/tests/test-ping6.xsh`, `core/tests/test-tracepath.xsh`, `core/tests/test-traceroute.xsh` (ICMP socket skip), `tests/xsh/stdlib/linux_confined.xsh` (`landlock_available`)
- **Problem:** The matched promotion fixture work removed temp paths and raw messages from skip reason text and made the dd preconditions order-independent, but many skip decisions still match exact error or stderr wording (`failure.message == ...`, `"unshare failed" in ran.stderr`, `"mount /proc failed" in ran.stderr`, `"Operation not permitted" in ran.stderr`, and similar checks). A provider or wrapper that reports the same host condition with different wording can fail instead of skipping or select a different branch, so skip outcomes still depend on provider text. The fixture brief limited this change to reason text and precondition order.
- **Recommendation:** Give the relevant host boundaries structured error kinds or errno values and branch on those, keeping exact-text assertions only where the text is the tested CLI contract. Add a fixture that changes the wrapper wording and pin both stock-musl and Crabc-provider agreement for these skip outcomes.
- **Fix with:** typed-values
- **Effort:** M

### XSH-537 · P3 · `process.run` and `process.spawn` accept `umask:` only on Linux

- **Area:** Stdlib, process
- **Where:** process.run/process.spawn umask option; niceforge scripts/dogfood-ci.mjs runs children under umask 077 on macOS
- **Problem:** The `umask:` option is rejected on macOS, so a portable script cannot start a child with a private umask; it blocks a faithful macOS port of niceforge's dogfood-ci.mjs.
- **Recommendation:** Support `umask:` on Darwin in the child setup path (posix_spawn has no umask attribute, so set it in the pre-exec path the Linux backend uses), with a test on both platforms.
- **Fix with:** none
- **Effort:** S

### XSH-553 · P3 · The consolidation harness termination-signal test fails intermittently

- **Area:** Dev tooling, tests
- **Where:** `dev/tests/test-consolidation-harness.xsh`, `test_a_termination_signal_cleans_the_group_of_the_running_child` (line 472)
- **Problem:** On Threadripper (Linux x86_64, busy host) the test failed 2 of 3 runs on master 9dd11b932 with no change applied. The par-map worker reuse lane (xsh#959) found it during its full native run; the failure is not caused by that change.
- **Recommendation:** #962 now publishes the complete PID readiness record atomically and waits for process-group verification. The named hosted test and 20 local exact copies passed; the delayed-empty-marker control changed from 0/3 to 3/3. Repeat on the original Threadripper host to establish whether its natural failure is resolved. Do not relax the cleanup assertion.
- **Fix with:** root-cause
- **Effort:** S

### XSH-555 · P3 · The aarch64 Linux release dies with SIGILL on CPUs below Neoverse N2

- **Area:** Release targets
- **Where:** `dev/targets.xsh` (`aarch64-unknown-linux-musl`: `target-cpu=neoverse-n2`, `-sve,-sve2`); Graviola's `low/aarch64/cpu.rs` `dit::maybe_enable`
- **Problem:** The aarch64 Linux release is compiled for Neoverse N2, so `is_aarch64_feature_detected!("dit")` and other N2 features are compile-time true. The released `xsht` executes `mrs`/`msr DIT` (offset 0x5475c0) with no runtime check, and the compiler may emit other Armv8.2+ instructions anywhere. An Armv8-A CPU with AES, PMULL and SHA2 but no DIT (Neoverse N1/Graviton2, Cortex-A72-class boards) gets SIGILL at the first TLS handshake or earlier, with no message. The arm64emu-user fork hit this and implemented FEAT_DIT; its guest profile is the fleet's Armv8-A-with-crypto floor. Unproven on real N1 hardware.
- **Recommendation:** Build for the [fleet's CPU floor](https://github.com/laputa-systems/stuff/blob/main/docs/platform-floor.md), which is Armv8-A with the crypto extension, and keep faster paths behind runtime detection. Record the cost of the lower target on the performance rows; if it is large, raise the fleet's floor on purpose instead of in one product. Prove it by running the release under arm64emu-user without FEAT_DIT.
- **Fix with:** root-cause
- **Effort:** S

### XSH-557 · P3 · Qualify remaining nested script empty-list inference holes

- **Area:** Checker · lowering
- **Where:** a `var x = []` inside an `if` or `for` block at script level (not in a function), followed by a method call on it
- **Problem:** On 6c3cd5e9 this fails with `err[compact.indexed-build]: indexed IR could not encode 'full_ir_verification': condition producer has no checked contract ... ExprMethod` instead of the `err[check.local-inference]: local type needs an annotation` the same code gives inside a `pure` function. Top level and `var levels: List[Int] = []` are fine. Repro:
- **Recommendation:** #994 merged the actionable annotation diagnostic for the exact ordinary nested script direct `[]` followed by a zero-argument `.len()` on the same lexical binding, including if/for/expression-block witnesses. The integrated #999 hosted tests passed all three regression and compatibility cases. Keep broader material uses open only with a current reproducible witness; preserve valid typed, inert, shadowed and inferred-global cases rather than imposing a blanket local inference rule.
- **Fix with:** root-cause
- **Effort:** S

```xsh
if true {
  var levels = []
  print f"{levels.len()}"
}
```

The same happens with `for item in [1, 2] { var levels = []; ... }`.

### XSH-566 · P3 · Byte conversions and one-byte Bytes values cost five times a `byte_at`

- **Area:** Runtime, performance
- **Where:** module calls such as `bytes.unpack_signed`; `prove_inline_expr` in `src/runtime/eval/indexed/full/fast_expr_sites.rs` and the module-call arm of `eval_inline_tree`
- **Problem:** `total += bytes.unpack_signed(data, i * 4, 4, "little")?` costs 6,204 instructions, down from 16,889, against 1,151 for `data.byte_at(i)`; in a comprehension it costs 10,750. What is left is the generic native argument list and the `Result`. Making a one-byte value has the same cost: over 200,000 iterations a bare loop takes 0.15 s, with `data[index..index + 1].len()` 1.45 s, with `bytes.from_text("A").len()` 2.5 s, and with `(bytes.from_ints([65]) ?? b"").len()` 3.1 s.
- **Recommendation:** Give the conversions and constructors a typed entry that skips the generic argument list, and add a benchmark row for a per-byte loop. A bulk conversion is new API and needs the owner.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-572 · P3 · `xsht check` still lowers a shared module once for every root that imports it

- **Area:** Dev tooling, performance
- **Where:** `crates/xsht/src/cli/check.rs` (each root lowers through `CompactRootScope::from_view` in `src/lower.rs`, which links none of its imports)
- **Problem:** A file that another root imports is no longer a root of its own, which cut a check of Stuff from 43.6 to 17.6 s of user CPU (2026-12-23). The remaining roots still each lower and verify their own copy of every shared module.
- **Recommendation:** Link imports as shared units, as `module.load` does (`lowered_run/units.rs`). Unit building is quadratic on long import chains; settle that first. Measure the remaining share of lowering before starting.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-574 · P3 · `xsht check` gets slower beyond about eight workers

- **Area:** Dev tooling, performance
- **Where:** the worker count of `xsht check`, which is the machine's core count and has no flag
- **Problem:** On an 18-core Mac the Stuff tree takes 9.3 s with eighteen workers and 6.9 s with eight, and each extra worker costs 70 to 80 MB. User CPU grows from 17.8 s with one worker to 44 s. About 5% of the samples wait on the lock in `checked_entry_domain`; the rest is not separated into slower cores and allocator contention.
- **Recommendation:** Measure again now that imported files are not roots and root records are released, on Linux too, before choosing a limit. Find the contention rather than hide it if it remains.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-582 · P3 · The verifier's list-pipeline rule has no test against altered IR

- **Area:** IR verifier
- **Where:** `src/runtime/eval/indexed/full.rs` (the `ListPipeline` arm of the binding-path preservation check)
- **Problem:** The arm covers a write in any stage that can run before a read in another, but nothing covers a pipeline inside a loop body, and no test alters the IR to show that the verifier refuses the unsafe form. Found by review of #1147; no wrong result is known.
- **Recommendation:** Add an altered-IR test for a stage write that follows a cached read, inside and outside a loop. Add the loop-body check if the first fails.
- **Fix with:** test-audit
- **Effort:** S

### XSH-595 · P3 · A static contract over a generic export works only in a top-level `let`

- **Area:** Modules, lowering
- **Where:** module plans in `src/runtime/eval/indexed/full/value_materialization.rs`; `module_node` in `src/runtime/eval/indexed/full/verify_schemes/materializations.rs`
- **Problem:** With `plugin` exporting the generic `export pure value(payload, number: Int) -> Int` and `type C = module { export pure value(payload: Str, number: Int) -> Int }`, `let m: C = plugin` at top level loads and runs. The checker also accepts two forms that fail: `pure f(m: C) -> Int { m.value("a", 1) }` called as `f(plugin)` stops at load with `ground producer value disagrees with its checked contract`, and `let m: C = plugin` inside a proc stops at load or fails its schema check at run time. Binding the module at top level first and passing the name works. Part of [#376](https://github.com/laputa-systems/xsh/issues/376).
- **Recommendation:** Plan the instance at call arguments and at function-local bindings as the top-level `let` does, and extend `module_node` to a caller owner. Failing tests first in `tests/xsh/module-contract-parameters.xsh`, plus altered-IR tests.
- **Fix with:** root-cause
- **Effort:** M

### XSH-596 · P3 · A generic call on a method of a list literal of reassigned top-level locals fails to load

- **Area:** Lowering, IR verifier
- **Where:** `derived_argument_type` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** `pure identity(v) { v }` then `if true { var s = "a"; s = "b"; let _ = identity([s, "x"].join(s)) }` fails with `generic call argument has no closed checked type`. The derivation follows a method, index or slice down to a binding, but not into a collection literal. Binding the list to a name first works, and so does the same code in a proc.
- **Recommendation:** Derive a list, map or record literal from its elements, raising an obligation for each one as the binding case does. Add an altered-IR test that swaps an element's source.
- **Fix with:** root-cause
- **Effort:** S

### XSH-605 · P3 · `xsht lint --fix --only exact` skips exact edits of codes that can also be inexact

- **Area:** Tooling, agents
- **Where:** `EXACT_REPAIRS` in `crates/xsht/src/app.rs`, `DiagnosticCode::exact`, and the exact edits in `src/sema/check`
- **Problem:** The `exact` profile selects whole codes, so an error with one exact edit is left out when its code also covers errors without one. `let s: Shape = Shape.Dot` reports `check.unresolved-name` with the edit that writes `Dot`; `--fix --only exact` changes nothing and exits 0.
- **Recommendation:** Mark the edit as exact and not the code, and let the profile apply every edit so marked. Keep style rules out of it. Measure it with the agent mistake corpus.
- **Fix with:** design
- **Effort:** M

### XSH-609 · P3 · The verifier refuses six unannotated function bodies the checker accepts

- **Area:** Verifier, inference
- **Where:** `src/runtime/eval/indexed/full/verify_schemes.rs` and `verify_schemes/`
- **Problem:** Each program below loads once its parameters, and in the last program also its return type, are annotated.
- **Recommendation:** Fix one message at a time; they are separate causes. Keep a forged-IR test beside each fix so the verifier does not get weaker.
- **Fix with:** root-cause
- **Effort:** L

Refused with `guard local substitution has no independently checked input evidence`:

```xsh
pure left(name, other) {
  if let found = name { if let o = other { f"left {found} {o}" } else { f"left {found}" } } else { "left none" }
}
print left("a", "b")
print left("a", null)
```

Refused with `wrapper handler error or fallback disagrees with its relationship`:

```xsh
pure choose(outcome) {
  let selected = outcome ?? { |_| return 7 }
  selected
}
print "x"
```

Refused with `generic comprehension value disagrees with its item domain`:

```xsh
pure targets(users) {
  let targets: List[Str?] = if users.is_empty() { [null] } else { [name for name in users] }
  targets
}
print "x"
```

Refused with `union member type cannot be a member of a union`:

```xsh
proc count(location) {
  var count = 0
  for _ in archive.list(location, .Tar, compression: .Auto)? { count += 1 }
  Ok(count)
}
print "x"
```

Refused with `generic body reads an uninitialized slot`:

```xsh
pure selected(outcome) { var value = 0; while let Ok(found) = outcome { value += found; break }; value }
print "x"
```

Refused with `generic pattern fallback value disagrees with its result`:

```xsh
pure parsed(result) { if let Ok(value) = result { value.params } else { {} } }
print "x"
```

### XSH-610 · P3 · Three argument types are refused when an unannotated function is called

- **Area:** Verifier, inference
- **Where:** `src/runtime/eval/indexed/full/verify_schemes/producers.rs`, generic call arguments
- **Problem:** The call is accepted and the loader refuses it. The annotated function loads.
- **Recommendation:** Give a built list, a narrowed refined value and an optional record field the contract the checker recorded for the argument. Keep a forged-IR test beside each fix so the verifier does not get weaker.
- **Fix with:** root-cause
- **Effort:** M

Refused with `generic call argument has no closed checked type`:

```xsh
pure count(items) { items.len() }
print ${count([].push(3))}
```

Refused with `generic call argument does not match its checked parameter slot`:

```xsh
type Port = Int range 1..=65535
pure widen(port) { port }
let number = 8080
if number is Port { print ${widen(number)} }
```

Refused with `generic type binder disagrees with the checked argument`:

```xsh
proc label(row) { if row.node == null { print "none" } else { print "some" } }
if true {
  let missing: Str? = null
  let present: Str? = "sda"
  label({node: missing})
  label({node: present})
}
```

### XSH-611 · P3 · Six programs load at the top level and not in a top-level `if`

- **Area:** Verifier, lowering
- **Where:** Driver-step bindings in `src/runtime/eval/lower.rs` and `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** A `let` inside a block of the entry file takes another path than a global or a proc local. The first four also load as the body of a proc. In a proc the fifth asks for an annotation and the sixth is refused the same way.
- **Recommendation:** Resolve a block-local driver binding to its initializer as a proc local is resolved. Keep a forged-IR test beside each fix so the verifier does not get weaker.
- **Fix with:** root-cause
- **Effort:** M

Refused with `temporary module slot has no unique local initializer`:

```xsh
type C = module { export pure item() -> Int }
if true {
  let modules: List[C] = []
  for item in modules { print "unreachable" }
}
```

Refused with `ground direct scheme argument has no instantiated producer obligation`:

```xsh
stream values(value, count) { for _ in range(count) { yield value } }
if true {
  let producer = values("row", 2)
  for item in producer { print $item }
}
```

Refused with `generic argument temporary is not bound on a unique path to its use`:

```xsh
pure identity(value) { value }
if true {
  let {text} = {text: "ready"}
  print ${identity(text)}
}
```

Refused with `checked optional field receiver has no non-null branch proof`:

```xsh
pure accept(s: Str) -> Bool { s != "" }
if true {
  let x: Str? = "ready"
  let missing = x == null
  print ${missing or accept(x)}
}
```

Refused with `ground field producer has no receiver contract`:

```xsh
if true {
  let row = {inert: [], typed: [1]}
  if true { let row = {inert: [], typed: ["a"]}; print ${row.typed.len()} }
  var changed = {inert: [], typed: [1]}
  changed = {inert: [], typed: [1, 2]}
  print ${changed.typed.len()}
}
```

Refused with `ground method has no receiver contract`:

```xsh
if true {
  let input: Any = 1
  let opaque: List[Any] = [].push(input)
  print ${opaque.len()}
}
```

### XSH-612 · P3 · Three calls through a stored function are refused at load

- **Area:** Verifier, checker
- **Where:** `src/runtime/eval/indexed/full/verify_schemes/producers.rs`, typed calls
- **Problem:** The last form is limited to `main`, whose arguments a splice may supply.
- **Recommendation:** Give an alias of `main` the splice rule of a direct call, or refuse it in the checker. Keep a forged-IR test beside each fix so the verifier does not get weaker.
- **Fix with:** root-cause
- **Effort:** M

Refused with `ground callable has no resolved lexical function identity for ExprDynamicCall`:

```xsh
pure twice(value: Int) -> Int { value * 2 }
pure keep(f, value) { let _ = f(value); f }
let alias = keep
let doubled = alias(twice, 1)
print ${doubled(...{value: 7})}
```

Refused with `materialized callable has no immutable function reference source`:

```xsh
type Wide = proc(n: Int) [fs, error] -> Int
type Narrow = proc(n: Int) [error] -> Int
proc same(n: Int) [error] -> Int { n }
type Box = {step: Narrow}
let box: Box = {step: same}
let wide: Wide = box.step
print ${wide(1)}
```

Refused with `typed call splice has no rest parameter`:

```xsh
proc main(name: Str) { print $name }
let start = main
let names = ["a"]
start(@names)
```

### XSH-618 · P3 · `test_set_times_now_uses_the_kernel_clock` fails about one run in ten on macOS

- **Area:** Standard library, tests
- **Where:** `tests/xsh/stdlib/fs_prims.xsh`; `fs.set_times` with `mtime_now` and `atime_now`
- **Problem:** The test failed in 3 of 25 and 2 of 25 runs on macOS. It sets one timestamp to now and expects the other to keep its value of 1 s. The failing assertion and the cause are not recorded.
- **Recommendation:** Record which assertion fails and both timestamps, then decide whether the `now` path on macOS changes the timestamp it should omit or the file system updates it. Do not retry or loosen the assertion.
- **Fix with:** root-cause
- **Effort:** S

### XSH-619 · P3 · `stdlib.git` has no call for untrusted repositories

- **Area:** Processes, stdlib
- **Where:** `stdlib/git.xsh`; `tools/swarm/src/host_git.xsh` in usr
- **Problem:** `host_git.xsh` runs Git in an untrusted repository through `/bin/sh`, `ulimit`, `head` and `cat` to bound memory and up to 64 MiB of output. `process.capture` replaces that glue, but no `stdlib.git` call uses it.
- **Recommendation:** Give `stdlib.git` a call for untrusted repositories on `process.capture` with `env_clear`, `max_output` and, on Linux, `address_space`. Then move `host_git.xsh` to it.
- **Fix with:** direct
- **Effort:** M

### XSH-621 · P3 · Six forms in an unannotated body are refused at load

- **Area:** Lowering
- **Where:** `lower_scheme_*` in `src/runtime/eval/lower.rs`
- **Problem:** The checker accepts these bodies and the loader refuses them. The same bodies load when the parameters are annotated.
- **Recommendation:** Lower each form as the annotated body does. Refuse one in the checker, with the missing annotation named, only where that is not possible.
- **Fix with:** root-cause
- **Effort:** M

```xsh
proc store(value) [env] { e"XSH_GAP" = "changed"; value }
```

```xsh
enum Choice { Text(Str), Count(Int) }
pure make(value) { let _ = value; Text("a") }
```

```xsh
proc inspect(tag, closed) -> Result[Unit] { closed }
```

The others are `child.cancel(kill_after: 0ms)` on a spawned process, a call of a local annotated callable (`let bump: pure(v: Int) -> Int = double`, then `bump(1)`), and `f"{tag}{tui.reset()}"`.

### XSH-622 · P3 · A module with a generic export satisfies a module contract only in an annotated `let` or an argument

- **Area:** Checker, verifier
- **Where:** `materialize_static_contract_binding` in `src/sema/check/callable_contract.rs`, `materializations.rs` in `src/runtime/eval/indexed/full/verify_schemes`
- **Problem:** With `wg.xsh` holding `export pure wrap(x) { x }` and `type C = module { export pure wrap(x: Int) -> Int }`, the checker accepts each of these and the loader refuses it with `ground producer value disagrees with its checked contract` or `value materialization has incomplete or inconsistent owned evidence`: `let r: List[C] = [wg]`, `var m: C = wg`, `pure get() -> C { wg }`, a default `m: C = wg`, a branch of `let m: C = if ready { wg } else { wg }`, a `C?` parameter, named arguments out of order (`need(k: 5, m: wg)`), and an argument inside an unannotated function. A contract whose entry names a type with a default or a refinement, such as `kinds.Port` with `port: Int = 80`, is refused in every position.
- **Recommendation:** Decide which positions convert a module for its contract, and refuse the rest in the checker with a message that names the generic export. Take the expected contract in the verifier from the declaration that receives the value, as for an argument.
- **Fix with:** architect
- **Effort:** M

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

### XSH-324 · P4 · The module image tail still stores tag variants and error families nothing reads

- **Area:** Prepared cache
- **Where:** `ModuleImageTail` in `src/runtime/eval/indexed/full/program_image/module_tail.rs`
- **Problem:** Since lane 87 a warm hit derives the interface from the verified program and the parsed source; the tail's two remaining fields, `tag_variants` and `error_families`, are written and decoded but have no reader that affects a result (lane 87's report, 2026-12-06).
- **Recommendation:** Confirm there is no reader, delete the tail and its codec, and bump the module image magic. Cache bytes and decode instructions should fall slightly; the oracle sweeps cold and warm must stay clean.
- **Fix with:** delete
- **Effort:** S

### XSH-368 · P4 · Shared module fact rows: later-import-wins and collect-yield removal have no reachable input

- **Area:** Checker, tests
- **Where:** `BodyFactRows`/`publish_rows` in src/sema/check/compact.rs; `cached_module_rows_replay_against_a_grown_arena_and_match_full_publication` in src/sema/check/module_record.rs
- **Problem:** XSH-236 asked for two imports that publish facts for the same row. The new test asserts every module record names spans of its own source only, so within one load no two imports name the same row (generic helpers called from two modules do not change that). The later-wins ordering and the `collect_yields` removal in `publish_rows` therefore have no test input and may be dead.
- **Recommendation:** Decide whether imports can ever overlap (for example one module checked under two args domains in one load). If not, simplify publish_rows to plain insertion and drop the removal; if so, add the input that reaches it.
- **Fix with:** none
- **Effort:** S

### XSH-386 · P4 · A unit is obtained for an import called only from unreachable code

- **Area:** Modules, prepared cache
- **Where:** `Units::calls` and `Units::linked` in `src/runtime/eval/lowered_run/units.rs`
- **Problem:** The calls an importer makes into an import are taken from all of the importer's checked calls, including calls in functions its reachable code never reaches, so a unit is built (and stored) for an import whose only calls are unreachable, although the importer's program then contains no call that uses it (lane 89 review, round four).
- **Recommendation:** Offer an import only when a call into it lies in a function the importer's reachability pass keeps; the pass that decides linking already computes the unreachable functions.
- **Fix with:** none
- **Effort:** S

### XSH-403 · P4 · Nine Python test helpers need Linux calls that XSH does not have

- **Area:** Tests, Linux host boundary
- **Where:** `core/tests/fixtures/util-linux/{locks,ipc,waiters}/keeper.py`, `core/tests/fixtures/util-linux/contexts/identity_ipc.py`, `core/tests/data/lslocks-nondumpable.py`, `support/kmod/{generate-oid-table,install-signature-metadata}.py`, `tests/kmod/signature-metadata.py`
- **Problem:** These helpers stay in Python because XSH has no call for what they set up: POSIX and open-file-description record locks and leases (`lslocks`), creating and using System V and POSIX IPC objects (`lsipc`), clearing the dumpable flag, and libcrypto and libkmod (the kmod image stage, which also ships no xsh). Only test fixtures need these calls.
- **Recommendation:** Do not add public library API for fixtures alone. When a shipped program needs one of these calls, add it for that program and port the helper with it. A small compiled test helper is the alternative if Python must leave the tests sooner.
- **Fix with:** none
- **Effort:** S

### XSH-406 · P4 · `linux.sendto` cannot send ancillary data such as SCM_RIGHTS

- **Area:** stdlib, sockets
- **Where:** `linux.sendto` (src/modules/linux/net_prims/sockets.rs); `linux.recvfrom` already returns `LinuxControlMessage` records; `net.udp_bind` is IP-only and cannot reach the syslog Unix socket
- **Problem:** A script can receive descriptors and credentials with `linux.recvfrom`, but it cannot send a control message, so it cannot pass descriptors over a Unix socket. `test-syslog-service.xsh` checks that `syslogd` closes descriptors that clients send with their datagrams. After the Python-to-XSH slice P4, `core/tests/support/syslog_sender.xsh` sends every other scenario, and `core/tests/support/syslog_sender.py` stays only for the `rights` scenario.
- **Recommendation:** Add a `control: List[LinuxControlMessage]` argument to `linux.sendto` (or a `linux.sendmsg`) for `SCM_RIGHTS` and `SCM_CREDENTIALS`, with the same limits as `recvfrom`. Then move the `rights` scenario into `syslog_sender.xsh` and delete the Python sender.
- **Fix with:** none
- **Effort:** S

### XSH-601 · P4 · Two Code Mode tasks fail their own reference on a case-insensitive disk

- **Area:** Code Mode, bench
- **Where:** `bench/codemode`, tasks `pre-symlink-audit` and `pre-rename-batch`
- **Problem:** On a default macOS volume the fixtures of these tasks hold names that differ only by case, so accepted programs are judged wrong. They pass on a case-sensitive volume.
- **Recommendation:** Refuse to grade these tasks on a case-insensitive scratch directory and say why, or change the fixture names.
- **Fix with:** direct
- **Effort:** S

### XSH-602 · P4 · Decide whether `run.status` should report a program that cannot start as a status

- **Area:** Language, processes
- **Where:** `run.status` in `docs/templates/SPEC.md` and the process runtime
- **Problem:** `let s = run.status no-such-program` returns a Status with `kind == "exec"` and the script continues. An expired `--timeout` and a redirection that cannot open raise an error instead. Agent programs that check only `s.code` or `s.signal` miss a program that is not installed.
- **Recommendation:** Choose one rule for failures that happen before the program runs. If the behaviour stays, make the checker or the guide point at `kind`.
- **Fix with:** design
- **Effort:** S

### XSH-623 · P4 · The formal project is still on Lean 4.35

- **Area:** Formal, build
- **Where:** branch `dot/xsh-lean-4-37-1` (closed #855); [aeneas #8](https://github.com/laputa-systems/aeneas/pull/8)
- **Problem:** The branch locks Lean 4.37.1 with Buildlib and its installer works on both architectures. Two checked-in receipts (`impl.arith.checked_int_binary`, `impl.duration.checked_duration_binary`) are bound to 4.35.0, some proofs need changes for the new Lean API, and lint follows the pinned Buildlib module and reports 142 warnings.
- **Blocked by:** laputa-systems/aeneas#8
- **Recommendation:** Qualify the Aeneas fork on 4.37.1, regenerate both receipts by replaying the proofs, then rebase the branch work onto master and run the full Formal gate.
- **Fix with:** none
- **Effort:** M
