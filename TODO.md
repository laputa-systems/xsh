Prefix: XSH
Next: 633

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-630 · P2 · Every release ships the runtime twice, as `xsh` and as `xshi`

- **Area:** Release, binary size
- **Where:** `crates/xshi`, `dev/targets.xsh`, `dev/release.xsh`, `docs/RELENG.md` (Size record); Laputa's seed and image, usr's and other consumers' locks
- **Problem:** `xshi` was a 46 KB stub until `5ccfb8e02` (2026-12-20). It is now a complete program of 34,793,112 bytes beside the 33,492,504 bytes of `xsh` (x86_64 Linux, `4a325019f`), and both contain the same runtime. The x86_64 archive grew from 22.1 MB to 34.1 MB, and a system that installs both holds about 33 MB twice.
- **Recommendation:** Build one executable that acts as `xsh` or `xshi` by the name it was started with, and install the second name as a link. Keep `xsht` apart, because it alone has the test seams. `xshi` is built today without `ssh` and without the Bun allocator, so measure its startup, memory and behaviour before and after. Keep the published asset names until every consumer's lock has moved. Start once the open issue lanes have landed.
- **Fix with:** reference-parity
- **Effort:** M

### XSH-149 · P2 · The whole-project paranoid kernel recheck exceeds its time cap

- **Area:** Formal
- **Where:** `formal/scripts/fresh.xsh:5-7` (`WALL_LIMIT_MS`, `PARANOID_WALL_LIMIT_MS = 1620000`), run log from the EFF-LATTICE integration on 2026-11-21
- **Problem:** After a clean build (298 jobs), the bundled lean4lean paranoid check of all 35,093 project declarations ran past its 1,620-second cap on one 4-CPU Lean slot and was terminated. Several decode certificates take 1-4.5 s each in lean4lean (`actual_scoped_facts_are_checked` 4.0 s, `scoped_fixture_accepted` 4.6 s). The plan requires every production proof root to pass a separate fresh kernel recheck, and G10 runs it over the whole root import, so the fixed gate cannot pass as the project grows. An exceeded cap is inconclusive evidence, not a pass.
- **Recommendation:** Recheck each closed root's import closure (`leanchecker --fresh <module>`) as the per-closure gate. Size the whole-project paranoid run from a measured baseline: give it its own budget within the plan's 45-minute clean-room cap, or run the paranoid kernel with more threads in a dedicated slot. Record the measured time per run, and treat certificate-heavy modules as the first optimization target.
- **Fix with:** make-it-fast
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

### XSH-483 · P2 · A prepared-cache first hit and a cold preparation spend most of their time in the full verifier

- **Area:** Prepared cache, IR verifier, performance
- **Where:** `src/runtime/eval/indexed/full/program_image.rs` (image decode), `FullVerifier` in `src/runtime/eval/indexed/full.rs`
- **Problem:** Stages 0-3 of the [RFC](docs/rfc/XSH-483-proof-carrying-prepared-images.md) landed: an entry, module or unit image runs the full verifier on its first hit, and every later hit runs the structural verifier and trusts the persisted proof. The full verifier's own cost remains for a cold preparation and a first hit, and decode is now most of a later hit.
- **Recommendation:** Stage 4: allocation work in `VerificationTables`, `MaterializedTypes` and `verify_schemes`, which helps cold preparation and first hits. Stage 5: decode cost (lazy or zero-copy sections), in its own RFC if needed. Qualify on native macOS arm64.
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
- **Measured (release build of 2a979eba1, `instructions:u`, busy host, 20,000 calls, loop cost subtracted):** scalar about 120; `proc leaf(n) -> Result[Int]` with `?` 5,200; the same through a local 10,700 and through a record field 11,000; a proc whose body is one leaf call 14,400; a body with a one-item loop 14,200; a three-field record 3,800. A real workload that pays this is the Rust lexer in `dev/source_metrics.xsh`: `dev/ratchets.xsh check` makes 27.1 million pure calls, none on the scalar route, in 1,285 G instructions. 11.3 million of them are `ident_part`, a body that calls the leaf `ident_start`, and the wrapper alone adds 7,500 instructions a call, about 85 G or 7% of the run. No fleet `pure` takes a callable, so calls through a value come last.
- **Recommendation:** Start with a body that only calls leaves, the `ident_part` shape. Let a body that contains calls start as a leaf and give it a scheduler record only at the first row that needs one. Resolve a call through a local or a record field on the row path as a static call is. For records, what remains is the per-field check and storage steps. Do not add argument types to the scalar plan. Native recursion is ruled out by the native stack depth.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-221 · P3 · cargo dev gate loses test binaries that earlier cases in the same run built

