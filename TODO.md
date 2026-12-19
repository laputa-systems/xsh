Prefix: XSH
Next: 546

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-529 · P0 · Bring the Test workflow's bottleneck job to about 8 minutes at p90

- **Area:** CI
- **Where:** .github/workflows/ci.yml (test, formal, lean-corpora); dev/ci_container.xsh; laputa-systems/stuff STUF-225
- **Problem:** Owner priority 2026-12-18: fast CI before everything else (fleet target about 8 minutes at p90 for the bottleneck job). On master run 50204271530 the critical path is about 24 minutes: Test (rust) 1,266 s and Test (native) 1,173 s, then lean-corpora (181 s) waits on the rust job for its corpora; formal takes 1,201 s, 942 s of it rebuilding every Lean module. Per-job setup before the container is about 60 s, but each test job then spends about 2 minutes starting the container and 2 to 5.5 minutes building before any test runs. Rust tests run about 12 minutes, 528 s of it one tests/integration.rs invocation of 132 tests; native runs 17,728 tests in about 14 minutes.
- **Recommendation:** First cut per-shard serial setup to about 90 s warm: build once and hand the binaries to the test jobs, or keep the build cache warm enough that a shard's build is seconds. Then shard rust and native tests across jobs, balanced by recorded durations, with a proof that every test runs exactly once and any failure fails the job; split the 528 s integration group. Generate the lexer and grammar corpora without waiting for the whole rust test job. The Lean build cache is PR #744. Measure with usr ci-campaign before and after. Progress (PR #757, runs 50228680221 attempts 1 and 2): the test jobs build once (about 8 minutes, 3 sequential forge invocations; a restored Forge store does not shorten it because the first-party xsh crate compiles twice), then 2 rust and 3 native shards start in 5 s with 36 to 48 s of setup each and finish in 4 to 9 minutes; gates keep the two required names and prove every unit ran once; lean-corpora starts after the build (4 minutes). Trigger to last required test job fell from 25 minutes to 17 minutes. Progress (PR on ci/build-once, runs 50245433345 and 50249963489): the layout perturbation test runs as four corpus slices (XSH_LINT_SLICE, 144 to 159 s each, partition proven by ci_shards verify), the rust tests run on three shards (262 to 294 s of tests each), and the build is a matrix of three machines (build-lib, build-xsh, build-packages: 2m05s to 3m35s warm, 2m55s to 5m18s on a commit's first run) whose targets the test jobs unpack over one another with one file time. The xsh crate still compiles three times (feature sets differ between the bins and `-p xsht` tests, and the root build script keeps it out of the Forge store); merging them needs a Cargo manifest change and was not made. Longest job 6m17s warm (native 2/3); trigger to last required job 10m24s warm, 11m58s on a commit's first run. Progress (PR #783, runner minutes): a push to master whose tree a passing pull request run already tested reuses that run (`dev/ci_reuse.xsh`; Test 50.5 to 0.3 runner-minutes and Lint 4.3 to 0.2 on runs 50299818132 and 50299818210, attempt 1 against attempt 2), and the formal and lean-corpora Lean checks skip when the hash of everything they read already passed  (the coverage inventory always runs). Progress (PR #801, ci/one-xsh-compile): the xsh crate compiles twice instead of three times (once as the library, once as its own `cfg(test)` build): `xsht`'s `native-tests` feature now names `xsh/default`, so the `xsht` build selects the feature list every other build uses and shares those units (the shipped `xsh` and `xshi` unit graphs are unchanged; the shipped `xsht` differs only by the `default` marker, which no code reads). The container now mounts the checkout at `/xsh-ci-checkout`: Forge refuses to store a unit whose output contains the checkout path as a substring, and the old `/work` mount matched the `xsh` library's own source path `indexed_run/work_list.rs`, which is why the crate never reached the store (a guard test keeps tracked paths free of the mount name; Forge's check should match whole path components, not substrings, which is a Forge fix). The build matrix is two machines (build-lib for the library tests, build-xsh for products plus every test executable in one `cargo test --no-run`); build-packages is gone. Warm builds take 89 to 121 s (130 to 488 s before); trigger to last required job 8m15s and 8m31s warm (15m04s and 19m55s before, the latter queue-inflated; without queueing the chain is 7m58s to 8m15s against 9m49s to 14m47s), 10m41s on a commit's first run with a source change (11m19s before); runner minutes per Test run 41 to 43 warm (54 to 58 before) and 48 first-run (54 to 55 before). The longest job is still a 6-minute test shard (native 1/3, 2/3), so p90 of about 8 minutes is not shown; the ticket stays open. Options not measured: one build machine (saves about 2 runner-minutes, but the `cfg(test)` library build then runs after the product build on a first run), and slicing the native shards further. Progress (PR #847, 2026-12-19): over the last 12 full Test runs the bottleneck job was formal, 19 to 21 minutes in 5 of them (p90 job 1,189 s, p90 trigger-to-last-job 1,201 s), while the longest test shard stayed near 6 minutes. Formal rebuilt all 468 Lean modules (925 s) because pull request runs saved 0.3 to 1.1 GB Forge and Lean caches on every push, filled the 10 GB repository limit and evicted master's. Pull requests now restore master's caches and save none; on #847's own run formal took 254 s with a 24 s Lean build. Remaining: master saves only when it does not reuse a pull request run, so after a toolchain or lock change every push builds cold until a master run saves; measure the p90 over the next day of runs before closing.
- **Fix with:** optimize-ci
- **Effort:** L

### XSH-225 · P1 · Binding publication copies whole values, so top-level collection growth can be quadratic

- **Area:** Runtime, performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (`step_statements` publication before a statement) and `assign_binding_identity` in `src/runtime/eval.rs`
- **Problem:** Appends to a list variable are linear inside procedures and at top level when the loop body's statements read only slots (`items = items.push(i)`, `.extend`, `+`, `+=`: -99% instructions at 8,000 and 16,000 appends). A top-level loop statement that may read published bindings (a call such as `items.push(line.trim())` or `x = x + f(i)`, a method other than `push`/`extend`, `print`, `run`, a pipeline or a `match`) still publishes the changed list first, and publishing converts and copies the whole list, so such loops stay quadratic (8,000 appends with a `match` in the body: 11.0 G instructions).
- **Recommendation:** Owner steering (2026-12-05) makes this a primary architecture task: remove the synchronization and conversion between indexed slots and published bindings instead of adding more guarded fast paths. Compare three designs: selective publication from verified read sets; collection representations shared across both sides so publication does not rebuild lists and records; and one canonical binding representation with indexed access. The third is the most promising and the hardest to integrate. Preserve aliasing, captured writes, resource ownership, context-scope checks, signal observations, failed-assignment atomicity (`29cdb0153`) and cleanup. Acceptance: ordinary collection construction scales linearly with calls, branches, `match` and transformations in the loop body. Keep `tests/xsh/list-append-top-level-aliasing.xsh` passing and add those scaling cases. Top-level maps and sets grow linearly since `6327463e8` (`table = table.set(k, v)`, `table[k] = v`, `seen = seen.add(x)` and path assignments write through the binding store); a map spread `table = {...table, [k]: v}` still copies by its semantics, and a map or set that holds callables still copies on each write. Hooked top-level growth is linear since `6cb41a7d6`; growth under trace or inside a context scope still copies. Acceptance (2026-12-05 supplement): a generated inventory at N, 2N and 4N rows (N = 2,000): each row has an ID, a kind, a whitespace-padded label and a value; the loop trims, calls a typed helper, branches or matches on kind, appends the transformed record, and keeps one midway snapshot used after completion. Top-level, procedure, callback and stream forms; exact records, order, count, digest and snapshot; absolute CPU and allocation growth must be linear in the mixed form, not only in a `push`-only loop. Existing aliasing, capture, failed-assignment atomicity and scope tests stay the semantic guardrails.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-545 · P1 · `xsht check` rejects an imported const when two entries reach the module by different paths

