Prefix: XSH
Next: 694

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/roadmap.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-623 · P1 · The formal project is still on Lean 4.35

- **Area:** Formal, build
- **Where:** branch `dot/xsh-lean-4-37-1` (closed #855); [aeneas #8](https://github.com/laputa-systems/aeneas/pull/8); `formal/`, `dev/verify/aeneas/lean/`, `experiments/millipede-arith/`
- **Problem:** The owner asked for Lean 4.37 on 2026-12-18, for faster proofs and CI. The branch locks Lean 4.37.1 with Buildlib and its installer works on both architectures. Three things are missing. aeneas #8 builds but fails its Lean check on a generated file that differs, and its check that the Charon pin only moves forward. Two checked-in receipts (`impl.arith.checked_int_binary`, `impl.duration.checked_duration_binary`) are bound to 4.35.0. Some proofs need changes for the new Lean API, and lint follows the pinned Buildlib module and reports 142 warnings. No speed gain has been measured.
- **Recommendation:** Qualify and merge the Aeneas fork on 4.37.1, regenerate both receipts by replaying the proofs, then move the branch work onto master and run the full Formal gate. Keep every theorem statement, the axiom policy and all required checks.
- **Acceptance:** `formal/lean-toolchain` names 4.37.1 from the Buildlib lock, the full Formal gate passes on x86-64 and arm64, and the commit gives cold and warm proof build times against 4.35.0 on the same machine.
- **Fix with:** upgrade-the-world
- **Effort:** M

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
- **Problem:** A function whose whole body runs in place on statement rows (`let`, assignment, `if`, `match` and `return` over in-place operands, no call or loop) now runs in one step with a frame that never reaches the scheduler. Guest instructions per iteration (callgrind, profiling profile, x86_64, N=20000 minus N=0) before and after: scalar 1,279 to 1,309; `pure f(m: Map[Any])` 7,634 to 4,973; `proc f(n) -> Result[Int]` with `?` 12,632 to 6,758; the same proc through a local binding 15,271 to 12,164, by name with the result kept 16,909 to 9,326, through a record field 22,227 to 19,860 (measured at #1197). A leaf call inside a larger expression (`total += f(x)?.len()`, `f(x) + 1`, `f(x).field`) now runs in place too when it is the expression's only call: `greet(call)?.len()` 14,462 to 9,311. A record constructor is now one in-place value, and its check answers a record that holds its type's own fields without searching them: five fields with two defaults 13,376 to 7,617, five fields 8,606 to 8,196, a three-field record 6,462 to 6,238. A `let` or `return` of a tree of operands now keeps its body a leaf, so a guard that returns `Err(error.failure(...))` costs 7,565 where it cost 11,325, `if` and `else` that give `Err` and `Ok` 7,627 (11,387), and a body that returns `bytes.unpack_le(d, 1, i)?` in `Ok` 9,702 (17,996). The target of three scalar calls (3,850) is unmet by all of them. A callee that calls or loops still pays the full frame, and a call through a value is resolved, checked and delivered on frames before its body runs. In a release build of 2a979eba1 (`instructions:u`, busy host, 20,000 calls, loop cost subtracted): scalar about 120; `proc leaf(n) -> Result[Int]` with `?` 5,200; the same through a local 10,700 and through a record field 11,000; a proc whose body is one leaf call 14,400; a body with a one-item loop 14,200; a three-field record 3,800. A real workload that pays this is the Rust lexer in `dev/source_metrics.xsh`: `dev/ratchets.xsh check` makes 27.1 million pure calls, none on the scalar route, in 1,285 G instructions. 11.3 million of them are `ident_part`, a body that calls the leaf `ident_start`, and the wrapper alone adds 7,500 instructions a call, about 85 G or 7% of the run. No fleet `pure` takes a callable, so calls through a value come last.
- **Recommendation:** Start with a body that only calls leaves, the `ident_part` shape. Let a body that contains calls start as a leaf and give it a scheduler record only at the first row that needs one. Resolve a call through a local or a record field on the row path as a static call is. For records, what remains is the per-field check and storage steps. Do not add argument types to the scalar plan. Native recursion is ruled out by the native stack depth.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-684 · P2 · Adding a value that a type test narrowed to a typed variable is refused at load

- **Area:** Checker, IR verifier
- **Where:** the parameter and value checks in `src/runtime/eval/indexed/full/verify_schemes/producers.rs` ("ground producer parameter disagrees with its signature", "ground producer value disagrees with its checked contract")
- **Problem:** With `v: Any` or `v: Union[Int, Str]` and `var w: Int = 0`, `if v is Int { w = w + v }` passes `xsht check` and the program is then refused when it loads. `w += v`, `w = v`, `let r = v; w = w + r` and the same shape with `Str` work. Older than #1613.
- **Recommendation:** Compare the operand facts of `w = w + v` with those of `w += v`: the read of `v` inside the addition loses the type the test proved. Keep a forged read without a test refused.
- **Acceptance:** Both forms run for `Any` and `Union[Int, Str]`, and a forged image without the test is refused.
- **Fix with:** root-cause
- **Effort:** S

### XSH-688 · P2 · cli.commands rejects separated short option value like -n 4 while -n4 works

- **Area:** stdlib / cli
- **Where:** src/modules/cli.rs (`parse_commands`)
- **Problem:** `cli.commands` rejects a short option followed by a separate argument value (for example `-n 4`), while accepting the attached form (`-n4`). Callers using standard POSIX short-option syntax fail unexpectedly.
- **Recommendation:** Fix short-option value parsing in `cli.commands` so both `-n 4` and `-n4` parse identically and add regression tests covering separated and attached short option values.
- **Acceptance:** `cli.commands` accepts both `-n 4` and `-n4` with identical parsed values, verified by unit tests.
- **Fix with:** none
- **Effort:** S

### XSH-689 · P2 · Debug build of xsh running as PID 1 can crash guest during shutdown

- **Area:** runtime / unix
- **Where:** src/modules/unix.rs (`shutdown_process_groups_native`), src/modules/linux/real/boot.rs (`kill_all`), src/runtime/process.rs
- **Problem:** A debug build of `xsh` running as PID 1 can panic/crash the guest during shutdown, likely when reading the process group (`getpgid`) of kernel threads (which have pgid 0 and fail a debug assertion or non-zero PID/PGID assumption).
- **Recommendation:** Audit PID 1 shutdown and process-group inspection paths for kernel threads (pgid 0 / non-positive pid/pgid), handle them without panicking in debug builds, and add a regression test.
- **Acceptance:** A debug build of `xsh` running as PID 1 completes guest shutdown cleanly without crashing, with a regression test covering kernel-thread / pgid-0 entries.
- **Fix with:** root-cause
- **Effort:** S

### XSH-693 · P2 · Expose the resolved module graph to tooling as typed JSON

- **Area:** Tooling, module loading
- **Where:** `src/loader.rs` (`UserModuleResolution`, `resolve_user_module`, `CompactModuleGraph`), `crates/xsht/src/cli/` (`check`, `ast`), Buildlib `scripts/package_xsh.xsh`
- **Problem:** Buildlib's nested module packager (`scripts/package_xsh.xsh --root --entry`) reconstructs each closure with a regex over `syntax.inspect` use findings and copied `STANDARD_MODULES`/`STDLIB_LIBRARIES` lists. The loader already resolves imports beside the importer, skipping the importer, through `XSH_MODULE_PATH` and project roots, and classifies standard modules, embedded `stdlib.*` libraries and files, but tooling cannot read that resolution as typed output. `xsht ast` prints only syntax and `xsht check --format json` emits diagnostics. The copies drift with module or library changes, and the producer cannot reproduce project roots, `XSH_MODULE_PATH`, embedded-library file conflicts or cycles. Buildlib fixed the self-shadow case (`foo/bar.xsh` `use bar`) locally; the second authority remains.
- **Recommendation:** Add an `xsht module-graph` command beside `check` and `ast` sharing the loader's registry and candidate order, with explicit module roots (`--root DIR --entry MODULE ...`), deterministic resolution without ambient `XSH_MODULE_PATH` or project config, and one typed JSON object listing entries and each resolved module's imports (`file`, `standard`, `library` with root-relative path or library name). Fail nonzero on missing, unreadable, cyclic or conflicting imports, naming the importer and candidates. Buildlib then drops its regex and copied lists and packages the emitted graph. Fields and acceptance criteria are recorded in Buildlib's `docs/module-graph.md` and BLIB-28; coordinate the consumer change with Buildlib.
- **Acceptance:** `xsht module-graph --root DIR --entry MODULE --format json` emits the graph for XMCP's `mcp.xsh`, `mcp/client.xsh`, `mcp/stdio.xsh` closure and for the `bar.xsh`/`foo/bar.xsh` self-shadow fixture, classifies standard and `stdlib.*` imports from the executable's own tables, and fails on a missing import, cycle and `stdlib` candidate conflict.
- **Fix with:** none
- **Effort:** M

### XSH-221 · P3 · cargo dev gate loses test binaries that earlier cases in the same run built

- **Area:** Build tooling
- **Where:** product observation in dev/gates.xsh (`ExecutionError.ProductUnavailable`); kache cargo-gc collection, which runs after each gate cargo step (`Collected N stale units ... in target/aarch64-apple-darwin/debug`)
- **Problem:** On macOS arm64 (2026-12-05, branch feat/callback-completion at d392ddcd8, worktree target dir), `cargo dev gate <changed paths> --status` after a full selected run reports cases that passed in that run as `stale (product unavailable: target/aarch64-apple-darwin/debug/build/<crate>/<hash>/out/<binary>: ExecutionError.ProductUnavailable)`, for example test-core-unit, test-ambient-fs-policy and test-ssh-unit, while their neighbours stay current. The gate's cargo steps print kache collections; one removed 427 units (870 MiB). A large change scope therefore cannot finish green in one run; the lane reran the stale cases separately. Landed: PR #555 retains a checkout-scoped hard link to each passed Cargo harness so status can verify its digest and mode after collection. Qualified on macOS arm64 with Kache collection on (2026-12-24, `kache/shims` first on `PATH`; without the shim no collection runs). After more than eight later generations Kache removed both original executables (`Collected 198 stale units, 872.7MiB`). `test-ambient-fs-policy` stayed current. `test-core-unit` stayed current through every collection that left its executable, but became `stale (product changed: ...)`: a later case that uses the same `xsh` library harness (between `test-registry` and `test-signatures`) relinked it at the original path, and the new file is 233,556,224 bytes where the executed one is 233,532,720, with the same sources. So cases that share a harness can still go stale in one large run. Decided 2026-12-24: `evidence_state` keeps refusing a harness that was relinked at the original path. Accepting it on the source digest alone would hide a change that the digest does not cover, such as a toolchain or a flag. Cause, found 2026-12-25: One source gives two harnesses, because rustc splits a crate into other codegen units when it compiles incrementally. Cargo asks for incremental compilation of workspace crates in the gate's debug builds. Kache removes that request on a normal compile and keeps it, in `incremental.kache-auto`, while a crate is being edited (`src/incremental_policy.rs` in Kache), so a harness first built after an edit and linked again later can change without a source change. Shown with a 30-module test crate on Linux and the pinned compiler: two builds of each kind are identical, and the incremental harness is 3,217,240 bytes against 3,208,544. That the relink of 2026-12-24 crossed from one kind to the other is inferred; Kache's build events on macOS would show it.
- **Recommendation:** Compile the harnesses in one mode: set `CARGO_INCREMENTAL=0` where `dev/gate_case.xsh` prepares one, as hosted CI already does. That needs no change to the rule, but a local gate then compiles the whole `xsh` crate after every edit and may no longer share artifacts with a plain `cargo test`, so measure that cost first. To reproduce on macOS, edit a source file, pass `test-core-unit`, run cases that build more than eight new harnesses until its executable is gone, run `test-signatures`, then ask for `--status`.
- **Fix with:** root-cause
- **Effort:** M

### XSH-313 · P3 · Forged cached IR passes the verifier in three places and is caught only at run time

- **Area:** Runtime, IR verifier
- **Where:** `slot_holds_plain_data` and `verify_slot_writer` in `src/runtime/eval/indexed/full.rs`; `ProducerDemand`, `GroundProducerIndex::new_with_types` and `verify` in `full/verify_schemes/producers.rs`
- **Problem:** The verifier does not prove some facts of a stored image that no checked program can violate. A forged image can only be written by the owner of the 0700 cache directory, and every case below is caught by a later check or changes only a span or a scope, so these are gaps in the proof and not unsafe reads. A plain slot type fact with a stream, module, callable or handle writer, and a write to a driver local outside its declaring block in a program that needs the ground producer proof, are now refused. Left: (1) A positional argument with a path literal of the wrong path type is accepted when the call result is not demanded. (2) A program with no demanded operation skips the ground producer proof, so the arguments of an inlined call are not proved against its parameters, and the block check of driver locals does not run. (3) `declare_slot` records a `let` in a nested driver block under the enclosing scope; admission keeps context scopes off the driver, so no wrong answer is known. Measured 2026-12-25 on macOS arm64 with a debug build of 96df54baf: the proof was demanded for every program, in `ProducerDemand::for_declarations` and in `new_with_types`, and `verify` called `call_arguments` for every ground row of `checked_call_targets` that is not a generic application. It refused no program in `tests/xsh`: the 7 failures of 6,843 cases were time limits of the debug build and one signal test, all of which also fail without the change and pass in a release build. Cold preparation, median instructions: `core/wc.xsh` 1,301.2M to 1,302.1M; a three-line script that skips the proof today 116.1M to 116.5M, with a spread of 7%. Not done: the forged stores, so it is not shown that this refuses cases 1 and 2; a release build; the Laputa rows.
- **Recommendation:** Demand the producer proof for a ground call argument whose parameter is validated, bounded or schema-bearing. Lowering and the verifier decide the demand separately and must change together. Start from the measured change, add one forged-store test for each of cases 1 and 2, then measure a release build on short scripts and on the Laputa rows. Case 3 needs its own change in `declare_slot`, which is in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-622 · P3 · A module value cannot be used in a generic body

- **Area:** Checker, lowering, verifier
- **Where:** the scheme body lowering in `src/runtime/eval/lower.rs` (`lower_scheme_*`); `body::verify_body` and `BindingAccess::StaticCallableNamespace` in `src/runtime/eval/indexed/full/verify_schemes`; `static_contract_instance` in `src/sema/check/callable_contract.rs`
- **Problem:** `docs/SPEC.md` 4.9 accepts an import wherever a contract type takes it. In a function with an unannotated parameter the checker accepts these forms and the program is refused at load (rerun on 2026-12-24): with `type C = module { export pure wrap(x: Int) -> Int }`, a call through a module contract, `pure g(y, m: C) { let _ = y; m.wrap(4) }` (`generic expression is outside the supported parameter projection path`); a bound or passed import, `let m: C = wg` or `used(wg)` (`checked expression type row is neither callable ...`); and a returned import, `pure g(y) -> C { let _ = y; wg }` (`generic body return does not match its scheme return`). A call on a propagated module, `pure g(y) -> Result[Int] { let _ = y; Ok(built()?.wrap(8)) }`, is refused like the first. The first and the last fail also when the export is not generic, so the gap is module values in scheme bodies, not the plan of a generic export. Only `wg.wrap(4)` on the import's own name works, and a module contract parameter that the body passes on without calling it. Outside generic bodies, two forms are still refused at load: `var g = wg` followed by `let m: C = g`, and an exact contract as a list item, `let xs: List[E] = [wg]` with `type E = exact module { ... }`.
- **Recommendation:** First give scheme bodies a module value with a closed contract type: a call through it, a binding, an argument and a return, proved with a module whose exports are not generic. Then record module plans there with evidence owned by the scheme. Keep the rule that an exact type never vouches for a plan, since the plan's own destination is exact; `static_module_return_contract` in `producers.rs` shows how a declared contract is looked up instead.
- **Fix with:** architect
- **Effort:** L

### XSH-632 · P3 · PID1 event waiting cannot observe readiness descriptors directly

- **Area:** Unix process events · Laputa xinit
- **Where:** `unix.wait_pid1_event` and the process-group notification-fd spawn path; Laputa `xinit/docs/SUPERVISION.md`.
- **Problem:** xinit's notify readiness uses a 100 ms polling cadence because the wait primitive cannot return events for a set of readiness descriptors alongside child exits, control wakeups, signals and deadlines.
- **Recommendation:** Extend the narrow existing event boundary to return readiness/closure for explicitly supplied descriptors, or reuse an existing equivalent if available. Preserve deadline, signal and child-exit semantics; keep service policy in xinit. Do not introduce a second event loop or make arbitrary blocking ready hooks event-driven.
- **Acceptance:** Native Linux tests cover simultaneous child exit/readiness/control wakeup, pipe closure, timeout, interrupted waits, descriptor removal and idle behavior; existing PID1 tests remain green. Coordinate adoption with LAP-175; unsupported targets must have explicit behavior.
- **Fix with:** os-boundaries
- **Effort:** M

### XSH-681 · P3 · Two xshi terminal tests and one mock worker test fail at random

- **Area:** xshi · tests
- **Where:** `killed_child_in_raw_mode_does_not_leak_into_the_next_command` and `foreground_terminal_mode_changes_on_stdout_apply_to_stdin` in `crates/xshi/tests`; `test_dynamic_module_initializer_{first,second}_case` in `tests/xsh/mock-workers.xsh`
- **Problem:** On a busy Linux host the two terminal tests failed in 4 of 30 runs on master (2026-12-25). The first sometimes prints `stopped: sh`, which points to a race when the shell hands the terminal over, so an interactive user could see it too. The mock worker test also fails at times with released builds.
- **Recommendation:** Find the race in the terminal handover first and fix it in xshi, not in the test. Then look at the mock worker test.
- **Fix with:** root-cause
- **Effort:** M

### XSH-685 · P3 · A generic try refuses a comprehension whose element and source fail differently

- **Area:** IR verifier, checker
- **Where:** `captured_loop_source_errors` and the "capture contributions disagree with its actual body" check in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`; `check_comp_qualifiers_arena` in `src/sema/check`
- **Problem:** In a `try` of a generic function, `[nar(n)? for n in range(2)]` or `[nar(n)? for n in bad()]`, where `nar` has another typed error than the source, passes `xsht check` and is refused at load. A map comprehension does the same. The checker records the source's error first; the IR holds the element before the qualifiers, so the verifier derives the errors in the other order. Older than #1613.
- **Recommendation:** Order a comprehension's errors by evaluation, qualifiers before the element, in the verifier. Do not compare the lists as sets: the forged-order tests `wrapper_capture_*_order` need the order.
- **Acceptance:** List and map comprehensions with two different errors run, and the forged-order tests still pass.
- **Fix with:** root-cause
- **Effort:** S

### XSH-686 · P3 · A map over an empty list literal passes the check and is refused at load

- **Area:** Checker, IR verifier
- **Where:** "ground producer form has no executable type proof" in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`
- **Problem:** `([] |> map { |n| n + 1 } |> collect()).len()` passes `xsht check` and is refused at load: the item has no type, so the verifier has no proof for `n + 1`. A loop over the same list has the same cause and a worse message: `proc put(values: List[Str]) -> Result[Int, Error] { Ok(values.len()) }` with `for key in [] { let _ = put(["a", key])? }` reports `ground producer writer has no authenticated transfer contract` at line 1 of the file, not at the list. A list of `Str` in place of `[]` runs. Nobody writes this on purpose, but the check should give the answer. Older than #1613.
- **Recommendation:** Report the empty list without an item type in the check, as XSH-677 did for inferred bodies.
- **Fix with:** none
- **Effort:** S

### XSH-687 · P3 · An untyped map.empty() in an inferred body reports an internal name

- **Area:** Checker, diagnostics
- **Where:** `untyped_empty_lists` and "callable generalization failed" in `src/sema/check/decl.rs`
- **Problem:** In a generic body, `map.empty().len()`, `for k in map.empty()` or a returned `map.empty()` reports `callable generalization failed: Build(UnresolvedType)` over the whole body. The message names an internal state and not the expression that needs a type.
- **Recommendation:** Extend the empty-list diagnostic to the empty map and set constructors, at their own span.
- **Acceptance:** Each form reports the position of the constructor and says to declare its type.
- **Fix with:** error-model
- **Effort:** S

### XSH-690 · P3 · An optional value is refused where an optional union holds its type

- **Area:** Checker
- **Where:** `check.type-mismatch` on assignability of `T?` to `Union[..., T]?`; `SqliteDb.execute` and `query` parameters in the `sqlite` module
- **Problem:** `proc put(value: Str?) -> Int { let xs: List[Union[Int, Str]?] = [value]; xs.len() }` is refused with `expected Union[Int, Str]?, found Str?`. The scalar form `let x: Union[Int, Str]? = value` is refused too, while the same code with `value: Str` passes. Every value of `Str?` is a value of the target. The cost is in SQLite code: a nullable column cannot be bound from a `Str?` or `Int?`, so each consumer writes one helper for each type that matches on null (`text_cell` and `int_cell` in laputa-systems/xd `xd/runtime.xsh`). Seen in 5490e6006 and release-94356c26.
- **Recommendation:** Accept `T?` where `Union[..., T]?` is expected, in the same places that accept `T`.
- **Acceptance:** Both forms run with null and with a string, `db.execute(sql, [value])` binds a `Str?`, and `Str?` for `Union[Int, Str]` without the option is still refused.
- **Fix with:** none
- **Effort:** S

### XSH-691 · P3 · A field shorthand that tests a field for null and then compares it does not compile

- **Area:** Lowering, lint
- **Where:** `this function cannot be compiled yet: unsupported statement in body`; the `xsht lint --fix` rule that rewrites a block to field shorthand
- **Problem:** `type Node = {verdict: Str?}` with `pure f(nodes: List[Node]) -> Bool { nodes |> any .verdict != null and .verdict != "a" }` is refused with `this function cannot be compiled yet`. The block form `any { |n| n.verdict != null and n.verdict != "a" }` runs, and so does the shorthand with only the null test. `xsht lint --fix` turns the block that runs into the shorthand that does not. Seen in 5490e6006 and release-94356c26.
- **Recommendation:** Lower the shorthand as the block it stands for. Until then the lint must not offer this rewrite.
- **Acceptance:** The shorthand runs with the same result as the block, and a lint test holds that a fixed file still passes the check.
- **Fix with:** none
- **Effort:** S

### XSH-634 · P4 · An inferred function refuses a stream whose producer cannot fail

- **Area:** Checker, constraints
- **Where:** `admit_iteration_failure` in `src/sema/constraints/iteration.rs`; the `fallible_stream_pull` exemption in `src/sema/check/stmt.rs`
- **Problem:** `proc known() [] -> Int { steady() |> count() }` is accepted when `steady()` is a stream producer without the `error` effect, but `proc total(xs) [] -> Int { xs |> count() }` called as `total(steady())` is refused, and so is a `for` loop in `total`. The exemption looks at the expression that produces the stream. The type `Stream[Int]` does not say whether the producer can fail, and only the type reaches the constraint at the call.
- **Recommendation:** Leave it until a script needs it: declare `error`, or pass `steady().collect()`. A fix has to carry the infallible origin of an argument to the call's constraint, which is a new iteration policy.
- **Fix with:** none
- **Effort:** M

### XSH-680 · P4 · An interrupted mv --replace across directories leaves the contents swapped

- **Area:** File transfers · crash recovery
- **Where:** `replacement_published` in `crates/xsh-root/src/transfer/native/journal.rs`
- **Problem:** Recovery finishes a replacement when source and destination share a directory. The record names the destination directory by device and inode, not by path, so across directories recovery keeps both files, says once that the source name holds the old contents, and leaves the rest to the user. Nothing is lost and nothing is blocked.
- **Recommendation:** Record the destination directory's path as well. The `.fdu-quarantine-v2` format is shared with ish and big-pile-of-zig, so all three change together. Not worth a format change of its own.
- **Fix with:** durable-state
- **Effort:** M

### XSH-682 · P4 · Killing a test run leaves its `group-leak` helpers alive

- **Area:** Tests
- **Where:** `group-leak` in `xsh-test-helper` and the pipeline cancellation tests that start it
- **Problem:** The helpers ignore TERM on purpose and wait without a limit. When the test run itself was killed on 2026-12-25, four of them stayed for 90 minutes and held an 8 GB build reservation on the shared host.
- **Recommendation:** Let the helper exit when its test process is gone, or after a few minutes.
- **Fix with:** lifecycle-concurrency
- **Effort:** S

### XSH-683 · P4 · `cargo dev check` stops at Clippy

- **Area:** Developer tools · CI
- **Where:** the `check-clippy` step in `dev/build.xsh`; `.github/workflows`
- **Problem:** With the current toolchain, Clippy reports about 55 findings on master, so `cargo dev check` fails before it reaches the steps after it. No hosted job runs Clippy, so nothing shows this. None of the findings is a defect: most are nested `if`s, needless borrows and items after a test module.
- **Recommendation:** Fix the findings by hand and run the same Clippy command in the hosted Lint job. `cargo clippy --fix` settles most of them, but it leaves wrong indentation and moves whole test modules in the evaluator, so take its result as a list, not as a patch.
- **Fix with:** none
- **Effort:** S

### XSH-692 · P4 · A constant record with an Any field is refused

- **Area:** Checker, constants
- **Where:** `check.const` with `constant preparation failed`
- **Problem:** `type Outcome = {value: Any}` with `const DONE = Outcome(value: 1)` is refused with `constant value does not match its expected type`, and so is `value: null`. `let done = Outcome(value: null)` runs, and a constant with a `Str?` field runs. The message is wrong: the value does match. Seen in 5490e6006 and release-94356c26.
- **Recommendation:** Prepare the constant, or say that a constant cannot hold an `Any` field.
- **Acceptance:** The constant runs and reads back its value, or the message names the `Any` field as the reason.
- **Fix with:** none
- **Effort:** S

