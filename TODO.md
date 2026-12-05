Prefix: XSH
Next: 226

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/ROADMAP.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-231 · P2 · An optional module call with `??` fails to compile with an internal IR verification error

- **Area:** Runtime, lowering
- **Where:** driver-slot lowering of `MatchExpr` temporaries for optional chaining (`plugin?.value(..) ?? default`); the error comes from full IR verification
- **Problem:** With `var plugin: M? = module.load(path)?.require(M)?` for `type M = module { export proc value(n: Int) [] -> Result[Int, Error] }`, the top-level statement `let r = plugin?.value(4) ?? Ok(-1)` aborts before running with `err[compact.indexed-build]: indexed IR could not encode full_ir_verification: temporary driver slot type fact disagrees with its MatchExpr initializer`. The checker accepts the program, so this is a lowering bug, not a user error. Reproduced at `7d7e1a30d` (verification build, Linux x86_64); found during review of the frame-call changes on 2026-12-05, unrelated to them.
- **Recommendation:** Make the temporary driver slot's type fact agree with the lowered `MatchExpr` initializer for optional-call results (likely `Result[Int, Error]?` against the unwrapped arm type). Add a native regression test with the script above, writing the module to a temporary directory.
- **Effort:** S

### XSH-231 · P2 · Path.exists reports a dangling symlink as existing

- **Area:** Standard library, filesystem
- **Where:** `Path.exists` (documented in `docs/reference/stdlib.md` as "Checks a filesystem property for a path")
- **Problem:** `Path("dang").exists()?` returns `true` when `dang` is a symlink to a missing path, so it tests the entry (`lstat`), not the target. POSIX `test -e`, Python's `Path.exists` and Rust's `Path::exists` all follow the link and return false. The reference does not say which applies, and scripts ported from Python or shell inherit the wrong answer silently. Reproduced with the `e1b2e08b6` release build on macOS arm64. Found through usr sync (2026-12-05): the doctor port missed dangling owned paths, and the ffmpeg link check accepted a launcher whose target was gone. usr now uses `fs.stat(path, follow_symlinks: true)` at those sites.
- **Recommendation:** Make `Path.exists` follow symlinks like `test -e`, or keep entry semantics and rename or document it explicitly with a `follow_symlinks:` parameter. Either way, state the choice in the reference and add a dangling-symlink test.
- **Effort:** S

### XSH-230 · P1 · FsRoot.mkdir ignores the umask and creates world-writable directories by default

- **Area:** Standard library, filesystem, security
- **Where:** `FsRoot.mkdir` (`RuntimeOp::FsRootMkdir` in `src/runtime/eval/lowered_run.rs`, `rooted_mkdir` and `rooted_create_dir_all` in `src/modules/fs.rs`)
- **Problem:** When no `mode:` is given, the call defaults to `0o777` and `rooted_mkdir` then calls `rooted_set_mode` with that exact mode, so the process umask never applies. Under umask 022, `fs.open_root(dir)?.mkdir(Path("x").require(RelPath)?)?` creates `drwxrwxrwx`, while `Path("x").mkdir()` creates `drwxr-xr-x`. Reproduced with the `e1b2e08b6` release build on macOS arm64. Found through usr sync's links task (2026-12-05), which created `~/.claude`, `~/.codex` and `~/.config` world-writable in a test home. usr now passes the umask-narrowed mode explicitly.
- **Recommendation:** When `mode:` is omitted, create with `0o777` narrowed by the umask and skip the explicit chmod, matching `Path.mkdir` and `mkdir(2)`. Keep the exact chmod only when the caller passes a mode, and document that difference. Add tests for both forms, with and without `parents: true`, under a non-zero umask.
- **Effort:** S

### XSH-229 · P2 · Each run re-checks and re-lowers the script's whole module closure

- **Area:** Runtime, startup
- **Where:** script entry (`xsh FILE`): parse, check, lower and verify of the entry script and every `use`d module
- **Problem:** No prepared program persists between processes, so a large script pays its full front-end cost on every invocation, even when it does almost nothing. usr sync's XSH executor (`tools/sync/sync.xsh`, about 40 modules) spends 0.31–0.32 s user CPU on `sync launchers fd`, which only prints one line, against near zero for a one-line script. `xsht check` attributes 0.38 s of thread time to the same closure (load 0.06 s, check 0.20 s, lower 0.12 s). Paired benchmarks on macOS arm64 at `e1b2e08b6` (7 interleaved rounds, busy host, usr `tools/bench/bench.py --xsh`) measure XSH at 1.57–1.87x Python's CPU on every sync command, and Python reuses cached bytecode. For short commands the fixed front-end cost dominates.
- **Recommendation:** Cache the verified prepared program on disk, keyed by the runtime build and the content digests of the entry and every module in its closure, and load it instead of rebuilding when every key matches. Store the cache under the user cache directory and fall back to a rebuild on any mismatch or read error. Measure a cold run, a warm run, and a run with one module edited. Add tests that an edited module, a changed runtime, and a corrupt cache entry each force a rebuild.
- **Effort:** L

### XSH-228 · P2 · Every durable write on macOS is a full device flush

