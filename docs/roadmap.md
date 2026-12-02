# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

**Winding down 2026-12-02.** Freeze the active lanes for the profiling checkpoint.

The current performance checkpoint starts with observing dynamic initializers,
checking every M1 repetition and establishing when two profiles are comparable.
Run the compact workload portfolio on identified current products with ordinary
timing after those checks pass. Prioritize XSH-191's typed helper returns once
the current helper/inline gap has a baseline. Use production profiling
transitions and the existing Lean model for the next performance-facing proof.
The corpus join must preserve oracle strength and unobserved execution.

- **Active 2026-12-02.** XSH-180, XSH-184, XSH-185 and the two native fixture repairs are integrated at `c359c1cac`. The Asterinas native run used XSH `c83d64b7b`, Laputa `f4dab3bf` and kernel `f6e22684`. The kernel stopped on a 512 KiB heap allocation after 6,405 passes, 24 failures and 239 skips, with 9,056 of 15,724 discovered IDs still without results. Reproduce with Laputa's full native fixture on a two-vCPU, 4 GiB Firecracker guest at those revisions. The ethtool channel test failed because CPU sysfs lacked `possible`. Asterinas `6021e22d`, pinned by Laputa `4f0b7e16`, returned the correct masks in one- and two-vCPU guests. The unchanged test then skipped at the unprivileged namespace prerequisite. Laputa verified the published input pins. Continue guest compatibility and current-pin qualification after the Linux aggregate. Run one full native suite at a time.
- The original-kernel guest also failed three lsipc cases, one lslocks case and six lsns cases. All ten failed again in focused runs. That kernel lacked `/proc/locks`, the three `/proc/sysvipc` tables and `/proc/sys/kernel/msgmax`; mounting mqueue reported an unknown filesystem. Creating the empty `/dev/mqueue` mountpoint alone let the non-UTF-8 name case pass. The lsns filter expected a ten-digit inode and received 2. Two lsns cases encountered EPERM on additional namespace operations. XSH `5f522bae4` accepts variable-width namespace IDs. On Asterinas `fc31e357`, four unchanged lsns tests still failed. The type filter and JSON listing returned two user namespaces, and the extra row changed the raw output and the table column widths. Keep the single-namespace expectations under review alongside kernel namespace visibility.
- The six `nsenter` and six `unshare` failures reproduced as UID/GID 1000. `unshare -r true` passes. Combined mount and PID namespace calls fail with EPERM, and user-namespace reassociation fails with EINVAL. The kernel exposes initial network namespace identity and lacks network namespace creation.
- Laputa `90f46bfd` pinned Asterinas `8186a877`. The kernel reports the delivered prefix of an `SCM_RIGHTS` message when the descriptor table fills and releases reservations on a failed userspace copy. In a two-vCPU Firecracker guest, both socket types passed `test/initramfs/src/regression/network/unix_rights_fd_limit.c`. The original XSH fixture passed both descriptor-exhaustion and unexpected-descriptor syslog tests as UID/GID 1000. Laputa verified the published pin and gitlink.
- Laputa `fbace843` pins Asterinas `fc31e357`. The replacement kernel exposes held and waiting locks through procfs. The original exited-acquirer lslocks case passed. The kernel also supplies process credentials to the dynamic loader on exec. All four credential checks and both original curl cases passed in focused guest runs. With the native init script’s PTY setup, the unchanged lslocks non-UTF-8 filter, lsmem zero-column terminal and mountpoint memfd tests also passed. The seven syslog cases that subsequently failed on the older pin and the util-linux terminal width and exit-status case all passed unchanged on this pin. Laputa verified the published pin and gitlink.
- The full two-vCPU, 4 GiB guest run of XSH `a83f029a4` on kernel `8186a877` stopped on a kernel heap allocation of `0x9c428` bytes. Against the 15,736 discovered IDs, 6,455 passed, 38 failed, 240 skipped and 9,003 had no result. The dd write-count case timed out in this run and passed unchanged in a focused guest on `fc31e357`. Failures seen during the run include the two curl cases, concurrent DHCP resolver-file updates and the GNU install ignored-SIGCHLD case. XSH `213b2c3df` preserves the resolver lock's filesystem error and passed all 13 DHCP DNS cases on Linux. The install timeout reproduced in a focused guest. Using the smaller built test helper as strip input passed with the same inherited signal disposition, strip child and timeout. Laputa now pins the qualified concurrent-creation fix in `dc6896c1`.
- SQL1 passed native macOS arm64 qualification. XSH-203 and XSH-204 passed their pinned Linux native gates, including 59/59 module tests for XSH-204. XSH-206 passed its pinned native callable-map regression and both verifier controls. XSH-207 at `6558db65e` specializes nested generalized pure callables defined in the loaded module against the requested signature. The value retains its module generation across reloads. All 61 module tests passed on pinned Linux and Asterinas `fc31e357` with integrated XSH `e4ef0bf52`. The guest also passed all 15 narrowing-provenance cases, 16 relative-path cases and the GNU install signal case. Both focused runs used the pinned image, a read-only disk containing the tracked checkout, and the four verification products checked by hash in the guest. At `2495b4973`, imported pure callbacks retain their owner across reloads, including same-named functions from two imports. All 62 module tests passed with the qualified-target change. At `0a64b6ac3`, the owner verifies ground guard-call bindings and prepares the packets used by recursive calls. The inferred recursive formatter passes for present and absent suffixes. All 63 module cases, 23 source guard cases and the verifier controls passed. At `69a8b3d95`, scalar annotations on generic callback parameters and returns are accepted. All 64 module cases passed on pinned Linux and as UID/GID 1000 on Asterinas `a3fa9d45`. The guest verified the module source and all four verification binaries by hash. An explicitly typed recursive formatter also returned the expected output for present and absent suffixes. At `dc4372f6b`, nested procedures specialize when their effects fit the requested contract. Cross-module callbacks keep their owner through returns, stage pulls, errors and producer cancellation. The pinned Linux build passed 131 native cases and 13 focused Rust checks, including error-cause lifetime and dispatch across reloads. The full pinned Linux gate exited 0, including 15,534 native passes, 222 skips and both split resource tests. The Asterinas guest used all four verification products from that revision on kernel `a3fa9d45` as UID 1000. Across all 5,103 IDs discovered under `tests/xsh`, 5,034 passed, 64 skipped and five failed. The passes include all 131 focused cases and 554 additional inference, generic and effect cases. All five failures were in `tests/xsh/stdlib/linux_namespaces.xsh`: four unshare calls reported EPERM, and the namespace-holder readiness assertion failed. Those five cases passed in the pinned Linux gate. Of the guest skips, 28 SSH cases passed separately on the Linux host using the same binaries and the loopback OpenSSH fixture. At `fb6feaafd`, generalized pure callbacks can specialize to retained parameter and return schemas when the declaration identity and type arguments match. The pinned Linux products passed 422 focused Rust tests and 231 native cases. A fresh guest on Asterinas `2c23992d3` passed all 41 selected module and callback cases, including reloads and the schema-bearing calls. Its console and disk results agreed on every ID. At `423b09342`, requiring a module also specializes a generalized pure callback carried by the error arm of a Result. All 83 module cases passed on the pinned Linux build. Generalized procedures with retained schemas remain open.
- All 5,086 `tests/xsh/` IDs from XSH `e4ef0bf52` ran on Asterinas `fc31e357` in ten successive two-vCPU, 4 GiB guests. Of these, 5,015 passed, seven failed and 64 skipped. Each guest ran its exact IDs with the standard native fixture as UID/GID 1000. Six failures were namespace tests. One checked the padding in `/proc/self/uid_map`; the kernel returned the expected mapping. The revised assertion at `63693400c` passed on both pinned Linux and Asterinas. The other five namespace failures involved refused namespace operations or a namespace holder that did not start. The remaining failure was the silent-server deadline test, where the final nonblocking accept returned EAGAIN. The unchanged case passed in a fresh guest on the same kernel with the four verification products checked by hash. Skips included external service fixtures, kernel or privilege prerequisites, and tests that exercise skipping. All 88 showcase tests passed. Of 288 development tests, 281 passed, three failed and four skipped. The JSON fixture could run Python directly but the same interpreter failed to resolve its shared library when launched through a script shebang. Laputa `75b68b4a` pins Asterinas `a3fa9d45`, which exposes the resolved ELF interpreter through `/proc/self/exe` and preserves the script argument. The original JSON fixture passed on this pin. On the earlier kernel, the required-skip gate timed out, and the product-deadline test expired during source inspection. On `a3fa9d45`, the unchanged product-deadline case passed. The required-skip case timed out at 120 seconds and passed on an unchanged retry in 53.8 seconds. Both focused runs used the fixture read-only with temporary files on guest tmpfs. Laputa `67eb2e16` retains a structured XSHT report for each native selection on its private guest disk. An explicitly requested skip now makes qualification incomplete. On `a3fa9d45`, the disk reports accounted for three passing binary-output cases and one skipped basename case, and the guest returned its failure marker. Core command qualification is separate.
- On Asterinas `fc31e357`, eight guests ran 3,673 distinct core text and arithmetic test IDs from XSH `e4ef0bf52`. Of these, 3,672 passed. The basename shebang case skipped because that fixture lacked `/bin/xsh`. Laputa `e11d3598` installs the interpreter there. In a focused run on kernel `a3fa9d45`, the original case skipped before installation and passed afterward as UID and GID 1000. Each guest's console results matched its requested IDs. For the final six guests, the structured XSHT events also matched all 2,649 selected IDs and the child exit statuses. On Asterinas `a3fa9d45`, two further guests ran 1,016 distinct IDs from the same XSH revision. The 1,015 passes and one failure matched the selected IDs and child exit statuses. The GNU `csplit` case that creates 1,001 files exceeded its 20-second deadline. It also timed out in focused runs on the original script and on `43b1d0af2`, which reduces allocation traffic. Under the same 20-second limit, both XSH and a Bash writer created all 1,001 files on tmpfs. On the writable ext2 root, Bash created 851 and XSH created 811 before timeout. A separate XSH run to completion on each filesystem produced identical byte counts and file contents. The ext2 case remains open. Other core commands and newer revisions require their own qualification.
- Two further guests at XSH `e4ef0bf52` and Asterinas `a3fa9d45` ran 782 additional file listing, metadata and checksum cases. Of these, 781 passed. The `ls` capability-color case skipped because its file-capability fixture was unavailable. The XSHT events from both guests matched the requested IDs, child statuses and event files on the writable roots. A further 715 filesystem utility cases completed on the same revisions. Of those, 713 passed. Two `df` cases skipped because a private user namespace was unavailable. Both batches reconciled with the selection and on-disk events. Another 1,094 selected copy, move, install and dd cases reconciled on the same guest. Of those, 1,084 passed and ten skipped on direct I/O, xattr behavior, block-device availability, root ownership, ACL tooling or supplementary-group prerequisites.
- In the remaining Asterinas core run for `dc4372f6b`, the first 3,584 selected IDs produced 3,373 passes, 192 skips and 19 failures. Cohorts six and seven added three lsipc, six lsns and six nsenter failures, all among the original-kernel cases described above. Two curl cases could not start their TLS peer because guest init replaced the image search path. Both original cases passed on Laputa `5458c6a8` with the image path restored. The uptime case timed out on two cold starts and passed after an interpreter-only startup. Its cold deadline remains open. The fourth failure was concurrent DHCP DNS configuration: one process received EEXIST opening the shared lock file. On Asterinas `2c23992d3`, the unchanged case passed three times as UID 1000. The same guest passed its exclusive-create and existing-file mode controls. Preserve the original batch outcomes when reconciling later cohorts.
- **Linux qualification passed at `e4ef0bf52`.** The pinned `cargo dev test linux` aggregate passed 301 integration cases, 18 soundness cases, 3,197 Rust library tests, 170 tooling integration tests, and 15,517 native tests with 222 skips. Both split-resource tests passed. The separate pinned namespace gate passed all 84 native tests. The profiler comparison uses fixed reports for the relative threshold and calibration floor. The DHCP recreation test waits for the replacement listener before enabling carrier and for a bound lease before checking address and route ownership.
- The Darwin direct descriptor fix passed 1,829 selected macOS runtime cases at `b73a793bc`. XSH-198 remains open for hook-bearing launches and physically absent standard descriptors. Parked `roadmap/xsh-198` at `d1bfb0295` contains the rejected fork-path experiment. Resume only with an async-signal-safe fallback that preserves explicit descriptors and error reporting.
- **XSH-149.** At `e8271476f`, the clean build passed 380 jobs with the 8 GiB limit. All nine closed proof roots passed fresh replay. The axiom audit checked 57,910 project declarations and the Aeneas implementation proofs passed. The inventory still counts nine of 77 closed universal obligations. The first independent kernel exceeded the 1,620-second whole-project limit. All six kernels passed on the toolchain-only control in 649 seconds. In a diagnostic export of 375 project modules excluding the two raw-IR certificates, the first kernel accepted and the second exceeded the shared deadline. The whole-project check remains open.
- Integrated formal revision `052328096` passed a clean 382-job Lean build under 8 GiB. Both selected pinned Linux checks passed. The vertical translation checker accepted the two published scenarios and rejected mismatched source, facts, computation and observations. The live extrema witnesses cover early errors, key evaluation, delegated lists and the materialization boundary at `take`. The nested-stream witness uses distinct identities and checks that terminal and keyed NaN errors stop both producers in child-before-parent defer order. Its module passed fresh kernel replay and the native regression passed in the pinned Linux gate.
- At `6ccbad8e7`, the scoped function entry is constructed from the admitted declaration and checked facts. Every accepted entry's body is typed for every solution of its published requirements. The scoped mutable-local witness returns its input after 16 internal steps and agrees with the exported fixture's assertion for 7. At `225171da6`, the mixed projection caller is built from its admitted source and decoded Rust checker evidence. It calls the installed generic callee and returns 7 in 20 steps. At `efb68dcaa`, both functions and the initial stored callee come from the admitted source and checked facts. The same 20-step execution returns 7 with the validated principal substitution. At `f500f475a`, the generated function table authenticates the stored generic scheme, and every representable entry in the initial and final stores has Core membership. General table construction and Rust execution correspondence remain open.
- At `5db3e66a9`, the pinned Lean compiler rebuilt all 391 project modules in dependency order from source, using an empty output directory. The axiom audit of those outputs passed for 59,567 declarations and all nine closed roots under an 8 GiB container limit. Each of the six negative controls failed for its expected reason. At `ffa89b670`, a 397-job build from empty output incorporated the frozen parser correction. Incremental builds qualified the mixed caller and finite effect solver, reaching 401 jobs. Both final proof modules passed fresh kernel replay. The project audit accepted 60,510 declarations and nine closed roots and rejected all six negative controls. That revision had 1,370 fragments. The combined build at `efb68dcaa` passed 403 jobs. Its inventory has 1,374 fragments and nine of 77 universal obligations closed. Complete in-place passes now provably reach the least finite effect solution in any edge order. For seeded internal calls, `4eb86e8f9` proves that complete passes select the shortest reachable diagnostic chain with lexicographic tie breaking. Chain presence agrees with the unresolved bit given matching direct seeds and explicit contracts on contract-reading edges. The Rust checker selected the same diagnostic in six declaration orders. At `f500f475a`, per-edge symbolic specialization retains the known effects of other arguments when one argument is unknown, rejects a missing active argument and preserves diagnostic naming across error capture. The combined build passed 405 jobs and all 90 inventory tests passed at 1,378 fragments. Recursive symbolic convergence, Rust graph correspondence and independent-kernel qualification remain open.
- **EFF-SOLVE.** At `054698163`, recursive symbolic propagation reaches the least known-effect solution. At `9b1496d4c`, the joint solver proves least known effects and least unresolved diagnostics together for every finite typed call graph, including unknowns discovered through recursive argument forwarding. Every sequence of complete passes reaches the same result. Renumbering declarations preserves that result when the resolved calls and their arguments are transported with them. EFF-ORDER remains open for source declaration and import reordering. The combined Lean build passed 408 jobs. The axiom audit accepted 61,093 declarations and all ten closed roots, and rejected all six negative controls. The inventory has 1,381 fragments and ten of 77 universal obligations closed. At `df05798ea`, any complete dependency-first publication order yields the same module summaries when each module reads its resolved imports. This covers permutations of the resolved import lists. At `7b4515918`, source aliases, imports and declarations select the same target across statement permutations for statically classified calls. All 24 Rust source-order comparisons agreed. Body elaboration and its correspondence with Rust remain open.
- **EFF-BOUNDS.** At `f61f45051`, the checker accepts a declared effect bound and its enclosing `without` regions exactly when every assignment satisfies their constraints. Each accepted declaration bounds its recursive body summary and its specialized calls. The connected source classifier at `5154d57e7` follows the same directional rule for `io`; all 42 required-effect and exclusion pairs matched Rust. The pinned Lean build passed 411 jobs. The audit accepted 61,397 declarations and all 11 closed roots and rejected six negative controls. The inventory has 1,383 fragments and 11 of 77 universal obligations closed.
- Parked `roadmap/control-memory` at `ec0f00a1a` contains the superseded proof split. Its clean build still failed in Witness, and its inventory census test still expects the original fragment count. Revisit only if a module split has independent value.
- **Stream contracts.** XSH-184 shares ordinary environment writes across producer suspension and restores private scope overrides. The pinned products passed 28 context-scope and eight stream-producer tests. XSH-180 implements the [extrema ordering](rfc/XSH-180-min-max-ordering.md) for scalars and records, rejects NaN and retains the first tie. XSH-185 rejects known captured writes in `par-map` at check time and hidden writes at the assignment on every execution route. All 52 selected Linux gate cases passed in two groups of 26 on `c359c1cac`. The keyed reduction fixture and all three root-only workflow tests also passed on that revision.
- **Functional cores.** IFC-1 shares prepared membership checks for arguments, schema-bearing returns and stored stream items. The seven selected Linux gate cases passed at `d2c8092e1`. The same pinned test binary agreed with Lean on 3,828 structural cases, 216 supplied retained-contract cases and 176 source-backed cases. At `f5a3aef6c`, connected binding, assignment and function entry check stored instantiated callables against the live function table, including nested values. At `2c1c3831c`, every representable typed store cell after connected execution has Core membership authenticated by the final function table. At `c701da80a`, admitted source and checked node typing provide the invocation signature, propagation compatibility and separation of local and parameter binders. At `4f799d271`, an accepted source function that returns from inside a value block leaves the block’s completion type open. The source-built membership theorem permits a well-sorted proof substitution for such variables. At `80e3e407d`, one such substitution closes every proof-side monotype and typed node while preserving body typing, parameter typing and propagation. At `efdf4022f`, the full source-built body certificate is equivalent to checking the kind and runtime storage tag of each generated local binding for every successful instantiation. At `5ed5adc03`, a single check on the generated body suffices for every instantiation when all binding kinds are ordinary and their initializers contain no function return. The scoped source fixture passes the check. Whether source admission and generation establish this property remains open. Fresh kernel replay passed under 8 GiB, and the census passed at 1,359 fragments with nine of 77 universal obligations closed. TYPE-MEMBER remains open. IFC-2 shares cleanup deadline shielding across the top-level driver and suspended frames at `1c4cedfd8`. All ten selected Linux gate cases passed, including the 54 native tests for deadlines, defer and errdefer. CLEAN-ORDER remains open.
- **Validation proofs.** At `0cfa3a6fe`, a completed Core assignment preserves facts about unaffected fields, given facts that hold after evaluating its selectors and right-hand side. The checker invalidates saved facts when a mutation counter saturates. All 15 pinned native provenance cases passed. At `58e6493e6`, the introduction proof covers the result of stripping a path prefix, and a separate proof covers formatted paths given decoded literal bytes and known relative-path operands. Both passed fresh replay. At that revision the inventory counted 1,334 fragments and nine of 77 closed universal obligations. VAL-NARROW and VAL-INTRO remain open.
- Parked performance work: `lane/b2` remains parked under the final checker architecture decision in this roadmap. `lane/g2c-verify` lacked a measured gain. `lane/s9-origins` needs proof that a record holds no resource. `lane/typed-tail` needs a typed IR value form and certificate. `lane/g1-lower` and `lane/mg2` are superseded and await owner retirement review. `parked/winddown/20261128/{probe,reccap-probe}` retain counters and Lean edits for review before retirement.
- Parked prior qualification and review branches await a scope-specific comparison against current master before integration or retirement: `camp/*`, `campaign/full-inference-*`, `mac/*`, `macos2/uu`, `parked/winddown/20261113/*`, `parked/winddown/source-*`, `feat/fsroot-exec`, `fix/gate-correctness-once`, `integrate`, `integrate-xsh-147`, `lane/{cleanup-inventory,clippy-green-20261118,close-r2-20261118,debloat-xsh,gate-correctness-20261116,gate-guest-budget-20261116,ln-force-replace-20261116,millipede-arith,r5-lsipc-20261117,suite-wall,ul-a,ul-b,ul4-*,ur-*,xsh-112,xsh200,xsh3-tools-20261116}`, `perf/{finish-linux,reference-9d-qualification,xsh-14-lint-candidates}`, `proof/connected-machine-safety`, `qualify/connected-machine`, `refactor/drop-linux-interfaces`, and `review/{accounts,download,formal-scripts,numeric,shadow-mode,shutdown}`.
- Laputa master `f4dab3bf` contains the validated allocator repair, libffi 3.8.2 package qualification, packaged compiler-runtime proof, and host Libabigail experiment. The installed graphical dependency graphs were unchanged by the libffi upgrade.

