Prefix: XSH
Next: 660

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-639 · P3 · A release still offers a second full copy of the program for `xshi`

- **Area:** Release, binary size
- **Where:** `package_binaries` in `dev/release.xsh`, the `xshi` binary target in `crates/xshi/Cargo.toml`; in Laputa, `seed/xsh_seed.xsh`, `packages/xsh/PKGBUILD.xsh`, `pm/build.xsh`, the `xsh-native` rule of its `Makefile` and `guest/qemu-developer-proof.xsh`
- **Problem:** `xsh` is the shell when it is started as `xshi`, and the platform archive holds one program and a link. Two leftovers remain for consumers. Each release still publishes `xshi-TAG-TARGET`, a full copy; on 2026-12-24 no checkout in the fleet downloaded it. Laputa builds the `xshi` Cargo target from source, which is a separate program, and copies `xsh` and `xshi` as two files into its packages, so its image does not get the saving yet.
- **Recommendation:** In Laputa, build only `xsh` and install `xshi` as a link to it. Then remove the Cargo target with its `laputa-asterinas` feature, and the `xshi-TAG-TARGET` assets.
- **Fix with:** delete
- **Effort:** S

### XSH-483 · P2 · A prepared-cache first hit and a cold preparation spend most of their time in the full verifier

- **Area:** Prepared cache, IR verifier, performance
- **Where:** `src/runtime/eval/indexed/full/program_image.rs` (image decode), `FullVerifier` in `src/runtime/eval/indexed/full.rs`
- **Problem:** Stages 0-3 of the [RFC](docs/rfc/XSH-483-proof-carrying-prepared-images.md) landed: an entry, module or unit image runs the full verifier on its first hit, and every later hit runs the structural verifier and trusts the persisted proof. The full verifier's own cost remains for a cold preparation and a first hit, and decode is now most of a later hit.
- **Recommendation:** Stage 4: allocation work in `VerificationTables`, `MaterializedTypes` and `verify_schemes`, which helps cold preparation and first hits. Stage 5: decode cost (lazy or zero-copy sections), in its own RFC if needed. Qualify on native macOS arm64.
- **Fix with:** make-it-fast
- **Effort:** L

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
- **Problem:** On macOS arm64 (2026-12-05, branch feat/callback-completion at d392ddcd8, worktree target dir), `cargo dev gate <changed paths> --status` after a full selected run reports cases that passed in that run as `stale (product unavailable: target/aarch64-apple-darwin/debug/build/<crate>/<hash>/out/<binary>: ExecutionError.ProductUnavailable)`, for example test-core-unit, test-ambient-fs-policy and test-ssh-unit, while their neighbours stay current. The gate's cargo steps print kache collections; one removed 427 units (870 MiB). A large change scope therefore cannot finish green in one run; the lane reran the stale cases separately. Landed: PR #555 retains a checkout-scoped hard link to each passed Cargo harness so status can verify its digest and mode after collection. Qualified on macOS arm64 with Kache collection on (2026-12-24, `kache/shims` first on `PATH`; without the shim no collection runs). After more than eight later generations Kache removed both original executables (`Collected 198 stale units, 872.7MiB`). `test-ambient-fs-policy` stayed current. `test-core-unit` stayed current through every collection that left its executable, but became `stale (product changed: ...)`: a later case that uses the same `xsh` library harness (between `test-registry` and `test-signatures`) relinked it at the original path, and the new file is 233,556,224 bytes where the executed one is 233,532,720, with the same sources. So cases that share a harness can still go stale in one large run.
- **Decision (2026-12-24):** `evidence_state` keeps refusing a harness that was relinked at the original path. Accepting it on the source digest alone would hide a change that the digest does not cover, such as a toolchain or a flag.
- **Recommendation:** Find why the relink differs and make the harness reproducible; that needs no change to the rule. To reproduce, pass `test-core-unit`, run cases that build more than eight new harnesses until its executable is gone, run `test-signatures`, then ask for `--status`.
- **Fix with:** root-cause
- **Effort:** M

### XSH-313 · P3 · Forged cached IR passes the verifier in three places and is caught only at run time

- **Area:** Runtime, IR verifier
- **Where:** `slot_holds_plain_data` and `verify_slot_writer` in `src/runtime/eval/indexed/full.rs`; `ProducerDemand`, `GroundProducerIndex::new_with_types` and `verify` in `full/verify_schemes/producers.rs`
- **Problem:** The verifier does not prove some facts of a stored image that no checked program can violate. A forged image can only be written by the owner of the 0700 cache directory, and every case below is caught by a later check or changes only a span or a scope, so these are gaps in the proof and not unsafe reads. A plain slot type fact with a stream, module, callable or handle writer, and a write to a driver local outside its declaring block in a program that needs the ground producer proof, are now refused. Left: (1) A positional argument with a path literal of the wrong path type is accepted when the call result is not demanded. (2) A program with no demanded operation skips the ground producer proof, so the arguments of an inlined call are not proved against its parameters, and the block check of driver locals does not run. (3) `declare_slot` records a `let` in a nested driver block under the enclosing scope; admission keeps context scopes off the driver, so no wrong answer is known.
- **Recommendation:** Demand the producer proof for a ground call argument whose parameter is validated, bounded or schema-bearing. Lowering and the verifier decide the demand separately and must change together, and the proof then runs for programs that skip it today, so first check that it refuses no valid program and measure verification on the Laputa rows. Add one forged-store test for each case.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-622 · P3 · A module value cannot be used in a generic body