- **Area:** Checker, modules
- **Where:** check.const bounded-constant evaluation across module identities; repro in laputa-systems/buildlib#120 first comment; reproduced on 6e765720, 50bcdcc5, c0f6d096, ff38e7a9, a9b1734f
- **Problem:** With mods/a.xsh `export const T = ["x", "y"]`, mods/b.xsh `use a` + `const ALL = a.T`, and entries mods/e1.xsh and other/e2.xsh both `use b`, `XSH_MODULE_PATH=$PWD xsht check e1.xsh ../other/e2.xsh` fails with err[check.const]: expression is outside the bounded constant data subset at `const ALL = a.T`, while checking either entry alone passes and `xsh` runs it correctly (prints x,y). It blocks buildlib's `make test-xsh XSH_AREA=all` (tool_cache.xsh `const ALL = targets.TRIPLES`) and with it the XSH executor default flip.
- **Recommendation:** Resolve the imported const through one module identity regardless of the entry's path (canonicalize the module key before const evaluation), and add the 6-file repro as an xsht check test.
- **Fix with:** root-cause
- **Effort:** S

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

### XSH-381 · P2 · Hold inferred pipeline inputs and inferred .collect() receivers to the stream pull rule

- **Area:** sema
- **Where:** src/sema/check/stream.rs check_pipeline_input_type (IterationPolicy::PipelineTransport); src/sema/check/method.rs Stream collect dispatch; src/sema/schemes.rs IterationPolicy; compact FullIterationPolicy and its verifier
- **Problem:** An inferred (generic) pipeline input keeps PipelineTransport, which imposes no error bound, and .collect() on an inferred receiver and a flat-map callback whose inferred result becomes a Stream are not checked. A generic Result[T, Narrow] function that drains a fallible stream can still return an Err that is not Narrow. Using the context policy refuses tests/fixtures/runtime/generic-pipeline-{shapes,table,aggregates}.xsh, which rely on transport for Result sources and infallible streams. Review reproduction (2026-12-12): `proc g(xs) -> Result[Int, Narrow] { Ok(xs |> count()) }` called as `g(numbers())` with a fallible `numbers()` passes the checker and the run fails with `match did not match any arm` when the caller matches `Err(Narrow.Bad)`; `zip(xs)` with an inferred `xs` is the same. The nearest existing policy, PipelinePropagates(E), would also force a Result source's own error to fit E and refuse `g(r)` for `r: Result[List[Int], Error]`; the policy is generalized into scheme contracts, encoded as a u8 in the indexed program, and re-derived by the verifier (iteration_contract in verify_schemes.rs, PipelineTransport refusals in verify_schemes/body.rs), so the change spans checker constraints, contract comparison, rendering, encoding and verifier. The bound sits on the stream type, which does not say whether its producer can fail, so an inferred input would lose the cannot-fail exemption (the for-loop path already refuses `g(steady())`).
- **Recommendation:** Add an iteration policy that holds a pull only where the boundary returns it as a value (matching check_stream_pull_failure), carry it through FullIterationPolicy and the verifier, and apply it to inferred pipeline inputs and inferred collect receivers.
- **Fix with:** none
- **Effort:** M

### XSH-443 · P2 · One test that aborts the process ends the whole `xsht test` run

- **Area:** Tooling, test runner
- **Where:** `run_native_test_with_timeout` in `crates/xsht/src/xsht/test.rs`: native tests run on threads of the runner process
- **Problem:** An unwinding panic in a test is caught at `handle.join()` and reported as that test's failure, but a non-unwinding panic or an abort ends the runner: the misaligned `gr_mem` read fixed in `fix(group)` aborted every `xsht test` that reached core/tests on macOS arm64 with "thread caused non-unwinding panic. aborting.", with no result for any other test and no name for the one that crashed. Debug builds turn several kinds of undefined behavior into such aborts. Progress: #577 flushes `case_started` before admission with `--events-jsonl`. Unfinished starts name the possibly active tests after an abort; this does not isolate them or complete the run. Evidence: On pinned Linux x86-64 musl XSHT `702157aa`, 16 real tests in 11 files had identical successful ID ledgers in seven warm alternating pairs. Re-executing the existing CLI once per file raised serial median wall/child CPU from 118/118 to 213/181 ms; at four slots, from 67/139 to 80/206 ms. This is a small cloud sample, not full-suite qualification.
- **Recommendation:** Keep shared preparation as the default. First qualify opt-in file isolation using the existing selector and lifecycle records: deliberately stop one owned worker after its flushed start, prove unrelated files still finish, retain the failed or incomplete result, and bound cleanup of any processes the worker started. Preserve exact selection, skip status and coverage semantics before extending it beyond that bounded mode.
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

### XSH-519 · P2 · An already-reaped stream leader with stdout open can let group cleanup hit a recycled process group

- **Area:** Runtime, process cancellation
- **Where:** `src/runtime/process.rs`, `ProcessStream::next`, `ProcessStream::cancel` and `terminate_stream_child`
- **Problem:** An untimed stream can collect its leader while a descendant still holds stdout open, then the descendant writes the row that triggers an early break. The consumed guard skips the direct PID signal, but cleanup still signals the saved process group. That reaches surviving members, yet if all members have left and the PGID is reused a later group signal can target an unrelated group. Misdelivery is unproven; this precedes XSH-256.
- **Recommendation:** Keep the leader's wait status until stdout closes or cancellation finishes so its number stays reserved, and never target the producer's new group, which can include the consumer. Add a test where a descendant writes after leader exit and cleanup never signals a recycled group.
- **Fix with:** root-cause
- **Effort:** M

### XSH-520 · P2 · A stream timeout can wait forever for a regrouped stopped producer

- **Area:** Runtime, process cancellation
- **Where:** `src/runtime/process.rs`, `process_timeout_watch_loop` and `ProcessStream::reap_timeout_child`
- **Problem:** A producer can leave its launch group, emit one row and stop. When the loop asks for another row, the timeout watcher treats a missing group as successful termination and skips the direct kill, so timeout reaping polls indefinitely. This precedes XSH-256 and is unproven in a live run.
- **Recommendation:** Exercise a regrouped stopped producer under an outer watchdog. Use checked direct signaling and bounded cleanup with late reaping on timeout.
- **Fix with:** root-cause
- **Effort:** M

### XSH-521 · P2 · Capture timeout can block forever waiting for a child outside its launch group