## Charter

- Decide and keep going. Record a decision here only when a later slice
  depends on it. Park an item that needs authority outside the grant.
- Observation must not change results or execution routes. A profile of a
  parallel stage runs that stage in parallel.
- Extend what exists: `dev/performance/`, `xsht runtime-stats`,
  `xsht frontend-stats`, `xsht trace` and the native-test coverage collector.
  No second benchmark or trace framework.
- The supported profiling path needs no `perf`, `strace`, Massif or external
  flamegraph tool. External tools may cross-check a calibration fixture once;
  no acceptance command depends on them.
- Calibrate every instrument (coverage, profiler, oracle) on fixtures with
  known answers before trusting what it reports on the corpus.
- Parity before optimization. Each optimization lands with five things: what
  costs too much, why the change removes that cost, which behavior must be
  preserved, what verifies it, and interleaved before/after measurements.
  Keep it only if the win survives integration.
- No blanket speed target before attribution. End-to-end timings are reported
  next to internal attribution, so a faster evaluator cannot hide slower
  startup, more retained memory or costlier cleanup.
- Parallel lanes only for the disjoint sets named in **Sequence**; serial
  otherwise. Worktrees at `.work/wt/<lane>`, following `orchestrate`'s
  worktree lifecycle.
- Conventional Commits, scope `perf`, `profile`, `coverage` or `formal`, with
  the slice ID in the body. Code comments never cite this doc.