- **Area:** Build tooling
- **Where:** product observation in dev/gates.xsh (`ExecutionError.ProductUnavailable`); kache cargo-gc collection, which runs after each gate cargo step (`Collected N stale units ... in target/aarch64-apple-darwin/debug`)
- **Problem:** On macOS arm64 (2026-12-05, branch feat/callback-completion at d392ddcd8, worktree target dir), `cargo dev gate <changed paths> --status` after a full selected run reports cases that passed in that run as `stale (product unavailable: target/aarch64-apple-darwin/debug/build/<crate>/<hash>/out/<binary>: ExecutionError.ProductUnavailable)`, for example test-core-unit, test-ambient-fs-policy and test-ssh-unit, while their neighbours stay current. The gate's cargo steps print kache collections; one removed 427 units (870 MiB). A large change scope therefore cannot finish green in one run; the lane reran the stale cases separately. Landed: PR #555 retains a checkout-scoped hard link to each passed Cargo harness so status can verify its digest and mode after collection. A Linux fixture verifies that both cases stay current after simulated eviction and that changed evidence is still stale. It did not exercise Kache on macOS.
- **Recommendation:** Qualify macOS arm64 with normal Kache collection enabled. Run two Rust harness cases in one gate (for example, test-core-unit and test-ambient-fs-policy), verify that the later Cargo step evicts the first original executable, and confirm both cases show current in that scope's `--status`. A run without an observed eviction does not qualify the original incident.
- **Fix with:** root-cause
- **Effort:** M

### XSH-235 · P3 · Model which store an unchecked payload read indexes

- **Area:** Formal model, indexed IR, safety
- **Where:** `DecodeContext::for_payload` in `src/runtime/eval/indexed/full/decode.rs`; the raw-id functions `instruction_id`, `pattern` and `block_id` beside it
- **Problem:** Verified string and span fields are read without bounds checks. Every such read now indexes the payload's own store, and takes its proof flag from that payload, so a payload from another store can no longer index the wrong one. No model states this rule, and no test ties the code to it.
- **Recommendation:** State in a focused Lean model that an unchecked read decoding a payload indexes that payload's store, and that the proof flag comes only from a verified store. Add a production-correspondence test of that boundary, including the raw-id functions. Broad Lean expansion stays paused.
- **Fix with:** none
- **Effort:** M

### XSH-274 · P3 · A regular expression match over a large text holds a deadline or signal until it returns

- **Area:** Runtime, liveness
- **Where:** `linear_search` in `third_party/regex-lite/src/pikevm.rs`; the regex methods in `src/modules/regex.rs`
- **Problem:** The matcher runs to its end whatever the deadline says. It reads about 24 MB/s (`Regex.find` over 92 MB took 3.8 s, `Regex.replace` 3.2 s, both past a 5 ms deadline), so a 100 MB text overshoots by about 4 s. The matcher is owned code, and a host that runs agent programs relies on the deadline to bound them. The text builders (`Str.replace`, `Str.split`, `List.join`, `json.encode`) stay as SPEC 10.4 documents: one call is not interrupted, and the deadline is noticed when it returns.
- **Recommendation:** Give the matcher the bounded polling that pipeline stages use, end the call with the same deadline or signal failure, and name regular expressions as the exception in SPEC 10.4. Compare instruction counts on short matches before and after.
- **Acceptance:** A match over 100 MB ends within 100 ms of a 5 ms deadline and of a signal, and short matches cost no more instructions beyond noise.
- **Fix with:** root-cause, lifecycle-concurrency
- **Effort:** M

### XSH-313 · P3 · Forged cached IR passes the verifier in three places and is caught only at run time