- **Area:** Runtime, process cancellation
- **Where:** `src/runtime/process.rs`, `run_capture_stdio` timeout cleanup
- **Problem:** Capture timeout termination signals only the launch group, so a child that changes groups can escape the signal while the following blocking wait defeats the timeout. This precedes XSH-256 and is unproven in a live run.
- **Recommendation:** Test a stopped regrouped child with an outer watchdog and bound the synchronous wait while retaining reaping ownership.
- **Fix with:** root-cause
- **Effort:** M

### XSH-522 · P2 · Managed cancellation and escalation can miss regrouped children

- **Area:** Runtime, process cancellation
- **Where:** `src/runtime/process.rs`, `cancel_managed` and `Cancellation::tick`
- **Problem:** Managed cancellation and ordinary escalation signal only the process group, so a regrouped child can stay alive and delay cleanup indefinitely. This precedes XSH-256 and is unproven in a live run.
- **Recommendation:** Test regrouped children for both cancellation paths. Signal the verified direct child as well and bound synchronous cleanup without losing the wait.
- **Fix with:** root-cause
- **Effort:** M

### XSH-524 · P2 · Reaper backlog has no capacity or admission policy

- **Area:** Runtime, process cancellation
- **Where:** `src/runtime/process.rs`, `StreamReaper`, `release_stream_to_reaper` and its worker loop
- **Problem:** The singleton stream reaper worker bounds thread growth, but its pending vector has no corresponding bound or admission policy. Repeated cancellations of children that remain in kernel waits accumulate identities, and every 10 ms the worker scans the entire backlog while holding the queue mutex. This can increase memory use and delay subsequent handoffs. The final completed worker also remains unjoined until another handoff, although this retains at most one handle. This was finding 4 of the XSH-256 round 2 review.
- **Recommendation:** Define a capacity and backpressure policy that preserves outstanding wait ownership, and retire completed worker state without waiting for another handoff.
- **Fix with:** root-cause
- **Effort:** M

### XSH-530 · P2 · Built-in effects cannot be interpreted, so tests and dry runs fake the host by hand

- **Area:** Effects
- **Where:** docs/SPEC.md (9.6 Effects); formal/Xsh/Effects/Capture.lean; formal/Xsh/Effects/ApiClassification.lean; laputa-systems/stuff xsh/repomod/merge_test.xsh, xsh/repomod/merge_fake.xsh, xsh/repomod/fix.xsh
- **Problem:** Effects describe and bound what code touches but cannot change what touching it means. Consumers rebuild that by hand: Stuff tests merge policy by spawning a fake GitHub HTTP server (merge_fake.xsh), repomod fix threads a dry_run flag through its code, and clock-dependent tests depend on wall time. Each consumer reinvents an interpretation of an effect, and the checker sees none of it. How handlers lower also shapes call representation in the native compilation IR, so deciding after that IR settles costs more.
- **Recommendation:** Settle the design in the RFC as stage 1 of algebraic effects: scoped handlers for the built-in host effects whose clauses return a value or abort (no captured continuations), operations taken from the API classification rows, and a handled effect removed from the inferred set the way a capturing try removes error, designed so user-defined effects and one-shot resumptions can follow. Gate implementation on paper rewrites of three consumers that show deleted machinery. Design only during stabilization; implement alongside native compilation.
- **Fix with:** architect
- **Effort:** L
- **Design:** docs/rfc/XSH-530-host-effect-handlers.md

### XSH-533 · P2 · An `on SIGTERM` hook reads a top-level `var` as of its definition, not its current value

- **Area:** Runtime, signals
- **Where:** signal hook capture of module vars (`on SIGNAL [...]` blocks); found porting niceforge scripts on release 50bcdcc5 and 6e765720
- **Problem:** With `var flag = false`, then `on SIGTERM [process, time, error] { print f"hook sees {flag}"; exit 7 }`, then `flag = true` and `time.sleep(5s)?`, a SIGTERM during the sleep prints `hook sees false` and exits 7. The hook reads a snapshot taken when it was defined, so cleanup hooks that consult state the main body updates (a child PID, a "deploy started" flag) act on stale values without any error.
- **Recommendation:** Make hooks read module vars through the same cell main writes, or reject capturing a mutable top-level var in a hook at check time. Add a native test for the repro above.
- **Fix with:** root-cause
- **Effort:** M

### XSH-534 · P2 · A method call on a `Status` returned from a `cd` block aborts `xsht check` with compact.indexed-build

- **Area:** Checker, IR
- **Where:** indexed IR lowering (`full_ir_verification`); repro on release 50bcdcc5
- **Problem:** `let status = cd (p"/") { run.status true }?` followed by `print f"{status.exited()}"` fails both `xsht check` and `xsh` with err[compact.indexed-build]: indexed IR could not encode `full_ir_verification`: ground method has no registered parameter contract. Using the field instead (`fail ... unless status.ok`) gives `condition producer has no checked contract` (seen on 6e765720). Valid code cannot run, and ports must keep whole bodies inside the `cd` block to avoid it.
- **Recommendation:** Register the parameter contract for Status methods (or the ground method the cd block's result resolves to) in the indexed IR, and add the repro as a native test.
- **Fix with:** root-cause
- **Effort:** S

### XSH-542 · P2 · A tail `run.status` inside `try { }` checks as Status but is Unit at runtime

- **Area:** Runtime, checker
- **Where:** try-block tail value lowering for run.status; repro on release 50bcdcc5 and 6e765720 (found porting niceforge smolvm builders)
- **Problem:** `match try { run.status --timeout=5s sh -c "exit 3" } { Ok(built) => print f"ok={built.ok}"; Err(error) => ... }` passes `xsht check`, but `xsh` fails with `missing-field: ok` at `built.ok`: the try block's value is Unit at runtime, not the Status the checker typed. Checked code fails at runtime; binding the status with `let` first works around it.
- **Recommendation:** Make the try block yield its tail `run.status` value (or reject it in check), and add the repro as a native test covering run.status, run.capture and plain expressions as try tails.
- **Fix with:** root-cause
- **Effort:** S

### XSH-543 · P2 · A process-group supervisor cannot both keep child stdio and kill the group

- **Area:** Stdlib, process
- **Where:** ProcessHandle (spawn) has no pid or group id; unix.spawn_process_group ignores the command's stdout:/stderr:; repro on release 50bcdcc5 (found porting niceforge scripts/dev.mjs; Stuff's dev.mjs stayed on Node for a related Darwin gap)
- **Problem:** A supervisor needs output passthrough, the child's exit status, and a final group KILL for stragglers. `spawn(process.command_argv(..., new_session: true))?` keeps stdio and status, but its ProcessHandle exposes no pid or pgid, and `h.cancel(signal: "TERM", kill_after: 1s)` returns once the leader exits, leaving a TERM-ignoring group member alive (repro: `sh -c "(trap '' TERM; sleep 30) & echo $! > grand.pid; trap 'exit 0' TERM; sleep 30 & wait"` — the grandchild survives cancel). `unix.spawn_process_group` returns the pid but drops `stdout: p"/dev/stdout"`/`stderr:` redirects, so the child's output is lost (repro: `sh -c "echo from-child; exit 4"` prints nothing, only the reap event). `process.spawn` keeps redirects but hands status to a background reaper. No combination gives all three, so dev-server supervisors (niceforge dev.mjs, stuff-worker dev.mjs) stay on Node.
- **Recommendation:** Expose `pid` and `group_id` on ProcessHandle and make `cancel` finish with a group KILL after `kill_after` even when the leader already exited; or make `unix.spawn_process_group` honor the command's stdio and return a waitable handle. Add native tests with the two repros, on Linux and Darwin.
- **Fix with:** none
- **Effort:** M