- Push each accepted slice to `origin/master` once its gate passes on the
  integrated tree (owner, 2026-11-23). Lane branches are never pushed.
- Fix egregious problems met on the way in their own commit: wrong results,
  route-dependent behavior, or measurement that misreports by more than 10%.
  File anything else in `TODO.md`.

## Sequence

| ID | Campaign and item | Owned files | Prerequisites | Acceptance command and condition |
|---|---|---|---|---|
| B1 | Performance: complete portfolio baselines and Laputa benchmarks | `dev/performance/`, Laputa `bench/` | M1 met; quiet host | `perf-gate-ready` then the [performance baseline commands](TESTING.md#performance-baseline), and `perf-gate-ready -1` immediately after each measurement; report each workload's median, spread and oracle, or inconclusive. Run Laputa registry rows under its testing instructions. |
| O2 | Performance: evaluate the Stats shape counterfactual | `dev/performance/stats_shape*` | O1; quiet host | `perf-gate-ready`, `python3 -B -m dev.performance.stats_shape`, then `perf-gate-ready -1`; establish whether a field-name cliff exists or retain a general replacement within 5%. |
| F6 | Performance: complete memory views, cross-thread frees and high-water marks | `src/mem_track.rs`, profiler | F4 | `cargo dev gate src/mem_track.rs` and the affected profiler paths; cross-thread-free fixture reconciles and worker peaks are not labelled RSS. |
| O4 / XSH-191 | Performance: investigate remaining helper call and frame cost | `src/runtime/eval/`, `dev/performance/` | B1; attribution and quiet host | `cargo dev gate` on changed paths and interleaved abstraction measurements; preserve call, pruning and traceback behavior. |
| IFC-1 | Functional cores: extend structural membership correspondence | `src/runtime/eval/type_view.rs`, production adapters, `formal/Xsh/Core/Membership*.lean` | finite domain and retained contract assumptions in `formal/README.md` | `cargo dev gate src/runtime/eval/type_view.rs` and `formal/scripts/check-inventory.py`; compare production acceptance and rejection with Lean. |
| IFC-2 | Functional cores: extend cleanup boundary only where it removes runner complexity | `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`, `formal/` | accepted pilot boundaries and deadline shielding | `cargo dev gate src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` and `formal/scripts/check-inventory.py`; preserve cleanup ordering and failure precedence. |
| L2 | Performance / semantic soundness: bring forward `MODE-EQUIV`, `STREAM-CURSOR` or `CLEAN-ORDER` | `formal/` | dependent optimization slice | `formal/scripts/check-inventory.py` and `leanchecker --fresh`; close the relevant obligation in `formal/coverage.json`. |
| MG1 | Performance: migrate excluded lint rules | corpus `.xsh`, `xsht-config.ini` | after M2; complete 2026-11-28 (`a836ad16e`) | `xsht lint --only RULE` and `cargo dev test linux`; rule reports nothing and native suite passes. |

## Campaign: performance and profiling

### Goal and state

Make `xsht` profile real XSH and Laputa workloads faithfully without external profilers, then use that evidence to optimize natural, well-factored XSH. The campaign is active again (owner, 2026-11-27): M1 and M2 are met, and the `pm --help` 200M target was closed on 2026-11-30 at 1.091G instructions (about 0.14 s); work now follows user-visible latency, see **Status**. No R1 language change has landed. Targeted proofs served the performance campaign. The owner resumed the whole-core proof campaign on 2026-11-29. See the [ticket backlog](../TODO.md) and [workload matrix](../dev/performance/MATRIX.md).

### Slice record

Moved from Status at the 2026-11-28 pause; newest summaries first in each list.

- Reopened slices (2026-11-27, `pm --help` instructions, 3 interleaved runs, each with an unchanged world plan digest, byte-identical `xsht check` over tests, core, examples and Laputa, and a green `cargo dev gate`): lexer token ends kept instead of rescanning, -1.71% (`fe7aaa53c`); return-inference references shared per source, -1.36% (`60c8fbfd0`); builder statement spans in a vector, -0.85% (`9fa2c12c9`); import alias owners memoized per lowering pass, -0.34% (`0cb663e3d`); stream return summaries copy-on-write, -0.63% (`f35ea6f6a`); builtin error-family variant tables shared between checkers, -0.81% (`db77b64c9`); qualified names built without `format!` and the unnarrowed-union message formatted only for unions, -0.53% (`ae204ed77`); a verifier table insert with one lookup, -0.003% (`5dec9dfdb`). SQL1 integration adds +0.21% (one more standard module, receiver and error family registered per checker). Measured and rejected: inserting module facts one at a time instead of `BTreeMap::append` (+0.6%).
- **Landed (2026-11-27):** SQL1, the `sqlite` standard library, integrated at `b5d882a6f` after the full `cargo dev test linux` suite passed (cargo 3182 lib and 168 xsht integration tests, 15,453 native tests, split resource tests); see its campaign section. Adding `SqliteDb.close` means a receiver whose only use before assignment is `.close()` is no longer inferred from the method name; `core/sort.xsh` now annotates that variable.
- Earlier close record: M1, M2, B1, O1, O2, F6 and L2 pass; O4/XSH-191, S9 and `infer_proc_return` are parked with their causes below. B1b recorded Laputa's nine registry rows on 2026-11-24 in [performance baseline](TESTING.md#performance-baseline), every oracle passing and every scenario median within its anchor tolerance, but as busy-host observations during the openorange cutover (owner, 2026-11-24). The scenario rows time the Laputa seed's `xsh` (XSH `748dc69e`), so XSH gains reach them only after a seed rebuild.
- B1 `b4c3b7afd`: quiet-host baselines at `5784eaec` in [performance baseline](TESTING.md#performance-baseline) for every XSH-side family. That covers the 15 core cases through `dev.performance.core_bench`, comparative directory 9.31 ms and JSON 7.52 ms (fastest of seven interpreters), and `tooling-check` 0.0699 s. That last row's anchor regression is not in the checker: a cycle A/B against the anchor revision matches instructions within 0.3%.
- O1 is published as the eight-pair ranking in [performance README](../dev/performance/README.md#abstraction-costs): inline/pure helper 1.888x, stage builtin/helper 1.454x, local/imported helper 1.035x. O2 (`2026-11-26`) ran `python3 -B -m dev.performance.stats_shape` with `perf-gate-ready` 0 before and after: exact 4.239G cycles, renamed 4.320G (1.019x), `exact-blob` 3.497G (0.825x), verdict `no cliff (cycles)`, so the existing specialization stays. F6 gate (`cargo dev gate src/mem_track.rs crates/xsht/src/cli/profile.rs`) passes; F6a (`d6d506b04`) reports retained par-map input/result bytes and `worker_alloc_peak_bytes` as thread-local pressure rather than RSS, and cross-thread frees debit the freeing thread, as [XSHT](XSHT.md#xsht-profile) documents. L2's `PAR-BOUND` closure stands in [formal coverage](../formal/coverage.json). A current `dev/verify/aeneas/check.sh` passed (exit 0, `leanchecker --fresh XshImpl` wall 135.30 s, user 131.14 s), and its refreshed harness identities plus the G2c indexed type-pool owner row make `python3 formal/scripts/check-inventory.py` exit 0: `inventory ok: 91 owner sets, 1316 Lean fragment roots, 15 artifact certificates, 77 theorem obligations (9 closed), 2 implementation proofs`. The inventory's verification owner is that script; `cargo dev gate` has no path mapping for `formal/coverage.json`.
- O4 slices since B1 (cycles:u, interleaved, oracles pass):
  - `wc --lines` 16 MiB: -99% (`dd7d2e924`).
  - `sort -k2,2n` 16k rows: -95.5% (`ca759c0e5`).
  - Checked integer compound assignment: `n += b.byte_at(i) ?? 0` now lowers to the integer path, -93% on that probe (`b898f4651`).
  - `Bytes.len()` lowering: `line_ends` -11.4%, `rev` about -8% (`3ed75837c`).
  - Helper call arguments decoded once: helper fixture -7.9%, `awk` -5.3% (`774c20129`).
  - Integer records validated without rebuilding schemas: record-argument fixture -31.2%, one allocation fewer per construction (`8e3095d93`).
  - Byte comparisons and constant byte membership lowered to integer compares: `awk` -7.3% (`8e3095d93`).
  - Stream loops step in place and skip publication for host streams: empty top-level `range` loop -28%, inline fixture -4% (`0b5721756`).
  - Slot-only expressions and parameter operands skip root publication unless scopes changed, a signal hook is registered or tracing is on; identity equality compares offsets first: abstraction fixtures -3.5% to -6.5% (`11355a713`).
  - Typed integer and boolean lets and assignments skip the per-statement root publication under the same conditions: inline fixture -33%, typed callable -6%, record -4% (`b81261aca`).
  - Calls into the running program skip the namespace lease, and prunes with only always-live namespaces return early: call fixtures about -2% instructions (`db378cd46`).
  - Real workload, Laputa's offline world plan (`pm repo plan --all`, identical plan): binding prunes skip their scan when keys and live namespaces are unchanged, -14% instructions (`ffb3f079e`); function membership uses the cached identity map instead of a decoding scan, -6.7% (`9dab2ab3c`).
  - Producer-proof expression facts use hash maps: eighty import-heavy module loads -2% instructions (`53711f807`).
  - Loaded modules lower and verify only the import functions they reach, and the load workspace no longer accumulates earlier entries: world plan -20.4% instructions, 80-load probe -70.6% (`64f8d4040`).
  - Checking reuses merged import facts per module record, skips default-parameter probes when no parameter infers its default, and skips facts for sources without checked facts: world plan -8.9% instructions, `pm --help` -14.3%, 80-load probe -18.8% (`56a1a2acf`).
  - Binding prunes check only the key namespaces no dynamic function or the running program covers, cached by key and dynamic-function revisions: world plan -4.3% (`f29e02bc4`).
  - Preparation slices S1 to S6a, S7, S8a, S10, S11, L1, M1, W1, W2, W3 and G2a (`pm --help` 3.77G to 1.92G, world plan identical): preloaded names compare as bytes, -2.7% (`2aa82553c`); arena spans and kinds read without decoding whole nodes, -4.5% (`4cf01bee9`); the checked pass closes stream-origin loop fixpoints instead of replaying whole modules, -10.3% (`8d613d1a7`); lowering indexes globals by namespace, reuses function scratch and per-use module exports, -4.4% (`f72420c79`); the parser lexes once and matches grammar terms by token class, -3.4% (`791410daa`); the verifier decodes each instruction view once, resolves call owners from one table and instantiates builtin method signatures once per receiver, -4.6% (`a402680c5`); the checker builds each imported module type and identity scheme set once, skips parameter probes once every default is resolved, and shares scope snapshots across branch joins, -3.9% (`2febea74f`; the scope undo journal measured slower than shared snapshots and was dropped); one verification shares decoded views, materialized semantic types, return analysis and script effect rules across all decoders of an owner, and lowering derives producer read contracts without re-walking or re-canonicalizing types, -8.7% (`74c18b044`); the checker stores expression types and propagating-error facts in dense slots, one per distinct span so generated pattern arms keep sharing their condition's facts, -0.95% (`3616cab04`; per-module output merge and rebase remain); the checker interns expression types once per session, finalizes only types that still hold inference variables or exceed the resolver depth, and keeps small type searches inline, -3.1% (`e5777b14f`; carrying type ids through lowering and verification is S6b, after G2b). Top-level lowering shares the per-namespace global binding index instead of scanning every program binding per statement, -2.2% (L1, `7d3e7efbd`); stored values without scheme callables keep their type without rebuilding a materialization plan, -2.8% (M1, `9ab051810`); checked facts reach compact body facts by walking each fact map against one span index of expressions, -2.4% (S11, `1cfed4e48`). W1 ranks preloaded names at build time and compares dynamic spellings eight bytes at a time from a per-thread cache, -3.43% (`543dcc6b3`); W2 records each finished statement's control flow and reuses it in parent walks, -1.05% (`fdb9bea03`; the later query sites number about 88,000, not the 120,000 in its commit message); W3 prepares constants and module bindings from the owner's own entries and indexes record shorthands once per bundle, -2.50% (`b1ddd7c00`; the module-merge shortcut compares map sizes rather than contents, so test builds assert equality with a full merge, a wider run covered tests, core, examples, Laputa and the world plan, and a missing original binding falls back to the full merge). Profile after these: module checks are body checking in callee-first order (each module converges in one effect-probe round), so the remaining checker cost is per-expression work for G1; lowering is flat; verification is G2b's.
  - G1, checker half (`29cd6b544`, `pm --help` 1.922G to 1.839G, -4.30%; world plan -1.19%, identical): `Type::may_hold_resource` searches without allocating a worklist and visited set, and the opaque stream-origin fallback is built only when needed, -1.20% (`3ff866d00`); declaration inference states and schema origins are looked up by hash and the resource-scope declaration index is built per analyzed source, -1.68% (`5d09406d9`); resolutions of types with no inference variables, inferred callable effects or near-bound depth are skipped, -0.43% (`24419eeac`); fact finalization filters before sorting, -1.06% (`552d71387`). Remaining checker profile (`check_modules` 741M): function body checks 301M; `infer_proc_return` 111M, which checks a proc body with an inferred value return twice, the largest structural lever, but removing the second check changes inference, so it needs its own design; `generalize_pending_function` 101.5M; `prepare_owner` 88.5M; `record_checked_expression_origins` 55M; `into_output` 23M, mostly `expr_types.into_map` for `CheckOutput`'s BTreeMap contract, which goes away once lowering reads checker facts directly (G1's lowering half, after G2b, since it shares `src/runtime/eval/`).
  - G2b (`78f8ae63a` to `1d4097f80`, verifier only; `pm --help` 1.922G to 1.861G, -3.19%, and with G1 1.778G, -7.51%; world plan identical): producer owners, derivations, obligations and statement positions live in dense per-owner or per-instruction tables; cached instruction views are borrowed instead of cloning 312 bytes; the producer index shares the verification type cache; single obligations stay inline; return analysis takes one ascending pass when children precede parents. Verification is about 230M against its 30M budget: producer proof 95M (`verify_expression` 70M), `GroundProducerIndex::record` 40M, structural row verify 20M, callable facts 14M, return analysis 13M. G2 as designed does not hold: `pm --help` has 21,876 expression obligations over 20,782 instructions, 95% with exactly one and none above two, and derivations are cached per instruction, so the proof is already linear. The cost is about 8k instructions per IR instruction (28,815 in 1,449 owners) across about seven passes. Per-instruction annotations can replace derivation only if checking one yields the old derived type, but derivation depends on narrowing, prefix and contextual-aggregate context and pushes obligations, so replacing it rewrites the producer rules against about 1,500 forged-IR rejection assertions. Decision (owner, 2026-11-26): rewrite the producer rules (lane G2c, `lane/g2c-verify`). The bar is zero accept/reject changes: everything accepted today stays accepted and every forged or malformed IR rejected today stays rejected; only rejection messages may change, each listed in the slice. G1's lowering half (`lane/g1-lower`) runs in parallel on disjoint files; `infer_proc_return`'s double body check follows it, since both touch the checker.
  - G2c and G1 lowering landed together (`b3df58f7a` to `6535552b4`): `pm --help` 1.778G to 1.669G (-6.10%), world plan digest unchanged. G2c's five wins are 1.778G to 1.712G (-3.70%): intern strings, bytes, locations and bindings by hash; borrow decoded views in completion and effect walks; skip the executable type rebuild when no recovery type is present; validate each imported module's source boundary once; reuse interned ids of shared record, module and callable types. The producer rules themselves were not rewritten: the completion-source shortcut was tried and measured no gain (1.7127G against 1.7124G), so it was not integrated, and the IR hash corpus (466 files), help and world-plan hashes, gate and lib tests hold zero accept/reject changes. G1's lowering half is 1.778G to 1.735G (-2.42%): lowering borrows the checker's dense expression fact types through a lowered contract, canonicalizes only shared facts that require it, and shares one memo of module exports, top-level known bindings, script arguments and function call edges across passes; the span packing used for fact ordering has an order-equivalence unit test. The next check-slice is `infer_proc_return`'s double body check, which now has no parallel lowering lane.
- Next performance levers (2026-11-27 attribution at `a2f701337`, frame-pointer profile of `pm --help`, instruction-sampled): checking 61%, lowering 13%, verification 12%, encoding 3%, parse 7.5%. Instrumented counts show 21,389 checked expressions and 610 checked function bodies, each checked once (1,302 body entries, the rest return early), so the cost is per-node overhead, not repeated checking: about 79k instructions per expression end to end, 48k in the checker. A synthetic file of 800 eight-line functions scales linearly (about 460k instructions per function), so there is no hidden quadratic at that size. Within checking, body walks are 29% and work outside them 32%: module record preparation 6.4%, generalization 6.3%, output merging and rebasing 4.2%, resource scopes 1.8%, per-module `Checker::new` 1.5%. Self time is diffuse: B-tree operations 11%, arena accessors 7.8%, `Name` 7.6%, allocation 7.5%, copying 5.6%, hashing 5.5%. Reaching 200M therefore needs data-model changes (interned types carrying cached flags, dense per-expression facts in place of Span-keyed maps in `CheckOutput`, shared builtin prelude tables), not local tuning. Measured and rejected: inserting module facts one at a time instead of `BTreeMap::append` (+0.6%).
- `infer_proc_return` is parked (2026-11-28 measurement: skipping the second check saves 0.02% and changes the world plan digest, so it is not a lever): a defaulted-return proc's body is checked once to infer its return (`src/sema/check/infer_return.rs:689`) and again with that return known (`:411`); removing the second check changes inference. No design that records the final facts during inference is available without changing checker results, so the 111M remaining checker cost stays.
  - S6 (`dd1d3810b`, `pm --help` 1.55491G to 1.51811G, -2.37%, identical output; world plan 11.0073G to 10.9232G, -0.77%, digest `e0f712ad` unchanged): record fields, module types and typed callables are `Composite<T>`, an `Arc` wrapper that lazily caches the subtree's inference and scheme-callable flags with its walk and resolution heights; `make_mut` is the only mutable access and drops the summary. `contains_inference`, `contains_scheme_callable`, `resolves_unchanged` and the interned fact flags read the summary, and `has_inference` skips inference-free composites while still raising `TypeDepth` where the full walk would (a differential test checks both against the unpruned walks). Before it, those predicates cost about 4% of `pm --help`, mostly re-walking large shared module and record types; after it the summary walk is about 2%, now spent on first summaries of freshly built records and on `rebase::output` walking non-composite fact types. Interned `TypeId`s through lowering and verification remain S6b.
  - S12 (`e500a9567`, `pm --help` 1.51811G to 1.50132G, -1.11%, identical output; world plan digest `e0f712ad` unchanged): an output whose scheme callable table is empty is not rebased. All 36 module outputs in `pm --help` have empty tables, so the rebase only computed type summaries and rebuilt scheme allocations without changing an id; test builds assert that such an output's fact types hold no scheme callable.
  - S13 (`29e3183c5`, `pm --help` 1.50132G to 1.49443G, -0.44%, identical output and world plan): generalization's five passes over a body's expression types test the stored expression tag (`AstArena::expr_tag`) before decoding the full kind.
  - S14 (`e32a55bfe`, `pm --help` 1.49443G to 1.49194G, -0.17%; peak RSS unchanged for `pm --help` and 224 MB to 215 MB for the world plan, digest unchanged): binding hash maps reserve the source's length before merging a dependency's resolved bindings.
  - S15 (`68e830cad`, `pm --help` 1.49194G to 1.48274G, -0.62%, identical output and world plan): the IR builder's lowered function identities are an `FxHashMap` instead of a `BTreeMap` compared by name spelling (-0.57%; nothing iterates it), and compact body fact collection reads spans and tags instead of decoding every expression. Measured and rejected the same day: caching stream-origin projection domains per record allocation (-0.1%, not worth the retained domains, since most parameter and loop types are freshly built records).
  - S9 is parked on `lane/s9-origins`: a type predicate that skips origins for scalar values saves only 0.68%, and width-compatible records mean declared scalar fields do not prove a value carries no resource. S6 added no resource flag because none would help: `may_hold_resource` already answers true at the first record, module or callable, so the walk is short and the limit is semantic. Retry once a type can prove a record value holds no resource, which width-compatible records cannot today.
  - Module records start their bindings from the dependency that already covers the most modules, and generalization body facts are built in bulk: `pm --help` -3.1%, world plan -1.1% (`d122609ed`).
  - Ground functions capture only the top-level bindings they read (plus the typed script arguments), and binding identities hash without their source path: world plan -3.7% (`bd02f2c38`). This also fixed a top-level initializer that called a later function failing with `unknown captured name`.
  - Laputa's plan groups dependency edges by source once instead of scanning every edge per node: world plan -6.8% (Laputa `7c220954`).
- Release `dev.performance.core_bench` on master (busy host, cycles:u) against a release product built after `dd7d2e924`: `wc` -24%, `sort` -23%, `awk` -22%, JSON -29%, traversal -24% on the large cases.
- Defects are fixed when found, not ticketed: membership in an empty list literal failed the IR verifier and now compiles (`8e3095d93`). Gate containers mount `kache-engine` beside `kache` (`d309d90be`), the docker-gate test supplies a fake engine (`29f848e15`), and cargo-step fixtures copy `unlock_cargo_lock.py` (`a463dc255`). The last two cargo-step tests had failed on master since `091b8272b` (2026-11-25), hidden while the image lock was stale; both now pass, and all three gate failures found on 2026-11-26 were distinguished from the W1-W3 slices by reproducing them on the pre-slice tree.
- Top-level script loops paid to publish every changed binding to its scopes before each statement and expression; that publication, not dispatch, was the largest per-statement cost in the abstraction fixtures. A 2026-11-24 rerun of the abstraction suite on master ranks inline/helper first (2.47x by cycles), then loop/pipeline 1.46x and direct/typed callable 1.24x; same-build cycle counts show no regression against base `db2bbf063`.
- Decision (owner, 2026-11-25): no persistent prepared-program cache. Preparation must be fast by design; caching would hide the checker's cost from `pm` while every first run, edit, `xsht check` and test still pays it, and would add invalidation and a trust boundary for cached verified IR. Target (owner, 2026-11-25): `pm --help` preparation, parse through verification, at 200M instructions, about 16k per line; it was 3.8G at `bd02f2c38`. The workload is `../laputa` `pm.xsh -- --help` with `XSH_MODULE_PATH=$PWD:XSH/core`; Laputa's `pm/` is unchanged from `7c220954` (its dependency-edge index, world plan -6.8%) through `ca7106c4`, so slice deltas stay comparable; the world plan reference digest at `ca7106c4` is `cf8f4566c8b4f62293da25dfd1db0fc0d06291bbdd6063759ed6ba10c0366822` (`0605d4bd…` at `7c220954`), and a Laputa `pm/` change requires re-baselining master before the next comparison. Measured budget at `3c711a1fc` (3.77G): parse 6%, name resolution and module records 8%, module checks 48% (of which 5 repeated whole-module stream-origin rounds 11%), entry check and merge 4%, lowering 17%, verification 15%. Cross-cutting: arena decoding 10%, `Type` clone/drop 7%, `Name` ordering 6% (`str::from_utf8` on every preloaded-spelling compare), Span-keyed BTrees 6%, allocator 8%.
- Preparation slices, each gated by the native corpus, byte-identical `xsht check` diagnostics over tests, core, examples and Laputa, and an identical world plan (predicted cumulative instructions): S1 `Name` spelling fast paths (3.58G); S2 decode-once arena views and span accessors (3.35G); S3 one stream-origin fixpoint pass per module, with origin-dependent diagnostics deferred in order (3.04G); S4 imports built once per record, defaults in the signature pass, a scope undo journal (2.88G); S5 `ExprId`-dense facts with no module output merge (2.68G); S6 interned `TypeId`s (2.24G, at most 1.8G with recursive children); S7 lowering indexes (2.16G); S8 verifier decode-once and obligation memo (1.92G, the 2G milestone); S9 stream origins only for resource-capable values (1.84G); S10 one-lex parser (1.72G). Beyond S10 the profile is flat: G1 a fixed-cost per-expression path with lowering reading checker facts (about 1.0G), G2 a linear verifier over per-instruction type annotations, which regenerates the raw-IR export documents and retargets their certificates (about 0.5G, decided 2026-11-25), G3 per-phase budgets of parse 30M, names 15M, check 80M, lower 35M, verify 30M (0.2G). S1, S2, S7 and S10 own disjoint files and can run in parallel.
- Largest remaining real-workload lever (XSH-188): before `64f8d4040` the world plan's 104 recipe `module.load` preparations took 1.55 s of 3.04 s, mostly re-verifying and re-lowering imports. Reached-function lowering removed most of that, and `56a1a2acf` cut repeated checking. `pm --help` still costs 3.8G instructions to check and lower 12.3k lines on every invocation; the remaining checking cost is return inference re-checking root bodies and merging imported module outputs per load.
- Next helper lead (XSH-191): helper bodies such as `value * 2 + 1` lower to the generic `ExprBinary`, because no expression form carries a typed integer value; the typed in-place path the inline form uses needs a new IR value form and its proof update. A worker attempt (parked on `lane/typed-tail`, 2026-11-24) only regenerated the raw IR export: that export fails two `Certificate.lean` rejection proofs and 42 lowering tests, so the value form must be designed together with the certificate, not generated after it.
- The 152-byte `FrameWork` copy per evaluator step is not a lead: ten candidate layouts and in-place pops moved instructions under 0.2% and cycles within noise (2026-11-24).
- Host: niceforge containers and the stats and venus VMs were stopped, swap was cycled, and stale temporary files and Docker data were removed with the owner's approval (2026-11-24). Workers run on Codex only: Command Code has no credits and OpenCode Go is at its monthly limit.
- The owner resumed the broad semantic-soundness campaign on 2026-11-29. That campaign owns IFC-1 and IFC-2. The performance campaign uses focused proofs when an optimization requires them.
- `xsh-lean.md` stays unchanged because the formal inventory checker and its tests read it.

### Checker architecture design (for owner approval, 2026-11-29)

Requested by the owner on 2026-11-29: a checker design that can reach the `pm --help` 200M target, compared across structurally different designs, approved before any code.

Grounding (frame-pointer instruction profile of `pm --help` at `804bd06c9`, 1.483G): checking 58% (function bodies 21%, the defaulted-return second body check 9%, generalization 7%, module record preparation 5.5%, output merge 3.8%, the rest 11%), verification 16%, lowering 12%, parse and loading 6%, compact facts 3%. All 610 checked bodies are also lowered, because `pm.xsh` reaches every function statically. `--help` itself executes no user function: `cli main` prints its help string (trace: one script frame, 0.9 ms). Each expression costs about 48k checker instructions and is walked once, so the cost is per-node work, not repeated passes. SPEC 13 requires checks of code that never runs ("including bounds inside functions that are never called", `docs/SPEC.md:6039`), and the owner ruled out a persistent prepared-program cache on 2026-11-25.

Criteria, set before comparing: (1) reach about 200M for `pm --help`; (2) keep every observable result, including which diagnostics appear before execution; (3) keep the verified-IR trust boundary; (4) no persistent cache unless the owner revisits that ruling; (5) a migration that can land in gated slices.

- **A. Fused eager elaboration.** The checker emits typed IR directly: one dense fact table per body indexed by `ExprId`, interned types, no `CheckOutput` maps, no compaction, and a verifier that checks per-instruction type annotations in one linear pass (the G2 shape). Meets (2) to (5). Removes compaction (3%), output merge (3.8%), most of lowering's re-derivation (about 8%) and most of verification (about 10%): about 1.1G. Fails (1), because checking itself stays at about 0.85G.
- **B. Call-time body preparation.** Declarations, signatures and CLI dispatch are prepared eagerly; a function body is checked, lowered and verified when first called, and `xsht check` stays eager. `pm --help` would then prepare almost nothing beyond parsing and signatures, well under 200M. Fails (2): it changes the SPEC rule above, and type errors in uncalled bodies would appear only at their first call or under `xsht check`. Unannotated exported functions also need their bodies for signature and effect inference, so B also needs declared signatures and effects at module export boundaries: a language change.
- **C. Verified per-module artifacts.** Each module's checked and verified IR is stored, keyed by source and toolchain identity, and reused across runs. Meets (1) for warm runs only and fails (4); this is the cache the owner rejected, because every first run, edit, `xsht check` and test still pays the full cost.

**Decision (owner, 2026-11-29): B.** The selected shape is module-granular, because the checker's effect and stream-origin fixpoints run per module (`solve_file_effect_probes`) and function-granular laziness would mean rewriting them:

- The entry file is checked, lowered and verified before it runs, as today, including functions it never calls.
- An imported module whose exports all declare their parameter types, return type and effect clause (pure functions need no clause) is checked by its importers against those declarations alone. Its own bodies are checked, lowered and verified when the program first uses the module at run time, through the runtime module-loading path. That load verifies the declared interface against the checked module, so the static boundary stays sound.
- A module with any inferred export, or an exported `let`, is prepared eagerly as today. Nothing breaks during migration, and the gain grows as modules declare their exports.
- `xsht check`, `xsht test` and the native suites stay fully eager, so every diagnostic is still reported there.
- Contract change (SPEC 3.3, 5.1, 9.6 and the never-called-functions rule at `docs/SPEC.md:6039`): when a program runs, diagnostics in a fully declared imported module appear when the module is first used rather than before the entry runs.

Corpus scale (regex count of exported `proc`, `pure` and `stream` outside tests, 2026-11-29): core has 1,252 exports, 59 files with at least one undeclared return type, parameter type or proc effect clause; Laputa has 857 such files.

Slices, each gated on identical `xsht check` diagnostics, world plan digest and native suites:

- **B1.** An `xsht` lint with an autofix that writes each export's inferred signature and effect clause; migrate core, then Laputa, one rule's fixes per commit (AGENTS.md).
- **B2.** Interface checking: the checker builds a fully declared module's import signature from its declarations without checking its bodies, behind a mode that `xsht` leaves off.
- **B3.** Runtime: such static imports prepare on first use through the module-loading path, with interface agreement verified at load.
- **B4.** SPEC and documentation for the new timing; measure `pm --help` against 200M.

B1 state (2026-11-29): `lint.declare-export-signature` (run only when named) inserts each export's inferred return type, effect clause and non-defaulted parameter types, and offers a fix only when the file's checked facts and body contracts are preserved. Checked body preservation now accepts adding a redundant effect clause, mirroring its existing acceptance of removing one. The core migration declares 36 files and `xsht check --compare-with` qualifies all 1760 callables. Still undeclared in core: 6 effect clauses and 9 return types whose fixes would change checked facts (exported streams among them), and generic exports. Laputa (owner go-ahead, 2026-11-29) is migrated at Laputa `5d2d8f59`: 35 files under `pm/`, `system/`, `seed/`, `installer/` and `guest/` (942 callables qualified). Package recipes are excluded: `module.load` loads them, so declarations gain nothing and would change recipe hashes. Because `pm/` is a proof input, that commit regenerates the basic-aarch64 plan fixture; 8 recipes that import `pm.env`, `pm.ninja` or `pm.util` and their dependents (44 artifact keys) get new keys. New baselines at XSH `bde5cb81c` with Laputa `5d2d8f59`: `pm --help` 1.48233G instructions (1.49268G with Laputa `ce3b009c`, -0.69% from the declarations alone), world plan digest `47a2337a` (was `e0f712ad`; it moves because of the changed proof and recipe keys). Later slices compare against these.

B2 audit (2026-11-29): an importer takes three kinds of facts from a module record. The prepared facts (resolved bindings, assignment facts, return-inference index, local inference, record constructors, prepared constants) come from declarations and never need its bodies. The signature (`UserModuleSig`: values, procs, pures, streams, types, tag variants, error families) can be built from declarations when every export is declared. Stream-origin summaries cannot: a callee without one yields a pending origin in the importer's fixpoint. B2's eligibility rule is therefore: every exported function declares its signature, no exported parameter or return type can carry a stream origin, and the module exports no `let`. Any other module stays eager.

B2 finding (2026-11-29, parked on `lane/b2`): a worker built the eligibility predicate, a declaration-only module check mode (off by default) and an ignored corpus test. Over core `lib/` and Laputa `pm/`, all 73 eligible modules give the same signature both ways. The approach is still unsound in general, for two reasons. First, a defaulted parameter's type can come from a call into a body-inferred function; the predicate now excludes calls in defaults, and none of the 153 exported defaults has one. Second, and decisively, a fully declared function with no type parameters still carries body-derived requirements in its scheme: a `UInt`-keyed `Map.get` in the body adds a map-key operation and a key-validation wrapper. Callers instantiate those (`src/sema/check/args.rs:515` takes another path when an instance has wrappers or operations), so an importer checked against declarations alone can get different facts than one checked against the full scheme. Options for the owner: (a) keep checking every body before the entry runs and defer only lowering and verification of imported modules to first use; this keeps the SPEC rule, and is bounded by lowering 12%, verification 16% and compaction 3%, about 1.0G; (b) change the checker so a declared function's scheme exposes no body-derived requirements to callers, which needs its own design and a proof that caller results do not change; (c) stop design B here. Retry condition for `lane/b2`: the owner picks (b).

**Decision (owner, 2026-11-29): option (a), then S.** An independent read-only design review of deferring lowering and verification to first call found it buildable but not local. The IR is one dense, immutable store; some producer proofs read callee bodies (`producers.rs:5378`, `:4890`, `:5629`); and a body lowered later needs a separate unit program with a new cross-program boundary for generic calls (`explicit_run.rs:4353`). Estimated saving 0.34 to 0.42G at high complexity. The owner approved the cheaper alternative S: the runner parses argv against the CLI signature before lowering, selects the entry command, and lowers and verifies only what the root's non-function statements and the selected entry reach. It reuses the reachability pruning `module.load` already uses (`lower/reachable_imports.rs`). Nothing is lowered or verified at run time, and the program that runs is the program that was verified. Contract change: `xsh` no longer reports lowering or verifier failures in code the selected invocation cannot reach; `xsht check`, `xsht test` and the native suites stay fully eager. Estimated saving 0.37 to 0.43G for `pm --help`; real subcommands save less, so both are reported. Deferred verification (V) and first-call lowering (L) are parked: V until measurements show unexecuted verification matters for real subcommands, L until its cross-program design is approved.

S landed (`b0f0eba39` to `4776a1c5f`, 2026-11-30). `xsh` parses argv against the signature CLI before lowering and lowers and verifies only the root statements and what the selected entry reaches; a help request or parse error selects none, and the evaluator asserts the same selection at run time. A follow-up stops the reachable-import walk from visiting module `use`, `const`, type, enum and error declarations, which cannot run code. Before it, a record field named like a function kept that function and its call graph, and `--help` still kept 310 of 525 imported functions. Measurements on the verification profile, 3 interleaved runs against `master` at `c9eea5730` with Laputa `5d2d8f59`: `pm --help` 1.48242G to 1.09146G (-26.4%), output identical; `pm repo plan --all --output F` 10.7765G to 10.4840G (-2.7%, the narrower walk also serves `module.load`), digest `47a2337a` unchanged; `xsht check` identical over tests (467 files), core (957), examples (12) and Laputa (610); path gate 3850 cases; core native suite 10,023 passed, 0 failed, 29 namespace skips.

Recommendation: no design meets all five criteria. The target needs a contract change, either B (lazy body preparation plus declared export signatures, a SPEC change) or C (revisiting the cache ruling). A is the only option that keeps today's contract, and it is worth about 25% at most. Owner decision needed: keep the contract and take A, approve B's SPEC change, or revisit C. No checker code changes until then.

### Decisions

- **D1 (owner, 2026-11-23, extended 2026-12-01).** The checker rejects
  known writes to captured bindings in a `par-map` callback. When a callback
  hides the write from the checker, the assignment raises a runtime error on
  every route. S0's reproducer is the first profiler fidelity fixture.
- **D2 (owner, 2026-11-23).** Bounded streaming parallelism (lazy `par-map`
  with a bounded window) is out of scope before M2. Today's eager
  `par-map` is specified behavior. Changing it alters upstream effects,
  failure selection, cleanup and early termination, so it needs a SPEC
  change, a migration and the relevant Lean obligations, not a transparent
  optimization.
- **D3 (owner, 2026-11-23).** The owner initially paused the broad Lean sweep
  and retained L1 to L3 for performance work. The broad sweep resumed on
  2026-11-29. Its most
  productive output has been differential probes of the binary against the
  model, which found XSH-184 and XSH-185. Proofs come forward when an
  optimization needs them.
- **D4 (owner, 2026-11-23).** Performance and profiling succeeds the earlier performance and deployment campaign; focused Lean work supports it.
- **Prescribed.** One identity scheme: stable source-operation and branch IDs
  tied to source identity and mapped through lowering. Coverage and profiling
  both use it.
- **Prescribed.** `xsht` owns a versioned profile format: JSON with a
  completeness record (mode, overhead calibration, dropped data, opaque
  regions), plus folded-stack text for flame views. Rendering is deferred.
  Hooks do no allocation, string formatting or shared-lock work.
- **Prescribed.** Three collection modes. **Counters**: calls, items, copies,
  allocations and coarse phases. **Attribution**: function, stage and host
  boundary timing, plus task state transitions. **Events**: bounded traces.
  Exact branch coverage is a separate mode, never on during performance
  measurement.
- **Delegated, bounded.** Specializations such as `LoweredValue::Stats` and
  `StatsBlob` stay unless a counterfactual benchmark shows they are
  field-name cliffs. Replace one only with a general mechanism that keeps the
  win within 5%.

### Current baseline and remaining work

M1 profiled a warm Laputa source fetch with `python3 -B -m dev.performance.m1 --laputa-root ../laputa`, with identical summaries and progress, a complete profile and eight overlapping workers. The recorded five-pair medians were 2.80 s plain and 3.15 s profiled. B1a accounted for all 18 matrix rows, but only tooling-check had a timed baseline; the other rows were correctness-only or inconclusive. See [performance baseline](TESTING.md#performance-baseline) for qualification and reproduction.

O3 added dynamic claiming to plain `par-map`, preserving eager buffering; fused `par-map |> reduce-by` retains static partitioning. Its captured-state copying and nested oversubscription experiments were inconclusive. XSH-192 tracks repeated stage overhead. XSH-188's parsed and checked import reuse landed; imported body caching failed its gate, and further lowering gains require reworking the producer proof. XSH-191 remains open for call and frame costs after the integrated frame changes. L2 closed PAR-BOUND; nine of 77 universal obligations were then closed. L3's event-model theorems and profiler correction were integrated later.

The following is the historical pre-campaign baseline at `43e41840f`, not a claim about current behavior:

- `xsht trace` sends ordinary `par-map` down its sequential route
  (`serial_pipeline.rs:1307`, `!evaluator.trace_enabled && jobs > 1 &&
  item_count > 1`). Traced parallel stages are not parallel.
- XSH-185: tracing changes results, not just timing. A `par-map` callback's
  `b += 1` gives `b = 0` untraced and `3` traced.
- XSH-184: a producer suspended inside an `env` scope swaps its whole
  environment (`producer.rs:301-325`).
- Trace events go to an unbounded `Vec<TraceEvent>` (`src/runtime/eval.rs:135`)
  and are rendered after the run.
- Coverage collector (`crates/xsht/src/cli/coverage.rs`): line marks come from
  trace spans; there is no branch-edge coverage; the API `tests` field counts
  events, not distinct tests (`:129`); only `.xsh` paths count (`:308`), so
  Laputa's suffixless scripts are missed; no test-to-source matrix is kept.
- SPEC 13.6 (`docs/SPEC.md:6209`) advises built-in methods over small helpers
  in stage blocks for per-item cost: clean factoring costs speed today.
- `xsht-config.ini` excludes 52 default-on migration lints across the whole
  corpus until it is converted.
- Existing measurement: `dev/performance/` (runtime, inference and core case
  catalogues, interleaved comparison, an explicit inconclusive outcome) and
  Laputa's `bench/registry.xsh`. The 2026-11-23 external audit counted 21
  runtime, 52 inference and 21 core cases, plus 16 Laputa workloads. These
  counts have not been rechecked here, and historical results do not qualify
  the current HEAD.
- Corpus, per the same audit: 2,352 `.xsh` files in XSH (578 of `core/`'s 964
  under `core/tests/`), and 743 `.xsh` plus 12 suffixless shebang scripts in
  Laputa. Not rechecked here; C1 recounts them.

### Acceptance

- **M1, first milestone.** `xsht profile` profiles a real parallel Laputa
  workload (package-source fetching or Kbuild fingerprinting). The workload
  runs on its normal parallel route with unchanged output and effects. The
  profile identifies preparation cost and the critical path, explains
  allocation and buffering, and lists what it could not observe. It fails if
  the run serializes (the F1 rendezvous), if the results differ between
  traced and untraced runs, or if the profile claims completeness after
  dropping data.
- **M2.** B1's baselines exist for every C4 family, and O1's ranked
  abstraction penalties are published in `docs/TESTING.md#performance-baseline`.
- **Close.** Every slice above passes its acceptance, or is parked with its
  cause and named in **Status**. After M2, R1 proposals such as bounded streaming parallelism or deprecations require an RFC with corpus frequency, replacement, migration evidence and machinery removed; none lands without owner approval.

### Needs environment

- Laputa boot, publish and service-startup workloads need the Laputa VM
  harness. The owner runs the registry workloads per Laputa's
  `docs/TESTING.md`.
- SEC1 and SEC2 on aarch64: proven only where the host can cross-build and
  run the proof; otherwise named as unverified in the slice.
- macOS profiler clock and resource adapters are qualified on the m1-max host
  only. Physical suspend qualification for XSH-35 needs real hardware.

### Execution boundary and non-goals

- Authorized: edits and local commits in this repository, Laputa's
  benchmark registry and, for SEC1 and SEC2, Laputa's musl and zlib recipes, plus local containers through `dev/performance`'s owned
  containers.
- Authorized: pushing accepted slices to `origin/master`.
- Authorized (owner, 2026-11-24): passwordless `doas` for host maintenance the
  campaign needs, such as resetting swap for measurement readiness. Other
  projects' processes and VMs are not touched without asking.
- Forbidden: pushing lane branches or unverified work; posting outside
  `joshuarli` and `laputa-systems`; changing pinned toolchains.
- Non-goals: a native-symbol sampling profiler for third-party binaries
  (their invocations are attributed as opaque regions), a repository-wide
  line-coverage target, and syntax cleanup without measured or structural
  payoff.
- Contract changes for the owner: D1 (a new check diagnostic, or a SPEC 13.5
  rule); a versioned `xsht profile` interface and report format; corpus-wide
  rewrites from MG1; and any R1 language change.

## Campaign: semantic soundness

### Goal and state

The full-core universal-obligation sweep was paused from 2026-11-23 until the owner lifted the pause on 2026-11-29, starting with IFC-1. Focused Lean probes and proofs continue when performance work requires them. Nine of 77 obligations were closed at L2; model proofs and finite conformance evidence do not close other universal obligations. The [formal inventory](../formal/coverage.json), [formal README](../formal/README.md) and [implementation evidence](../formal/IMPL.md) own the current proof limits.

### Decisions, baseline and acceptance

The kept [semantic-soundness plan](../xsh-lean.md) contains the decisions, baseline, sequence G0–G10, connected milestone, acceptance commands and proof limits. It remains at its original path because the inventory checker and its tests parse it. Its status and links to the former campaign and roadmap are historical; this roadmap is the resume point. Continue the broad sweep from **Status**. The L2 item in **Sequence** covers obligations needed by performance work.

### Needs environment, execution boundary and non-goals

Use the proof and host-boundary requirements in the kept plan and formal README. Do not claim universal refinement from finite differential agreement. Preserve the existing language and host contracts; a proof or functional-core extraction does not authorize new syntax or a replacement runtime.

### Reference

[Formal README](../formal/README.md), [formal implementation](../formal/IMPL.md), [inventory](../formal/coverage.json), and [ticket backlog](../TODO.md).

## Campaign: internal functional cores

### Goal and state

**Status: active.** Make small semantic functions and explicit state
transitions an organizing principle inside the implementation. Semantic
functions receive their operands, relevant state, and observations explicitly.
Adapters acquire observations, perform host operations, and attach diagnostics
and source blame. Owned mutable storage remains an implementation choice.

Apply narrow gates to bounded fixes without requiring an unrelated full baseline.

The source basis is the owner's assessment of SX
[`9e9e4e5`](https://github.com/joshuarli/sx/tree/9e9e4e5bf3fcb834748eafedd227e22f5c95b527)
and XSH `ed917341e`, rechecked against the current implementation. SX's
[core/capability boundary](https://github.com/joshuarli/sx/blob/9e9e4e5bf3fcb834748eafedd227e22f5c95b527/docs/ROADMAP.md#rules-for-every-campaign)
and [request/response machine](https://github.com/joshuarli/sx/blob/9e9e4e5bf3fcb834748eafedd227e22f5c95b527/rust/sx-kernel/src/machine.rs)
are useful patterns. Its native cores remain trusted implementations, and
its mutation lowering admits fewer aliasing and escape cases than XSH.
Adopt explicit semantic dependencies while preserving XSH's language contract.

Use [`duration.rs`](../src/duration.rs) as the implementation template:
typed operands, explicit results and semantic errors, one decision shared by
constant preparation and execution, and thin runtime adapters. Keep components
internal modules. The [existing architecture](ARCHITECTURE.md#packages) governs
whether a later concrete consumer justifies a separate crate.

### Decisions and dependencies

Continue full Linux and Asterinas native qualification as a separate gate.
Start each pilot from an identified source freeze after its focused baseline
passes. Qualification repairs and test-cost work can continue independently;
partial runs cannot become a passing baseline. Performance, deployment, and
owner-deferred platform work keep their existing scope and gates.

Pilots 1A and 1B may proceed in parallel with separate ownership. Neither
requires completion of the other's implementation. Cleanup depends on their
accepted boundary discipline, including deadline shielding. It does not require
a blanket arithmetic or effect-system rewrite.

### Pilot 1A: structural membership

The first finite Rust/Lean comparison covers structural membership; its domain
and limits are recorded in [formal/README.md](../formal/README.md). This is
implementation evidence, not universal refinement. TYPE-MEMBER and the other
planned whole-core obligations remain planned.

Specify the admitted value views and closed, non-recovery type constructors
before changing code. Start with structural families already represented in
both implementations. State exact acceptance, rejection, and unsupported cases,
including scalar distinctions, key restrictions, record fields, and nominal
identity where admitted. Extend the domain deliberately after the first link.

Preserve borrowed `ValueView` access across runtime, lowered, and computed-field
representations. Keep the existing allocation boundary: no second generic value
tree, record materialization, value cloning, or stream pulling to make the
formal interface convenient. Production argument/result validation must use
the same decision being compared; a test-only reimplementation is insufficient.

Document each production route's interpretation of retained stream, callable,
scheme, generic, and environment-path contracts. The Rust callback and Lean
`ContractDecisions` must refer to corresponding facts. Name the validity and
preservation assumptions, and distinguish those assumptions from discharged
properties. Rust's permissive `Unknown` and `Invalid` recovery cases stay
outside the initial non-recovery correspondence domain.

Membership, schema conversion, and callable/module authentication retain
separate meanings. Inspect schema decoding's `&Evaluator` dependency and
narrow it only when its actual immutable requirements can be named. A broad
shared reference alone is not evidence of effects.

Relate the admitted Rust inputs and results to `Membership.value` and
`Membership.check_iff`. Compare acceptance and rejection through the production
operation, include rejected corruptions, and minimize counterexamples. State
unsupported cases explicitly. Finite differential agreement is implementation
evidence; the existing Lean decision theorem proves agreement with its own
judgment and does not by itself establish Rust correspondence or TYPE-MEMBER.

### Pilot 1B: supplied-time deadline selection

The production selector receives borrowed deadline state and a supplied
`Instant`; the evaluator acquires time and calls that selector. Lean proves
selection eligibility, earliest expiry and outermost tie order for arbitrary
finite states related to an order-preserving natural-tick clock abstraction.
It also proves the model's state update equations. Rust agreement is finite
conformance evidence over 2,925 inputs, supplemented by deterministic state
transition checks and the native `within` gate; it is not universal refinement.
Clock domain, units, representability and host behavior were qualified on Linux
and macOS (XSH-35) and remain assumptions of the formal model; physical suspend
needs real hardware.
No universal obligation is closed. See the [formal README](../formal/README.md)
for the relation and proof limits.

Retain native `within` tests for real sleeps, child cancellation, stream and
worker checkpoints, swallowed interruptions, and cleanup. Those tests establish
adapter behavior that supplied-time decision tests cannot. Expand into a full
state/event transition component only when selection extraction simplifies the
implementation. Do not add a universal request interpreter or serialized action
object to ordinary synchronous operations.

### Follow-up boundaries

Arithmetic and validation follow the duration pattern where two production
routes currently decide the same meaning. Checked Int `+ - * / %` now share
one decision across constant folding and execution, with a finite Lean
comparison in [formal/README.md](../formal/README.md#checked-int-arithmetic).
Effect work should preserve unknown
versus known-empty contracts, exact inclusion versus permission coverage,
concrete versus unresolved symbolic contributions, and error capture that
retains other contributions. The existing effect algebra may need no physical
extraction; connect its exact relations instead.
The finite effect algebra comparison and its proof limits are recorded in [formal/README.md](../formal/README.md#pilot-2-effect-algebra-domain).

For cleanup, first make the next action and failure disposition explicit.
Preserve reverse defer order, changing `errdefer` eligibility, managed-release
behavior, primary versus secondary errors, original exits and tracebacks,
forced cancellation, and deadline shielding. The runner still executes deferred
expressions and owns actual resources. Expand into frame scheduling or resource
transfer only when the initial boundary removes complexity. Pilot 3 extracts force-aware cleanup precedence, and Pilot 4 extracts next-action selection with `errdefer` dueness; each is checked against a Lean model and a finite conformance corpus ([formal README](../formal/README.md#pilot-4-cleanup-order-and-errdefer-dueness)). Frame scheduling, resource transitions and deadline shielding remain in the runner.

### Acceptance and proof limits

Each pilot must deliver all four outcomes:

1. Inputs and types expose a smaller dependency surface, with observations
   supplied at a visible boundary.
2. A real production path uses the semantic function, and any superseded
   decision is removed.
3. Record the formal connection in the existing [inventory](../formal/coverage.json)
   and its owner documentation: model, property, admitted domain, implementation
   relation, evidence, and remaining assumptions. Keep one proof inventory.
   Keep model proofs, artifact certificates, Rust evidence, and external host
   assumptions distinct. Partial pilots close none of the 77
   universal rows unless the existing whole-core closure rule is met.
4. A before/after comparison shows removed duplication, a narrower context,
   less fixture setup, or fewer route-specific cases. Moving files or adding
   another wrapper alone does not meet this requirement.

Keep Lean meaning independent of Rust layout and preserve the
[six-layer contract](../xsh-lean.md#layers-and-representation). State refinement
may permit several implementation steps per semantic step while preserving
observable outcomes. Independent verifier authentication remains a trust
boundary rather than duplicated decision logic to delete.

Preserve practical mutation and exact evaluation order. In particular, compound
assignment reads the target after evaluating its right-hand side and commits
nothing on a failed update. Account for failure and divergence when considering
rewrites. A proc's empty effect bound does not imply purity: `print` and `eprint`
remain observable despite requiring no effect. No persistent-collection mandate,
new language syntax, public API, or application-policy subsystem follows from
this implementation work. Pure administration and service policy stay in
ordinary XSH libraries over narrow host operations.

## Later

- XSH-66: remaining inference comparison drift; see [inference evidence](PERFORMANCE-INFERENCE.md#campaign-close).
- LAP-20: remain parked by owner choice to retain gnu-stubs.
- LAP-52: owner-deferred platform work.
- LAP-87, LAP-88: complete the aarch64 musl and zlib security proofs where the host can run them.
- LAP-16: physical sound and wireless hardware enablement remains out of scope.