- **Area:** Runtime, IR verifier
- **Where:** `slot_holds_plain_data` and `verify_slot_writer` in `src/runtime/eval/indexed/full.rs`; `ProducerDemand`, `GroundProducerIndex::new_with_types` and `verify` in `full/verify_schemes/producers.rs`
- **Problem:** The verifier does not prove some facts of a stored image that no checked program can violate. A forged image can only be written by the owner of the 0700 cache directory, and every case below is caught by a later check or changes only a span or a scope, so these are gaps in the proof and not unsafe reads. A plain slot type fact with a stream, module, callable or handle writer, and a write to a driver local outside its declaring block in a program that needs the ground producer proof, are now refused. Left: (1) A positional argument with a path literal of the wrong path type is accepted when the call result is not demanded. (2) A program with no demanded operation skips the ground producer proof, so the arguments of an inlined call are not proved against its parameters, and the block check of driver locals does not run. (3) `declare_slot` records a `let` in a nested driver block under the enclosing scope; admission keeps context scopes off the driver, so no wrong answer is known.
- **Recommendation:** Demand the producer proof for a ground call argument whose parameter is validated, bounded or schema-bearing. Lowering and the verifier decide the demand separately and must change together, and the proof then runs for programs that skip it today, so first check that it refuses no valid program and measure verification on the Laputa rows. Add one forged-store test for each case.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-354 · P3 · Verify that non-Linux FIFO copies can cancel before the first peer opens