### XSH-192 · P3 · Repeated par-map stages repeatedly create workers

- **Area:** Runtime performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/pipeline.rs` (`eval_indexed_par_map_parallel`: per-stage shared state, slot clone and thread scope); `dev/performance/par_map/setup-{many,one}.xsh`; `dev/performance/par_map.xsh`
- **Problem:** At equal work, 20 stages of 100 trivial items created 80 workers instead of 4 and cost 1.58x the CPU (range 1.54–1.62, busy host: paired ratio). The in-thread worker setup the profile measures is small (1.21 versus 0.88 ms in total), so the original profile left per-stage parent work unattributed: building the shared lowered state, cloning base slots, spawning threads and merging results, roughly 1 ms per stage. `par-map` is meant for heavy items, and Laputa's stages run once per command, so this matters only for many small stages. 2026-11-24 attribution: One verification-profile run per workload on a busy 32-CPU host (load average 20.85, 20.22, 20.69): `setup-many` (20 executions, 2,000 items, 80 workers) summed parent setup 27,674 ns, parent spawn 746,992 ns, parent wait 5,021,446 ns and worker setup 477,448 ns; `setup-one` (1 execution, 2,000 items, 4 workers) recorded 100,772 ns, 82,347 ns, 1,730,834 ns and 742,814 ns respectively. Parent spawn dominates the setup measures for `setup-many`; summed worker setup dominates for `setup-one`. Worker setup overlaps parent time, and this single profiled sample is not a performance comparison. Both scripts returned 101000 and complete profiles.
- **Recommendation:** Decide between reusing threads across stages and making shared-state construction cheaper using the parent-side attribution. Preserve ordering, failure selection and cleanup.
- **Fix with:** make-it-fast, lifecycle-concurrency
- **Effort:** M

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
- **Where:** `Durability::sync_once` (macOS branch) in `src/modules/fs.rs`, reached from `fs.fsync`, `FsRoot.fsync`, `Path.write_atomic` and `FsRoot.write_atomic`; durability descriptions in `crates/xsh-registry/src/signature/docs.rs` and `crates/xsh-registry/src/enums.rs`
- **Problem:** Measured 2026-12-15 on m1-max macOS arm64 with a standalone C probe calling `fcntl(F_BARRIERFSYNC)`, then `fcntl(F_FULLFSYNC)`, then `fsync` on a regular file in each mounted volume (64 MiB `hdiutil` images for non-APFS): APFS `F_BARRIERFSYNC=ok F_FULLFSYNC=ok`; HFS+ `F_BARRIERFSYNC=ok F_FULLFSYNC=ok`; exFAT `F_BARRIERFSYNC=ok F_FULLFSYNC=ok`; MS-DOS FAT32 `F_BARRIERFSYNC=ok F_FULLFSYNC=ok` (all `fsync=ok`). No measured filesystem refused `F_BARRIERFSYNC`, so no runtime fallback is warranted. Unmeasured: SMB, NFS and FUSE. No local SMB or NFS service is running (`127.0.0.1` ports 445, 111 and 2049 closed; `rpcinfo -p` and `showmount -e` fail), macOS `smbd`/`nfsd` need privileged system configuration, and no FUSE filesystem or mount helper is installed in `/Library/Filesystems`.
- **Recommendation:** Measure only the unmeasured filesystems: SMB, NFS and one FUSE mount. If one refuses `F_BARRIERFSYNC` with an errno while `F_FULLFSYNC` succeeds on the same file, retry with `F_FULLFSYNC` for that errno only, which strengthens and never weakens the guarantee; state the rule in the durability descriptions in `crates/xsh-registry/src/signature/docs.rs` and `crates/xsh-registry/src/enums.rs`, and test it with the DYLD interposer in `tests/xsh/stdlib/fs_durability.xsh` returning that errno for `F_BARRIERFSYNC`. Close if none does.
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

### XSH-360 · P3 · Cleanup after a failure cancels its waits on the first signal; cleanup after a decided success does not

- **Area:** signals, cleanup
- **Where:** src/runtime/eval.rs waits_outlive_primary, service_pending_signal; SPEC 12.1
- **Problem:** Review program c3: an ordinary error starts cleanup, an errdefer runs `run sleep 1003`, a first INT kills the sleep and the errdefer fails (exit 3). After a decided success, or after a handled signal, the same wait runs to completion and only a second signal ends it. The wait rule covers a decided success and a handled signal but not a decided failure, because outcome_decided is recorded only for success and shutdown_complete is still false when the signal arrives in failure cleanup, so the first signal is handled as an ordinary cancellation of the running wait. Left as is in lane 93: the SPEC sentence covers cleanup after a handled signal or a decided outcome, a failure's outcome is already failure so status does not change (3 either way), and extending the rule needs a failure decision recorded at the same checkpoint, which the ruling did not ask for.
- **Recommendation:** Decide whether the wait rule covers all cleanup: if yes, record the outcome decision for failure as well at the scope's cleanup checkpoint and let waits_outlive_primary read it; state it in 12.1 and test with c3 for INT and TERM.
- **Fix with:** XSH-254
- **Effort:** S

### XSH-365 · P3 · Lowering one large module is quadratic in its statement count

- **Area:** lowering, performance
- **Where:** src/runtime/eval/lower.rs lower_compact_function_units_into (pass_memo: Default per function) and lower/names.rs find_imported_module_owner; src/sema/check/infer_return.rs check_body_before_callers with BTreeMap ExtractIf in publish_function_generalization
- **Problem:** For one module of 8000 procs (2 MB, generated: each proc a comprehension, a loop and a record), lowering spends most samples in AstArena::stmt_kind under compact_imported_module_owner, because the memo is rebuilt per function and each miss scans every module statement; checking spends most samples in BTreeMap<Span, Type>::extract_if per function. Cold preparation of that module takes 3.6 to 4.4 s; 16 modules of 500 procs take about 2 s.
- **Recommendation:** Keep the imported-module-owner memo for the whole pass (it depends on namespace and alias only); replace the per-function extract_if over the module-wide fact map with a per-function range.
- **Fix with:** none
- **Effort:** M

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

### XSH-377 · P3 · An unannotated value export built from a schema-typed binding through a list or a join skips the contract comparison

- **Area:** Sema, modules
- **Where:** `value_export_contracts` in src/sema/check
- **Problem:** With `let h: hs.H = {f: keep}`, `export let ul = [h]` against `ul: List[hs.G]` and `export let uj = if true { h } else { mk() }` against `uj: hs.G` are accepted statically while `.require` refuses. The direct forms (`ua = h`, a call result, a field, a record) were fixed in lane 95; the binding's schema expectation is not carried through a list literal or a join. Master behaves the same.
- **Recommendation:** Carry the binding's schema expectation through list literals and joins when deriving an unannotated export's contract.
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

### XSH-431 · P3 · Adopt native Float sort for benchmark ratios after bootstrap qualification

- **Area:** Dev tooling, performance
- **Where:** `dev/performance/core_bench.xsh` (`ascending`, `describe_floats`, `ratio_spread`) and `dev/bootstrap/xsh-runtime.lock`
- **Problem:** Current XSH sorts Float keys in IEEE 754 total order. The [native witness](https://github.com/laputa-systems/xsh/actions/runs/50370361648/job/155398323759) checks finite values, signed zeros, infinities, signed NaNs and stable equal keys. The developer bootstrap still pins `702157aa` for all three targets, where Float is not a SortKey, so the benchmark retains its insertion sort.
- **Recommendation:** Wait for the ordinary bootstrap pin to support Float sorting. Then replace insertion sort on the measured nanosecond-ratio path and match normalized before/after reports on the same samples. Integer nanoseconds divided by a positive integer denominator produce finite ratios with no negative zero; preserve semantics for wider inputs to the exported `describe_floats` helper unless separately qualified. Keep Code Mode's `select_rank`: its [Python-facing rank and whole-report witnesses](https://github.com/laputa-systems/xsh/actions/runs/50370361648/job/155398323958) preserve each signed zero at its original numeric tie rank, whereas IEEE total order places negative zero first.
- **Fix with:** none
- **Effort:** S

### XSH-433 · P3 · `require_exact` treats an optional field as required

- **Area:** Stdlib, schema
- **Where:** `require_exact` record schema checking
- **Problem:** With `type R = { a: Int, b: Str? }`, `json.decode("{\"a\": 1}")?.require_exact(R)?` fails with "missing required field b". `.require(R)` has the same defect (seen porting niceforge scripts on release 50bcdcc5). A missing key for a `T?` field should read as null, as Python's `dict.get` readers assume.
- **Recommendation:** Accept a missing key for a field whose type is optional (binding null), keep rejecting unknown keys, and add a native test for both.
- **Fix with:** root-cause
- **Effort:** S

### XSH-437 · P3 · A consumer defect test expects a stale rejection message

- **Area:** Runtime verifier tests
- **Where:** `consumer_defect_tests::named_populated_map_reaches_a_dynamic_map_only_through_a_map_contract` (the former `named_populated_map_source_must_stay_a_map_literal` was replaced in `13f41008b`, PR #196)
- **Problem:** The failing test was replaced rather than repaired: the replacement forges the parameter contract to `List[Any]` and asserts "ground producer value disagrees with its checked contract", so no forged store now passes function ownership to reach the map-literal rule. The rejection itself is covered; the map-literal rule's own message is still untested.
- **Recommendation:** Forge the IR so it passes the function-ownership check and reaches the map-literal rule, then assert that rule's message. Do not just update the expected text.
- **Fix with:** test-audit
- **Effort:** S

### XSH-466 · P3 · The IR verifier overflows its stack on a self-referential temporary

- **Area:** runtime · indexed IR verifier
- **Where:** src/runtime/eval/indexed/full/verify_schemes
- **Problem:** For `for k in [0, 1] { let m = k |> identity(_); print f"{m + 1}" }`, forging the pipeline input read (instr 5, slot 0 to 2) to read `m`'s own slot makes the verifier recurse without bound; it aborts even with a 1 GiB stack. Reproduced on 8ca6836 and with e4e63c05. Only forged IR reaches it, but a verifier must reject, not crash.
- **Recommendation:** Track the slots under proof and reject a cycle. Acceptance: a Rust test with that forged instruction gets a verification error.
- **Fix with:** root-cause
- **Effort:** S

### XSH-480 · P3 · The code mode report takes minutes in the debug build because the bootstrap runs in the interpreter

- **Area:** Bench codemode, performance
- **Where:** `bench/codemode/harness_xsh/luna.xsh` (`bootstrap`, `evaluate`) and `report.xsh`; `pyrandom.random_floats`
- **Problem:** `codemode report` and `luna-report` resample tasks 4,000 times per statistic. A 32-cell, four-condition run took 458 s in the debug build on a loaded machine; the single-condition test fixture takes 5.8 s, so the native tests cannot cover a multi-condition report. Python took seconds. The draws are fixed by `Random(7)`, so the cost is the interpreted resampling loop, not the random stream.
- **Recommendation:** Profile `bootstrap` with `xsht` timing on the 32-cell run, then batch the resampling (index lists built once per round, the mean over a slice) or move the loop to a pure helper the runtime optimizes. Keep the byte-identical goldens as the check.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-486 · P3 · Move native XSHT selection policy behind the existing typed plan

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/src/xsht/test.rs, test_id_matches and exact_set_selects_file; #275 typed planning and sharding
- **Problem:** Rust still owns CLI filtering and file-selection policy alongside the typed planning introduced by #275.
- **Recommendation:** Reuse the typed inventory and runner. Prove listing/execution agree on selector union, missing and newline IDs, explicit files and diagnostics. Preserve file pre-pruning, exact manifest revalidation and bounded discovery. Delete genuinely replaced Rust policy; stop if a second predicate or discovery pass is needed.
- **Fix with:** none
- **Effort:** M

### XSH-488 · P3 · Move both prefer-text-pattern lint recognizers into XSH

- **Area:** Agent-first XSHT
- **Where:** crates/xsht/src lint.prefer-text-pattern Rust implementation and its CLI fixtures; typed source tooling from #274
- **Problem:** Rust still implements two diagnostic-only recognizers: positional use after a typed split and the prefix-check/byte-slice idiom.
- **Recommendation:** Use only a narrow internal trusted lexer/checker projection, never a public AST expansion or second parser. Prove exact enabled/disabled diagnostic, span, suppression, escaping and Unicode parity before deleting both Rust recognizers. Stop without meaningful net Rust deletion or if enabled corpus wall time or peak RSS regresses materially.
- **Fix with:** none
- **Effort:** M

### XSH-511 · P3 · Parallel Rust runtime gate exceeds both list append CPU ratios

- **Area:** Runtime qualification
- **Where:** tests/runtime/collections.rs::list_append_forms_scale_linearly_in_allocation_and_time and top_level_list_append_forms_scale_linearly_in_allocation_and_time
- **Problem:** At 57c2e10a0 on busy x86-64 threadripper, cargo dev gate tests/libc_hygiene.rs tests/core_compat_extra/cp.rs tests/linux_priv.rs tests/runtime/coverage.rs failed both push CPU ratios at 35.4× and 40.1× for 16× the input, above the 35× bound. The identical verification integration executable passed both with --test-threads=1, including a full serial runtime:: --skip runtime::coverage:: control (218/218). This does not isolate contention from a cost regression.
- **Recommendation:** Interleave parallel and isolated controls on a quiet host. Inspect cpu_time_ns and allocation scaling for each form without changing either bound.
- **Fix with:** root-cause
- **Effort:** S

### XSH-515 · P3 · Native skip conditions still branch on provider-dependent error and stderr text

- **Area:** Tests, provider independence
- **Where:** `core/tests/test-syslog-libc.xsh` (`run_scene`), `core/tests/test-fdu-scan.xsh` (mount-namespace and root user-namespace skips), `core/tests/test-unshare.xsh` (`-T` and `--mount-proc` skip checks), `core/tests/support/dhcp_scenario.xsh` (`run_scenario`), `core/tests/test-lsns.xsh` (bind-mount skip), `core/tests/test-ping.xsh`, `core/tests/test-ping6.xsh`, `core/tests/test-tracepath.xsh`, `core/tests/test-traceroute.xsh` (ICMP socket skip), `tests/xsh/stdlib/linux_confined.xsh` (`landlock_available`)
- **Problem:** The matched promotion fixture work removed temp paths and raw messages from skip reason text and made the dd preconditions order-independent, but many skip decisions still match exact error or stderr wording (`failure.message == ...`, `"unshare failed" in ran.stderr`, `"mount /proc failed" in ran.stderr`, `"Operation not permitted" in ran.stderr`, and similar checks). A provider or wrapper that reports the same host condition with different wording can fail instead of skipping or select a different branch, so skip outcomes still depend on provider text. The fixture brief limited this change to reason text and precondition order.
- **Recommendation:** Give the relevant host boundaries structured error kinds or errno values and branch on those, keeping exact-text assertions only where the text is the tested CLI contract. Add a fixture that changes the wrapper wording and pin both stock-musl and Crabc-provider agreement for these skip outcomes.
- **Fix with:** typed-values
- **Effort:** M

### XSH-527 · P3 · A warm program hit reopens and rereads each imported source once per import edge

- **Area:** Modules, performance
- **Where:** `replay_sources` in `src/prepared_cache.rs` (the `b'a'` alias rows)
- **Problem:** On a warm hit, each manifest alias row (one per import edge) canonicalizes its path spelling, reopens the file, checks its identity and rereads its content to compare with the source already read through the `b'f'` row. iac's `validate` (40 sources, 573 KB) at iac `56b09b4` on release `a82cf23f` makes 177 opens of 39 `.xsh` sources and 370 `readlink` calls; `lib/inventory.xsh` is opened 26 times, `lib/check.xsh` 21. Release `a9b1734f` made 179 opens and 1,630 `readlink` calls. Measured with `strace -f -e trace=open,openat,readlink,readlinkat ... xsh bin/iac.xsh -- validate` after a warm-up run. Found by iac's fewer-and-faster baseline (iac `docs/roadmap.md`, FF-0); its direct `validate` wall is 60 to 80 ms.
- **Recommendation:** Check each distinct spelling once per replay: memoize the canonical path and the identity already verified for a canonical file, and compare an alias row against the module's stored `(dev, ino)` and content without reopening it when the spelling maps to an already-verified canonical path. Keep the refusals for a changed file, a different identity and a spelling that now resolves elsewhere (XSH-307). Acceptance: one open and one read per distinct source on a warm iac `validate`, the same refusals in the prepared-cache tests, and opens and `readlink` counts recorded before and after.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-531 · P3 · `par-map` collects its whole input before downstream stages see results

- **Area:** Streams
- **Where:** docs/SPEC.md 13.5 (Configuration and parallelism: the eager stage and the work-list exception)
- **Problem:** Unproven. Except for a queue piped straight into one `par-map` consumed by a `for` loop, `par-map` is an eager stage: it maps every item before the next stage receives any result. A fan-out pipeline therefore holds all results in memory and cannot overlap downstream work or stop early. No fleet consumer has yet been shown to pay for this.
- **Recommendation:** First find a Buildlib or repomod pipeline that pays for the eager stage and measure the cost. If one does, make `par-map` stream results to the next stage with a bounded in-flight window for backpressure, keep its result order and error rules, and prove parity with the eager stage on the existing `par-map` tests.
- **Fix with:** make-it-fast
- **Effort:** M

### XSH-532 · P3 · lint.prefer-inferred-variant suggests an unqualified imported variant that check rejects

- **Area:** Lint
- **Where:** src/lint (the prefer-inferred-variant rule); repro: module `boot` exports `enum Boot { Direct, Firmware(FirmwareFiles) }` and `pure pick(boot: Boot)`; a caller with `use boot` writes `boot.pick(boot.Firmware(firmware))`
- **Problem:** In a module that does `use boot`, `xsht lint` warns lint.prefer-inferred-variant on `boot.pick(boot.Firmware(firmware))` (qualifier the expected type makes redundant). Applying the suggestion, `boot.pick(Firmware(firmware))`, fails `xsht check` with err[check.unresolved-call]: unresolved pure function call `Firmware`. Reproduced on pinned xsh 70790e88 and release-c0f6d096. Consumers (found in laputa LAP-124) must ignore or suppress a warning whose fix does not compile.
- **Recommendation:** Make the rule fire only where check resolves the unqualified variant from the expected type (a constructor call argument whose parameter type is an imported enum is not one today), or make check resolve it there; add a lint test pairing the warning with a check of the rewritten source.
- **Fix with:** none
- **Effort:** S

### XSH-535 · P3 · `lint.unused-local` flags a parameter used only as a `< input` redirect

- **Area:** Lint
- **Where:** lint.unused-local read tracking for redirect operands; repro on release 50bcdcc5
- **Problem:** In `proc feed(input: Path) -> Result[Int] { run cat < input\n Ok(0) }`, `xsht lint` warns `unused local variable input`, although the redirect reads it and the script runs. Scripts must suppress or restructure correct code.
- **Recommendation:** Count a bare redirect operand as a read of the binding, with a lint test.
- **Fix with:** none
- **Effort:** S

### XSH-536 · P3 · No cryptographic random source

- **Area:** Stdlib
- **Where:** `random.bytes` (documented as non-cryptographic); niceforge scripts/dogfood-ci.mjs uses crypto.randomBytes for tokens
- **Problem:** XSH has no CSPRNG, so scripts that mint tokens, nonces or secret file names (niceforge's dogfood-ci.mjs) cannot be ported without shelling out to another tool.
- **Recommendation:** Add `random.secure_bytes(n)` backed by getrandom(2) on Linux and getentropy on macOS, failing rather than falling back.
- **Fix with:** none
- **Effort:** S

### XSH-537 · P3 · `process.run` and `process.spawn` accept `umask:` only on Linux

- **Area:** Stdlib, process
- **Where:** process.run/process.spawn umask option; niceforge scripts/dogfood-ci.mjs runs children under umask 077 on macOS
- **Problem:** The `umask:` option is rejected on macOS, so a portable script cannot start a child with a private umask; it blocks a faithful macOS port of niceforge's dogfood-ci.mjs.
- **Recommendation:** Support `umask:` on Darwin in the child setup path (posix_spawn has no umask attribute, so set it in the pre-exec path the Linux backend uses), with a test on both platforms.
- **Fix with:** none
- **Effort:** S

### XSH-541 · P3 · `lint.redundant-tail-return` turns `return .Variant` into a line the parser joins to the previous one

- **Area:** Lint, parser
- **Where:** lint.redundant-tail-return; leading-dot continuation in the parser; repro on release 50bcdcc5 (found by the repomod language-inventory lane)
- **Problem:** In `pure classify(path: Str) -> Role { return .Oracle when path.ends_with(".py")\n  return .App }`, lint warns `tail return can supply its value implicitly`. Removing it as advised leaves `.App` on its own line, which the parser reads as a method chain on the previous line's `path.ends_with(".py")`, so check fails with check.field-access (field access requires a record-like value) and check.missing-return. Following the lint (or `--fix`, if it applies this rule) breaks valid code.
- **Recommendation:** Suppress the lint when the tail value starts with `.` after a statement line, or make the parser stop a leading-dot continuation after a `return ... when ...` statement. Add the repro as a lint and parser test.
- **Fix with:** none
- **Effort:** S

### XSH-544 · P3 · Spawned children always get /dev/null stdin

- **Area:** Stdlib, process
- **Where:** spawn / process.command_argv / unix.spawn_process_group stdin handling; release 50bcdcc5
- **Problem:** Every spawn form connects the child's stdin to /dev/null, so an interactive supervisor cannot pass its terminal stdin to a child the way Node's stdio: 'inherit' does.
- **Recommendation:** Add `stdin: .Inherit` (or accept the parent's stdin) to process.command_argv, honored by spawn and spawn_process_group, with a test.
- **Fix with:** none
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

```xsh
const boundary = rx"\bfoo"
const word = rx"^\w$"
const space = rx"^\s$"
print (json.encode([boundary.matches("éfoo"), word.matches("é"), space.matches("\u{a0}")])?)
```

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

### XSH-342 · P4 · A driver let in a nested block records its slot under the enclosing scope

- **Area:** Runtime, evaluator, resources
- **Where:** `declare_slot` and `slot_outlives_context_scope` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`; the `ImmediateRow::Let` arm of `run_immediate_rows` and the `CallStore::Let` arm of `run_call_row`
- **Problem:** From the first review of lane 90, read against `a8af81e72`; not run. `declare_slot` records `self.evaluator.current_scope_id()` as the slot's scope. A nested block the driver runs pushes no `FrameWork::Statements` record or scope, so a `let` in it is recorded under the enclosing block's scope, where frames record it under the nested block's. `slot_outlives_context_scope` compares that scope against the statement records above the latest context scope. Admission keeps context scopes and scope-owning work off the driver, so no wrong answer is known; the invariant is implicit.
- **Recommendation:** Either record the scope frames would (the nested block's) or state in `immediate_rows` that admitted bodies never contain a context scope, and add a verifier test that rejects one. Add a default-against-forced-frames test with a `let` in a nested driver block followed by a context scope in the enclosing block.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** S

### XSH-349 · P4 · Path.exists with an argument misses the PathExists row

- **Area:** Evaluator, performance
- **Where:** the name == "exists" && args_vec.is_empty() guards in src/runtime/eval/lower/calls.rs
- **Problem:** Only the no-argument call lowers to the checked PathExists row; exists(follow_symlinks: false) takes the generic host-method route. Unmeasured, and a rare spelling.
- **Recommendation:** Measure; if it matters, carry follow_symlinks in the row.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-353 · P4 · net.download and net.upload cannot truncate an oversize body

- **Area:** Standard library, net
- **Where:** truncate_body in crates/xsh-net/src/lib.rs (h12_collect_response, h12_write_download_response) and net_download_from_record, net_upload_from_record in src/runtime/eval/modules/net.rs
- **Problem:** XSH-237 gave net.request, net.request_many and net.start truncate_body, as the owner ruled for the request calls. net.download still fails an over-limit body as net-body-limit and keeps neither status nor headers, and net.upload fails the same way though it returns no body. The download response has no body field to hold a cut body and no truncated field.
- **Recommendation:** Decide whether net.download should write the first max_body_bytes to the destination and report truncated: true (a partial file under an atomic rename needs a ruling), and whether net.upload needs it at all; add the field to those responses only with the option.
- **Fix with:** api-surface-and-module-boundaries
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

### XSH-368 · P4 · Shared module fact rows: later-import-wins and collect-yield removal have no reachable input

- **Area:** Checker, tests
- **Where:** `BodyFactRows`/`publish_rows` in src/sema/check/compact.rs; `cached_module_rows_replay_against_a_grown_arena_and_match_full_publication` in src/sema/check/module_record.rs
- **Problem:** XSH-236 asked for two imports that publish facts for the same row. The new test asserts every module record names spans of its own source only, so within one load no two imports name the same row (generic helpers called from two modules do not change that). The later-wins ordering and the `collect_yields` removal in `publish_rows` therefore have no test input and may be dead.
- **Recommendation:** Decide whether imports can ever overlap (for example one module checked under two args domains in one load). If not, simplify publish_rows to plain insertion and drop the removal; if so, add the input that reaches it.
- **Fix with:** none
- **Effort:** S

### XSH-371 · P4 · A list built by `map` at a module contract type is refused as `expected List[Module], found List[Module]`

- **Area:** Sema, modules
- **Where:** expectation of a `map` callback result against a `List[Contract]` annotation in `src/sema/check`
- **Problem:** `type C = module { export pure value() -> Int }; use plugin; let ms: List[C] = [1] |> map { plugin }` is refused with `check.type-mismatch` `expected List[Module], found List[Module]`, though `plugin` exports `value() -> Int` and `let ms: List[C] = [plugin]` is accepted. The contract names no schema. Base `a8af81e72` behaves the same. The same holds for a generalized helper that builds a list, `pure wrap(x) { [x] }; let ms: List[C] = wrap(tuner)` (`inferred types disagree`, `expected List[Module], found List[Module]`), so such helpers are refused for honest modules too; no wrong-schema module gets through them.
- **Recommendation:** Check the callback's result against the list's item type as a list literal's items are, so the module's exact type meets the contract. Failing test first in `tests/xsh/module-contract-types.xsh`.
- **Fix with:** root-cause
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

### XSH-420 · P4 · Abrupt process death may leave a staged cleanup marker

- **Area:** stdlib, filesystem
- **Where:** `write_marker` in `dev/leases.xsh`.
- **Problem:** `Path.write_new` is available for exclusive name creation and refuses an existing entry, including a dangling symlink. The lease marker deliberately stages and syncs its full contents before a no-replace rename, then syncs the directory. It removes the unpublished sibling on ordinary pre-publication errors when cleanup succeeds.
- **Recommendation:** Abrupt death before rename may leave a staged sibling. Verify whether these siblings need reclamation and, if so, test cleanup without deleting an active writer's stage or weakening atomic publication, no-clobber behavior, or durability. A direct `Path.write_new` would expose the name before its contents are complete and is not a substitute.
- **Fix with:** none
- **Effort:** S

### XSH-422 · P4 · A held FsLock cannot read or write the file it locks

- **Area:** stdlib, filesystem
- **Where:** `fs.lock` and `FsLock` (only `path` and `shared` are readable); `mark_cleanup_unresolved` in `dev/leases.xsh`
- **Problem:** The util-linux lease writes its cleanup fence into the lease file it holds. Python wrote through the locked descriptor (`os.pwrite`, `os.ftruncate`, `os.fsync`), so the text always reached the locked inode. XSH can only write by path, which opens the name again; if the name were replaced after the lock was taken, the fence would go to the new file while the old inode stays locked. The port checks the device and inode after it locks, but cannot close the window before the write.
- **Recommendation:** Give `FsLock` positional write, truncate and sync methods that act on its descriptor, or let `bytes.write_at` and `Path.truncate` take a held `FsLock`. Then make `mark_cleanup_unresolved` write through the lock.
- **Fix with:** none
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

### XSH-471 · P4 · Keep Python-port text compatibility only where native semantics differ

- **Area:** stdlib · text
- **Where:** `dev/performance/census.xsh` and Python compatibility in the Code Mode harness
- **Problem:** XSH now documents and tests `Bytes.decode_lossy()`, `Str.trim_end()`, `Str.ord()`, and `Float.format(precision: …)`. The census still replaces invalid bytes one by one; native lossy decoding instead emits one replacement for a valid prefix of an interrupted multibyte sequence. The Code Mode compatibility trim includes Python's U+001C–U+001F whitespace, which native `trim_end()` does not remove.
- **Recommendation:** Preserve both observable behaviors unless the owning consumer explicitly changes its output contract. Use the native methods where their behavior already matches.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-474 · P4 · dev/performance retains Python only as an independent core benchmark comparator

- **Area:** dev tooling · performance harnesses
- **Where:** `dev/performance/core_reference.py` and `dev/performance/core_bench.xsh`
- **Problem:** `core_reference.py` holds the standard-library Python rows that `core_bench --comparators` measures XSH against. Python is the subject of the measurement, not glue; the harness also uses `python3 -I` to record the interpreter version. The other Python file was a byte-checked excerpt of Laputa's former `bench/scenario.py` used by the matrix mutant tests. XSH PR #589 ported that fixture to `oracle_mutants/service_oracle.xsh`; `matrix.xsh` now checks it against Laputa's native `bench/scenario_lib.xsh`.
- **Recommendation:** Keep the independent Python reference workload and version probe for as long as the comparator set includes Python. Revisit both together if that comparator is retired.
- **Fix with:** dead-code-archaeology
- **Effort:** S

### XSH-476 · P4 · Qualify a native child peak RSS measurement for the consolidation harness

- **Area:** stdlib · process
- **Where:** `dev/performance/consolidation_harness.xsh` (`max_rss_bytes`, `resource_scope`); `Status.usage()`; `bench/consolidation/README.md`
- **Problem:** On Linux, raw wait RSS can include the XSH launcher's high-water mark. It is not equivalent to the dedicated `/usr/bin/time` child's peak in the consolidation comparison; keep that comparator until a native measurement is qualified. Progress: #548 records child CPU time in both benchmark harnesses and keeps raw wait RSS separate as `status_max_rss_bytes`. Untimed and deadline-killed runs do not claim completed-child CPU.
- **Recommendation:** Demonstrate an equivalent child peak using a high-RSS launcher, a small child, and a child that touches a large allocation. Compare against the existing dedicated Linux samples before removing the wrapper. Keep the original CPU and output/effect checks; neither raw wait RSS nor aggregate tree memory is a substitute.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-491 · P4 · A TCP listener leaves HTTP fixture scripts to parse requests by hand

- **Area:** stdlib net
- **Where:** `xsht api module:net`, `tests/xsh/stdlib/net_sockets.xsh`
- **Problem:** net.listen accepts TCP connections and net.request is a client. Porting a node:http createServer fixture needs request framing and response writing even for a loopback test.
- **Recommendation:** Identify the minimal HTTP fixture operations shared by existing loopback tests and expose a bounded helper. Test fragmented requests and oversized headers with a local client.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-495 · P4 · XSH has no locale-aware string collation

- **Area:** stdlib · strings
- **Where:** string comparison and sort; TypeScript porting guide's `localeCompare` row
- **Problem:** XSH compares strings by code point only. `["ä", "z"]` sorts as `["z", "ä"]`, while Node's `localeCompare` and `Intl.Collator` sort it as `["ä", "z"]` and follow the locale: under `LC_ALL=da_DK.UTF-8`, Node orders `"aa"` after `"z"`. Scripts that sort human-facing text with `localeCompare` cannot be ported with identical output. The usr skills port (usr #196, 2026-12-15) worked around this by restricting IDs to `^[a-z0-9][a-z0-9-]*$`, where code-point and locale order agree.
- **Recommendation:** Decide whether XSH needs collation at all. Most fleet ports sort machine identifiers, where code-point order is the better contract. If it does, add an explicit collator (a locale argument and no dependence on ambient `LC_*`) backed by a vetted Unicode collation implementation, with tests for accents, the Danish `aa` rule and stability. Until then, the guide tells porters to pin code-point order and restrict the input alphabet.
- **Fix with:** architect
- **Effort:** M

### XSH-516 · P4 · Qualify native skip reasons on hosts that trigger them

- **Area:** Tests, provider independence
- **Where:** `core/tests/test-gnu-chown.xsh`, `core/tests/test-dhcp-reference.xsh`, `core/tests/test-ping.xsh`, `core/tests/test-tracepath.xsh`, `core/tests/test-uu-rm.xsh`, `core/tests/support/util_linux.xsh`, `tests/xsh/stdlib/fs_write_mode.xsh`
- **Problem:** [#731](https://github.com/laputa-systems/xsh/pull/731) replaced host-specific text in these reasons with fixed strings and kept the details on captured stderr. Its DHCP control produced the same reason when either reference tool was absent. In a later [paired Crabc/musl run](https://github.com/joshuarli/crabc/actions/runs/50409147603), both providers agreed on outcomes and skip reasons for all 17,780 native test IDs per architecture. The named chown, loopback, deep-directory, mode-bit and representative util-linux cases passed rather than exercising the changed skip branches; DHCP skipped earlier for lack of real root.
- **Recommendation:** Exercise the fixed reasons under the same missing-capability conditions with each provider, and vary the relevant host details where practical. Verify that the reason stays fixed and the captured stderr still distinguishes the conditions.
- **Fix with:** none
- **Effort:** S

### XSH-538 · P4 · `fs.lock` creates a missing lock file with the process umask and takes no mode

- **Area:** Stdlib, fs
- **Where:** `fs.lock` (src/modules/fs.rs); niceforge scripts/test-controller-pilot.xsh works around it with write_new then chmod
- **Problem:** A script that needs a 0600 lock file must create it with `write_new`, `chmod` it, then lock it, which leaves a window where the file has the umask's mode.
- **Recommendation:** Add `mode:` to `fs.lock`, applied with O_CREAT so the file is created private.
- **Fix with:** none
- **Effort:** S

### XSH-539 · P4 · `xsht test` exposes `ctx.xsh_bin` only when CARGO_BIN_EXE_xsh is set

- **Area:** xsht
- **Where:** xsht test context `ctx.xsh_bin`; niceforge tests/xsh run under a released xsht
- **Problem:** Consumers running a released xsht outside Cargo cannot get the interpreter path from `ctx.xsh_bin`, so their tests find xsh through their own launcher instead.
- **Recommendation:** Default `ctx.xsh_bin` to the xsh shipped beside the running xsht (or current_exe's sibling), keeping the environment override.
- **Fix with:** none
- **Effort:** S

### XSH-540 · P4 · `FsRoot.mkdir(mode:)` clears an inherited setgid bit

- **Area:** Stdlib, fs
- **Where:** `FsRoot.mkdir` mode handling; usr tools/worktree-prepare `private_dir` works around it
- **Problem:** mkdir(2) under a setgid directory keeps the setgid bit on the new directory; XSH's `mkdir(mode:)` drops it (apparently by applying the mode with chmod afterwards), so group-shared trees lose group inheritance.
- **Recommendation:** Pass the mode to mkdir(2) and let the umask apply, or preserve S_ISGID when chmodding a directory created under a setgid parent; test under a setgid parent.
- **Fix with:** none
- **Effort:** S