- **Area:** Standard library, filesystem, performance
- **Where:** `fs.fsync`, `Path.write_atomic`, `FsRoot.write_atomic` (`src/modules/fs.rs`, through Rust's `File::sync_all`)
- **Problem:** On Apple platforms `File::sync_all` issues `fcntl(F_FULLFSYNC)`, which flushes the drive's cache. Measured on macOS arm64 with the `e1b2e08b6` release build: 100 rounds of `write_atomic` plus a directory `fs.fsync` take 0.80 s, against 0.04–0.10 s for the same sequence in Python with `os.fsync` (plain `fsync`). usr sync's links task journals each link durably, so applying 183 links into an empty home takes 7.9 s wall time (1.4 s CPU) in XSH against 0.84 s in Python. Scripts cannot choose a cheaper ordering guarantee.
- **Recommendation:** Let callers pick the guarantee: for example, `fs.fsync(path, durability: .Barrier | .Full)` and the same option on `write_atomic`, where `.Barrier` uses `F_BARRIERFSYNC` on Apple and `fsync` elsewhere. Document which one is the default. Keep `.Full` available for data that must survive power loss. Test that both options reach the matching syscall on macOS and Linux.
- **Effort:** S

### XSH-227 · P3 · No way to read a bounded prefix of a file

- **Area:** Standard library, filesystem
- **Where:** `Path.read_bytes()`, `Path.bytes_lines()`
- **Problem:** A script that needs the first few bytes of a file, such as a format's magic number, can only read the whole file (`Path.read_bytes()`) or the first line-delimited chunk (`Path.bytes_lines()`), and a binary file's first "line" has no bound. usr sync's archive installers (2026-12-04) detect zip by its `PK\x03\x04` prefix on a downloaded body. Streaming that body to disk to cap memory brings the whole file back into memory just for those four bytes.
- **Recommendation:** Add a bounded read, for example `Path.read_bytes(limit: Int)` or `Path.read_prefix(count: Int) -> Result[Bytes, Error]`, that opens with the same follow rules as `read_bytes` and returns at most `count` bytes. Test it on a short file, an exact-length file, a FIFO and a directory.
- **Effort:** S

### XSH-226 · P2 · An error pulled from a stream aborts the script instead of returning Err

- **Area:** Runtime, error handling
- **Where:** stream pulls through `|> collect()` and `for item in stream` inside a proc whose declared result is `Result[_, Error]`; observed with `archive.list`
- **Problem:** `docs/SPEC.md` says the enclosing result contract admits errors from pulling a stream, so a pull failure should leave the proc as `Err`. Instead it is fatal. In `proc count(location: Path) -> Result[Int, Error] { let entries = archive.list(location.read_bytes()?, .Tar, compression: .Auto)? |> collect(); Ok(entries.len()) }`, a truncated `.tar.xz` ("Truncated: premature eof"), a flipped xz byte ("Corrupt: lzma data error") or random bytes (tar header checksum) end the whole script with exit 3; the caller's `match count(...)` never sees `Err`. The `for entry in archive.list(...)? { ... }` form behaves the same. `archive.list` itself returns `Ok`; the failure surfaces on the first pull. Reproduced with the `e1b2e08b6` release build on macOS arm64. Found while porting usr sync's Player installer (2026-12-04): a corrupt archive whose pinned checksum still matches kills the sync run instead of failing that one task.
- **Recommendation:** Route errors raised while pulling a stream through the same propagation as `?` at the pull site, so they return from the enclosing `Result` proc (and stay fatal only where the contract has no error boundary). Add regression tests for `collect()` and `for` over a failing `archive.list` stream inside a `Result` proc, asserting the caller receives `Err` with the archive error kind.
- **Effort:** M

### XSH-225 · P3 · A top-level loop that publishes a list on every iteration copies it

- **Area:** Runtime, performance
- **Where:** `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (`step_statements` publication before a statement) and `assign_binding_identity` in `src/runtime/eval.rs`
- **Problem:** Appends to a list variable are linear inside procedures and at top level when the loop body's statements read only slots (`items = items.push(i)`, `.extend`, `+`, `+=`: -99% instructions at 8,000 and 16,000 appends). A top-level loop statement that may read published bindings (a call such as `items.push(line.trim())` or `x = x + f(i)`, a method other than `push`/`extend`, `print`, `run`, a pipeline or a `match`) still publishes the changed list first, and publishing converts and copies the whole list, so such loops stay quadratic (8,000 appends with a `match` in the body: 11.0 G instructions).
- **Recommendation:** Publish only the bindings a reader can observe, or publish lists as shared handles so a publication does not copy the vector. Keep the existing top-level aliasing tests (`tests/xsh/list-append-top-level-aliasing.xsh`) passing and add a scaling case with a call in the loop body.
- **Effort:** M

### XSH-224 · P3 · A body limit hides a failing HTTP status

- **Area:** Network
- **Where:** `crates/xsh-net/src/lib.rs` `h12_collect_response` (body-limit check) before the `fail_status` check in the request path (around line 1283), and the matching path near line 1383
- **Problem:** `net.request({url, method: "GET", max_body_bytes: 2, fail_status: true})` against a URL that answers 404 with a larger body fails with `net-body-limit` ("response body exceeds 2 bytes") instead of `net-status` ("HTTP status 404"). The status is known from the headers before any body is read, so a caller that bounds the body to a pinned asset size reports a misleading cause for a missing release. Found while porting usr sync's usr-hook download (2026-12-04).
- **Recommendation:** When `fail_status` is set and the final status is outside 2xx, discard the body and return `NetError::http_status` before collecting it; add a regression test with a small `max_body_bytes` and a 404 body larger than it.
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