- **Area:** fs, signals
- **Where:** `src/modules/fs/prims.rs`, `copy_file_unnamed`, before transfer on non-Linux hosts.
- **Problem:** [#583](https://github.com/laputa-systems/xsh/pull/583) made Linux wait for the first FIFO peer without blocking signal cancellation. The source-built Linux test covers INT and TERM while either the writer or the reader is absent. The non-Linux open path is unchanged; the first-peer stall has not been reproduced or ruled out there.
- **Recommendation:** Reproduce on a supported non-Linux host with no source writer and no destination reader. Verify INT and TERM terminate the copy without replacing the destination; if necessary, make the first-peer wait interruptible while preserving empty-stream and ordinary transfer behavior. A write that blocks after a reader has already connected is outside this ticket.
- **Fix with:** XSH-252
- **Effort:** S

### XSH-383 · P3 · Decide whether non-loop stream pulls owe the error effect

- **Area:** sema
- **Where:** src/sema/check/stmt.rs check_stream_pull_failure; SPEC 8.3
- **Problem:** A for or comprehension source over a fallible stream needs the error effect and a Result context, but a pipeline, .collect(), zip, flat-map stream or archive stream argument over the same stream does not: a `[]` stream producer or a pure List function can pipe a fallible Stream parameter and fail its call. Tests pin the pipeline transport (lint2-recovery, effect-replay, lowering-coverage, checker-control-flow take(0) in try, and lib tests typed_pure_pipeline_collector_preserves_observed_stream_failure and in_place_methods_require_a_synchronous_receiver_and_operands).
- **Recommendation:** Pick one effect rule for every pull: either loops transport like pipelines, or pipelines owe `error` like loops, and migrate the pinned tests deliberately.
- **Fix with:** none
- **Effort:** M

### XSH-537 · P3 · `process.run` and `process.spawn` accept `umask:` only on Linux

- **Area:** Stdlib, process
- **Where:** process.run/process.spawn umask option; niceforge scripts/dogfood-ci.mjs runs children under umask 077 on macOS
- **Problem:** The `umask:` option is rejected on macOS, so a portable script cannot start a child with a private umask; it blocks a faithful macOS port of niceforge's dogfood-ci.mjs.
- **Recommendation:** Support `umask:` on Darwin in the child setup path (posix_spawn has no umask attribute, so set it in the pre-exec path the Linux backend uses), with a test on both platforms.
- **Fix with:** none
- **Effort:** S

### XSH-557 · P3 · An unannotated empty list in a script block reaches lowering without an element type

- **Area:** Checker · lowering
- **Where:** `src/sema/check/local_inference.rs` (empty-list origins, use tracing), the `.len()` case in `src/sema/check/method.rs`, tests in `tests/xsh/local-inference.xsh`
- **Problem:** A function body reports `check.local-inference` when no use fixes the element type of `var x = []`, or accepts the use. A script-level binding follows one use at a time instead, so a use the tracing does not know passes the checker and fails in lowering with `compact.indexed-build`. Witnesses on e693503b0, each with `var x = []` inside a script-level `if`, `for`, `while` or `match`: `[v for v in x].len()`, `(x |> collect()).len()`, `(x |> where true |> collect()).len()`, `x[0..0].len()`, `(x + x).len()`, `[@x].len()`, `[x].len()`, `{a: x}` as a map, `(if true { x } else { [] }).len()` and `(collect { yield x }).len()` report that a ground method has no receiver contract; `[@x, 1]` reports that a list splice disagrees with its element contract; `let z: List[Int] = x` reports that a checked value input has no producer contract. At the top level of a script, also after `x += [1]`: `x + [1]`, `[1] + x`, `[x] + [[1]]`, `if true { x } else { [1] }`, a `match` with such arms, `[1].extend(x)`, `z += x` and `collect { yield x }`. The same uses inside a function pass or get the proper diagnostic. An annotation, `var x: List[Int] = []`, avoids all of them.
- **Decision (2026-12-24):** A script binding follows the function rule: an empty list whose element type no use fixes is refused with `check.local-inference` and asks for the annotation. The inert, shadowed and inferred-global cases that tests pin today keep their results. Accepting an always-empty list was rejected because it hides the likely mistake, a list nobody fills.
- **Recommendation:** Do not add another traced use: the list above has no end. Give a script binding the local inference a function binding has, and delete the origin tracing. Before migrating, count the scripts the refusal newly rejects over XSH's own sources and the fleet consumers, and make the change on its own branch. Publishing `List[Unknown]` for the nested binding instead would break the nested uses that work now.
- **Fix with:** root-cause
- **Effort:** L

### XSH-622 · P3 · A static module with a generic export is refused at load in generic bodies, copied bindings and schema-valued contracts

- **Area:** Checker, verifier
- **Where:** `materialize_static_contract_binding` in `src/sema/check/callable_contract.rs`; `require_static_module_receiver` and `request_static_module_receivers` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** `docs/SPEC.md` 4.9 accepts a static import wherever a contract type takes it, and declared receivers convert it. With `wg.xsh` holding `export pure wrap(x) { x }` and `type C = module { export pure wrap(x: Int) -> Int }`, the checker accepts these forms and the program is refused at load (rerun on 2026-12-24): `let m: C = wg` in, or `g(1, wg)` to, a function with an unannotated parameter (`generic expression is outside the supported parameter projection path`); `pure g(y) -> C { let _ = y; wg }` (`generic body return does not match its scheme return`); a copied binding, `let g = wg`, then `let m: C = g`, and a contract naming a schema with a default, such as `kinds.Port` with `port: Int = 80` (both `ground producer value disagrees with its checked contract`); and an `exact module` contract as a return type (`value materialization has incomplete or inconsistent owned evidence`). A branch that joins `wg` with a value of type `C` now runs, in a `let` and in a return.
- **Recommendation:** Record module plans in generic bodies with evidence owned by the scheme, and follow a copied binding to its import when the checker records the plan. Keep the rule that an exact type never vouches for a plan, since the plan's own destination is exact.
- **Fix with:** architect
- **Effort:** L

### XSH-293 · P4 · An export mixing a generic schema parameter with a plain record parameter loses parameter widening on the plain one

- **Area:** Modules
- **Where:** `checked_callable_matches` and `specialize_module_callable` in `src/runtime/eval/lowered_run/module_utils.rs`; `export_callable_aliases` in `lowered_run.rs`; `schema_invocation_matches` in `full.rs`
- **Problem:** Reproduced on `a8af81e72`: `mixed.xsh` exports `mix(payload, r: A) -> Int` (`A = {a: Int}`, `payload` generalized) and `mono(payload: Str, r: A) -> Int`; `.require` accepts `mono(payload: Str, r: Wide)` (`Wide = {a: Int, b: Int}`) and `mono(payload: Str, r: Any)` but refuses both for `mix` (`the export is generalized and has no instance for the contract's ...`, then `does not satisfy the contract's schema declarations`). Two causes: `CheckedCallableContract::instance_evidence_with` constrains each parameter of a generalized export to equal the contract's, and `specialize_module_callable` in `src/runtime/eval/lowered_run/module_utils.rs` both constrains each parameter to equal and declines any export whose parameter names a schema when no retained-schema requirement applies, so no instance exists to run. Lane 95 tried the comparison side (ground rule for a closed-ground parameter in `instance_evidence_with`); the runtime then still had no instance, and accepting statically alone would split the static and `.require` routes, so the change was withdrawn. Without widening the two routes agree (`test_a_generic_export_with_a_record_parameter_runs_alike_on_both_routes`). A widened static plan also needs `module_node` in `materializations.rs`, which requires the plan's signature to equal the contract's, to change with it.
- **Recommendation:** Apply the callable export rule (`contract_parameter_fits`) to each closed-ground parameter of a generalized export in both `instance_evidence_with` and `specialize_module_callable`, and let `specialize_module_callable` build an instance whose closed-ground parameters keep the export's own schema when no requirement applies (the call checks the argument against it). Failing test first in `tests/xsh/module-contract-parameters.xsh` with the programs above, static and `.require` routes alike.
- **Fix with:** single-source-of-truth
- **Effort:** M

### XSH-623 · P4 · The formal project is still on Lean 4.35

- **Area:** Formal, build
- **Where:** branch `dot/xsh-lean-4-37-1` (closed #855); [aeneas #8](https://github.com/laputa-systems/aeneas/pull/8)
- **Problem:** The branch locks Lean 4.37.1 with Buildlib and its installer works on both architectures. Two checked-in receipts (`impl.arith.checked_int_binary`, `impl.duration.checked_duration_binary`) are bound to 4.35.0, some proofs need changes for the new Lean API, and lint follows the pinned Buildlib module and reports 142 warnings.
- **Blocked by:** laputa-systems/aeneas#8
- **Recommendation:** Qualify the Aeneas fork on 4.37.1, regenerate both receipts by replaying the proofs, then rebase the branch work onto master and run the full Formal gate.
- **Fix with:** none
- **Effort:** M

### XSH-631 · P2 · Command execution has no native child identity policy

- **Area:** Process execution · Laputa xinit
- **Where:** `Command`, `process.command_argv`, `process.run`, `process.spawn`, `unix.exec`, and the process-group/logging/notify spawn variants; `core/su.xsh` and `unix.set_credentials` are existing identity primitives.
- **Problem:** Laputa service modules cannot express the equivalent of OpenRC's command_user on the command itself. They invoke a separate su applet or a launcher. Changing the supervisor's own identity is not an option.
- **Recommendation:** Design one typed, opt-in child credential policy for Command, shared by the supported launch paths. Reuse existing account/group lookup and credential mechanics; keep name resolution and service defaults in ordinary XSH where possible. Define primary and supplementary groups, environment/cwd behavior, failure reporting and unsupported-platform behavior explicitly. Do not change ambient defaults or silently run as the caller when a requested identity cannot be applied.
- **Acceptance:** In isolated Linux fixtures, assert the requested real/effective/saved IDs and supplementary groups, unchanged parent credentials, explicit failure for invalid identities, preserved argv/env/cwd and exit/signal behavior, and compatibility with process-group/log/notify spawning. Prove the existing su and default command behavior unchanged. Document platform limits and coordinate adoption with LAP-177.
- **Fix with:** architect, os-boundaries
- **Effort:** M

### XSH-632 · P3 · PID1 event waiting cannot observe readiness descriptors directly

- **Area:** Unix process events · Laputa xinit
- **Where:** `unix.wait_pid1_event` and the process-group notification-fd spawn path; Laputa `xinit/docs/SUPERVISION.md`.
- **Problem:** xinit's notify readiness uses a 100 ms polling cadence because the wait primitive cannot return events for a set of readiness descriptors alongside child exits, control wakeups, signals and deadlines.
- **Recommendation:** Extend the narrow existing event boundary to return readiness/closure for explicitly supplied descriptors, or reuse an existing equivalent if available. Preserve deadline, signal and child-exit semantics; keep service policy in xinit. Do not introduce a second event loop or make arbitrary blocking ready hooks event-driven.
- **Acceptance:** Native Linux tests cover simultaneous child exit/readiness/control wakeup, pipe closure, timeout, interrupted waits, descriptor removal and idle behavior; existing PID1 tests remain green. Coordinate adoption with LAP-175; unsupported targets must have explicit behavior.
- **Fix with:** os-boundaries
- **Effort:** M
