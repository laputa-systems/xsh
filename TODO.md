Prefix: XSH
Next: 727

Apply the [design principles](docs/DESIGN.md) to each slice: prefer reusable
host boundaries and ordinary XSH policy over command-specific runtime growth.
Existing distribution follow-ups remain in
[Laputa's queue](https://github.com/laputa-systems/laputa/blob/master/TODO.md);
its [roadmap](https://github.com/laputa-systems/laputa/blob/master/docs/roadmap.md)
owns VM milestones. Implement each item in its owning repository.

Runtime proof limits appear in each ticket. Findings marked unproven need a
reproducer. The [roadmap](docs/roadmap.md) owns campaign status and sequence.

### XSH-719 · P1 · A TUN device cannot be opened without an ioctl number outside the guarded catalogue

- **Area:** Linux network primitives, ioctl guard
- **Where:** `CATALOGUE` in `src/modules/linux/net_prims/ioctl.rs`; `src/modules/linux/real/net.rs`, `unsupported.rs`; `crates/xsh-registry/src/signature/modules.rs` (`linux` module)
- **Problem:** xnet N0 (`xnet dev/probe/tun_real.xsh`) opens `/dev/net/tun` and calls `linux.ioctl(fd, 0x400454ca, ifreq, 16)`, which the guarded catalogue refuses with `invalid-argument`. TUNSETIFF takes a pointer to a caller-filled `struct ifreq` on a character device; the guard admits only fixed-shape requests whose buffers the kernel may not follow, so the number does not belong in it.
- **Recommendation:** Add one narrow primitive `linux.tun_open(name: Str) -> Result[Int]`: open `/dev/net/tun` with `O_RDWR|O_CLOEXEC`, fill a 16-byte interface name in `struct ifreq`, set `ifr_flags` to `IFF_TUN|IFF_NO_PI`, issue `TUNSETIFF`, and return the descriptor for `unix.read_fd`/`write_fd`/`poll_fd`/`close_fd`. Add its `RuntimeOp`, signature, docs and an unsupported-target stub like `set_ipv4_address`.
- **Acceptance:** With CAP_NET_ADMIN a script creates a named tun device, reads and writes packets on the descriptor, and closing the fd removes the device; without the capability the call fails with the kernel errno; `xsht lint` and the linux native tests pass.
- **Fix with:** os-boundaries
- **Effort:** M

### XSH-720 · P1 · Ed25519 signing and public-key derivation are absent while the verifier exists

- **Area:** Crypto module
- **Where:** `crypto_module` in `crates/xsh-registry/src/signature/modules.rs`; `CryptoEd25519Verify` in `src/runtime/eval/lowered_run`; `crates/oxish-client/vendor/graviola/src/high/ed25519.rs`
- **Problem:** `crypto.ed25519_verify` exists but there is no `crypto.ed25519_sign` or public-key derivation, so xnet cannot sign device control-key challenges in XSH (`xsht api api:crypto.ed25519_sign` is missing). The vendored graviola already implements `Ed25519SigningKey` (`PureEd25519`), so the operation is available.
- **Recommendation:** Add `crypto.ed25519_public(secret: Bytes) -> Result[Bytes]` (32-byte seed to 32-byte public key) and `crypto.ed25519_sign(secret: Bytes, message: Bytes) -> Result[Bytes]` (64-byte RFC 8032 signature) beside the verifier, with the same `crypto-ed25519-*` error kinds and hardware feature reporting. A keypair is seed from `random.secure_bytes(32)` plus `ed25519_public`.
- **Acceptance:** RFC 8032 test vectors sign and verify, `ed25519_public(seed)` matches the vector public key, a modified message fails verification, and the module docs list both functions.
- **Fix with:** api-surface-and-module-boundaries
- **Effort:** S

### XSH-721 · P2 · X25519 and ChaCha20-Poly1305 exist in graviola but not in the crypto module

- **Area:** Crypto module
- **Where:** `crypto_module` in `crates/xsh-registry/src/signature/modules.rs`; `crates/oxish-client/vendor/graviola/src/mid/{x25519,chacha20poly1305,xchacha20poly1305}.rs`
- **Problem:** xnet N0 reports no X25519 or ChaCha20-Poly1305 surface. `crypto` has P-256 key agreement and AES-128-GCM, but not the Curve25519/ChaCha primitives WireGuard-style protocols use; graviola already implements X25519, ChaCha20Poly1305 and XChaCha20Poly1305.
- **Recommendation:** Expose `crypto.x25519_public(secret) -> Result[Bytes]`, `crypto.x25519_shared(secret, peer_public) -> Result[Bytes]`, and `crypto.chacha20poly1305_seal`/`open` with the same key/nonce/aad/plaintext shapes as the AES-GCM pair, plus the XChaCha variant for 24-byte nonces. BLAKE2s is absent from graviola; file it separately if a consumer needs more than the kernel support xnet plans to use.
- **Acceptance:** RFC 7748 X25519 vectors and RFC 8439 ChaCha20-Poly1305 vectors pass through the sealed/open pair; a tampered ciphertext returns null from `open`.
- **Fix with:** api-surface-and-module-boundaries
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

### XSH-717 · P2 · Dense scalar lists keep the plain List image alias and pay a materialization on every warm hit

- **Area:** Runtime · prepared images, dense lists
- **Where:** `src/runtime/eval/indexed/full.rs` (`lowered_value_schema!` alias `Self::DenseList(value) => List { fields { value.to_values() } }`), `src/runtime/eval/indexed/full/program_image.rs`, `tests/xsh/dense-list-values.xsh`
- **Problem:** Dense scalar lists (`LoweredValue::DenseList`, `List[Int]` and `List[Int?]` of 16 or more elements) encode their prepared-image value through the plain `List` alias, so a warm hit decodes a dense constant as a `List` of 32-byte `LoweredValue`s and pays one full materialization. The alias is correct and round-trips (covered by `dense_lists_encode_through_the_plain_list_image_alias` and `test_dense_list_prepared_cache_round_trip`), but malformed dense payloads cannot be rejected by tag and warm-hit decode cost and image size still count the wide form.
- **Recommendation:** Add a tagged dense-list image value with widths and presence-bitmap length validated by the verifier, refuse malformed widths or bitmap lengths and old-reader mismatch cleanly, and measure image size and warm-hit decode cost on the row fixture before making it the default.
- **Acceptance:** A prepared image carrying a dense list decodes to dense storage on a warm hit with equal values; malformed width or bitmap payloads are rejected at verify time; images produced before the change still decode as plain lists; and the row-fixture warm-hit decode allocation drops from a `List` materialization to the dense buffer size.
- **Fix with:** make-it-fast
- **Effort:** M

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

### XSH-726 · P4 · A list or if-expression of a null-tested record is refused at load

- **Area:** Lowering, IR verifier
- **Where:** `lower_record_copy` in `src/runtime/eval/lower.rs`; the list and `if` arms of `lower_expr_untyped`
- **Problem:** After `if p.a != null`, with `p: {a: Int?, b: Int}`, `let rows = [p]` with `return rows[0].a`, and `let q = if p.b == 1 { p } else { p }` with `return q.a`, pass the check and are refused at load with "ground producer value disagrees with its checked contract". A plain copy, a record update, a spread and a record field are accepted. Seen in 7ba9a9736.
- **Recommendation:** State the narrowed type on the read there too, as `lower_record_copy` does for the other copies.
- **Acceptance:** `tests/xsh/narrowed-reads.xsh` reads the tested field from a list and from an if-expression of the record.
- **Fix with:** none
- **Effort:** S

### XSH-725 · P2 · The interactive shell clears the screen when the terminal changes size

- **Area:** xshi, line editor
- **Where:** the `WINCH` arm of the event loop in `crates/xshi/src/interactive/repl.rs`; `RenderedRegion` in `render.rs`
- **Problem:** A size change clears the visible screen and draws the prompt at the top, so what the last command printed is gone from sight. It happens each time a tiling compositor puts another window beside the terminal. The code does it because terminals reflow the cursor in different ways, which leaves the saved position of the prompt wrong. BusyBox ash keeps the output in the same terminal.
- **Recommendation:** Redraw only the prompt and the line being typed, and leave what stands above. Find where the region begins from the cursor and the new width rather than from the saved position.
- **Acceptance:** In a terminal emulator that reflows and in one that doesn't, earlier output stays after a size change with a prompt that wraps, with an edited line of several rows, and when the size changed while a command ran.
- **Fix with:** none
- **Effort:** M
