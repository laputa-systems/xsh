Prefix: XSH
Next: 741

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/roadmap.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-725 · P2 · A dense Bool scalar list still stores a full value per element

- **Area:** Dense scalar lists / lowered value representation
- **Where:** `DenseList` in `src/runtime/eval.rs` (`Ints`, `OptInts`); its constructors and readers in `src/runtime/eval/lowered_ops.rs`, `src/runtime/eval/indexed/full/program_image.rs`; evidence in `joshuarli/lab` master 3e8f7ed9 `docs/research/LAB-11-xld-dense-arrays.md` ("Proposed follow-up (2026-12-28): dense Bool scalar lists")
- **Problem:** `List[Bool]` elements are full lowered values (32 bytes each), so xld's per-symbol redirect, live and per-section flag lists in `resolve/gc.xsh`, `resolve/comdat.xsh`, `resolve/icf.xsh`, `layout/thunks.xsh`, `layout/merge.xsh`, `version/pattern.xsh`, `report/trace.xsh` and others spend ~100 KB where a bitmap is ~1 bit per element. `List[Float]` and `List[UInt]` are rare (1 and 0 source lines).
- **Recommendation:** Add `DenseList::Bools` holding a bitmap (or byte) buffer behind the same 16-element threshold, copy-on-write sharing and borrow-only reads as `Ints`/`OptInts`, with a tagged image row that validates the width and bitmap length on load.
- **Acceptance:** A `List[Bool]` program with at least 16 elements narrows to the bitmap representation, round-trips through the package image, shares without copying on read, and matches the interpreter on mutation and iteration; the reduced-kernel harness shows the per-element footprint drop.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-719 · P1 · A TUN device cannot be opened without an ioctl number outside the guarded catalogue

- **Area:** Linux network primitives, ioctl guard
- **Where:** `CATALOGUE` in `src/modules/linux/net_prims/ioctl.rs`; `src/modules/linux/real/net.rs`, `unsupported.rs`; `crates/xsh-registry/src/signature/modules.rs` (`linux` module)
- **Problem:** xnet N0 (`xnet dev/probe/tun_real.xsh`) opens `/dev/net/tun` and calls `linux.ioctl(fd, 0x400454ca, ifreq, 16)`, which the guarded catalogue refuses with `invalid-argument`. TUNSETIFF takes a pointer to a caller-filled `struct ifreq` on a character device; the guard admits only fixed-shape requests whose buffers the kernel may not follow, so the number does not belong in it.
- **Recommendation:** Add one narrow primitive `linux.tun_open(name: Str) -> Result[Int]`: open `/dev/net/tun` with `O_RDWR|O_CLOEXEC`, fill a 16-byte interface name in `struct ifreq`, set `ifr_flags` to `IFF_TUN|IFF_NO_PI`, issue `TUNSETIFF`, and return the descriptor for `unix.read_fd`/`write_fd`/`poll_fd`/`close_fd`. Add its `RuntimeOp`, signature, docs and an unsupported-target stub like `set_ipv4_address`.
- **Acceptance:** With CAP_NET_ADMIN a script creates a named tun device, reads and writes packets on the descriptor, and closing the fd removes the device; without the capability the call fails with the kernel errno; `xsht lint` and the linux native tests pass.
- **Fix with:** os-boundaries
- **Effort:** M


### XSH-722 · P2 · tls_accept cannot request client certificates

- **Area:** Network sockets, TLS
- **Where:** `tls_accept` in `crates/xsh-registry/src/signature/methods.rs`; `net_tcp_tls_accept` in `src/runtime/eval/lowered_run/module_net_socket.rs`; `laputa-rustls-graviola`
- **Problem:** `TcpConnection.tls_accept(cert_chain, key, ...)` builds a server config with no client verifier, so a per-device authenticated control channel cannot use mTLS; xnet has to fall back to an in-session signed challenge.
- **Recommendation:** Add an optional `client_ca: Path?` parameter to `tls_accept`. When given, install a `WebPkiClientVerifier` rooted at that CA and require a client certificate. Check first whether `laputa-rustls-graviola` 0.4.0 exposes the verifier; if not, that crate change blocks this ticket.
- **Acceptance:** A client with a certificate signed by `client_ca` connects and one without, or signed by another CA, is refused; the existing `tls_accept` callers without `client_ca` behave as before.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** M

### XSH-723 · P3 · IPv6 addresses have no helper beside linux.set_ipv4_address

- **Area:** Linux network primitives
- **Where:** `linux` module in `crates/xsh-registry/src/signature/modules.rs`; `set_ipv4_address` in `src/modules/linux/real/net.rs`
- **Problem:** `linux.set_ipv4_address(interface, address, netmask)` configures IPv4 only. `linux.netlink_route_request` already accepts RTM_NEWADDR (20) and returns the kernel errno, so a script can add an IPv6 address today, but there is no parity helper and no typed parse of the ifaddrmsg payload.
- **Recommendation:** Add `linux.set_ipv6_address(interface, address, prefix_len)` mirroring the IPv4 helper (or write it in XSH over `netlink_route_request`), handle EEXIST as the IPv4 helper does, and add the unsupported-target stub.
- **Acceptance:** On a veth pair an IPv6 address added by the helper appears in `linux.network_dump` with the requested prefix, and a duplicate add answers as the IPv4 helper answers for an existing address.
- **Fix with:** os-boundaries
- **Effort:** S

### XSH-724 · P2 · The util-linux timeout tests race the fake docker script against their 200 ms limit

- **Area:** Test infrastructure, util-linux harness
- **Where:** `test_timeout_removes_a_container_the_daemon_creates_after_the_first_removal` and `test_timeout_without_a_late_container_still_cleans_up` in `dev/tests/test-util-linux-check.xsh`; `run_container` in `dev/util_linux.xsh`
- **Problem:** Both tests give `util_linux.container` a `timeout_ms: 200` and then read `calls(fixture)` or `later_verbs(fixture)` made by the fake `docker` shell script. On a loaded Darwin runner the timeout fired before the first `sh` invocation appended its line to `calls`, so the assertions saw `[]`: `Package aarch64-apple-darwin` in release run 52120475909 (12ec751eb) failed `later_verbs(fixture)? == ["rm --force", "container inspect", "container inspect", "rm --force"]` with `left: []` after 17,618 passing tests. The companion test expects `calls(fixture)?.len() == 152` under the same 200 ms limit, so either can fail the same way.
- **Recommendation:** Do not rely on wall time to produce the timeout: let the fake `docker` block on a file or sleep long enough (for example a large `delay` on the first response, or a marker the test writes after the log line exists) so the timeout always fires with the log already written, and keep the delay short enough for the suite. Alternatively raise `timeout_ms` to several seconds and have the fake `docker` sleep for longer.
- **Acceptance:** On a loaded host both tests pass repeatedly, and the timeout path (`cleanup(rt, owned, scratch, late: true)`) still runs its four-verb sequence: `rm --force`, two `container inspect`, `rm --force`.
- **Fix with:** none
- **Effort:** S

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
- **Recommendation:** Stage 4: allocation work in `VerificationTables`, `MaterializedTypes` and `verify_schemes`, which helps cold preparation and first hits. A profile of a first hit of usr's sync entry (d99a097c9, x86_64, 867.6M user instructions, about 75% of them in the verifier) is flat, about 8,000 instructions for each IR instruction, and shows no quadratic scan. The largest single items are 312-byte `ExprView` clones where `expression_view_ref` would do (`verify_expression` 1.4%, `derive_checked_expression_type`, `contextual_argument`, `verify_call_instantiations`), the cloned signature list of `FullDecoder::method_signatures` (1%), the `Vec` stacks of `closed_type_contains_any` and `Type::contains_builtin_parameter`, and the maps `GroundProducerIndex::record` builds (2%). Keep every `SchemeInstantiationBudget` charge, because a program over budget is refused. Compare the output of the ignored test `write_forged_image_verdicts` in `full/formal_bridge/raw_full/image_round_trip.rs` before and after each change; it must be identical. Stage 5: decode cost (lazy or zero-copy sections), in its own RFC if needed. Qualify on native macOS arm64.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-558 · P2 · Calls whose bodies need the scheduler and record constructions cost 5 to 15 times a scalar call