- **Area:** Checker, lowering, verifier
- **Where:** the scheme body lowering in `src/runtime/eval/lower.rs` (`lower_scheme_*`); `body::verify_body` and `BindingAccess::StaticCallableNamespace` in `src/runtime/eval/indexed/full/verify_schemes`; `static_contract_instance` in `src/sema/check/callable_contract.rs`
- **Problem:** `docs/SPEC.md` 4.9 accepts an import wherever a contract type takes it. In a function with an unannotated parameter the checker accepts these forms and the program is refused at load (rerun on 2026-12-24): with `type C = module { export pure wrap(x: Int) -> Int }`, a call through a module contract, `pure g(y, m: C) { let _ = y; m.wrap(4) }` (`generic expression is outside the supported parameter projection path`); a bound or passed import, `let m: C = wg` or `used(wg)` (`checked expression type row is neither callable ...`); and a returned import, `pure g(y) -> C { let _ = y; wg }` (`generic body return does not match its scheme return`). The first and the last fail also when the export is not generic, so the gap is module values in scheme bodies, not the plan of a generic export. Only `wg.wrap(4)` on the import's own name works, and a module contract parameter that the body passes on without calling it. Outside generic bodies, two forms are still refused at load: `var g = wg` followed by `let m: C = g`, and an exact contract as a list item, `let xs: List[E] = [wg]` with `type E = exact module { ... }`.
- **Recommendation:** First give scheme bodies a module value with a closed contract type: a call through it, a binding, an argument and a return, proved with a module whose exports are not generic. Then record module plans there with evidence owned by the scheme. Keep the rule that an exact type never vouches for a plan, since the plan's own destination is exact; `static_module_return_contract` in `producers.rs` shows how a declared contract is looked up instead.
- **Fix with:** architect
- **Effort:** L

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

### XSH-634 · P4 · An inferred function refuses a stream whose producer cannot fail

- **Area:** Checker, constraints
- **Where:** `admit_iteration_failure` in `src/sema/constraints/iteration.rs`; the `fallible_stream_pull` exemption in `src/sema/check/stmt.rs`
- **Problem:** `proc known() [] -> Int { steady() |> count() }` is accepted when `steady()` is a stream producer without the `error` effect, but `proc total(xs) [] -> Int { xs |> count() }` called as `total(steady())` is refused, and so is a `for` loop in `total`. The exemption looks at the expression that produces the stream. The type `Stream[Int]` does not say whether the producer can fail, and only the type reaches the constraint at the call.
- **Recommendation:** Leave it until a script needs it: declare `error`, or pass `steady().collect()`. A fix has to carry the infallible origin of an argument to the call's constraint, which is a new iteration policy.
- **Fix with:** none
- **Effort:** M

### XSH-638 · P4 · A call of a generic module export directly on a propagated result is refused at load

- **Area:** Lowering
- **Where:** `top_level_boundary_blocker` in `src/runtime/eval/indexed/full.rs`; the receiver binding in `src/runtime/eval/lower/calls.rs`
- **Problem:** With `type C = module { export pure wrap(x: Int) -> Int }`, `pure built() -> Result[C] { Ok(wg) }` and a generic export `wrap`, `built()?.wrap(8)` ends with `compact.indexed-build` (`top_level_boundary_blocker`). `let m = built()?` and then `m.wrap(8)` runs, and so does the one-line form when the export is not generic.
- **Recommendation:** Do not wrap the call in a value block, as befe87fdc did: leaving the block released the stream, database or root handle that an export returned, also for exports that are not generic. Bind the receiver only for a generic export whose result can hold no resource, and test exports that return a stream, a list of streams, a `SqliteDb` and an `FsRoot`.
- **Fix with:** root-cause
- **Effort:** S

### XSH-653 · P3 · A changed-path gate stops at the first case whose filter holds an ignored test

- **Area:** Build tooling
- **Where:** `test-registry-runtime-codes`, `test-formal-runtime-codes`, `test-trace-unit`, `test-runtime-unit` and `test-formal-grammar-export` in `dev/gates.xsh`; the `skipped` rule in `dev/performance/cli/results.xsh`
- **Problem:** `cargo dev gate PATH...` for a change in `crates/xsh-registry` or `src` selected 82 cases on Linux and ended with exit 2 at `test-registry-runtime-codes`: `trace::lean::tests::write_lean_runtime_codes` matches the filter, is ignored because it writes the generated module, and an ignored test makes the case incomplete. No later case ran. `test-trace-unit` and `test-runtime-unit` each hold one ignored test and `test-formal-grammar-export` has four, and `native-tests/xsh/stdlib` is incomplete on Linux for six macOS-only skips.
- **Recommendation:** Pass `--skip` with the writer's name in these cases, as `test-modules-unit` does for its replay test, so the selection names only the tests it needs. Keep the incomplete status for a test that a case does require, and run the remaining cases after an incomplete one.
- **Fix with:** none
- **Effort:** S

