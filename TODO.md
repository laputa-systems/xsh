Prefix: XSH
Next: 716

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/roadmap.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-623 · P1 · The speed of Lean 4.37.1 against 4.35.0 is not measured

- **Area:** Formal, build
- **Where:** `formal/`, `formal/scripts/check-fresh.xsh`
- **Problem:** `formal/` and `dev/verify/aeneas/` are on Lean 4.37.1 (#1630). The owner asked for the move for faster proofs and CI, and no comparison on one machine exists: an attempt at a 4 GiB limit with four Lean threads was killed for memory in the 4.35.0 cold build. `formal/scripts/check-fresh.xsh` has not run on 4.37.1.
- **Recommendation:** Build a checkout of `ba7e3f2ce` (4.35.0) and one of the current tree alternately, at least five pairs, with the same thread count and at least 6 GiB. Compare CPU time per pair for a cold build, a build with nothing to do, and `audit-axioms.sh`. Run `check-fresh.xsh` once.
- **Acceptance:** A commit gives cold and warm proof build times for both versions on the same machine, losses included, and `check-fresh.xsh` passes on 4.37.1.
- **Fix with:** make-it-fast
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
- **Problem:** A function whose whole body runs in place on statement rows (`let`, assignment, `if`, `match` and `return` over in-place operands, no call or loop) now runs in one step with a frame that never reaches the scheduler. Guest instructions per iteration (callgrind, profiling profile, x86_64, N=20000 minus N=0) before and after: scalar 1,279 to 1,309; `pure f(m: Map[Any])` 7,634 to 4,973; `proc f(n) -> Result[Int]` with `?` 12,632 to 6,758; the same proc through a local binding 15,271 to 12,164, by name with the result kept 16,909 to 9,326, through a record field 22,227 to 19,860 (measured at #1197). A leaf call inside a larger expression (`total += f(x)?.len()`, `f(x) + 1`, `f(x).field`) now runs in place too when it is the expression's only call: `greet(call)?.len()` 14,462 to 9,311. A record constructor is now one in-place value, and its check answers a record that holds its type's own fields without searching them: five fields with two defaults 13,376 to 7,617, five fields 8,606 to 8,196, a three-field record 6,462 to 6,238. A `let` or `return` of a tree of operands now keeps its body a leaf, so a guard that returns `Err(error.failure(...))` costs 7,565 where it cost 11,325, `if` and `else` that give `Err` and `Ok` 7,627 (11,387), and a body that returns `bytes.unpack_le(d, 1, i)?` in `Ok` 9,702 (17,996). The target of three scalar calls (3,850) is unmet by all of them. A callee that calls or loops still pays the full frame, and a call through a value is resolved, checked and delivered on frames before its body runs. In a release build of 2a979eba1 (`instructions:u`, busy host, 20,000 calls, loop cost subtracted): scalar about 120; `proc leaf(n) -> Result[Int]` with `?` 5,200; the same through a local 10,700 and through a record field 11,000; a proc whose body is one leaf call 14,400; a body with a one-item loop 14,200; a three-field record 3,800. A real workload that pays this is the Rust lexer in `dev/source_metrics.xsh`: `dev/ratchets.xsh check` makes 27.1 million pure calls, none on the scalar route, in 1,285 G instructions. 11.3 million of them are `ident_part`, a body that calls the leaf `ident_start`, and the wrapper alone adds 7,500 instructions a call, about 85 G or 7% of the run. No fleet `pure` takes a callable, so calls through a value come last.
- **Recommendation:** Start with a body that only calls leaves, the `ident_part` shape. Let a body that contains calls start as a leaf and give it a scheduler record only at the first row that needs one. Resolve a call through a local or a record field on the row path as a static call is. For records, what remains is the per-field check and storage steps. Do not add argument types to the scalar plan. Native recursion is ruled out by the native stack depth.
- **Fix with:** make-it-fast
- **Effort:** L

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

### XSH-696 · P2 · A block after `??` whose value is dropped is refused at load

- **Area:** Lowering, IR verifier
- **Where:** "implicit discard has no executable value contract" in `full_ir_verification`
- **Problem:** `proc may(x: Int) -> Result[Unit, E] { fail .Bad("no") when x < 0 }` and then, in a function that returns `Result[Unit, E]`, the statement `may(x) ?? { |lost| return Err(lost) }` passes `xsht check` and is refused at load. It runs as `let _ = may(x) ?? { … }`. Seen on `93f6b993` and `5ea434df` (big-pile-of-xsh FB-64).
- **Recommendation:** Give the dropped value the contract the `let _` form has.
- **Acceptance:** The program runs, with a regression test.
- **Fix with:** none
- **Effort:** S

### XSH-697 · P2 · Compressed bytes cannot be decompressed in memory with a limit

- **Area:** Standard library · compression
- **Where:** `archive.decompress_bytes`, `compression.transform`
- **Problem:** `decompress_bytes` reads only a file and has no zlib or raw DEFLATE. `compression.transform` goes from file to file without an output limit: 291,170 bytes of gzip became 300,000,000. gRPC messages and Automerge documents with compression stay out of big-pile-of-xsh for this reason (FB-63; reproducer in `projects/xgrpc/FEEDBACK.md` F-19).
- **Recommendation:** Compress and decompress from `Bytes` to `Bytes` for gzip, zlib and raw DEFLATE, with a required `max_bytes` when decompressing.
- **Acceptance:** Round trips match zlib, and output over the limit is a typed error that allocates no more than the limit.
- **Fix with:** none
- **Effort:** M

### XSH-711 · P2 · fs.files and fs.walk are refused at load in a function with an inferred parameter

- **Area:** Checker, IR verifier
- **Where:** "module call operation has no executable dispatch" in `src/runtime/eval/indexed/full/verify_schemes/`
- **Problem:** `proc f(x) { let _ = x; for p in fs.files(p"/etc")? { let _ = p } }`, called as `f(1)?`, passes `xsht check` and is refused at load. With `x: Int` it runs. The form is ordinary code. Older than #1613.
- **Recommendation:** Give the two calls a dispatch in a generic body, then sweep the other module calls that return a stream for the same gap.
- **Fix with:** none
- **Effort:** M

### XSH-712 · P2 · Expose the resolved module graph to tooling as typed JSON

- **Area:** Tooling, module loading
- **Where:** `src/loader.rs` (`UserModuleResolution`, `resolve_user_module`, `CompactModuleGraph`), `crates/xsht/src/cli/` (`check`, `ast`), Buildlib `scripts/package_xsh.xsh`
- **Problem:** Buildlib's nested module packager (`scripts/package_xsh.xsh --root --entry`) reconstructs each closure with a regex over `syntax.inspect` use findings and copied `STANDARD_MODULES`/`STDLIB_LIBRARIES` lists. The loader already resolves imports beside the importer, skipping the importer, through `XSH_MODULE_PATH` and project roots, and classifies standard modules, embedded `stdlib.*` libraries and files, but tooling cannot read that resolution as typed output. `xsht ast` prints only syntax and `xsht check --format json` emits diagnostics. The copies drift with module or library changes, and the producer cannot reproduce project roots, `XSH_MODULE_PATH`, embedded-library file conflicts or cycles. Buildlib fixed the self-shadow case (`foo/bar.xsh` `use bar`) locally; the second authority remains.
- **Recommendation:** Add an `xsht module-graph` command beside `check` and `ast` sharing the loader's registry and candidate order, with explicit module roots (`--root DIR --entry MODULE ...`), deterministic resolution without ambient `XSH_MODULE_PATH` or project config, and one typed JSON object listing entries and each resolved module's imports (`file`, `standard`, `library` with root-relative path or library name). Fail nonzero on missing, unreadable, cyclic or conflicting imports, naming the importer and candidates. Buildlib then drops its regex and copied lists and packages the emitted graph. Fields and acceptance criteria are recorded in Buildlib's `docs/module-graph.md` and BLIB-28; coordinate the consumer change with Buildlib.
- **Acceptance:** `xsht module-graph --root DIR --entry MODULE --format json` emits the graph for XMCP's `mcp.xsh`, `mcp/client.xsh`, `mcp/stdio.xsh` closure and for the `bar.xsh`/`foo/bar.xsh` self-shadow fixture, classifies standard and `stdlib.*` imports from the executable's own tables, and fails on a missing import, cycle and `stdlib` candidate conflict.
- **Fix with:** none
- **Effort:** M

### XSH-713 · P2 · A confined command without network can still open UDP and other sockets

- **Area:** Runtime, confinement
- **Where:** `linux.run_confined`
- **Problem:** The Landlock rules refuse TCP, but UDP, raw and netlink sockets stay open. A confined build action can still send data out or ask a DNS server. Buildlib's confined actions and Laputa's kernel build are the consumers. It is step 2 of [Stuff's order of work](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#system-operations-in-xsh-order-of-work).
- **Recommendation:** Add one policy that refuses every socket except Unix ones. It must hold for the whole descendant tree and be refused on a kernel that can't enforce it. This doesn't make it a boundary for an agent.
- **Acceptance:** A UDP, a raw and a netlink attempt each fail in a test, a Unix socket pair still works, and Laputa's kernel build passes under the policy.
- **Fix with:** none
- **Effort:** M

### XSH-715 · P2 · A root `guard let` over a type with `List[Any]` or `Map[Any]` is refused at load

- **Area:** IR verifier
- **Where:** "driver slot type differs from its defining binding writer" in `src/runtime/eval/indexed/full.rs` (the driver slot check that calls `checked_binding_identity_type`)
- **Problem:** A valid program fails `xsht check` with the internal error `compact.indexed-build`, whose span is line 1 and which names nothing the author wrote. `guard let s = json.read(p"/x")?.require(List[Any]) else { exit 2 }` followed by `print (s.len())` is enough. A record type with a `List[Any]` or `Map[Any]` field fails too; a record with a plain `Any` field passes. The same read with `?` in place of `guard let`, or inside a `proc`, passes, and so does a later step that reads the value only through an annotated `let`. Seen in a Code Mode program that parses a list of records from JSON. Reproduced on release `ba7e3f2ce` and on `aefac4c66`, macOS arm64.
- **Recommendation:** Find where the slot of a guarded root binding gets a type ID other than its writer's when the type holds a container of `Any`, and give both the same type. Keep the check that refuses a forged slot.
- **Acceptance:** A native test checks and runs the `List[Any]`, `Map[Any]` and record forms above, and the forged slot test in `full.rs` still passes.
- **Fix with:** root-cause
- **Effort:** S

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

### XSH-686 · P3 · A list that holds an item of an empty list is refused at load

- **Area:** Checker, IR verifier
- **Where:** "ground producer writer has no authenticated transfer contract" in `src/runtime/eval/indexed/full/verify_schemes/producers.rs`; `enter_untyped_items` in `src/sema/check/local_inference.rs`
- **Problem:** `proc put(values: List[Str]) -> Result[Int, Error] { Ok(values.len()) }` with `for key in [] { let _ = put(["a", key])? }` passes `xsht check` and is refused at load, with a message at line 1 of the file, not at the list. A list of `Str` in place of `[]` runs. The check now reports an operation on such an item, but not one that is only stored in a list. Nobody writes this on purpose, but the check should give the answer.
- **Recommendation:** Report the empty list without an item type in the check, as for an operation on its item.
- **Fix with:** none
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

### XSH-693 · P3 · A bounded literal in a generic body or call is refused at load

- **Area:** Checker, IR verifier
- **Where:** "generic body expression disagrees with its checked type" and "generic call argument does not match its checked parameter slot" in `src/runtime/eval/indexed/full/verify_schemes/`
- **Problem:** With `type Port = Int range 1..=65535`, `var w: Port = 5` in a body with an inferred parameter, and `f(3, 1)` for `proc f(v: Port, g)`, pass `xsht check` and are refused at load. Both run when every parameter has a type.
- **Recommendation:** Accept an integer literal inside the bounds where the verifier compares the literal with its slot.
- **Fix with:** none
- **Effort:** S

### XSH-694 · P3 · A few checked forms in generic code have no proof at load

- **Area:** IR verifier, lowering
- **Where:** `src/runtime/eval/indexed/full/verify_schemes/` and `src/runtime/eval/lower.rs`
- **Problem:** Each of these passes `xsht check` and is refused at load. (1) `let v: Any = [1]` and then `same(v)`, with `pure same(v) { v }`: "local initializer disagrees with its declaration annotation". (2) `pure f(k) { {[k]: 1} }`: "generic expression could not be lowered"; the map comprehension runs. (3) A `tempdir d { … }` in a `try` that also propagates an error of an inferred parameter (`let _ = x?`): "capture contributions disagree with its actual body". (4) `try { for n in [thru(w)?] { … } }` with an inferred `thru` that returns `Ok(x)` or a declared error: "generic call result has no checked instantiation fact"; it runs when the item is bound first.
- **Recommendation:** Fix each on its own; they share no cause.
- **Fix with:** none
- **Effort:** M

### XSH-714 · P3 · Export a program's `cli main` signature as data

- **Area:** Tooling, CLI
- **Where:** `cli main` and its generated help
- **Problem:** The checker knows a program's parameters, their types, defaults and descriptions, but a caller can only get them as help text. An agent has to read prose to call the program.
- **Recommendation:** Print the same signature as JSON from one owner, beside the help text, without running the program. Keep the result type and errors out until a consumer needs them.
- **Acceptance:** The export of a program with positional, optional, repeated and Boolean parameters is enough to build a valid call, and help and export can't disagree.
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

### XSH-683 · P4 · `cargo dev check` stops at Clippy

- **Area:** Developer tools · CI
- **Where:** `src/sema/check` (`expr.rs`, `stmt.rs`, `types.rs`, `call.rs`, `command.rs`, `callable_contract.rs`, `infer_return.rs`, `scheme_values/rebase.rs`, `result_control_tests.rs`), `src/runtime/eval/indexed/full/verify_schemes/producers.rs`; the `check-clippy` step in `dev/build.xsh`; `.github/workflows/lint.yml`
- **Problem:** With the current toolchain, Clippy reports 14 findings in the checker and the scheme verifier, so `cargo dev check` fails before it reaches the steps after it. The findings elsewhere are fixed. None of the 14 is a defect: a nested `if`, `let ... else` that `?` replaces, items after a test module, one large enum variant. No hosted job runs Clippy, so new findings show only in `cargo dev check`.
- **Recommendation:** Fix the 14 by hand once the open changes to these files have landed; `cargo clippy --fix` leaves wrong indentation and moves whole test modules. The owner decides whether the hosted Lint job then runs the same Clippy command: its image has no Clippy component by its Dockerfiles, so `rustup` would fetch it in each run unless the image gains it.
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

### XSH-695 · P4 · Items partly typed by an empty list are refused at load

- **Area:** Checker, IR verifier
- **Where:** `enter_untyped_items` in `src/sema/check/local_inference.rs`
- **Problem:** The check reports an operation on an item of a literal `[]`, but not of a source that only contains one: `[n.len() for n in [[]]].len()`, `[x.y for x in [{y: []}]].len()`, `([] |> enumerate() |> map { |p| p.index + 1 } |> collect()).len()` and `((if c { [] } else { [] }) |> map { |n| n + 1 } |> collect()).len()` pass the check and are refused at load. Nobody writes these on purpose.
- **Recommendation:** Carry the position of the empty list in the item type instead of the source expression, if another change needs that.
- **Fix with:** none
- **Effort:** S

### XSH-710 · P4 · The Millipede arithmetic experiment is still on Lean 4.35.0

- **Area:** Formal, experiments
- **Where:** `experiments/millipede-arith/`; the `lean-toolchain` of [laputa-systems/millipede](https://github.com/laputa-systems/millipede)
- **Problem:** `formal/` is on Lean 4.37.1. The experiment imports `Xsh.Core.Arith` from it but builds with 4.35.0, because the Millipede revision it requires, and Millipede's main branch, are on 4.35.0. A change to `formal/` that needs a newer Lean breaks it, and no CI job builds it.
- **Recommendation:** Move Millipede to the formal project's Lean first, then update the `rev` and the toolchain here and rebuild `Arith` and `Proof`. If Millipede does not move, retire the experiment.
- **Fix with:** upgrade-the-world
- **Effort:** S