- **Area:** Runtime · calls
- **Where:** the frame machine in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (`push_call_in_owner`, `close_call`, result delivery; `run_leaf` for bodies that need no scheduler); `FullProgram::leaf_row` in `src/runtime/eval/indexed/full.rs`; prepared call sites in `src/runtime/eval/indexed/full/static_calls.rs`; regression check `calls_and_record_constructions_allocate_only_their_values` in `tests/runtime/collections.rs`
- **Problem:** A function whose whole body runs in place on statement rows (`let`, assignment, `if`, `match` and `return` over in-place operands, no call or loop) now runs in one step with a frame that never reaches the scheduler. Guest instructions per iteration (callgrind, profiling profile, x86_64, N=20000 minus N=0) before and after: scalar 1,279 to 1,309; `pure f(m: Map[Any])` 7,634 to 4,973; `proc f(n) -> Result[Int]` with `?` 12,632 to 6,758; the same proc through a local binding 15,271 to 12,164, by name with the result kept 16,909 to 9,326, through a record field 22,227 to 19,860 (measured at #1197). A leaf call inside a larger expression (`total += f(x)?.len()`, `f(x) + 1`, `f(x).field`) now runs in place too when it is the expression's only call: `greet(call)?.len()` 14,462 to 9,311. A record constructor is now one in-place value, and its check answers a record that holds its type's own fields without searching them: five fields with two defaults 13,376 to 7,617, five fields 8,606 to 8,196, a three-field record 6,462 to 6,238. A `let` or `return` of a tree of operands now keeps its body a leaf, so a guard that returns `Err(error.failure(...))` costs 7,565 where it cost 11,325, `if` and `else` that give `Err` and `Ok` 7,627 (11,387), and a body that returns `bytes.unpack_le(d, 1, i)?` in `Ok` 9,702 (17,996). The target of three scalar calls (3,850) is unmet by all of them. A callee that calls or loops still pays the full frame, and a call through a value is resolved, checked and delivered on frames before its body runs. In a release build of 2a979eba1 (`instructions:u`, busy host, 20,000 calls, loop cost subtracted): scalar about 120; `proc leaf(n) -> Result[Int]` with `?` 5,200; the same through a local 10,700 and through a record field 11,000; a proc whose body is one leaf call 14,400; a body with a one-item loop 14,200; a three-field record 3,800. A real workload that pays this is the Rust lexer in `dev/source_metrics.xsh`: `dev/ratchets.xsh check` makes 27.1 million pure calls, none on the scalar route, in 1,285 G instructions. 11.3 million of them are `ident_part`, a body that calls the leaf `ident_start`, and the wrapper alone adds 7,500 instructions a call, about 85 G or 7% of the run. No fleet `pure` takes a callable, so calls through a value come last.
- **Recommendation:** Start with a body that only calls leaves, the `ident_part` shape. Let a body that contains calls start as a leaf and give it a scheduler record only at the first row that needs one. Resolve a call through a local or a record field on the row path as a static call is. For records, what remains is the per-field check and storage steps. Do not add argument types to the scalar plan. Native recursion is ruled out by the native stack depth.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-313 · P3 · A forged slot type fact hides a handle from the block scope that would release it

- **Area:** Runtime, IR verifier
- **Where:** `verify_slot_writer` and `slot_value_type` in `src/runtime/eval/indexed/full.rs`; `verify_callable_facts` and `verify_slot_writer` in `full/verify_schemes/producers.rs`; `declare_slot` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`
- **Problem:** Every program now runs the ground producer proof, and the proof covers the arguments of every ground call. What is left concerns a `let` in a nested driver block. A driver admits such a `let` without a block scope when the slot's type fact is plain data, and `declare_slot` then records the enclosing scope. `verify_slot_writer` refuses a plain fact whose writer has a known scoped type, but accepts one whose writer type it does not derive, such as `let returned = opened()?` with `opened` returning `Result[ProcessHandle]`. A handle in that slot is then released with the enclosing scope and not with its block. The ignored test `a_plain_slot_fact_never_describes_a_handle` in `full/consumer_defect_tests.rs` forges these facts and fails. Only the owner of the 0700 cache directory can write such an image.
- **Recommendation:** Do not refuse every plain slot with an underived writer: 805 checked programs have 29,833 of them (lists, binaries, comprehensions, value blocks). Proving each such slot with `ProducerProof::binding_slot` against its fact makes the ignored test pass, but it refuses 273 of 812 checked programs, most with `ground producer writer has no authenticated transfer contract`, because the producer proof types no source for some loops and patterns. Derive the writer's type there instead (`statement_binding_type`, `pattern_binding_type`, `comprehension_binding_type`, `declared_type` of a `let` value), refuse a type that `holds_scoped_value`, and first count the honest writers that still have no type.
- **Fix with:** make-invalid-states-unrepresentable
- **Effort:** M

### XSH-622 · P3 · A module value cannot be used in a generic body

- **Area:** Checker, lowering, verifier
- **Where:** the scheme body lowering in `src/runtime/eval/lower.rs` (`lower_scheme_*`); `body::verify_body` and `BindingAccess::StaticCallableNamespace` in `src/runtime/eval/indexed/full/verify_schemes`; `static_contract_instance` in `src/sema/check/callable_contract.rs`
- **Problem:** `docs/SPEC.md` 4.9 accepts an import wherever a contract type takes it. In a function with an unannotated parameter the checker accepts these forms and the program is refused at load (rerun on 2026-12-24): with `type C = module { export pure wrap(x: Int) -> Int }`, a call through a module contract, `pure g(y, m: C) { let _ = y; m.wrap(4) }` (`generic expression is outside the supported parameter projection path`); a bound or passed import, `let m: C = wg` or `used(wg)` (`checked expression type row is neither callable ...`); and a returned import, `pure g(y) -> C { let _ = y; wg }` (`generic body return does not match its scheme return`). A call on a propagated module, `pure g(y) -> Result[Int] { let _ = y; Ok(built()?.wrap(8)) }`, is refused like the first. The first and the last fail also when the export is not generic, so the gap is module values in scheme bodies, not the plan of a generic export. Only `wg.wrap(4)` on the import's own name works, and a module contract parameter that the body passes on without calling it. Outside generic bodies, two forms are still refused at load: `var g = wg` followed by `let m: C = g`, and an exact contract as a list item, `let xs: List[E] = [wg]` with `type E = exact module { ... }`.
- **Recommendation:** First give scheme bodies a module value with a closed contract type: a call through it, a binding, an argument and a return, proved with a module whose exports are not generic. Then record module plans there with evidence owned by the scheme. Keep the rule that an exact type never vouches for a plan, since the plan's own destination is exact; `static_module_return_contract` in `producers.rs` shows how a declared contract is looked up instead.
- **Fix with:** architect
- **Effort:** L

### XSH-716 · P3 · A CPU limit misses early children and leaves its cgroup behind

- **Area:** Runtime · cgroups
- **Where:** `CgroupScope` in `src/runtime/cgroup.rs`; `assign_cgroup_pid` in `src/modules/unix.rs`, `assign_pid` in `src/runtime/process.rs`
- **Problem:** `--cpumax` moves the child into its cgroup after the spawn, so a process the child started before that runs without the limit. `unix.spawn_process_group` and its variants drop the scope on return, while the child still runs, so the directory cannot be removed and stays for good.
- **Recommendation:** Let the child join before it executes, with the hook `process.with_cgroup` uses, and give the directory an owner that outlives the call, or refuse the limit on launches that return a running process and point to `process.with_cgroup`.
- **Acceptance:** A child that forks at once is limited with its children, and no launch leaves a cgroup after its processes ended.
- **Fix with:** os-boundaries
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

### XSH-718 · P4 · A counted repeat inside another repeat can match too much

- **Area:** Regular expressions
- **Where:** `tre_expand_ast` and `tre_copy_ast` in `third_party/musl-regex/regcomp.c`; `native_pattern` in `core/lib/gnu_regex.xsh`
- **Problem:** `echo abbb | grep -oE '((b{2})?.){2}.'` prints `abbb`. GNU grep prints `abb`, the only possible match. The matcher writes a counted repeat out as copies, and the copies of an inner one probably share position numbers. Unproven. Upstream musl has the same fault. Of 2,000 random patterns with counted repeats, two answered differently from GNU grep; of 3,000 without, none did.
- **Recommendation:** Number the copies apart in the expansion, or keep such patterns off the C matcher in `native_pattern`.
- **Acceptance:** The pattern above prints `abb`, and random patterns with counted repeats answer as in GNU grep.
- **Fix with:** none
- **Effort:** S

### XSH-710 · P4 · The Millipede arithmetic experiment is still on Lean 4.35.0

- **Area:** Formal, experiments
- **Where:** `experiments/millipede-arith/`; the `lean-toolchain` of [laputa-systems/millipede](https://github.com/laputa-systems/millipede)
- **Problem:** `formal/` is on Lean 4.37.1. The experiment imports `Xsh.Core.Arith` from it but builds with 4.35.0, because the Millipede revision it requires, and Millipede's main branch, are on 4.35.0. A change to `formal/` that needs a newer Lean breaks it, and no CI job builds it.
- **Recommendation:** Move Millipede to the formal project's Lean first, then update the `rev` and the toolchain here and rebuild `Arith` and `Proof`. If Millipede does not move, retire the experiment.
- **Fix with:** upgrade-the-world
- **Effort:** S

### XSH-726 · P2 · The xshi directory-listing cache test depends on the wall clock

- **Area:** Interactive completion / tests
- **Where:** `directory_modified_this_second_is_never_reused` in `crates/xshi/src/interactive/complete.rs`; the cache rule in `complete_in_dir`
- **Problem:** The test writes `one`, lists the directory, writes `two` and restores the directory mtime to the first listing's stamp, then expects both names. It passes only when the first listing runs in the same wall-clock second as the directory's mtime: if the second ticks before that first listing, `complete_in_dir` caches the listing (`read_started > st_mtime`), the restored stamp matches the cache entry, and the second listing returns one name (`left: 1, right: 2`). Observed once on a PR run (xshi interactive::complete::tests).
- **Recommendation:** Make the test independent of the clock: set the directory's mtime to a second in the future (now + 5) so a listing is never cached, or inject the clock the cache compares against.
- **Acceptance:** The test cannot observe a second boundary: it passes with the directory mtime stamped in the future (or a fixed clock) and still fails if the same-second guard is removed.
- **Fix with:** none
- **Effort:** S

### XSH-727 · P3 · The signalled stage deadline test fails when the stage ends before the signal

- **Area:** Tests / stage deadlines and signals
- **Where:** `tests/xsh/stage-deadlines.xsh`: `signalled`, `signalled_outcomes`, `test_a_signal_from_another_process_ends_a_stage_before_later_operands`
- **Problem:** The signal is sent by `sleep 0.05; kill -USR1 $1; : > $2` while a stage runs (`[0] |> repeat(40000000)`). On a loaded host the stage ends before the signal lands: the `sent` marker exists, so the later operand raises division by zero and the hook prints `hook` when USR1 arrives. stdout is `hook\n` rather than the `after 0\n` late marker, so `signalled_outcomes` does not retry, and the assertion expects exit 7 with empty stderr fails (`repeat, default route: hook` plus `runtime.error: division by zero`). Observed once on the Darwin release packaging of `29e03d431` (run 52319190910, job 161820368056, 16:17Z); 17626 other tests passed.
- **Recommendation:** Treat a run whose `sent` marker exists after the stage ended as a late signal and retry it, regardless of stdout, instead of keying only on the `after 0` line; or make the stage reliably outlast the signal delay.
- **Acceptance:** A run where the stage finished before the signal (sent marker present) is retried rather than counted as a failure, while a signal delivered during the stage that misses a checkpoint still fails the test.
- **Fix with:** none
- **Effort:** S

### XSH-728 · P2 · Readiness waits cannot poll a UDP socket or a file beside a TLS connection

- **Area:** Network sockets, readiness polling
- **Where:** `net.wait_ready` in `crates/xsh-registry/src/signature/modules.rs` and `net_wait_ready` in `src/runtime/eval/lowered_run/module_net_socket.rs`; `UdpSocket` in `src/modules/net_socket.rs`; `TlsStream` in `crates/xsh-net/src/tls_stream.rs`
- **Problem:** xnet's adapter (a single-threaded `poll()` loop over UDP fds plus a TLS socket; xnet `docs/n5-n6-plan.md` §5, case N6-B-UNIT-003) cannot be written in XSH: `net.wait_ready` admits only `TcpConnection` (`net.connect`), `TcpListener` and `Http2Connection`, so a `UdpSocket` from `net.udp_bind` cannot be waited on together with the TLS `TcpConnection`. There is no readiness op for a `File` either. The TLS side is already a nonblocking state machine (`TlsStream` steps `WantRead`/`WantWrite`, partial `send_some`), and `net.connect`/`tls_connect` are deadline-sliced nonblocking loops, so the missing part is the fused readiness surface.
- **Recommendation:** Extend `net.wait_ready` to admit `UdpSocket`s (readable/writable positions in its result) and add a general readiness wait for files/fd holders (or an `io.wait_ready` over `List[File]` plus sockets), reusing the existing `wait_any_ready` fd poll; return the datagram source address with the UDP readiness position if xnet needs it without an extra `recv_from`.
- **Acceptance:** A program polls one UDP socket and one TLS `TcpConnection` (and a file) in a single `net.wait_ready` call: a datagram arrives, the TLS socket has decrypted bytes, and the file is readable, each reported by position; a timeout returns the empty result; the existing TcpConnection/TcpListener/Http2Connection cases are unchanged; a dataplane ping-pong between two XSH processes runs in one loop.
- **Fix with:** os-boundaries
- **Effort:** M
- **Shape chosen (2026-12-29, with xnet):** a new one-poll call `net.wait_any(udp, tls_readable, tls_writable, listeners, files, timeout)` returning index lists (`udp_readable`, `udp_writable`, `readable`, `writable`, `listeners`, `files`), leaving `net.wait_ready`/`NetReady` untouched; lane started on `feat/net-wait-ready`.

### XSH-729 · P3 · The XSH TLS client stack inside a Crabc-linked compiled closure is unproven

- **Area:** Native compilation, C library, TLS transport
- **Where:** `crates/xsh-net/src/tls_stream.rs` and `laputa-rustls-graviola`; `dev/libc.xsh` (`XSH_LIBC=crabc`); `experiments/native-lex` closure work
- **Problem:** xnet's adapter-convergence plan (owner steering 3f223f0b) wants the ~19.45 MiB C/OpenSSL adapter to disappear into an XSH runtime transport module inside a `<=2 MiB` compiled binary. XSH's TLS is Rust (`rustls-graviola`) on the normal `std`/XSH runtime today, and nothing shows that stack can link in a Crabc/no_std compiled closure or fit the size gate. This is a feasibility question, not an accepted design.
- **Recommendation:** After closure-driven specialization lands (reachable-code trimming of the compiled runtime), measure a minimal TLS-client closure compiled to a static x86-64 musl Crabc binary: does `rustls-graviola` build without std against `crabc-rs`-provided primitives, what is the size, and what throughput does a ping-pong reach? Hold the adapter removal until that measurement exists; keep the C adapter meanwhile.
- **Acceptance:** A recorded measurement of a Crabc-linked static binary with the XSH TLS client stack (size breakdown, handshake and echo throughput, no OpenSSL) or a stated blocker showing why it cannot fit; the direct/relay parity gates (101%/100%, 96.99% DERP) unchanged by any change.
- **Fix with:** none
- **Effort:** L
- **Scope (2026-12-29, CoS):** measurement-only P3, blocked on closure specialization (roadmap "Expand deployment" step 6) existing; re-scope and measure when it does.

### XSH-730 · P1 · SharedMap has no 16-bit atomic load/store

- **Area:** Filesystem, shared mappings, atomics
- **Where:** `SharedMap` methods `load_u32`/`store_u32` in `crates/xsh-registry/src/signature/methods.rs`, lowering in `src/runtime/eval/lowered_run/module_fs.rs` (`FsMapLoadU32`/`FsMapStoreU32`), implementation in `src/modules/fs.rs` (`load_u32`/`store_u32`); `read_at`/`write_at` are checked copies, not atomic.
- **Problem:** Mandatory upstream XSH correctness deliverable (owner steering 2026-12-29T03:10Z, xvmm review c6081f19; top of the correctness queue after the current lanes). xvmm (pinned XSH runtime 3143553a3) keeps a two-byte virtqueue used index in a `SharedMap`, and updating it after a `fence(Release)` goes through the checked two-byte `write_at` copy — there is no atomic 16-bit store, and no 16-bit load either. Only 32-bit `AtomicU32` accesses exist, so a 16-bit field either cannot be updated atomically or must pad to 4 bytes and share a word with other fields.
- **Recommendation:** Add `SharedMap.load_u16(offset, order) -> Result[UInt]` (Relaxed/Acquire/SeqCst; offset aligned to 2 bytes; bounds-checked within the mapping) and `SharedMap.store_u16(offset, value, order) -> Result[Unit]` (Relaxed/Release/SeqCst; value fits in 16 bits; 2-byte aligned) with the same fs-map failure semantics and `RuntimeOp` pattern as the 32-bit pair; also consider `u8` if other ring fields need it. Update the registry, eval lowering, the native translator's `SharedMap` method table, formal coverage entries for the new runtime ops, and the SPEC section for `SharedMap` atomics.
- **Acceptance:** Two XSH processes mapping the same file: one stores a u16 with `Release` after a fence, the other loads it with `Acquire` and observes the value; a misaligned offset or out-of-range offset returns the documented fs-map error; a value above 65535 is refused; the existing `load_u32`/`store_u32` and `read_at` semantics are unchanged. Qualified through the real xvmm consumer witness: xvmm's virtqueue used-index publication compiles and runs its conformance against the fixed XSH (coordinate with the xvmm captain), and the xvmm Known limits paragraph is updated. Delivery is coordinated with the existing XSH/crabc runtime qualification campaign (qualified in that runtime, not only the scripting build).
- **Fix with:** os-boundaries
- **Effort:** S

### XSH-731 · P1 · Registered guest memory cannot be released before process exit

- **Area:** Shared mappings, guest memory registration (KVM), lifecycle cleanup
- **Where:** `SharedMap` in `crates/xsh-registry/src/signature/methods.rs` and `src/modules/fs.rs` (`close_map` / `SharedMapping::release`); KVM memory registration path used by xvmm (`linux.kvm_set_memory` / `KVM_SET_USER_MEMORY_REGION`); where guest-memory registration is tracked in the runtime
- **Problem:** Mandatory upstream XSH correctness deliverable (owner steering 2026-12-29T03:10Z, xvmm review c6081f19; top of the correctness queue after the current lanes). xvmm's shared lifecycle epoch records (xsh at the pinned runtime; xvmm `docs/roadmap.md` Known limits) that `SharedMap.close` releases the mapping only while no nonempty range has been registered as guest memory — the first nonempty KVM memory-slot registration pins the mapping until the process ends. So when a VM start fails after the first RAM slot is registered (`BuildFailure.Pinned`), the monitor must exit so process exit releases the mapping, and a second board or a restore in the same process keeps the earlier mapping until exit.
- **Recommendation:** Structural ownership, not an unrestricted manual `unpin()`: tie each guest-memory pin to the owning VM and slot so it ends when the registration does. Track live `(vm, slot) -> (mapping, offset, length)` registrations in the runtime; drop a registration's pin when the slot is overwritten on the same `(vm, slot)`, when it is deleted with length 0 (`KVM_SET_USER_MEMORY_REGION` with length 0), and when the VM descriptor is closed (`kvm.destroy(vm)` closes `vm.fd` through `unix.close_fd`, so hook that close in the runtime to drop every slot the VM owns); a pin protects only ranges a live slot still names. `SharedMap.close` unmaps when no live slot references the mapping; while a slot still names it, `close` fails with the documented `fs-map` facet and the mapping stays live; after the last slot is gone, `close` or `Drop` munmaps.
- **Acceptance:** In one process: create a SharedMap, register a nonempty KVM slot, overwrite or delete the slot with a length-0 registration (or close the VM fd as `kvm.destroy` does), and `close` the mapping — the pages are released without exiting the process; `close` while a slot still names the mapping fails with the documented facet and the mapping stays pinned; a failed VM start after the first slot registration cleans up RAM and starts a second VM in the same process. Qualified through the real xvmm consumer witness: xvmm's VM-lifecycle reclaim test (failed start then clean restart in one monitor) runs against the fixed XSH (coordinate with the xvmm captain), and the xvmm Known limits paragraph is updated.
- **Fix with:** os-boundaries
- **Effort:** M

### XSH-732 · P3 · `lslocks` can repeat a lock row the reference prints once

- **Area:** Core commands / lslocks, `/proc/locks` parsing
- **Where:** `core/lib/locks.xsh` `collect` (reads `/proc/locks` once, one row per parsed line) and `core/tests/test-lslocks.xsh::test_lslocks_filter_non_utf8_outside_literal`
- **Problem:** In the aarch64-linux release `Test Linux target` job of `dab860e79` (2026-12-29T03:41Z; 18,861 passed, 1 failed) the test failed: the system oracle printed one `python3 <pid> POSIX WRITE … non-utf8-filter` row for the script's `lockf` lock, and xsh `lslocks -- -p <pid> -Q '\xff PID > 0'` printed the same row twice. The same test passed on GitHub Test for the same commit, so this is either a race in what `/proc/locks` showed during the two invocations (a lock listed twice while it is being created or removed) or xsh emitting a duplicate row for one lock; the assertion output is truncated by the log so the second half of xsh's stdout is not visible.
- **Recommendation:** Reproduce in the xsh-test container under load (the test's python3 helper holds a POSIX `lockf` lock; loop the oracle and xsh invocations while a second process churns locks on the same file) and check whether `/proc/locks` itself ever lists the same lock twice during the transition; if xsh's `collect` rows are unique per `/proc/locks` line, dedupe identical `/proc/locks` (id, pid, inode, start, end, mode) lines in the applet instead — the oracle does not repeat them; if the oracle also repeats them sometimes, retry the test invocation when oracle and xsh differ only by duplicated rows.
- **Acceptance:** Either `lslocks` never prints the same `/proc/locks` lock twice (dedupe by id making the applet's output match the oracle under churn), or the test retries a race-only difference and a wrong row still fails; the loop described above runs 100 iterations without a mismatch.
- **Fix with:** none
- **Effort:** S

### XSH-733 · P2 · xnet native-compilation M0: no compiled hello binary for the reachable closure exists

- **Area:** Native compilation, closure specialization, deployment
- **Where:** `experiments/native-lex` (`native-lex package` + `native-program`, behind the `native-lex` Cargo feature); `docs/roadmap.md` "Expand deployment" step 6; xnet `docs/n6-native-compilation.md` and its `dev/n6/native-compile/closure.json` manifest (42 reachable modules, 651,954 B; xnet main 0be3086, owner gap-closure review bd1a31ba)
- **Problem:** Campaign ask, not a ticket-sized change (recorded 2026-12-29 from the xnet gap-closure direction "drive the M0 hello binary with XSH's compiler, then closure specialization"). xnet needs a compiled hello/daemon binary for its reachable closure to measure size and close `N6-B-UNIT-002`; today the native compiler is the opt-in experiment: `native-lex package` compiles covered functions (xld: 1,270/1,459 default, 1,352/1,459 with `--hybrid` verified native→interpreted boundaries, 92.66% of functions / 98.99% profile-weighted) into a `native-program` that embeds the generic ~31 MB runtime (xld's binary is ~108 MB), whole-program effectful compilation (effects `net`/`fs`/`sqlite`/`process`/`linux`/`tls_*`/`unix.*`, recursion, `defer`, deadlines/signals) is still refused in `translate.rs`, and closure-driven specialization/runtime trimming has not started.
- **Recommendation:** Treat as the next structural campaign after the current codegen/coverage lanes: (1) first small step — a manifest-driven reachable-set check in XSH that consumes xnet's `closure.json` and reports reachable modules/capabilities vs the manifest (xnet can provide the format); (2) whole-program effectful admission on top of hybrid boundaries; (3) closure specialization and runtime trimming (include only reachable modules + transitive stdlib; omit tooling, unused stdlib, generic runtime surface); (4) a compiler interface taking entrypoints/manifest and emitting static `x86_64-linux-musl`/`aarch64-linux-musl` binaries with per-component size and refused-function reports; then measure xnet's M0 (size, handshake/echo, memory, throughput) against the `N6-B-UNIT-002` gates (≤2 MiB closure, ≤5 MiB idle private memory, ≥95% direct throughput).
- **Acceptance:** A compiled hello/daemon binary for xnet's reachable closure exists with a size breakdown and passes or states the gap against the N6 gates; the reachable-set check fails on manifest drift; no xnet repository edits (all through XSH).
- **Manifest format (xnet, 2026-12-29, main d910aac):** `dev/n6/native-compile/closure.json` (`schema_version: 1`; generator `dev/n6/native-compile/closure.xsh`; deterministic, sorted, no timestamps): `entrypoints` (6 scripts: src/control/controller.xsh, src/node/{agent,daemon,node}.xsh, src/path/agent.xsh, src/relay/relay.xsh), `pending_entrypoints`, `reachable_modules` / `unreachable_modules` (list of `{path, bytes, lines}`; 42 reachable = 653,502 B, 9 unreachable = 44,542 B), `totals` (`{all, reachable, unreachable}` of `{bytes, lines, modules}`), `xsh_modules` (13 entries `{name, symbols: [Str], used_by: [module path]}` — the runtime-surface input for closure specialization), `xsh_method_calls` (`{name, used_by}`), `generator`. xnet also ships `dev/n6/native-compile/closure-check.xsh` (verify == recomputed closure, fail on drift, `--write` to regenerate) as the reference implementation.
- **Fix with:** none
- **Effort:** L

### XSH-734 · P2 · Warm runs of small scripts spend most of their time preparing each called function on first call

- **Area:** Prepared cache, lazy per-function preparation, warm-path startup
- **Where:** `FullExecution::for_function` in `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` (called on first call at lines ~2511/2542/2563/3357/4593/4660/5827/8850); the prepared image and units in `src/prepared_cache.rs` and `src/runtime/eval/lowered_run/units.rs` (entry image, module images and shared units are cached; per-function execution is built in-process at first call); `docs/rfc/XSH-483-proof-carrying-prepared-images.md`; `docs/SPEC.md` 3.1 prepared cache and receipt
- **Problem:** XTS round-54 warm-path measurements on Linux arm64 (`aeff83c03`, prepared-cache hits, 10 Bun-comparable rows; xts `.work/tmp/r54/REPORT.md`): for rows under ~35 KB, first-call preparation of each function the run touches is most of warm execution. In-process N=1 minus N=2 under a warm prepared cache: emit-project 93,306 allocations at N=1 → 2,186 steady (first call = 91,120 = 98% of warm exec allocations); emit-mitt 211,416 → 35,033 (first 83%); bundle-mitt 221,499 → 39,340 (82%); transpile-mitt 372,941–410,437 → 163,927–195,571 (52%); emit-tinyspy 416,811 → 198,099 (52%); bundle-tinyspy 485,870 → 253,772 (48%); transpile-tinyspy 1,045,787 → 780,701 (25%); stuff-worker 1,913,066 → 1,681,615 (12%); stuff-dashboard 1,772,538 → 1,538,955 (13%); voxl 1,995,064 → 1,720,713 (14%). That is 91k–265k allocations and 26–68 ms per process on small rows spent in lazy per-function preparation — e.g. a 9-line `function_signature` costs 1.4 ms on its first call and a 12-line `statement_names` 984 us. Separately, the fixed per-process cost on a warm hit is ~50 ms per `xsh` invocation (36 ms hit preparation + startup), already at XTS's ≤50 ms target for emit rows. The stored image is reused; the per-function `FullExecution` (lowering rows + schemes the function needs) is rebuilt on first call every process.
- **Recommendation:** Make per-function preparation part of the prepared-cache hit, or make it proportional to executed code: (1) persist the per-function lowered/checked row tables (or the parts of `FullExecution::for_function` that are deterministic from the verified program image — schemes, rows, leaf classification) beside the entry/unit image, loaded lazily per function from the stored image instead of rebuilt; the proof-carrying prepared image already binds the image to the verified program, so a stored per-function execution is covered by the same proof; (2) for functions the program never calls on many runs, keep them unprepared — so a function's preparation cost should be paid once per process at most (cache `FullExecution` per function index for the process lifetime rather than per call site if it is currently rebuilt), and the first-call work should shrink; (3) cut the 36 ms hit preparation (decode + structure + proof + full verifier on first hit — XSH-483 Stage 4 tables/schemes work) and startup for the fixed ~50 ms cost. Measure with XTS's N=1/N=2 attribution on the same rows and with `XSH_PREPARED_CACHE_RECEIPT` phases (decode/structure/proof/full) plus allocation counts.
- **Acceptance (XTS numbers, Linux arm64 aeff83c03, warm prepared hit, round-54 harness):** in-process N=1 warm exec allocations ≤ 1.15 × steady-state (N→∞) on every measured row — emit-project ≤ 6k (from 93,306), emit-mitt ≤ 45k (from 211,416), bundle-mitt ≤ 48k (from 221,499), transpile-mitt ≤ 240k (from 373–410k), emit-tinyspy ≤ 240k (from 416,811); big rows (stuff-worker 1.91M, stuff-dashboard 1.77M, voxl 2.0M; ≤ 25% first-call share) need no target. First-call wall per small row ≤ 5 ms (today emit-project ~26–68 ms; a 9-line `function_signature` 1.4 ms first call). Unvisited functions stay unprepared (lazy load per function) and the per-process first-call cost does not grow with program size. A warm hit does not grow the stored entry beyond a bounded size; semantics and the receipt contract are unchanged; the XSH-483 proof/verifier story is preserved (no skipped verification).
- **Acceptance (held cost — XSH-483 Stage 4, same change set):** warm-hit prep (decode + structure + proof + verifier) 36 ms → ≤ 10 ms so the fixed `xsh` warm invocation cost is ≤ 20 ms (today ~50 ms = 36 ms hit prep + startup); this is the floor for XTS's emit-row ≤ 50 ms ladder target (10 ms prep + ~5 ms exec ≈ 15–20 ms).
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-735 · P3 · `Str.byte_at` returns `Int?`, costing an option per byte in hot scanners

- **Area:** Strings, byte scanning
- **Where:** `Str.byte_at` in `crates/xsh-registry/src/signature/methods.rs`; lowering in `src/runtime/eval/lowered_run/`
- **Problem:** XTS round-54 warm-path profile: `text.byte_at(i) ?? -1` allocates nothing but shows up in hot scan loops (XTS's scanner is now inlining ASCII class tests; steady scan is ~22% of transpile-mitt). Every byte read pays an optional result that is immediately defaulted, and a bulk slice scan is not expressible without that per-index optional.
- **Recommendation:** Add a non-optional byte accessor for in-range reads (e.g. `Str.byte_at_unchecked`-style checked-by-caller accessor whose contract is the caller's bounds check, or `Str.byte_in_range(i, end)` returning `Int` for `0 <= i < end`), and/or a bulk `Str.find_byte_in(range, class)`/`bytes.find` scan primitive so scanners do not loop per byte through optionals. Keep `Str.byte_at` unchanged. Document the contract in the API docs and add tests for out-of-range behaviour of the new form.
- **Acceptance (XTS numbers, Linux arm64 aeff83c03):** a non-optional integer byte accessor (checked by caller, 0 allocations) and/or a bulk scan primitive is used by an XTS-shaped ASCII scan loop and matches the optional form's output on all bytes including non-ASCII and boundaries; XTS scanner steady scan of a 16.5 KB / 4,868-token source: 55 ms / 29,746 allocations today → target ≤ 40 ms / ≤ 25,000 allocations (alloc goal already met by the XTS-side inlining; the wall target asks for the bulk scan); existing `Str.byte_at` semantics unchanged.
- **Fix with:** make-it-fast
- **Effort:** S

### XSH-736 · P3 · `test_regex_searches_stop_at_a_deadline_inside_one_call` intermittently fails on fast runners

- **Area:** Regex runtime, deadline/cancellation checkpoints, tests
- **Where:** `tests/xsh/regex-literals.xsh` (`test_regex_searches_stop_at_a_deadline_inside_one_call`); the regex search/replace loop and `within` deadline checkpoints in `src/modules/regex.rs` (and its runtime)
- **Problem:** Failed once on the x86_64-unknown-linux-musl release packaging run (`Package x86_64-unknown-linux-musl`, job 162376772275, 2026-12-29T09:44:54Z, 554579b72): `AssertionError.Failed: assertion failed: false: the search ignored the deadline` in 14 ms (1 failed / 18,872 passed). The test runs seven operations under `within 1ms` over a 4,000,000-byte text (`search.matches`, `search.find`, `search.captures`, `search.replace`, `nothing.replace`, `rx"a".replace(text, with: "b")`, and a backtracking `matches`) and requires every one to return `Err(Timeout)`. A search that completes inside 1 ms on an idle/fast runner legitimately returns `Ok`, so the assertion is timing-dependent (the `rx"a".replace` path over 4 MB is the most likely to finish inside the deadline).
- **Recommendation:** Make the test deterministic rather than timing-dependent: use a text size or regex that provably cannot complete within a short deadline (e.g. a large enough input such that a lower bound on the scan cost exceeds the deadline by a wide margin), or lower the deadline to a value the runtime treats as already expired (if `within` accepts `0ms` as immediately expired, or add a test-only expired-deadline injection), or assert on both outcomes where `Ok` is only accepted if the elapsed time is under the deadline. Keep the property being tested: a body ending in one call has no later checkpoint, so the regex search itself must notice the deadline. Do not weaken the deadline checkpoint itself.
- **Acceptance:** The test passes reliably (e.g. 20 consecutive runs on an idle machine) while still failing if the regex search deadline check is removed (verify by temporarily disabling the checkpoint).
- **Fix with:** root-cause
- **Effort:** S

### XSH-737 · P2 · Record construction and spread cost dominate steady-state allocation (single-alloc records)

- **Area:** Values, records, lists, maps — allocation cost of ordinary record code
- **Where:** record construction (`{...}` / enum-payload records) and record spread (`{...r, f: v}`) in `src/runtime/eval/lowered_run/` (value lowering and `rt` helpers for records and shape construction), `LoweredValue`/`Shape::record` in the runtime, and the dense-list / COW helpers these build on
- **Problem:** XTS round-55 warm-path measurements (Linux arm64, `xsht runtime-stats` N=100 vs N=1100 loop; xts `.work/tmp/r55/REPORT.md`): XTS's parser steady-state cost is dominated by XSH record construction, not an XTS algorithmic problem. Measured per-record costs: `model.Span(start, end)` = 3 allocs / 144 B; `model.ReadName("x")` enum-payload record = 8 allocs / 264 B; `model.Statement` (12 fields) = 13 allocs / 904 B; a one-element `[model.Span(...)]` list = 8 allocs / 461 B; context field write `c.context.f = v` = 2.5 allocs / 212 B; explicit spread `c = {...c, context: {...c.context, f: v}}` = 19 allocs / 6,144 B; `m[k] = v` on a shared 100-entry Map = 35 allocs; `{k: v for {k, v} in m}` rebuild = 447 allocs. Baseline parse of tinyspy `index.test.ts` (16,500 B, 4,868 tokens): 363,884 allocs / 88.3 MB per pass = 22 allocs per input byte, ~75 allocs per token (scanner 5.2/token, parser ~69/token), with the parser building ~45–75 records per token. A single-allocation record (or scalar replacement) would remove most of the 364k steady allocs per pass.
- **Recommendation:** (1) Single-allocation record construction for small fixed-shape records (2-field `Span`, enum payloads, 12-field `Statement`): allocate a record's fields (and slab for scalar fields) in one block instead of one allocation per field/list, target ≤1 alloc per record and ≤2× field bytes. (2) Cheaper copy-with-update for record spread `{...r, f: v}` (19 allocs / 6,144 B vs 2.5 / 212 B for a direct write): in-place write when the record is uniquely owned, or a single-block copy-with-update instead of a field-by-field rebuild; XTS has ~14 context/scope spread sites. (3) Map rebuild comprehension `{k: v for {k, v} in m}` 447 allocs vs persistent copy+assign 35 at 100 entries (XTS switched to copy+assign; make the comprehension reuse the persistent map path or pre-size it). This is the natural follow-up to XSH-734 once the prepared-cache lane lands; keep semantics identical (COW for shared records, identical output) and measure with XTS's per-record harness and the parse pass totals.
- **Acceptance (XTS numbers):** `model.Span` construction ≤1 alloc (from 3), enum-payload record ≤1 alloc (from 8), `model.Statement` ≤1–2 allocs (from 13), `[...]` one-element list ≤2 allocs (from 8), record spread ≤3 allocs / ≤600 B (from 19 / 6,144 B) or a direct-write equivalent; tinyspy parse steady-state allocations per pass drop substantially (target ≤ 50% of 363,884), with byte-identical output and unchanged COW semantics when the record is shared.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-738 · P2 · `xsht profile` for compiled native and hybrid execution: native stack sampling, allocation/COW/boundary attribution, and a unified report without GDB/Python

- **Area:** Profiling, native-lex runtime, xsht
- **Where:** `crates/xsht/src/cli/profile.rs` (report, `--json`/`--folded`/`--compare`, `xsht-profile/1`); `src/runtime_stats.rs` (`run_script_with_profile`, `ScriptProfile`, `RuntimeAllocationStats`); `src/mem_track.rs` (`CountingAllocator`, `AllocTraffic`, worker stages); `experiments/native-lex/runtime.rs` (`Runtime`, `Entry::run`, `enter_call`, `fits_hook`, `call_span`, `NATIVE_BOUNDARY_CALLS`/`NATIVE_BOUNDARY_NS`, `INTERPRETED_BOUNDARY_CALLS`/`INTERPRETED_BOUNDARY_NS`); `experiments/native-lex/translate.rs` (generated function names `xsh_{index}_{name}`, line 3123); `src/runtime/eval.rs` (`make_mut_shared_list`, `replace_shared_list_item`), `src/runtime/eval/lowered_run.rs` (`store_list_item`), `src/modules/bytes.rs` (`with_bytes_arc`), `Cargo.toml` `[profile.profiling]`; `dev/native.xsh`, `dev/ci_native_program.xsh`; xld `evaluation/native/profile-hybrid.sh` + its GDB sampler as the independent oracle
- **Problem:** Interpreter profiling (`xsht profile --json`), allocation profiling (`mem_track`), xld phase timing (`XLD_TIMING`) and boundary stats are XSH-native, but **compiled-native stack sampling is still GDB + a Python sampling script** (the lab image has no perf; xld's hybrid self-profile uses `XLD_TIMING` + gdb stop-samples every ~0.05-0.12 s). Routine fleet performance hillclimbs on native/hybrid programs cannot depend on GDB/Python. Owner steering (2026-12-29): `xsht profile` must transparently support **interpreted, native and hybrid** execution with one unified report: (1) function-level CPU time and call stacks, (2) allocation volume and peak live memory, (3) collection cloning and copy-on-write events, (4) native/interpreter boundary costs, (5) attribution to original XSH source locations. "The low-level collection machinery can live in XSH's Rust runtime, with aggregation and reporting implemented in XSH itself. External profilers should remain useful as independent validation oracles, but shouldn't be required for the fleet's routine performance hillclimbs."
- **Recommendation (two phases):**
  - **Phase A — native sampling core in the runtime.** (i) Sampling: a sampler thread plus a per-thread timer signal (e.g. `SIGPROF`/`pthread_kill`) whose handler only captures registers (`pc`, `fp`, `sp`) into a lock-free per-thread ring; unwinding happens offline. Unwind with frame-pointer chains when the binary carries them (add `-C force-frame-pointers=yes` to the `profiling` profile / native-program build), else from `eh_frame`/`_Unwind_Backtrace` data starting at the captured `pc`/`sp`/`fp`. Lift the `fits_hook` restriction in `experiments/native-lex/runtime.rs` (hooks are currently armed only for native leaves) so nested native frames can be sampled. (ii) Symbolization: generated functions are `xsh_{index}_{name}`; map `pc` to symbol -> function index -> `definition_span` + name through the embedded image's function table, with line-table attribution where `[profile.profiling]` (`debug = "line-tables-only"`, `strip = "none"`) gives file:line, so samples are reported against original XSH source locations. (iii) Attribution inside runtime helpers: track the current function index per thread (`Runtime`/`Entry::run`/`enter_call` frame state) so samples landing in `list_store`/`with_bytes_arc`/`LoweredValue::clone`/`drop_glue` are attributed to the calling XSH function (leaf/inclusive), and boundary calls (`call_interpreted`, `Entry::run`) keep their call-site span. (iv) Allocations and COW: enable `mem_track` for native/hybrid runs for allocation volume and peak live bytes, attributed per current function index; add counters at the COW/clone helpers (`make_mut_shared_list` when `strong_count > 1`, `replace_shared_list_item`, `store_list_item`, `with_bytes_arc` copy-on-write, `LoweredValue::clone`, `clone_from_ref_in`) as "collection cloning and copy-on-write events" per function and site. (v) Boundary costs: expose the existing `NATIVE_BOUNDARY_CALLS`/`NS` and `INTERPRETED_BOUNDARY_CALLS`/`NS` + `interpreted_calls` per call-site span. (vi) Emit the same `xsht-profile/1` JSON shape as the interpreter (sites with `definition_span`/`call_site_span`, `file`/`line`, `exclusive_ns`, `calls`; `edges`; `stages`; `completeness`) plus `execution` (mode, compiled functions, boundary stats), `allocations` (per site count/bytes/peak live bytes) and `cow` (clone/COW events per site) so `--compare` works across modes.
  - **Phase B — `xsht profile` unified UX.** `xsht profile [--native|--hybrid] script.xsh`: for native/hybrid, package (`native-program package`/`--hybrid`) into a private temp dir, build with the `profiling` profile (frame pointers, line tables, not stripped), run with sampling enabled, and merge the native sampler output with `XSH_PREPARED_CACHE_RECEIPT` phases and boundary stats into one report; `--json`, `--folded` (stack paths) and `--compare` work in all three modes; the text summary shows mode, top sites by exclusive time with XSH `file:line`, allocations, COW events and boundary costs. Keep the external GDB/Python sampler (xld `profile-hybrid.sh`) and perf as optional independent oracles, plus a differential check against the internal sampler on the same binary.
- **Acceptance:** On xld's hybrid linker fixture (1,352/1,459 functions, 33 boundary sites) `xsht profile --hybrid` produces a unified `xsht-profile/1` report with **no GDB/Python dependency**: sites attributed to XSH source functions (e.g. `version/assign.xsh.assign`, `reloc/apply.xsh.relocated`); per-function CPU sample shares within ±20% of the GDB sampler's stop shares on the same binary/run (oracle); phases matching `XLD_TIMING`; boundary calls/ns from the runtime counters; allocation volume, peak live bytes and COW/clone events per function; interpreted vs native vs hybrid reports in one schema with `--compare` working; sampling overhead ≤ ~5% wall at 100 Hz on the fixture. Each phase is a separate commit set with its own gates (lib tests, prepared_cache, native_lex boundary tests, whole-program gate).
- **Fix with:** architect
- **Effort:** L

### XSH-739 · P2 · A trusted prepared-cache hit still spends ~37 ms in image decode (verifier-only `scheme_schema_*` columns)

- **Area:** Prepared cache, image decode, warm-path hit preparation
- **Where:** `src/runtime/eval/indexed/full/program_image.rs` + `decode.rs` (entry image decode), `FullProgram::verified_ground_schemas` and `verify_schemes` consumers of the `scheme_schema_{expectations,instances,definitions,arguments,children}` columns, `src/prepared_cache.rs`, `src/runtime/eval/indexed/full/program_image/proof.rs`
- **Problem:** XSH-734 (PR #1810) cut the trusted-hit proof phase from 21.5–23.4 ms to 3.2 ms by binding the proof to the seal's payload digest, and the total trusted-hit preparation from ~56–59 ms to ~40 ms (macOS arm64, verification profile), but the ≤ 10 ms hit-preparation target is not met: ~80% of the remainder is image decode (~31.9 ms), dominated by the verifier-only `scheme_schema_{expectations,instances,definitions,arguments,children}` columns of the entry image. Deferring those columns on trusted entry hits was attempted in #1810 and reverted because they are read at run time on trusted entries (`FullProgram::verified_ground_schemas` → schema contract checks for module callables and schema checks): the tables must be lazily decoded on first use, keyed off the image bytes, instead of decoded eagerly.
- **Recommendation:** Lazy decode of the `scheme_schema_*` columns for trusted hits: keep the bytes (the image is already in memory) and decode each column on first access through a once-cell, or decode them into a compact borrowed form; then the trusted-hit decode drops by ~19 ms. Keep the structural verifier contract intact (the proof already covers the image bytes; lazily decoded tables must be validated the same way before use), the receipt `phases` accounting (decode/structure/proof/full) accurate, and the prepared-cache compatibility rules (old-seal entries self-heal as in #1810).
- **Acceptance:** On the XSH-734 harness (xts emit-project / emit-mitt trusted hits, same host/profile): hit preparation ≤ 10 ms (decode ≤ ~6 ms), fixed `xsh` warm invocation stays ≤ 20 ms, `xsht profile`/receipt phases accurate, 3,779+ lib tests and the 70 prepared_cache integration tests (hit/miss/disabled equivalence, damaged/foreign refusal, proof promote/trust, oracle checks) pass, no change to interpreted runs' output.
- **Fix with:** make-it-fast
- **Effort:** L

### XSH-740 · P2 · The macOS signal relay can block forever in sigwait, looking like managed stdin starvation under load

- **Area:** Process signals (macOS), evaluation thread join, tests
- **Where:** `src/runtime/process.rs` — `SignalsRoutedToWorker::{join, relay_pending_signals, relay_thread_pending_signals}`, `pending_signals_are_shared` / `probe_pending_signals_shared`; caller in `src/runtime/eval.rs` (`on_stack_of`); failing test `tests/xsh/scalar-routes-live-contexts.xsh::test_an_owned_child_is_fed_and_its_signal_is_served_during_scalar_work`
- **Problem:** Originally reported (macos27 owner review 6ba4d63c, 2026-12-29) as "managed stdin pumping can starve during fused scalar evaluation under concurrent load": under 4 concurrent `xsht test` runs on the Linux-arm64 Darling runners the test above times out at its `run.capture --timeout=30s`, and sibling signal tests fail in the same class (`signal-hook-publication::test_a_hook_delivered_during_in_place_statements`, stdlib `unix_daemon::test_daemon_start_forwards_startup_signals...`, stdlib FIFO signal-wait tests, `process-regrouped-cancel::test_pipeline_cancellation_stops_a_regrouped_first_stage`). **The stdin-starvation cause was ruled out** from the macos27 probe artifacts (`f4-flake-probe-*`, runs 52524969820 / 52524979591): the pump completed in about 0.5 s and the script ran to its end. Every failing lane shows the test's `xsh` with one thread left: the evaluator worker thread had finished the script, closed the stdin write end (fd 4), reaped `sh`/`wc`, ran the hook and exited; the main thread instead sat for the remaining 29.7–30 s in `do_sigtimedwait` — `libc::sigwait` inside `SignalsRoutedToWorker::relay_pending_signals` (a24 attempt 1 lane 2, pid 4615, item 8 "map, where, reduce"; a26 attempt 0 lane 0, pid 2894, item 6 "leaf call"). The relay blocked all signals on the joining thread and, every 1 ms while the worker ran, read `sigpending()` and then called blocking `sigwait(&selected)` for each pending signal and re-raised it with `kill(getpid(), ...)`. That is correct on XNU, where a pending signal belongs only to the thread that blocked it, but the Darling runners execute an apple-darwin `xsht` on a Linux kernel, whose pending signals are process-wide: the kernel delivers a pending signal to the worker as soon as it unblocks, so the signal could vanish between `sigpending` and `sigwait`, and `sigwait` then blocked forever. The join loop never saw `worker.is_finished()`, the process never exited and `run.capture` reported `timeout: process timed out`. A third stuck lane (run 52524979591 on 24.04, pid 4630, item 8) is a different mode: the parent's evaluator thread is inside the direct (`use_helper = false`) `posix_spawn` reading 8 bytes from Darling's spawn handshake pipe, whose write end the spawned `sh` inherited and holds while blocked on empty stdin — a Darling `posix_spawn` descriptor-closure defect, not XSH code. The `service_pending_signal_at` → `drive_checkpoint_input` pump path and the fused scalar fast paths are fine and unchanged (`tests/xsh/scalar-routes-live-contexts.xsh` and the sibling tests pass on real macOS with the fix while `unix_daemon`'s worker-signal forwarding still works).
- **Recommendation:** Decide once, before the script's worker starts, whether pending signals are process-shared: a worker probes with a handled `SIGURG` the joining thread has blocked (shared when the worker's `sigpending` sees the signal, thread-private otherwise; `pending_signals_are_shared`, eight tries for a stealing thread, original disposition and mask restored). On a shared-pending kernel the relay does nothing — the kernel itself delivers the pending signal to the worker when it unblocks — so the joining thread never calls `sigwait`; on XNU the existing consume-and-re-raise relay stays, which `tests/xsh/stdlib/unix_daemon.xsh` and `signal-hook-publication.xsh` cover. Keep the regression as a macOS unit test in `src/runtime/process.rs`: `pending_signal_relay_skips_shared_signals_and_re_raises_thread_private_ones` checks that the shared-pending relay leaves a pending signal unconsumed and unhandled on the joining thread, and the thread-private relay consumes and re-raises it to an unblocked receiver.
- **Acceptance:** The macOS unit test passes; `cargo test --locked -p xsh --lib` passes; `tests/xsh/stdlib/unix_daemon.xsh`, `signal-hook-publication.xsh`, `process-regrouped-cancel.xsh`, `tests/xsh/stdlib/process.xsh` and `tests/xsh/scalar-routes-live-contexts.xsh` pass on macOS and under 4-way `xsht` load; `cargo build --locked -p xsh` and `cargo check --locked -p xsh --features native-lex --bin native-lex` are warning-free; the Linux-arm64 Darling probe (`f4-flake-probe.yml` `xsh_src_ref=fix/stdin-pump-starvation`, `top_scalar_load` and `top_rotating_load`, repeat 3) passes.
- **Fix with:** root-cause
- **Effort:** M