### XSH-654 · P3 · A type-tested union member cannot be used as its optional

- **Area:** Verifier
- **Where:** `declared_read_type` and the `Type::Any | Type::Union(_)` arm of `narrowed_read` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** `pure f(v: Union[Int, Str]) -> Int? { if v is Int { v } else { null } }` is refused at load with "ground producer value disagrees with its checked contract". The same function over `Any` loads, because a runtime-tested read also reaches the optional of the proven type. A union read must equal the required type.
- **Recommendation:** When the members that survive the tests are one type, accept an optional whose payload equals it, one level deep, as the `Any` arm does. Prove with forged programs that another member, a wider integer, a nested optional and a read outside the branch stay refused.
- **Fix with:** none
- **Effort:** S

### XSH-655 · P3 · A generic function cannot use a value after testing its type

- **Area:** Verifier, generic bodies
- **Where:** "generic body expression disagrees with its checked type" in `src/runtime/eval/indexed/full/verify_schemes.rs`
- **Problem:** `pure f(v: Any, w) -> Int { let _ = w; if v is Int { v } else { 0 } }` is refused at load. Without the inferred parameter `w` it loads. The body of a scheme is checked without the type-test evidence that a ground body has. `v.require(Int)` works in both.
- **Recommendation:** Give the scheme body the evidence of `tested_read_type` for reads of a parameter with a closed type, with the same conditions on writes and scope. Do not accept the read because the checker typed it.
- **Fix with:** none
- **Effort:** M

### XSH-656 · P4 · A generic `try` is refused when a callback in it is never called

- **Area:** Checker, verifier, captures
- **Where:** "capture contributions disagree with its actual body" in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** In `proc f(x) { let r = try { let _ = x?; (range(0) |> map { |n| "x".parse_int()? } |> collect()).len() }; r is Err(_) }` the checker counts the error of the `map` callback, but the verifier counts only what can run, and nothing is pulled from `range(0)`. A ground body may declare more errors than it has. A generic capture whose error is inferred must list exactly the same ones, so this program is refused at load.
- **Recommendation:** Use one rule for a callback that cannot run on both sides. The checker cannot see every empty source, so let the verifier count the callback too rather than accept a longer list.
- **Fix with:** single-source-of-truth
- **Effort:** S

### XSH-657 · P4 · A generic function cannot bind a stream from a native call

- **Area:** Verifier, generic bodies
- **Where:** "generic checked value is not a complete storage contract" in `src/runtime/eval/indexed/full/verify_schemes.rs`
- **Problem:** In `proc f(x) { let r = try { let _ = x?; let s = archive.list(b"", .Tar)?; s.collect().len() }; r is Err(_) }` the `let s` is refused at load. `archive.list(b"", .Tar)?.collect()` without the binding loads.
- **Recommendation:** Find which part of the entry stream's type the storage check calls incomplete, and whether a stream of a plain record is affected as well, before changing the rule.
- **Fix with:** root-cause
- **Effort:** S

### XSH-659 · P3 · A `try` with a narrow error type misses the errors of a stream-or-bytes value

- **Area:** Checker, verifier
- **Where:** `src/sema/check/method.rs` (the native stream arguments); `captured_drain_errors` in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** Both sides look for exactly `Stream`. In `proc f() -> Result[Int, ArchiveError] { let c = true; try { let _ = archive.list(if c { badb() } else { b"" }, .Tar)?; 1 } }`, with `badb()` a byte stream that fails with another family after one item, `f` returns that error typed as `ArchiveError`.
- **Recommendation:** Count a union that has a stream member as a stream in the one rule that checker and verifier share since XSH-636.
- **Fix with:** root-cause
- **Effort:** S

### XSH-658 · P3 · Two `xsh-fs` gate cases never complete because a child test prints into their results

- **Area:** Build tooling
- **Where:** `a_deep_and_wide_tree_needs_few_descriptors` in `crates/xsh-fs/tests/discover.rs`, `concurrent_walks_of_deep_trees_share_the_default_descriptor_limit` in `crates/xsh-fs/tests/remove.rs`; `test-fs-engine-discover` and `test-fs-engine-remove` in `dev/gates.xsh`
- **Problem:** Both tests run their own binary again under a descriptor limit, and the child writes its plain test report to the inherited stdout. The gate reads that stream as JSON events and ends with "malformed event stream", exit 2, although every test passes. `cargo dev gate PATH...` for a change in `src` stops at `test-fs-engine-discover`, before the cases of XSH-653.
- **Recommendation:** Capture the child's output in the test and print it only when the child fails.
- **Fix with:** none
- **Effort:** S