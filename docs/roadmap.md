# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

**Owner direction, 2026-12-22: what XSH takes from Blood.** Blood is a young language with
effect handlers, generational references and a query-based compiler. Approved, in this order:

1. **Exhaustive model checking as a library.** Done for the first consumer:
   [iac #28](https://github.com/joshuarli/iac/pull/28) gives its three cloud models one shared search in
   plain XSH (`tests/support/explore.xsh`). Move it to a shared place only when a second project
   uses it.
2. **Profile the checker before designing anything.** Done. Lowering shared modules again for every
   root took 79% of a whole-tree check, and records nobody read again held the memory. Not checking
   imported files as roots and releasing those records cut a check of Stuff from 43.6 to 17.6 s of
   user CPU and from 4.32 to 2.53 GB. XSH-572 and XSH-574 hold the rest. A query engine is not
   justified. Reusing the results of tests without host
   effects is dropped: in Stuff, 574 such tests take 24.5 of 3,646 seconds of test time (0.7%). The
   profile found host operations missing from the effect table. Each now has a row or is refused.
   A top-level initializer runs at load time, so a body that reads the binding is not charged.
3. **Effect handlers on paper first.** Done and [rejected](rfc/XSH-530-host-effect-handlers.md):
   rewriting real Stuff tests with them saved too little.
4. **Trailing blocks on paper first.** Done 2026-12-23 and rejected. Three real programs were written
   three ways: as they are, in the best XSH available today, and with a block passed to a library
   function. Against today's best, blocks changed Buildlib's `tool_install.xsh` by +13 lines, Laputa's
   `backup_quiesce.xsh` by 0 and the Boxes engine with its receipts by +17. Cleanup, transactions and
   polling are only 3 to 4% of each program. A `return Ok(x)` inside a transaction block would roll
   back silently. A library can already close the forgotten-cleanup case: keep `acquire` private and
   export one function that takes a named callback and a context value. `defer` and `with` cover the
   rest. Reopen only for a program where that form fails.

The same work found XSH-569 to XSH-571, all fixed since, and a mock table that did not reach workers.
Released XSH-571 qualification compared checksum-verified aa98a06d and 57ee69f9 optimized Linux x86 products: ten old/new and stale-coverage capability combinations passed, including repeated procedure hits and expanded public traces. At 400,000 calls, four matched runs per release had median peak RSS 1,597,864 to 34,452 KiB; CPU medians 19.961 to 1.491 s on the shared guest are descriptive rather than a single-change timing claim. The ticket is retired.

Later, each with its own case: performance budgets in tests, benchmarks shared with Blood, and a
Blood arm in the authoring comparison. Not taken: ownership syntax, compile-time metaprogramming
and a compiler rewrite. All of it stays within the feature freeze below.

**Owner direction, 2026-12-19: shared filesystem engine, next after ish merges.**
One native filesystem engine in XSH serves `xshi`, usr's `sweep` and Laputa. It ranks
above new language features and is an approved exception to the feature freeze below.
**Done 2026-12-20: FS-0 to FS-4**, with the donor ish `ea84f3e`. `crates/xsh-fs` serves
`fs.scan`, `fs.discover`, `fs.tree_is_stale`, `Path.remove()`, `fdu` and `sweep`, and is
[qualified on XFS](#xfs). Every release carries the real `xshi` for macOS and Linux musl. The
[campaign](#campaign-shared-filesystem-engine-approved-2026-12-19) is closed, and `xshi` copies and
moves through its crash journal on [macOS](#xshi-on-macos) as on Linux.

**Owner direction, 2026-12-17: XSH leads the shell track and delivery latency.**
The shell-to-XSH track starts here: port XSH's own development, release and
qualification tooling first, then Stuff, Buildlib and usr, while the fleet's
remaining shell is inventoried in parallel. Fix the bootstrap boundary before
mass conversion. XSH's exact-green, Linux-first release model is the template for
[continuous foundational delivery](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-continuous-foundational-delivery-approved-2026-12-17); keep its release latency low and
report regressions in it as defects.

**Owner direction, 2026-12-17: stabilization above features.** XSH is the
center of the fleet's [consolidation campaign](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-consolidation-around-xsh-approved-2026-12-17)
and takes its largest share of engineering. A temporary feature freeze holds.
The exceptions are capabilities that Stuff, Buildlib or Laputa need, deficiencies
that any approved fleet migration demonstrates, and fixes those consumers find,
which proceed immediately. XSH is to become the fleet's sole first-party
scripting, automation and orchestration language
([XSH-native fleet](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-xsh-native-fleet-approved-2026-12-17));
the Python, TypeScript, shell and Makefile ports report the deficiencies they
find here. Write a shell-to-XSH porting guide beside
[the TypeScript guide](typescript-porting-guide.md). Work these areas first:

| Area | Tickets |
| --- | --- |
| Type and semantic correctness | XSH-481, XSH-376 |
| Runtime integrity | XSH-465, XSH-380, XSH-235 |
| Process control and liveness | XSH-461, XSH-274 |
| Performance | XSH-191, XSH-483 |
| Tooling and formal verification | XSH-443, XSH-149 |

XSH-273 (fast-path and ordinary evaluation disagree) leads. These tickets are
also the groundwork for [native compilation](#campaign-native-compilation); see its prerequisites.

The phase ends at a qualified revision on which every known Linux-relevant P1
and P2 semantic and runtime-integrity defect is resolved, each deferred platform
issue has an explicit disposition, and representative consumer acceptance tests
pass. Defects found after that revision do not reopen the gate. Profiling and
read-only compiler research may proceed during stabilization.

**Owner priority, 2026-12-16: Forge is on the critical path.** Qualify the owned Forge backend on native Linux XSH builds, with exact Buildlib toolchain provenance, no target fallback, existing release correctness gates and a pinned reference/rollback artifact. Fix backend defects in Forge; promote only the reviewed, qualified candidate. Do not block unrelated correctness work or waive gates to switch the compiler.

**Language definition in Lean (owner, 2026-12-12).** Nothing in XSH is defined in prose: every normative rule moves into Lean or into a table in code that a test ties to the implementation, and the prose that stated it is deleted. [`formal/SPEC-PLAN.md`](../formal/SPEC-PLAN.md) orders the work, records what is done and lists the documents that may stay prose. It runs in parallel lanes and does not wait on the performance order in **Sequence**. The Lint job's prose guard (`dev/prose.xsh`) keeps new normative prose out.

**Python to XSH (planned 2026-12-12).** Next: run P0, the dead-code pass, then P1, following [the campaign](#campaign-python-to-xsh). Parked branch: `port/dev-python-1`.

**SX clean-room authoring (paused 2026-12-14; resume only when the owner explicitly asks).** Use the [existing Code Mode harness](../bench/codemode/README.md)
and preserve the [historical SX report](../bench/codemode/results/REPORT.md) and frozen
guide/corpus. That pilot used HY4, requested medium but reported max. The compact guide
cut tokens per solved compared with the long XSH baseline, but first-shot correct was
25.0% versus 91.7% for TypeScript on eight held-out tasks; it is not evidence about Luna.

Next: attest the actual Luna model and Medium reasoning in a clean room with the same
task, capability and repair budgets for XSH and TypeScript. Keep model/provider drift,
unavailable tools and infrastructure failures distinct from program failures. First
prove the oracle with known-good and wrong-effect controls and a non-billable smoke.
Primary: first-shot correctness on matched tasks with task-level uncertainty; secondary:
within-three correctness, tool/repair turns, and all tokens per solved task including
failures. Report static and interactive measurements separately. Use development failures
to improve the compact guide and the API facts it points to; verify examples against the
pinned product, freeze the candidate before loading a fresh held-out set, and register
comparability margins before scoring. Do not claim TypeScript parity from successful
repairs alone or start a paid model run without authorization.

The [offline draft](https://github.com/laputa-systems/xsh/tree/draft/sx-luna-offline)
at `c42b6ba7` preserves the historical arm and passed eight controls including
route drift, missing attestation, hidden wrong output, unauthorized writes, and the
repair cap. A plan-only run reports no scored pairs. The first frozen `xsh` and `xsht`
(`08d7fe15…`, `a4a5c9be…`) were never archived and their build is not reproducible
(mimalloc embeds the build clock), so on 2026-12-12 the toolchain was re-frozen from
the same lane base `c68ac9594` as a static musl build inside the pinned `xsh-test`
image with fixed mounts and `SOURCE_DATE_EPOCH`; three independent builds reproduce
its SHA-256 ([Setup](../bench/codemode/README.md#setup)). The TypeScript image is now
pinned by its base layers and `/opt/ts` contents, which a rebuild reproduces; its
image ID never could. On that boundary, in Claude Cloud: isolation held, all 40
references passed, all 86 wrong programs were rejected, the selected guide held 50 of
50 checks, and the new `luna-smoke` (replayed programs, no model call) held 46 of 46
controls.

The live route uses `openai/gpt-6-luna` at medium through the vault-backed agent dir (`CODEX_API_KEY`; spend is authorized) with the same 8,192 output-token and 180-second limits on both arms. Run trials from the case-sensitive volume (`CODEMODE_RUNS`, [Setup](../bench/codemode/README.md#setup)). The first dev run (six pairs, toolchain `ded677340`, guide `selected.md`) gave XSH 4/6 first shot and 6/6 within three; TypeScript was 6/6 first shot. Both XSH misses had one cause: `not` used as prefix negation. On 2026-12-12 the boundary was rebaselined on `468300e4`. That revision adds `parse.not-prefix`, and the XSH arm now reads `luna.md`, which is `selected.md` plus the `!` and labeled-argument lines. It is requalified natively on arm64: 40 references, 86 rejections, 55 guide checks and 46 smoke controls pass. Two clean arm64 builds reproduce the pins bit for bit; the x86_64 pins come from one clean emulated build. The next matrix is fixed in [preregistration.json](../bench/codemode/preregistration.json): 12 native and 12 shared fresh tasks, three samples, alternating order, and a 0.10 first-shot margin. The six dev pairs were rerun on the new boundary (`luna-dev-468300e4`; all attested). XSH was correct first shot on 4 of 6 and TypeScript on 5 of 6; both arms were correct within three on 6 of 6. The `not` failure did not recur. A reserved-keyword line was then added, and `luna.md` is frozen by digest in the preregistration. The 24 `pre` tasks are authored, reviewed for fairness and qualified. A verifier gap that two authors hit (a reassigned top-level `var` string) is fixed in `0aedae48`, now the pinned toolchain, and every split requalifies on it. `luna-trials --split pre` runs the 144 preregistered cells, rerunning an unscored cell once and excluding it if it stays unscored, and `luna-report` reads the registered decision. The preregistered matrix is scored (2026-12-13): first-shot XSH − TS −63.9% [−76.4, −51.4], worse than the −10% margin; within three −11.1%, inconclusive; tokens 4.67×. See the [README](../bench/codemode/README.md#preregistered-result-2026-12-13). Static rejections dominate, and four fix lanes target the largest classes: Result-unwrap hints, multi-line pattern alternation plus `try`/`retry` hints, and two verifier gaps on valid programs. All four have landed, and the toolchain is re-pinned on `659195fe` and fully requalified. The optional-field-receiver proof passed a second opus soundness review after the first found a root-block `defer` writer; the checker half of that hole is XSH-428. On the explore split (20 tasks × 5 samples), `luna-2.md` raised XSH first shot from 40% to 52% on `0aedae48`. Run-to-run variance is large (TypeScript moved 81–90% between runs), so guides are now compared in concurrent runs. On `659195fe`, run together: `luna-2` 50% first shot and 88% within three, `luna-3` 58% and 88%; TypeScript 89–90%, tokens 2.9×. The fixes mostly turned rejections into repairs. The top remaining rejection, `try svc.f(x)`, also had a wrong fix hint that produced nested Results; a fix is in flight. Explore runs choose the guide with `--xsh`. Each later guide was measured against its predecessor in a concurrent run: `luna-4` 67% versus `luna-3` 52%, then `luna-5` 74% (within three 92%, tokens 2.1×, XSH − TS −12% [−26, +1]) versus `luna-4` 64%. `luna-5.md` is the guide to freeze. The `try` and `@field` hint fixes have landed (`0d432a80`), and a fixture-boundary flake now reruns the variant once instead of stopping a run. A confirmatory matrix needs fresh tasks, because `pre` failures shaped the toolchain fixes: 24 `pre2` tasks (12 native, 12 shared) are authored, and each preregistered split freezes its own guide. An opus fairness review found no must-fix; the three closest clones of `pre` tasks were replaced and the wording fixes applied. The toolchain is re-pinned on `0d432a80`; every guide, dev, held, pre and pre2 requalify on it. [preregistration-2.json](../bench/codemode/preregistration-2.json) freezes `luna-5.md` with the first registration's margins. Its sensitivity set drops the nine tasks with a guide-tuned twin, and its limitations disclose the tuning. The second preregistered matrix is scored (2026-12-13, six concurrent cells, about 8 minutes): first-shot XSH − TS −25.0% [−37.5, −12.5], worse than the −10% margin; within three −2.8% [−8.3, +2.8], inconclusive; tokens 2.74×. See the [README](../bench/codemode/README.md#second-preregistered-result-2026-12-13), which also lists the two unscored starts. A value-position `run` whose `--timeout` expired or whose redirect failed bound `Err` into a Status. That is fixed on master (`bc66c2d9`) after two opus reviews and stays out of the matrix toolchain. The XSH port of the `bench/codemode` harness has three merged slices: `luna-report` (byte-identical on 12 recorded runs), re-judging recorded programs (zero differences on 455 programs), and plan, live author call, trial runner and smoke (plans and smoke rows equal Python's; a live 12-cell dev run through the XSH runner scored 6/6 attested pairs). The XSH harness does not yet carry `xsh-luna6` or the vault check, and the Python harness is still the one `bench/codemode/codemode` runs. The pre2 rejections drove three product fixes on master after the pinned toolchain: two `compact.indexed-build` verifier gaps (`461e472e`), module-name bindings (`9bee43b8`) and the run status fix (`bc66c2d9`). `luna-6.md` (pre2 rejection classes) measured equal to `luna-5` on explore (`luna-explore-7-*`, concurrent: XSH first shot 64% both, static rejections 26/126 both; TypeScript 87% and 93%). A locked vault now stops `luna-trials` before any cell. An exploratory arm64 toolchain on `033fece7` (branch `bench/explore-033fece7`, aarch64 pins only) measured the fixes against `0d432a80` concurrently on explore with `luna-5` (`luna-explore-8-*`): XSH first shot 78% against 72%, XSH − TS −11% [−17, −5] against −23% [−33, −13], static rejections 21/119 against 22/124. TypeScript moved 89% to 95% between the runs, so the gain is within run noise. The nested-scope shape is now a checker diagnostic with a `?` fix (`bbe2ed6f`); the language keeps the nested Result. `bench/codemode/codemode` runs the XSH harness for qualification and every `luna-*` command. The `~/usr` agent rules (`~/.agents/instructions/xsh.md`) are merged and installed. The third preregistered matrix is registered on master (`efbbdf1c`): toolchain `e5f24f65` (two arm64 builds bit-identical, x86_64 one emulated build), guide `luna-7.md` (luna-5 with the module-name rule as the checker now has it, the nested-scope `?`, and Str slicing by character; 82/82 checks), 24 fresh `pre3` tasks that an independent review found fair after one fix and seven wording or facts fixes, and `preregistration-3.json` with the pre2 margins and a ten-task sensitivity set. Qualification on `e5f24f65`: references and judges pass for dev, held, pre, pre2 and pre3, and `luna-smoke` holds 259/259 on pre3. Before registration the harness gained two fixes: the fixture service mounts its spec's directory (a single-file mount lost `spec.json` three times), and a reply's code block closes only at a line-start fence (a ``` inside a program string cut it short). The pre3 matrix (`luna-pre3`, 72/72 pairs) read worse: first shot −37.5% [−50.0, −25.0], within three −2.8% [−13.9, +9.7], tokens 3.37×; see the [README](../bench/codemode/README.md#third-preregistered-result-2026-12-13). Result and Optional operators applied where they do not fit caused 25 of the 38 rejected XSH programs, the class `luna-6` already targeted without effect, so guide text has stopped moving it. The experimental `lang/conventional` branch (never merged) accepts those habits and the other common ones; on pre3 it raised XSH first shot from 51% to 75% (gap −13.9% against −37.5%), and on explore from 73% to 77% in a concurrent run; see the [README](../bench/codemode/README.md#conventional-syntax-branch-2026-12-13). Master gained richer checker diagnostics with `xsht check --format json` (`91f800bc`) and an exploratory muse-ember route (explore: XSH first shot 79%, TS 95.5%). Branch round 2 (2026-12-14) accepts `List[T>`, `exit N if`, `()`, Optional `var` without a value, `path / name`, runtime top-level `const`, `print` of `Str?` and functions named after modules: on pre3 XSH first shot rose to 84.7% (gap −4.2% [−16.7, +8.3]); on explore it stayed at 77% as removed rejections turned into wrong programs; see the [README](../bench/codemode/README.md#conventional-syntax-branch-2026-12-13). `luna-trials` now reads the vault key once per run (`bf5d00dc`), so a run that outlasts vault's 15-minute idle cache no longer stalls on a prompt. Master adopted the approved round 1 and round 2 forms on 2026-12-14 (#246): Result and Optional forgiveness on plain values, `()`, `Path / Str` and `Path / Path`, `if` guards after control statements, and `List[T>` closers in declared types. The same merge moved every `bench/codemode` command to the XSH harness and deleted `codemode-py`. `luna-report --first-executed` (#248) scores the first program the checker accepted. On `luna-explore-10-branch` that is 85% for XSH against 77% first shot, and XSH − TS narrows from −17% [−30, −5] to −10% [−21, 0], with −14% [−26, −4] on shared tasks. When the owner resumes it, work in this order (owner, 2026-12-14). Steps 1 and 2 use the runs already on disk:
  1. Classify the wrong programs on `luna-explore-10-branch` (14 of 109 XSH programs completed with wrong output) as surprising stdlib behaviour (naming, defaults, output format), a missing guide fact, or an author reasoning error. The first two are fixable on our side.
  2. Check whether forgiveness hides bugs: count how many wrong programs use a forgiven construct (`?` or `??` on a plain value, a Result field read, `Ok`/`Err` patterns on a plain value). If they cluster there, a lint warning at those sites would bring the signal back without the rejection.
  3. Improve repair hints for the wrong-output cases that steps 1 and 2 find. Within three, XSH is already close to TypeScript, so the lever is first-repair quality.
  4. Cut token cost, the largest remaining gap (2.1× to 3.4× TypeScript across matrices): shrink the guide without losing its checked facts, and cut repair-turn overhead. Report tokens per solved task per change, from concurrent runs.
  5. Then re-pin the toolchain on a master revision with the adopted forms and register a fresh `pre4` matrix reporting first shot and first executed, with a concurrent muse-ember arm.

Comparative scores remain unverified.

**Immediate execution order (owner, 2026-12-13).**
1. Fix obvious, reproducible correctness bugs from [TODO](../TODO.md) on
   Linux first. Take disjoint fixes in parallel, repro before changing code,
   and verify the actual affected route. Leave macOS-dependent fixes parked;
   do not turn this pass into a backlog burn-down or a language redesign.
2. The Linux allocator cutover landed in [#169](https://github.com/laputa-systems/xsh/pull/169)
   and the interactive guest cleanup in [#170](https://github.com/laputa-systems/xsh/pull/170).
   Record the exact post-cutover shipping baseline before broad performance work.
3. Land the small [redesign preflight](#performance-redesign-preflight) before
   integrating invasive work. Only after the allocator cutover, refresh the
   shipping baseline and start the broader [performance checkpoint](#next-performance-checkpoint)
   and [binary-size campaign](#reduce-shipping-code-size). No new release gate;
   the Lean language-definition and unrelated work can continue.

**Agent-first XSHT migration (owner, 2026-12-14; start now).** Run the
[three migration lanes](#campaign-agent-first-xsht-tooling) in parallel:
test policy, syntax and lint policy, and conversion of Rust black-box test
families. Deliver large, coherent PRs that remove the Rust paths they
replace. Typed XSH values are canonical; CLI output is derived. No
allocator, release-gate, or performance-sequence change.

**Checker-to-runtime release contract (2026-12-11).** Add a bounded Linux checkpoint that takes the same supported source fixtures through check, lowering, IR verification, and the applicable execution routes. Compare observable results and diagnostics, and prove the check refuses a missing route or a differing result. Extend the existing soundness and route gates rather than create another runner. Link Lean evidence only for the cases it actually covers; do not substitute model theorems for runtime correspondence or skip native proof. This is separate from process-test stabilization and allocator tuning; it is not yet a release gate.

The first slice is in `crates/xsh-fuzz/{src/harness.rs,tests/soundness.rs}`. The sandbox
clears the worker environment, so setting the forced-frames test marker outside it
does not exercise that route. Pass it only to the explicit forced-frames worker, use
the same fixed legal-source cases and existing reference oracle, and require exact
status, stdout and stderr on default and forced frames. A pair of known differing
successful outputs must fail comparison. Run the focused test and
`cargo dev gate --case test-soundness` on the pinned Linux verification profile
before wiring a release requirement. This scopes two configurations, not all
optimized routes or an extension of a Lean theorem.

The [focused review](https://github.com/laputa-systems/xsh/commit/01b8084f9e18b3878c40b07a0b0bd1571dffd1a6)
passed five tests on Linux x86-64 musl, pinned `nightly-2026-11-09`,
offline locked verification build. Three legal-source cases agreed across
the checker, reference outputs and both execution routes; the comparison
rejected differing successful outputs. The harness kept its environment
filtering and sent the marker only to the explicit frames worker.
The full `test-soundness` gate still needs the exact Linux image registered;
this is not a release qualification.


**Process-test stability (2026-12-11).** The [XSH-336/339 draft](https://github.com/laputa-systems/xsh/tree/draft/xsh-336-339-process-tests) at `d2677552` eliminates sleep-dependent readiness and tests slow progress against an actual stall. The focused Linux controls passed; nine exact change-gate cases remain open. The locked amd64 test image was reachable and digest-verified, but a rootless VFS executor ran out of unpack headroom before it could register the image. Do not retry a large cold pull on that storage or replace the pin: use an executor with the exact image already registered and matching warm verification artifacts. This is not a runtime or macOS qualification.

**Performance campaign active (2026-12-05). Persistent prepared programs (XSH-229) landed in `4c98de932`; qualifying them and the operational supplement below come next.** Parallel lanes were each gated on the integrated tree before push. Against base `f7cfd9b05` (verification build, `instructions:u`, interleaved pairs, both Laputa oracles byte-identical at Laputa `b0258d17`), the Laputa catalog fell from 4,004M to 3,525M instructions (-12.0%) and the world plan from 5,934M to 4,987M (-16.0%) at `678eb278b`. These are verification-build counts, not shipping wall time: link-time optimization in the shipped profile already removes part of what the inlining slices save (lane 33: catalog -2.55% verification, -0.63% shipping). No shipping timing window has run since the December 4 winddown; run one before any headline claim. Accepted on master: the consumed-receiver and named-callback fixes (`f7cfd9b05`, `66d0ab533`); whole-input sort for integer keys and key columns (`770f129d3`, `2c92eebef`); one-allocation string results and static call binding (`03c1a5b25`, `f97f5e4ac`); source-row and span lookup sharing (`9839e5e72`..`8ccc70b62`); inline index/try/fallback stores (`df33c9256`, `f47b48fad`); main's argument domain and identical-expectation checks (`a564c5bb3`, `abf6f4bd7`); in-place JSON `require` (`492607c3a`); typed wide returns (`490b9e295`); integer pipeline callbacks, -91% on the abstraction pipeline pair (`a2f13d566`, `4f5f4b3dd`); the inline-call panic fix (`7f35d82d9`); checker call-instance and record-domain reuse (`82d01bad8`, `eaabcc5da`); one-pass plain JSON decode with incremental limits, -12% on core-json-large (`eb7ab0717`, `b3d1f5021`); per-variant instruction decode and verified field reads, -5.5% world plan (`1a1e65888`..`de0e16492`); in-procedure list appends, -90% to -98% at 8,000 appends (`9689dab2a`, `890071db8`); frame-call identity and lease reuse (`4af6d3bac`, `34eefd4d9`, `70e33c488`); packed span-key sorting (`1d8c09406`); linear top-level appends without published readers, with failed-assignment atomicity (`0a4032ccb`, `29cdb0153`); typed integer trees by bounded recursion (`8c41f699b`); sorted owned host-scope parents (`8b1d397f2`); mutable-capture-only refresh after calls, -23% on the capture fixture (`99c48c58c`); inlined arena and symbol accessors (`5be8e051c`, `2abde4b37`); shared module body fact rows, -2.9% catalog (`678eb278b`).

**Native macOS qualification (2026-12-09).** Passed on a native macOS 26.6.2 arm64 host at `087ac3551` plus the profile test fix (rebased onto `bed6f51a2`, docs-only since): `cargo dev test macos --ci` passed every Rust lane, and the native corpus (`cargo dev test xsh`) passed 14,903 tests, 0 failed, 1,322 skipped. `profile_sleep_and_compute_are_distinguished` failed on every run here: it required the 200 ms sleeper and the ~25 ms compute loop to be within 4× of each other in wall time, a host-speed ratio rather than profiler behavior. It now checks attribution directly: the sleeper is at least 200 ms blocked and at least 80% blocked, and compute is at least 80% exclusive with no blocked time. The first native run's other failures came from the host, not XSH (now in [Testing](TESTING.md#native-macos-qualification)): a Spotlight-indexed `TMPDIR` resets atimes, a symlinked `TMPDIR` breaks path checks, and the HTTPS fixtures need the Rustls `python3.15`. The pinned Laputa CPython serves those fixtures on macOS 26, but it crashes in `os.pipe` because macOS 26 lacks `pipe2`, so it must not shadow `python3`.

**Native macOS qualification (2026-12-22).** Passed on macOS 27.2.1 arm64 at the XSH-561 branch head `04a817cfc`: `cargo dev test macos --ci` passed every Rust lane and the native corpus (16,588 passed, 0 failed, 1,410 skipped). The first run found two test defects, both fixed on that branch: the descriptor hand-off test duplicated above macOS's default limit of 256, and the `ln` replacement racer kept spinning after its test was stopped. The allocator tests from XSH-549 passed.

**Owner steering for the next phase (2026-12-05).** Prefer structural improvements that remove machinery over narrow fast paths. Planned split: module preparation and reusable artifacts about 35%, binding and value representation 30%, general calls, expressions and pipelines 20%, profiler fidelity and qualification 15%. Defer specialist utility tuning, scheduler redesign (XSH-192) and marginal instruction-count reductions. Instruction counts are supplementary evidence; results qualify on shipping products in a quiet timing window. Keep the scoreboard's primary targets open and specialist applications separately budgeted. In order:

1. **Persistent verified prepared programs (XSH-229), landed in `4c98de932`; not yet qualified.** Default on under the user cache directory; `XSH_PREPARED_CACHE=off` keeps fresh-source rows. A hit still loads and parses the source closure, digests it, decodes the image and runs the full verifier. `module.load` is not covered yet (lane 40). The landing's numbers are verification-build instruction and task-clock counts; the macOS runtime-identity path (Mach-O `LC_UUID`) passed on native macOS arm64 at `0a2154958` (macOS 27.2.1, verification build: its unit test, the seven `prepared_cache` and three `module_resolution` integration tests, and an end-to-end pass over first store, unrewritten hit, edit and restore, four kinds of damage, off, the default `~/Library/Caches/xsh/prepared` directory and a copied binary; a hit ran 299M instructions against 624M off and 716M cold). Qualify on shipping products per the supplement before any headline claim. The module error contract stays (D5, XSH-233).
2. **Binding publication architecture (XSH-225), landed.** Of selective publication, shared collection representations and one canonical binding representation with indexed access, the last was built: the binding store owns each script variable and every frame binds its slots to it ([architecture](ARCHITECTURE.md#runtime-design)). The mixed-inventory workload is linear in its top-level, procedure, callback and stream forms (`tests/xsh/script-variable-ownership.xsh`). XSH-225 keeps the forms that still copy.
3. **Observer route fidelity (XSH-234).** Profile and trace observation no longer change execution routes, and since lane 79 coverage keeps the statement driver, inline expressions, straight-line scalar plans and pipeline scalars; four route families still fall back to frames under coverage (XSH-234). Required attribution stays in `xsht`; hardware counters stay optional.
4. **Natural abstraction.** Common typed execution machinery for procedures, pure functions, callbacks and stages. Report absolute performance of both helper and direct forms; the ratio alone does not judge a change. Include the live operational contexts of XSH-240.
5. **Verified execution boundary (XSH-235).** Make payload/store provenance a type invariant; focused formal work only on boundaries that justify unchecked access, publication elision, prepared-program reuse and ownership transfer. The language definition is a separate campaign, not part of this item: see **Language definition in Lean** under [Status](#status).
6. **usr sync in the primary portfolio.** Compare the XSH implementation with its Python predecessor on short commands, warm reuse, filesystem work and large syncs; separate computation, preparation and host operations; compare equal durability guarantees: XSH durable writes take `durability: .Barrier` or `.Full` (F_BARRIERFSYNC or F_FULLFSYNC on macOS), and Python's `os.fsync` there is weaker than both. XSH-230 (umask) is fixed.
7. **Shipping measurement window.** Fixed campaign baseline, immediate predecessor and the current XSH/Laputa pair, with complete oracles, absolute latency and memory.

**Unattended operation (owner, 2026-12-05).** The owner is away and takes the parent's recommendation on every open decision; the goal is to finish this roadmap. Record each decision taken on the owner's behalf under **Decisions taken while unattended** below.

- **Protocol (throughput mode).** Lanes prove a slice with the verification build, focused tests and interleaved `instructions:u` pairs; they do not run the gate. The parent integrates lanes in batches without squashing, runs one change gate per batch in `.work/wt/gate` with paths from the last gated commit, fetches, and pushes the batch when it passes. Prose-only commits to this file and `TODO.md` take the native `mdtool` check. Wall-clock acceptance is deferred to the shipping window, where a slice that does not hold is reverted. A risky runtime change is not integrated until an independent adversarial review and a differential run of base against candidate have both reported; review claims are proved or refuted with a test before they are acted on.
- **Codex is exhausted (2026-12-05 22:56 UTC; resets 2026-12-12 13:01).** Its usage limit stopped lanes 57, 58 and 66 mid-run. As the owner's plan says, lanes are native Claude Opus lanes (medium effort) from here, and reviews stay with Gemini while its five-hour quota lasts. Gemini's weekly quota ran out on 2026-12-06 23:14 UTC (resets in about six days), so from the lane 87 delta on, reviews are native Opus reviewers in a detached checkout with fresh context, the same prompts, and the prebuilt binaries of the reviewed commit to demonstrate findings (`.work/tmp/codex/review-*.prompt`; reports in the task results, findings recorded here and in tickets). Lane 66 was finished by the parent, lanes 57 and 58 were handed to Opus lanes with the previous agents' notes. Until then the rest of this paragraph is history.
- **Who does the work.** The parent (Claude Fable) orchestrates, integrates and verifies; no other Fable lanes. New lanes run through the Codex CLI until its usage runs out: `gpt-6.2-astra` at high effort for the hardest structural work, `gpt-6.2-sol` at high effort for expert lanes, `gpt-6.1-terra` at high effort for worker lanes (the newest Terra available). Driver: `.work/tmp/codex/run.sh NAME WORKTREE MODEL EFFORT PROMPTFILE`, one non-interactive `codex exec` per lane with stdin closed, rules in `.work/tmp/lane-common-codex.md`, results in `.work/tmp/codex/NAME.N.{md,jsonl}`; continue a lane with `run.sh ... resume THREAD_ID`. When Codex is exhausted, fall back to native Claude lanes (Opus, medium effort), sparingly. Adversarial reviews and design consultations go to Gemini (`agy`, `gemini-4-neon-xhigh`, read-only in a detached worktree) while its five-hour quota lasts (exhausted 18:06 UTC on 2026-12-05, resets about 20:45 UTC); otherwise to a read-only Codex run of the other model (`CODEX_SANDBOX=read-only run.sh ...`: Sol reviews Astra's lanes, Astra reviews Sol's). Codex stops reviews of changes to the verifier's acceptance rules and to the in-place method classification: the provider's content filter ended five runs on lanes 58 and 55 with no report, whatever the wording. Those reviews wait for Gemini; do not retry them on Codex. A delta review of lane 41R was stopped the same way after three earlier reviews of that lane went through, so treat any Codex review of evaluator or verifier internals as likely to fail and have the Gemini route ready.
- **Evidence.** Raw results worth keeping go under `.work/evidence/` (reviews, the sort anatomy and its microprograms, paired closure rows, the hit design consultation); summaries go in commit messages and here.
- **In flight (2026-12-12; master is pushed through `52da94d90`, reconciled with the work other sessions pushed while this one was out of usage).** Origin's 30 commits came first and this session's commits were rebased on them; the remote's XSH-346 took that ID, so the local tickets then numbered 346 to 352 became 347 to 353. Lanes 93, 92 (slice 1), 98 and 95 have landed (items 9k, 17, 9m and 9l). Gate batch 21 (`5b5c463dd`) and batch 22 (`72d0e77ef`, 91 cases) passed every case except infrastructure incompletes: `product changed: xsht` on the `xsht` integration cases, which reproduces on origin's own head and is XSH-379, and the 29 privileged native-core cases, which pass in the root lane. Lane 97 has landed (item 9n); lane 99 has landed (item 13a). Next in line after those: lane 92 slices 2 and 3, then the P2 tickets XSH-362, 370 and 376.

**Work queue (2026-12-05, in order within each wave; waves overlap where files do not).**

Wave 1, in flight:

1. **Batch gates.** Batch 1 (lanes 28, 45, 44) passed 43 of 44 cases. The failing one, `test-tooling-unit`, fails on one test, `lint_callable_alias::…callable_aliases_keep_schema_contexts_and_preserve_default_values`, which also fails at `6a1c3632f`, before the batch: it is older than this campaign's lanes, and lane 62 (Terra) is fixing it. Another session pushed local master through `470b23783` and added four commits of its own (`3b057e039`..`e0f3e5322`: `argv[0]` for children, no creation of a missing home for the cache, a lint fixture). Local master is rebased on that; the gate for everything since `e0f3e5322` is running. Assume origin can take whatever is on local master, so only reviewed work goes there. The lint regression came from `4e9b8ea1b` (structural aliases made transparent to callable-contract equivalence); lane 62 fixed it in `a37162515` by comparing declared schema contexts in the lint only. **The gate needs a quiet host.** Its runtime budget is fixed per tier: at load 90 the batch-2 run finished 17 of 52 cases before the budget expired, and a rerun in chunks at load 100 to 145 timed out in `source`, `test-runtime-unit` and `test-lowering` (explicit `--case` also rejects some plan entries, such as `test-formal-raw-export` and the `native-*` prefixes, so chunking by case is not a way around it). No case failed on an assertion except two tests since fixed: the `FsRoot` registry census (`cf9b1fcf7`) and the staged-marker race in the interrupted copy test (`133791549`). Batch 3 (2026-12-06, the range through `aec851d48`, by path in chunks and then per case with retries): 78 of 80 cases passed; `test-runtime-unit` and `test-lowering` ran every test green (1,888 and 1,850 passed) and were incomplete only because the gate's skip filter named the old module of seven ignored image measurements, which origin fixed in `48ed1a5c0`. **Origin merge (2026-12-06).** Origin gained 30 commits while the campaign was unpublished (the stream pull `Err` fix, durable write modes, twelve tickets); local master merged them in `90c80d5ab`, without rebasing or squashing. Verified on the merged tree: both oracles on both routes with the cache off, cold and warm, the native sweep on both routes with no failure (origin repaired `run-argv.xsh`), the formal bridge tests, a full `lake build` (412 jobs) and the formal inventory check, which was stale on master and is repaired in `ea8a761ba`. Origin's ticket numbers stand; the campaign's colliding tickets were renumbered (XSH-253 to 268, 254 to 269, 256 to 270, 257 to 271, 258 to 272, 262 to 273, 263 to 274), and commits before the merge name the old numbers. `core/tests/test-ss.xsh` failed three tests on this host before and after the merge because `ss` could not name cgroups when one cgroup directory was unreadable; fixed with a fixture test. Batch 4 (`f8ef0cfb5`): 86 of 87; the failure was origin's own `every_registry_path_method_lowers`, fixed in `0db3d9844`. Batch 5 (`80e751516`): 81 of 89 cases ran; the two unit cases failed on one test whose forged store kept a stale mark cache (a defect of the test that lane 67's per-block marks exposed; `cc3a95ecd`), the stdlib case was incomplete because origin's macOS durability test skipped itself on Linux (`5f6f79f30`), a wall-clock profile assertion failed twice under six concurrent compiles, and eight cases did not run because the planner refuses a chunk that names `core/tests/test-ss.xsh`, one of whose tests needs namespaces. Batch 6 (`6327463e8`): 89 of 90, every case that can run in the unprivileged lane; the `test-ss.xsh` file case is refused by design and its tests ran through the namespace lane (84 passed) and the shared core scenario (10,053 passed, none failed, 29 skipped where the lane's kernel refuses namespaces); the root lane passed 27 of 28, the exception being a mode assertion that a setgid checkout breaks (XSH-280). Throughput mode let two unit-test failures reach master and one reach a lane's final verification, so parent verification now runs the whole lib suite, not name filters. The push of `a7c0f6b0b` then failed CI on both workflows: `xsht lint` reported 103 warnings in test and fixture files that recent lanes added, and the repository layout-perturbation test failed on one of those findings (XSH-295). The gate's change tier skips the repository lint and `lint_format_invariance` tests, so neither a lane nor a batch gate had run them. Fixed in 25 lint-only commits, one rule each, with three files excluded where the flagged shape is what a test or measured fixture exercises; every lane must now be lint-clean before it reports, and parent verification runs `xsht lint`. Batch 7 (lanes 67c and 75, `85636dc6a`): 35 of 35 after a rerun of one case that timed out under load. Lint commits (`5c54395e3`): 40 of 41 change cases, the forty-first being the refused `test-ss.xsh` file case; namespace lane 84 of 84 on a rerun (a DHCP link-flap test failed once at load 30) and the core scenario unchanged at 10,053 passed. Batch 8 (lane 68, `92044479f`): 38 of 40, then 40 of 40 on the next head: `check-docs` saw the SPEC one commit before it was regenerated, and a CPU-time scaling assertion read 61x for 16x the appends under load where instructions read 11.6x on three binaries. Batch 9 (lane 77, `925e97f25`): 31 of 31. `925e97f25` is pushed. Batch 10 (lane 74, `1953faf81`): 35 of 35, pushed. CI on `925e97f25` then failed its Test job in the fuzz soundness target: a seeded mutant that type-checks was refused by the IR verifier with an internal diagnostic. The defect dates from 2026-10-23 and no lane introduced it: seed 5 picks a fixture by index over every small `.xsh` file, and newly added files moved it onto one whose mutant has an `Any` field. For `Result[List[Any]]` the lowering stores no checked type on `Ok([7])`, so the verifier derived `Result[List[Int]]` from the payload and refused it. Lane 80 (native Opus; `bf383e998`) lets the verifier accept a value whose every branch tail is such an `Ok`, each payload still being checked against the declared success type; forged-store tests keep a forged `Result[List[Str]]` and a stored `List[Int]` payload refused (XSH-301 for the cleaner design, XSH-302 for a checker difference found on the way). Neither the gate's change tier nor parent verification ran the soundness target (no path selects the `test-soundness` case), so every batch now runs `cargo dev gate --case test-soundness` as well. Batch 11 (the span constructor and lane 76, `5f3e9c436`): 32 of 32. Batch 12 (lanes 78 and 80, `bf383e998`): 40 of 40, and the soundness case 18 of 18. `38bb31f42` is pushed. Batch 13 (lanes 81 and 79, `8d3574da1`): 39 of 39 and the soundness case 18 of 18, with one case rerun: `native-tests/xsh/generic-pipeline-callbacks.xsh` timed out in the container while the host ran three builds (load average above 100) and cut its chunk short; the four unfinished cases pass on rerun, and the file passed 520 further runs (120 serial on both routes, 400 at 24-way concurrency). Batch 14 (the cache stack of lanes 57 and 73, lanes 83, 84 and 85, the effect-rule table and the cache key fix, `f97034525`): two test failures, both in how the tests met the gate container and neither in the product. The filesystem allowlist did not name the new receipt module, and the receipt test's unwritable-directory case stores anyway where the suite runs as root. `f130d7a28` adds the allowlist entry and skips that case where the directory accepts writes. Batch 15 (the same range plus the lazy line table, `f130d7a28`): 59 of 59, with `dev/tests/test-native-workflows.xsh` run through the `native-dev/tests` suite (290 passed, 3 outside the lane) and `lane/root-native` alone (28 of 28), and the soundness case 18 of 18. Batch 16 (`f130d7a28..dfd8a2595`: the XSH-290 and XSH-312 fixes and lanes 86, 82 and 88): 55 of 56 cases plus `lane/root-native` alone (29 of 29) and the soundness case 18 of 18. The failing case, `test-runtime`, failed on one test, `dynamic_import_fifo_is_read_once_on_miss_and_stale_retry`, a race in the test's `recreated` case on a busy host (the second payload written into the first FIFO while the reader still held it); `4884ccd46` makes the test wait for the script's marker, and `test-runtime` then passed (201 cases). Batch 17 (`d76d5e3ca..a4a03b40f`: lane 87 and the decode fix `4b3a975b5`): 37 of 37 cases and the soundness case 18 of 18. `f130d7a28` is pushed. Batch 18 (`1822fd6e2..aaa03ed2d`: lane 91 and the list-extension test fix `580697ef3`): 42 of 42 cases and the soundness case; `test-runtime` failed once on `xsht_syscall_trace_subprocess_spawn_reaches_exec`, a 10 s wait on a ptrace-traced run that timed out at load 40, and its chunk of eight cases passed when rerun (XSH-336). Batch 19 (`aaa03ed2d..c5adca9e7`: lane 90): 33 of 33 cases and the soundness case; pushed.
2. **Lane 40, `module.load` image reuse: landed on local master (`62dabdf18`, `9e6ba79ad`).** Rebased over the cache trust rules by a Sol lane: `is_published_name` also admits `<64 hex>.module.xshprep`, with tests for module eviction, writable and hard-linked images and foreign names; warm Laputa catalog -13.72%, plan -7.86%, cache off +0.03%; each cold oracle stores 105 module images and warm runs leave their inodes, mtimes and bytes alone. The rebase found a failing fixture on master (the Lean record document still held the symbol IDs from before `digest_stream` and `read_chunks`); the parent refreshed it. The review fixes are in: the cache handle is a field of the evaluator instead of a process static, a warm decode interns into the parsed module's symbol owner, and the tests prove reuse by unchanged inode, mtime and bytes; two of them fail with the fix reverted. Warm Laputa catalog -13.77%, plan -8.02%; a miss costs +6.45% and +4.46%; 727 native tests over the 35 `module.load` files pass off, cold and warm. The rebase has to make master's cache trust rules (`is_published_name`, eviction, permission and link checks) cover module image names. The author found a verifier gap, filed as XSH-270.
3. **Lane 41R, binding publication repair (XSH-225; Astra): landed on local master (26 commits through `b0225b6bf`); follow-up lane 66 landed too (`0cfa1ea4f`, `0d9721a58`, `b68457173`, `8e22209c6`).** Lane 66: a view of at most one eighth of a backing buffer of 64 KiB or more is copied once when it enters a binding (XSH-264: 300 small slices of distinct 1 MiB buffers peak at 32 MB instead of 340 MB, for `Bytes.slice` and both bracket forms); eight plugin variants of the review's stale-slot scenario ran clean and a guard test pins the namespace invariant; two failing slots, a changed failure and a root write after a failure are now reported and cleared correctly, and a `defer` no longer reads a failed slot's stale value; `xs = xs + suffix` with a leased callback in the prefix was quadratic and now appends in place; the untested hunks have tests. No row above +0.1%; verified by the parent on master (oracles off, cold, warm; 143 focused tests). On the integrated tree (with lanes 40, 60 and 65) the six binding-publication files, both Laputa oracles with the cache off, cold and warm, and the live-context witnesses pass; loops -95% to -99.5%, catalog -1.09%, world plan -0.80%. The Gemini delta review (`.work/evidence/review-lane41r4-gemini.md`) made three claims, which the parent ran: the stale-slot scenario after a failed root refresh did not reproduce (right output, nothing on stderr, base and candidate); the retention claim is real but narrower than stated, since bracket slices already pinned their buffers on master and only `Bytes.slice` changed (XSH-264); the missing tests are missing. Lane 66 (Astra, `fix/lane66-binding-followup`) adds one retention rule at publication, settles the reachability question with a trace, fixes the refresh failure state for two failing slots, and adds the tests. Earlier state: The third repair fixed the unwind after a failed refresh, shares byte slices instead of copying them (4,000 appends of a record with a sibling buffer allocate 1.0 MB against 39.9 GB on the base), and commits in place with a leased callback in the prefix (0.96 MB against 770 MB). Loops -94.9% to -99.5%, controls -5.2% and -6.5%, catalog -0.95%, plan -0.65%. Still open and recorded with a skipped scaling test: appends copy while a hook is armed, under trace, or in a context scope (item 15). The 25 commits merge onto master without textual conflict; backup at `backup/lane41-repair-f085f7334`. Third review: The review (`.work/evidence/review-lane41r3-sol.md`) asks for four things: a failed root refresh must not block unwinding (a suspicion, treated as a defect); normalizing a compact view copies its sibling fields and backing buffer on each append; a leased callback in the prefix sends every append to the copying fallback; and appends still copy while a signal hook is armed, which is item 15. After this round the new commits get a delta review and the lane lands. Second repair: All three second-review findings reproduced and are fixed (refresh by per-binding write revision; compact representations normalized at publication; the suffix transfers ownership, so a live `FsRoot`, stream or callback lease no longer makes appends quadratic: allocation grows 2.2x to 3.4x for 4x the appends). The review's suspicion also reproduced, on the pre-lane base too: after 270 dependency reloads a retained record showed another key's spelling, because `module.load` dropped the old program's symbol owner; records crossing programs now own their dynamic key spellings. Accumulation loops -94.9% to -99.4%, the two controls now -3.6% and -5.0%, Laputa catalog -0.96%, plan -0.67%; 1,389 native tests and 99 differential programs pass. Second review: The review (`.work/evidence/review-lane41r-sol.md`): a scope write that replaces a callable with another specialization of the same declaration is not seen by the root frame, because the refresh test uses language equality; a compact record representation now stays in the store and nested path assignment through it fails; a live host capability in scope (an `FsRoot`, a stream, a callback lease) disqualifies every in-place append, so the loop is quadratic again. List evaluation order, failure atomicity, uniqueness and snapshots held up. The second repair also has to bring the two regressed controls within 1%. Earlier result: Four of the review's six claims reproduced with tests (tombstone visible at block-exit cancellation, during error unwind, to `module.load` children and through `+=`); the two shared-representation claims did not. The binding store now holds the complete list through argument evaluation, dispatch, cleanup and unwind, a successful self-append commits its validated suffix through the store, and all four append forms share one take gate. Top-level accumulation loops -94% to -99%; Laputa catalog -0.78%, plan -0.63%; two already-linear controls regress against the pre-lane base (match in `let` +4.54%, interpolation +2.07%), which the second review is asked to explain before integration. 0 of 99 differential programs diverge.
4. **Lane 49R, live-context liveness repair (XSH-240; Sol): parked on `perf/lane49-live-contexts` (`ac8edbe71`); not landed.** Round three reproduced all eight findings of the second review and fixed them with one evaluator work budget on every route, each charge proved by a mutation (`.work/evidence/lane49r/`). With the exclusions lifted the gains held (helper -39% to -40% under a deadline or an owned child, integer pipeline -91% under a hook, deadline or owned child), but every no-context row exceeded +0.5% (up to +2.3%) and the world plan cost +0.68%. The fallback that restores the base exclusions and keeps the liveness fixes still costs +0.96% on a no-context integer pipeline and +0.66% on the world plan, over the campaign limit, so it is parked too. Cause: a per-route budget charge with no cheaper place to sit. Retry condition: slice (a) of item 17, whose statement driver has one checkpoint per statement and loop turn; that lane takes this branch's tests, route audit and mutation list as acceptance. The measurement harness (`439794ae7`, `b137452e2`) is on master; the liveness gaps that are older than the lane are XSH-274 (a `within` deadline does not interrupt a materialized `sum` or `repeat`; a pending signal waits behind a later fault). History: The first repair added polls where the first review pointed; the second review (`.work/evidence/review-lane49r-astra.md`) found the next unpolled sites: a direct scalar call after a swallowed deadline, `any`/`all` predicates ahead of a pending signal, materialized stages drained between polls (older than the lane, against SPEC 10.4), a 256-step bound that does not compose across expression entries, a duplicate cleanup diagnostic, and a re-armed cancellation that interrupts an abandoned worker's own deferred action. It also found that the measurement harness wrapped three fixtures wrongly. The third round replaces per-site polls with one evaluator-owned work budget that every unit of unpolled work charges, zeroed by events that make a poll due, with interruption mode as evaluator state. If that cannot keep both the bound and at least half of the measured gains (helper -40%, pipeline -91% under a deadline) with no-context rows within 0.5%, the lane restores the base exclusions and its goal moves into evaluator slice (a) of item 17.
5. **Parse-free and check-free cache hits: landed (lane 57, 37 commits through `1cdfa7243`).** A static entry hit no longer parses to prepare: it validates the entry's closure from file bytes, derives the script driver from the parsed entry and installs the verified image. A `module.load` image is keyed by the module's own source closure and carries its checked interface in a tail; a warm hit whose tail is bound to the verified program installs it without running the checker, and a hit is a miss unless each exported function's checked signature equals the verified one. Six review rounds (`.work/evidence/review-lane57*-gemini.md`, `review-lane57-sol.md`) moved the design from comparing image fields to deriving every installed fact from the verified program, the parsed source and the runtime value; `docs/ARCHITECTURE.md` now states what a hit trusts and names the entry run state as not yet verified (item 11). Parent verification of the 57 and 73 stack at `efe5de622`: both Laputa oracles off, cold and warm on both routes and with the cache oracle on; the native sweep on both routes; 3,332 lib tests, 43 cache tests, 79 `xsht` CLI tests, 18 soundness tests; the inventory. Laputa pairs against `8041e2f60` (user instructions, median of 3): catalog off +0.15%, cold +0.54%, warm -17.64%; plan off +0.13%, cold -5.63%, warm -7.88%. On the 72 cache-off rows the worst is `startup-template` at +0.67%: the same 55 calls of `script_implementation_effect_rule`, which scans the whole API spec per call and which the stack does not touch, compile to more instructions. `28f8b9528` replaces the scan with a table built once (`startup-template` -1.41% against the stack, -0.76% against the pre-stack master; the other 71 rows within +0.11%). The worker DAG's primed-cache control then exposed a regression of the stack: the closure locator hashed the working directory, so a script run by absolute path from a second directory missed and stored its image again, where the content-keyed cache had reused it; no measured row changes directory. `f97034525` hashes the working directory only when the entry, its importer, an `XSH_MODULE_PATH` directory or a project root is relative, with a test of both cases. Follow-ups: XSH-305 (per-plugin copies of imported schemes, about 12 MB peak RSS when measured), XSH-308 (a closure with schema-typed signatures still runs the checker: 0 of 64 fixture plugins and 73 of Laputa's 105 preparations install from the tail), XSH-306 and XSH-307 (path identity edges and the tail oracle), XSH-309 and XSH-310 (hit checks that should miss earlier, profile of a refused hit, the entry parse). A warm profile of the catalog after the stack (1,748M instructions) put the checker at 19.9%, IR verification at 11.6%, parsing at 4.9% and image decoding at 4.5%, which is why XSH-308 (lane 87) runs before unit images. It also showed `SourceFile::new` at 1.7%: every source built its line table on load, used or not. `9f6bc2b41` builds the table on first use: catalog -0.35% cache off and -1.82% warm, world plan -0.21% and -0.84%, outputs identical (`.work/evidence/lazy-lines/`). **Lane 87 (native Opus, two rounds) landed on master (six commits through `68983a159`); XSH-308 closed.** A warm module hit derives each ground function's contract from the verified program and the parsed source and binds it only where it provably equals what the checker publishes; otherwise the checker runs (`hit_checked`) or the hit is a miss. The image tail no longer stores schemes or contracts (magic `XSHMOD05`). Parent-verified on master's code: warm catalog 1,722.8M to 1,376.9M instructions (-20.1%), warm plan 3,471.9M to 3,124.9M (-10.0%), 64-plugin dynamic hit 4,678M to 3,957M (-15.4%), cache-off rows -0.08%; lib 3,372, cache integration 54 on both routes, oracle sweeps cold and warm clean (`.work/evidence/lane87/`). Round one's review found six cases where the derived contract differed from the checker's or a forged default or rest flag was accepted; round two answers them, and its review (Opus, about 90 scratch modules under the oracle) found nothing to fix before landing. Follow-ups: XSH-319 (binding is quadratic in a module's definitions: a 16,000-function plugin loads warm in 1.98 s against 0.58 s with no cache), XSH-322 (a module that declares a `test` stays on the checker: 544 of 954 loadable `core/` modules), XSH-323 (three honest shapes that do not bind), XSH-324 (the tail's two remaining fields have no reader), XSH-325 (the oracle does not compare the symbol owner).
6. **Lane 60, decoder and verifier cost (Sol): landed on local master (`1068b358c`, `1f44bf0ad`, `d2bff5b73`), reviewed clean (`.work/evidence/review-lane60-astra.md`).** After the rebase: static hit -7.61%, 64-plugin hit -7.52%, Laputa catalog -0.42% off and -2.37% warm, plan -0.27% off and -1.36% warm. Cached payload descriptors, no return-flow rebuild for owners with no try or loop, packed producer ancestry reused: static hit -7.54%, 64-plugin hit -7.44%, cache off -1.50%; warm Laputa catalog -2.34%, plan -1.39%. A test-only replay of the old scanner and full return analysis gave 88,892 identical verifier and image-error events. No remaining removable item reaches 2%: the rest of verification is proof work, so the next step is verifying shared modules once (item 13). The 64 plugin loads make 424 import occurrences of 40 distinct modules; a unit must export callable contracts, producer summaries keyed by return projection, and binding evidence.
7. **Lane 58, in-place evaluation of pure builtins (Astra, then a native Opus lane; item 4): landed on local master (nine commits through `35a43e64b`); the delta review's two items are recorded in XSH-234 and XSH-273, not fixed.** The follow-up found that one shared route for in-place statement values costs +0.5% to +0.75% on six abstraction rows (patch kept in `.work/evidence/lane58/`), and could not build a verified program for the wrapper-mode gap. Against master before it (parent's pairs): Laputa world plan -4.20%, catalog -0.76%; the lane's rows against its pin: directory rows -6.3% to -6.8%, abstraction branch -6.1%, stage -2.7%, `core-traversal` -4.2% to -5.7%, JSON about -1%, no row above +0.04%. The keyed-sort gain it was written for no longer shows because master's `sort` rewrite removed that cost first (with the older core it is still -15% to -16%). The rebase kept master's three-way inline outcome in place of the lane's own escape fix (the test stays), classified `FsRoot.read_chunks` as effectful, and added one commit: in-place comparisons, value methods and byte lengths run on the inline tree, because on master they had left it for the in-place evaluator, which repeats root publication and stream registration at every node (+2.8% and +1.7% on two abstraction rows before the commit). The Gemini delta review (`.work/evidence/review-lane58c-gemini.md`) found no reachable panic and no semantic difference, and two things now with the lane: trace and coverage choose the inline tree for `let`, assignment and `if` values where normal and profile runs use the in-place evaluator (same results and counts; new), and a verified image could evaluate `Result[T]? ?? fallback` in place without its wrapper mode (older; not producible by the compiler). Verified by the parent: both oracles on both routes, cache off, cold and warm; the native sweep on both routes (only `run-argv.xsh` fails, environmentally). Earlier state: The repair round proved the `?` escape defect (ten cases leaked the cleanup context and dispatched `get` twice on the default route) and fixed it, kept ranges scheduled, and found the generic `??` case not reproducible (pinned by a parity test); 2,711 native tests passed and no measured row rose more than +0.08%. The rebase has to reconcile its escape fix with lane 64's three-way inline outcome, which solves the same problem on master. Earlier state: The Gemini review (`.work/evidence/review-lane58-gemini.md`) found the registry classification, the verifier's independent derivation of the in-place marks, the depth bound and receiver handling sound, and four defects: a `?` that escapes inside an in-place expression is reported to its caller as a declined fast route, so the expression runs two or three times and a `ctx` label stays on later cleanup reports (older than the lane, widened by it); `??` on an optional `Result` in an inferred generic function ignores the wrapper mode in place and returns the fallback instead of the present `Err` (the bare form is wrong on master too); an in-place range evaluates its end before validating its start; in-place prefixes are evaluated again when a later sibling is scheduled. The author proves each with a failing test and fixes the first three now; the fourth is lane 64's preflight, checked again when lane 58 rebases over lanes 41R and 64. The registry classifies each method overload once and the verifier marks a call in place only when every overload of the name is synchronous native value work: keyed sort -19% to -20%, Laputa catalog -1.10%, world plan -5.56%. Three Codex review runs were stopped by the provider's content filter; a fourth, narrowed to evaluator semantics, is running, and the image and verifier-rule part goes to Gemini after its quota resets.
8. **Lane 59, `sort` key restructuring (Terra): landed on local master.** Each key computed once, key options resolved in the plan, field boundaries shared across keys: keyed check -67% to -70%, plain check -20%, keyed merge -43%, two-line sort +0.45%; fixes a failure on valid UTF-8 input with a numeric key.
9. **Native lanes:** 52 landed on local master (the plain JSON route no longer attempts a fast expression that cannot complete: `json-*` -15% to -17%); 54 landed (XSH-247: a stage value polled during shutdown now unwinds instead of panicking); 53 is done (XSH-242, XSH-245) and being rebased over the concurrent cache fix by a Sol lane; 55 (XSH-248 to XSH-250) and lane 40's fixes are still building.

9. (continued) **Lane 55, module boundary values (native Opus): landed on local master (eight commits through `1c6a45858`); XSH-248, XSH-249 and XSH-250 closed.** The repair round proved review findings 1, 3 and 4 with failing tests and fixed them: the checker refuses a type pattern that binds an unrequired module, a pattern-bound module is proven only from a proven source, a pattern condition holds only where it captures, and a loaded module gets byte arguments without having to read `args`. Finding 2's self-proving cycle is fixed; its unchecked-fact claim did not reproduce. A curried callable returned across a module boundary is still rejected at build time (XSH-266). The rebase needed one change: the verifier's field view now carries an interned name (lane 63). Verified by the parent on the rebased head: both oracles off, cold and warm; the native sweep (only `run-argv.xsh` fails, environmentally) and the module files cold and warm. Earlier state: The Gemini review (`.work/evidence/review-lane55-gemini.md`) found no regression for programs accepted before, and that the new verifier rules accept IR the checker would not produce: a type pattern naming a module contract proves a module slot without `require`; the capture rule trusts unverified checked types on block, match, capture and retry subjects and lets a slot take part in proving itself; a slot can be read in an arm that did not capture it. It also found XSH-250 fixed only for a loaded module that reads `args`. Each is to be proved by a failing test first; a rule that cannot be made sound is removed and its ticket restored. XSH-250: a loaded module reads `args` as `List[Bytes]` under a byte entry. XSH-248 and XSH-249 add verifier rules: a module slot bound only by match-arm captures on `require` is proven, and a dynamic call's result is accepted when it equals the return type of the callee's proven contract or of a non-optional callable export of a derived module receiver. New tests fail on the base; both Laputa oracles identical. Leftovers filed as XSH-271 and XSH-272.
9a. **Lane 64, effect replay (a fast record route repeated an effectful method; Sol): landed on local master (`0508484b3`, `3e19b6156`, `9df0286cd`).** The integration round reproduced the one review finding against it after the rebase (default route at the 32-machine limit where forced frames print `0`) and fixed it: the inline proof admits a scalar child only when its plan can complete, and no inline child opens a second machine. All 72 rows stay under +0.5% against the binding repair (`abs-branch-a` -18.8%, `abs-stage-b` -23.3%, `abs-pipeline-b` -17.1%, Laputa catalog -0.51%, world plan -2.05%). On master the parent ran both oracles off, cold and warm, 136 focused native tests and its replay and scalar probes on both routes. The Gemini delta review of the memo and the last fix (`.work/evidence/review-lane64b-gemini.md`) found both commits sound; its four findings are older than the lane (generic `??` in place, owned by lane 58's repair; `trim` observation and the call-depth boundary, in XSH-273; trace and coverage switching routes, XSH-234). With eligibility memoized per verified instruction no row is above +0.14% against its base and most improved (`json-*` -2.8% to -3.4%, `abs-branch-a` -13.3%, `abs-pipeline-b` -16.9%, Laputa catalog -0.53%, world plan -2.11%). History: The fix decides before evaluating any child whether an inline route can finish; its 56 default-against-frames comparisons pass. Measured by the parent against its base it costs `json-*` +8.3% to +10.1%, `abs-branch-a` +19.8%, `core-traversal` up to +6.0%, `directory-*` +3.5% and about +1.5% on most abstraction rows (`.work/evidence/lane64-pairs.txt`), because it replaced lane 52's per-site memo with a walk on every execution. The follow-up computes the answer once per site; target no row above +0.5%. A review by Astra is running. Original defect: A defect on master, found by the lane 49R review and reproduced on the campaign base: `{a: q.push(2), b: [n for n in [1]]}` pushes twice, because the speculative record route runs the method, meets a field it cannot evaluate and restarts on frames. The lane audits every "try fast, restart" site and makes abandonment after an effect impossible.

9b. **Lane 65, scalar route arguments (three scalar route defects found in review; Astra): done, on master in `277ee4faf`, `2b5933c57`, `8ec29b81d`.** Arguments now bind by parameter slot, forwarded calls share one argument capacity (16), and inline `if` conditions accept `Status`; no measured row moved more than +0.1%. The parent reran its own reproductions on the candidate, on both routes. Defects on master found by the review of lane 64 (`.work/evidence/review-lane64-astra.md`) and reproduced on the campaign base: a `pure` function with two string or two callable parameters reads the wrong one on the scalar route (`label(" first ", " second ")` returns `second`; `apply_first(inc, dec, 8)` returns 7), a forwarded call with nine arguments panics the interpreter, and an `if` on a `Status` expression fails. Forced frames are right in each case. The lane adds a generated differential test over scalar plan shapes. The same review's lower-severity differences (lost traceback frame, eager coverage hits, unobserved `trim`, a value block that keeps a resource past its scope) are XSH-273, and its one finding against lane 64 itself (an admitted record whose scalar child declines opens an extra frame machine) goes into lane 64's next round.

9c. **Lane 68, module contract and producer verification (native Opus, three review rounds): landed on local master (15 commits through `fd379412b`).** `.require` now instantiates a generalized export at its contract, keeps the schema requirement of callable, nested and validated exports, and refuses a contract parameter the export cannot accept (a contract change, recorded in SPEC 4.9). The verifier proves a module guarded out of an optional variable and a curried callable returned across a module, refuses a driver declaration on a root binding slot, and gives an empty pipeline stage its own slot declaration so it cannot share a producer key with a match arm. Parent verification at the rebased head: whole lib suite (3,297 passed), both-route sweeps, oracles byte-identical off, cold and warm, lint clean, 72 instruction rows within ±0.05%. The third review's remaining findings were not regressions against master and are tickets: XSH-283 to XSH-294 (six are P2: XSH-283, XSH-285, XSH-288, XSH-289, XSH-290, XSH-291 cover forgeries through unions, module-typed parameters, driver-step locals, stream exports, the same-program scalar route and `Int` returned as `UInt`).
9d. **Lane 78, module contract soundness (XSH-285, XSH-289, XSH-291; native Opus): landed on local master (five commits through `0c24f46fc`).** Three holes where a module contract gave the program a value at a type the module does not provide, each with a test that fails on the base (`tests/xsh/module-contract-types.xsh`, both routes; cache off, cold and warm for the loaded form) and each a contract change (`!`): `require` and the checker refuse an `Int` return where the contract promises `UInt`, at any depth, keeping record width subtyping; a statically imported module bound to a module type, and a module-typed parameter or return inside a contract, are held to the signature rule `.require` applies (parameter names, defaults, rest markers; a wider contract parameter only where the call checks the argument), which is now one function in `src/sema/types.rs`; a `Stream[T]` value export is compared with the contract's item type, and a live stream with no item contract is refused. SPEC 4.9 states the three rules. Laputa (616 files) and `core` (960) check with no diagnostics and both oracles are byte-identical; instructions are flat. Parent verification: library suite 3,303, cache tests 22, native sweep clean on both routes, `tests/xsh/stdlib` 1,175, lint 0. Found on the way: XSH-299 (a loaded module's stream export passes `require` but cannot be consumed) and XSH-300 (the static mismatch note does not say what differs). Still open from lane 68's review: XSH-283, XSH-288, XSH-290.
9e. **Lane 81, verifier slot protection and refused valid programs (XSH-288, XSH-284, XSH-294, XSH-276; native Opus): landed on local master (four commits through `3d12067f3`).** XSH-288 reproduced as a forged-image hole: in a top-level block an empty `each` stage could take an active local's slot and still verify (the `for` and `match` forms were refused already, for an unrelated reason). Driver steps now run the active-slot overwrite checks functions run, counting only a visible lexical declaration as active; `driver_step_local_writers_cannot_overwrite_an_active_local_slot` pins `for`, `match`, `each` and `tee`. Three valid programs the verifier refused at build now build, each with a native test that fails on the base (both routes) and a forged-store test of the neighbouring forgery: `guard let m = raw.require(A)` on an `Any` source, empty guarded `match` arms and empty observer stages, and a stream producer that delegates to a loaded module's stream export (cache off, cold and warm). Parent verification: library suite 3,310, fuzz soundness 18, cache tests 22, native sweep clean on both routes, oracles identical in all cache modes, catalog +0.03%, plan +0.03%, lint 0. Left open: the typed-callable containment through records and optionals refused a valid program when tried (XSH-303), and two older guards lost the only tests that reached them because the new check refuses those forgeries first (XSH-304).

9f. **Lane 84, a second close signal during a network wait (XSH-263; native Opus): landed on local master (`413fc39e9`).** On the base 29 to 40 of 40 runs hung when a second SIGTERM arrived 0.2 ms to 10 ms after the first during a stalled HTTPS or HTTP download: the escalation branch of the signal service returns success, and the network wait loops stopped only on an error. The single and batch wait loops now ask `blocking_wait_abort` after servicing signals, and the module call propagates the abort instead of wrapping it as a result. Test: `net_wait_on_a_stalled_https_body_exits_three_after_a_close_signal_pair`; the lane's driver is kept in `.work/evidence/lane84/repro/`.

9g. **Lane 85, test reliability (XSH-279, XSH-280, XSH-295, XSH-296; native Sonnet): landed on local master (four commits through `c19568ef8`).** Two were product defects. A process spawn could fail with `Text file busy` when a sibling thread forked while the script's writer was open, since the forked child holds the writable descriptor until it execs: 1 failure in 1,200 runs of `tests/xsh/run.xsh` on the base, twice; spawn now retries only that error, at most 20 times over a bounded backoff, on both spawn routes, with a deterministic test per route. `lint.prefer-implicit-message` vanished when the source also had redundant parentheses, because the rule's finalizer ran only when the checker reported no error; it now ignores that spelling-only diagnostic. The root-lane scratch kept its parent's setgid bit under a numeric mode (now a symbolic mode; the same pattern in the gate is XSH-312), and the Laputa corpus invariance test now resolves imports through this checkout's `core`.

9h. **Lane 91, module contracts under one rule (XSH-283, 286, 287, 292, 299, 300, 302 and 315 closed; native Opus, four rounds, reviewed three times): landed on local master (24 commits through `5fe852ec9`).** A union member keeps its schema requirement and the verifier refuses a member schema outside its union or at a position its union does not have (XSH-283); an optional contract entry no longer fits a required one (XSH-286, breaking); forwarded namespaces, generalized exports in nested modules and imported callables in collections satisfy `.require`, and a value callable is held to the callable export rule (XSH-287, two of XSH-293's three cases); a contract entry and an export agree on a retained schema by content where both name one, and where only the contract names one the ground rule alone applies, so an export may take a wider parameter and return a narrower value (XSH-292; the first review found the lane's first form refused both); static `let m: C = mod` uses the comparison `.require` uses and says what differs (XSH-300); `.require` on a loaded module refuses a value entry that holds a stream, in a field, item, map value, tag payload, either `Result` arm or error payload (XSH-299, breaking); SPEC 5.3 states that a binding keeps its own inferred type (XSH-302); a schema application is expanded once per annotation, so the nested phantom program checks in 0.01 s at n = 30 where the base ran 40 minutes without finishing (XSH-315). Round four removed the cost the fixes had added (a component set the verifier's strict order made redundant, reason strings built for every candidate, a position walk on schemas with no union member, one identity check per function instead of per module tail). Parent verification against `4b3a975b5`: lib 3,377, cache integration 54 on both routes, cli 79, fuzz 18, native sweeps and both oracle sweeps 0 failures, lint 0; catalog off -0.00%, plan off -0.02%, warm catalog +0.12%, warm plan +0.04%, static hit +0.04%, dynamic hit +0.14%, no row of 72 outside -1% to +0.3% (`core-sort-*` -0.4%); evidence in `.work/evidence/lane91/`. Open and ticketed: the static check covers only `let m: C = ident` (XSH-326), static value callables disagree with `.require` (XSH-327), a call chained on `.require(C)?` fails to build (XSH-328), and XSH-329 to XSH-335; XSH-293 keeps its second case; XSH-301 and XSH-303 were not started.

9i. **Lane 94, five host-boundary tickets (XSH-259, 232, 261, 257 and 316 closed; native Sonnet, three rounds): landed on local master (nine commits through `505fa50b6`).** `fs.children` skips an entry that left the directory between `readdir` and its own lookup and names the entry in any other error (XSH-259). `Path.exists` follows symbolic links like `test -e` and takes `follow_symlinks: false` to test the entry itself (XSH-232, breaking: a dangling link and a link loop are now false by default). Every atomic writer stages under one name form, `.NAME.RANDOM.tmp`, from one builder, with NAME shortened when the full name would pass 255 bytes (XSH-261; `fs.install`, `fs.root_install_file`, the compression writer and `linux.depmod` moved too; `net.download` keeps its own form, XSH-347). The parent found by hand that the first form of this made an atomic write to a 244-byte name fail where master succeeded; the shortening is the fix, and a 255-byte destination now works for the rooted writer and `temp_sibling`, where master fails. `xsh --version` and `-V` exist and print the source revision a build was given through `XSH_SOURCE_REVISION` (the release workflow sets it to the commit; `cargo dev dist` forwards it; no build script reads git, so an ordinary build does not recompile per commit; one revision built twice is byte-identical) (XSH-257). A command group's usage listing is built only when it is shown, with padding capped at 24 bytes (XSH-316). Parent verification of round two against `5fe852ec9`: lib 3,392, cache integration 54 on both routes, cli 79, fuzz 18, native and oracle sweeps 0 failures, lint 0, both oracles byte-identical, no row of 72 outside -1% to +0.3%; the round-three fix was checked by hand and by its native test (`.work/evidence/lane94/`). **Consumers must migrate when they take this runtime:** Laputa has 89 `.exists()` calls in 47 package proofs that test paths under a rootfs, where a link with an absolute target now reads false on the host, plus `packages/llvm-toolchain/PKGBUILD.xsh:551`, `pm/build.xsh:78` and the removal assertions in `tests/pm/`; usr changes at `tools/sync/sync_archive_tools.xsh:215`, `sync_library.xsh:55` and `sync_node.xsh:998`. Each is `follow_symlinks: false` where the entry is meant; the full list is in `.work/evidence/lane94/tickets.json` and goes into the LAP and USR tickets of items 21 and 22 at the pin. Open: XSH-347 to XSH-350.

9j. **Lane 96, five host-boundary and test tickets (XSH-224, 237, 227, 348 and 339 closed; native Sonnet, one round): landed on local master (five commits through `1c4b516e2`).** With `fail_status` set, `net.request` and `net.upload` return a final non-2xx status before the body is collected, so `max_body_bytes` no longer replaces the status error with `net-body-limit` (XSH-224). `net.request`, `net.request_many` and `net.start` take `truncate_body: Bool = false`: an over-limit body is cut at the limit with status and headers kept, and every response carries `truncated` (XSH-237, breaking: a typed `NetResponse` literal must name the new field). `Path.read_prefix(count)` reads at most `count` bytes with the follow rules of `read_bytes` (XSH-227; `FsRoot` keeps `read_result` for bounded rooted reads). `FsRoot.exists(path, follow_symlinks: Bool = true)` tests the entry itself with `false` and keeps a refused link as an error with `true` (XSH-348). The process-group test waits for its child's exec through a FIFO line instead of racing it (XSH-339). XSH-345 did not reproduce in 80 concurrent runs and stays open; XSH-336 waits for lane 93's progress wait. Parent verification against `505fa50b6`, all 72 rows (`.work/evidence/lane96/`): lib 3,395, `xsh-net` 37, net integration 41, `cli::` 79, soundness 18, both sweeps and the oracle sweep cold and warm with no failure, both oracles byte-identical off, cold and warm on both routes, Laputa within -0.10% to +0.01%, no row above +0.3%. Not reviewed separately (no trust-boundary code); the parent read the filesystem diff. Follow-ups: XSH-352 (`FsRoot.exists` blocks on a FIFO with no writer, base too) and XSH-353 (`net.download` and `net.upload` cannot truncate).

9k. **Lane 93, signals during preparation and cleanup (XSH-320, 254, 255 and 252 closed; native Opus, three rounds, reviewed three times): landed on local master (19 commits through `35e8f588e`).** Any INT or TERM recorded during preparation ends the run with status 3 at the next checkpoint (parse, module load, check, lowering, verification, cache decode), since no hook can be armed before its `on` statement runs; a scope's outcome is decided once before its cleanup; after a decided success a signal does not cancel the run, defers run under the cancellation-cleanup rules, and one gate (`waits_outlive_primary`) decides which waits a handled signal ends (the first ends none in a hook or cleanup, a second escalates); cleanup `run` forms return their real results; a hook that exits nonzero or fails after a decided success turns the run into a failure from that point; process signals reach the thread that runs the script; `fs.copy_file` on a FIFO is cancelable; the storm test fails on lost progress rather than wall time (XSH-255). XSH-320's premise was wrong: no signal was lost (bash starts background jobs with SIGINT ignored and xsh keeps an inherited ignore). Parent verification: lib, storm and process tests on both routes, both sweeps, Laputa within +0.05%. Follow-ups XSH-354 to XSH-361 and XSH-364 to XSH-367.

9l. **Lane 95, one contract comparison for static modules and `.require` (XSH-326, 327, 330, 331, 333 and 334 closed; native Opus, three rounds, reviewed three times): landed on local master (16 commits through `ac9792a47`).** A statically imported module meets a contract type exactly where `.require` of the same module at the same contract would, in every form a value takes a contract type: argument, return, list, record, generic call (resolved against the constraints so far), a callable held in a value export, an `if`/`match`/list join with a contract value, an unannotated export at its checked type, and contract to contract (the first contract's written entries stand for a module's declarations, so parameter widening and an `Any` parameter apply). A type or `error` declaration named as a builtin error family is refused (breaking). Module diagnostics name the module and contract and the first difference. Parent verification on the rebased head: lib 3,410, cache and module integration 56 on each route, `cli::` 79, soundness 18, sweeps off on both routes and cold and warm with the oracle with no failure, lint 0, Laputa byte-identical; the lane measured no row above +0.3%. The third review found two forms master also accepts (XSH-376: a join of two static modules keeps only the first one's identity; XSH-377: an unannotated export through a list or join) and a SPEC wording gap (XSH-378); XSH-293, 328 and the `.require` route difference (XSH-370) remain.

9m. **Lane 98, test and gate tooling (XSH-351, 267, 236, 344 and 343 closed; native Sonnet): landed on local master (five commits through `7f8a697fd`).** The xshi parity goldens no longer hold an external program's diagnostic (the container's `cat` words it differently from the recording host); `formal/` and `.github/workflows/` have gate owners (`test-formal-connected`, `verification/workflows` with `dev/check_workflows.py`); the shared module fact-row cache test replays against a grown arena; `dev/route_differential.py` is the maintained seeded generator that compares the default route with forced frames, with and without coverage, and a committed test runs it at seeds 0 to 7. XSH-350 (`xshi -V` run only under the feature) stays open: printing it from the stub would add a product dependency. Follow-ups XSH-368 and XSH-369 (three parity scenarios that fail under load).

9n. **Lane 97, checker soundness (XSH-253, 223, 318 and 260 closed; native Opus, one review round): landed (ten commits through `0e333cc02`).** Every stream pull in a `Result[T, E]` function outside a `try` must fit `E` (pipeline input, `zip`, a `flat-map` stream whose producer can fail, the `Stream.collect()` receiver, archive stream arguments), and loop, comprehension and `yield @` sources keep the full `?` rule; a module's error families never enter the importer's names, and a module loaded with `module.load` gives its families its own namespace; a generic function passed to `utils.cache` directly, through an alias, a record field, a list element or a destructured binding is refused at check time; in a loop or condition head a `{` right after an empty `()` stage call is the body. Three of these are contract changes, marked `!` in their commits. The review found a `flat-map` over an infallible stream wrongly refused and three storage forms of a generic `utils.cache` argument still reaching run time; the fix round fixed both and pinned the two behaviour changes with tests. Parent verification on the rebased head: lib 3,411, cache and module-resolution integration 56 on each route, `cli::` 80, soundness 18, both Laputa oracles unchanged on both routes, the native sweep on both routes with no failure, lint 0 findings, every commit compiles. Left open: XSH-381 (an inferred pipeline input is not held to the pull rule; it needs a new iteration policy through the stored encoding and the verifier), XSH-382, 383, 384, and XSH-380 (a panic on `.collect()` of an inferred stream parameter, older than this lane).

Wave 2, after lane 40 lands (shared cache files; rebase lanes 57 and 60 first):

10. **Cache receipt and occupied-cache miss: landed (lane 73, through `1d03a5aed`; XSH-238 and XSH-239 closed).** `XSH_PREPARED_CACHE_RECEIPT` names an absolute file to which a run appends one JSON line: the requested policy, the entry lookup and store outcome, and per-outcome counts for `module.load` images, separating a bound-tail hit from one whose checker ran. `closure_rows.py` and `worker_dag.py` request it for every measured launch and reject a sample whose receipt contradicts its label. A miss with 0, 100 and 1,000 unrelated entries costs 1,274.18M, 1,274.53M and 1,277.67M user instructions (+0.27% at 1,000 entries, two `fstatat` calls per entry) and 1,278.98M at the size limit with one eviction, so the scan stays as it is (`.work/evidence/lane57-73/xsh239-measure.out`).
11. **Decode hardening (XSH-243, XSH-244, XSH-314 closed; lane 82, native Opus, three rounds): landed on local master (20 commits through `1951d91fe`).** A warm entry's stored command line is accepted only if it agrees with the `cli main` statements of the parsed entry and with the verified procedures it names; every command it can dispatch to must carry the runtime parameter validation a script `main` carries; the stored `form` and the group-entry rule pass the checker's own checks, which now have one owner in `sema::cli_entry`; a decoded CLI plan is rebuilt from its descriptor through the fresh-build normalizer and the plan codec is deleted; a generic contract that quantifies nothing is refused, a scheme contract never counts as a ground signature, a generic `main` is never run automatically, and `utils.cache` refuses a generic callable value; a stored `Path` is decoded through its constructor. Two Gemini reviews drove rounds two and three. The first found six defects in round one. The second found that a forged entry image could bind a list with wrong element types into a verified `List[Int]` parameter of a `cli main <sub>` entry, because the verifier required runtime validation only for a procedure named `main`; that is the fix above. **Decode bound, as ruled in round three:** an image costs no more to decode than a fresh build of a source of the same size. The earlier bound, work linear in image bytes, made the lane add a shared regex budget that refused honest images with several large patterns; the budget is gone and each stored pattern compiles once under the limit a fresh build uses. Payload nesting is bounded at 256, type-name parsing no longer recurses, and two fresh-build costs the review met on the way are fixed (aliases share one parsed command, option names merge in linear time). **Language change (`f90e2f2f4`, `fix(parser)!`):** a record destructuring target now counts against the 128-level nesting limit and reports `parse.nesting-depth`; before, a target 200,000 levels deep ended the process with a segmentation fault and one past 255 levels could never be stored. The SPEC lists destructuring targets among the counted constructs. Parent verification of round three: lib 3,362, cache tests on both routes, both native sweeps, both oracles identical in off, cold and warm on both routes; catalog +0.03% cache off and +0.12% warm, world plan +0.09% and +0.06%. The third Gemini pass was cut off by its quota and runs as an audit after the landing. Open: XSH-270 (a forged positional path literal passes when the call result is not demanded; same cause as XSH-313), XSH-316 (group usage padding), XSH-317 (a regex constant compiles once per use on decode), XSH-318 (a generic function passed to `utils.cache` as a value checks and fails when called). The audit of the last round (Opus reviewer, forged images run against the binary) confirmed that no forged image can put a wrong-typed command-line value into a slot of a dispatched `cli main`, and found two defects, fixed in `4b3a975b5`: a path stored as a set or map key decoded without the NUL check (a forged key was a hit), and a `const` regex used N times was compiled N times on decode (an honest 235-byte program: 0.03 s and 60 MB cold, 1.29 s and 1.3 GB warm; now 0.02 s and 54 MB). XSH-317 closed. The architecture text now says which CLI form rules a hit runs again (spelling and type; not positional order, a `List`'s option form or the `min` bound's type, which change parsing but never a parameter's type).
12. **Transition journey and XSH-246: landed (lane 83, native Sonnet; `c0a1ac69b`, `d17ca91b0`; XSH-246 closed).** Every cached-run comparison now asserts the run receipt, the CLI cases use a fixture that really projects, and resealed images reach the verifier, installation and the CLI index. The journey covers a same-length edit with a restored timestamp, a nearer import candidate through unreadable and removed states, a dynamic plugin through edits and build errors under a warm entry, and six concurrent writers with one killed plus a read-only directory. 51 cache tests on both routes (parent's run). A `selected-cli` run prepares twice and its receipt reports only the second (XSH-311).
13. **Unit images (lane 89, native Opus, four rounds, reviewed four times): landed on local master (seven commits through `eaf717902`); lane 99 (`perf/lane99-any-links`) continues with links through `Any`.** Each module image carries its import closure, pruned per importer, so a process that loads many plugins decodes, verifies and derives the interface of the same imported functions once per importer. Measured on lane 87's build with per-phase counters (warm, all hits): the 64-plugin fixture holds 12,638 functions in images of which 2,654 are unique, and repeats are 54.4% of the hit's instructions and 80% of its image bytes; the Laputa catalog holds 1,466 of which 400 are unique (`make.xsh` in 31 images, `util.xsh` in 41), repeats are 27.5% of the warm catalog and 12.1% of the warm plan, and 52% of the image bytes. Verification is about 4,400 instructions per row. Design chosen: a unit is one source module lowered once with its own rows and pools, identified by the content of its source and of its imports' identities; an importer stores an import table (unit identity and the contract it assumes for each member it uses) instead of copies; the verifier proves each unit once against the contracts it assumes of its imports, and each importer's assumptions are compared with what the shared verified unit provides; the process keeps one decoded, verified unit per identity. The alternative, one image with a process table of verified sections, keeps every duplicate byte and rebuilds the same boundaries inside one store. Rulings for the implementation: dynamic loads first, static programs keep whole-program lowering; a unit is built once per process whether decoded or built fresh, so cache-off rows must gain too; module instance and initialization semantics do not change (a unit shares code and verified facts, never state the language does not already share); imports whose used members are generic stay inlined for now; a cross-unit call resolves its callee once at link. Acceptance: the 64-plugin row and the Laputa catalog in every cache mode, cache bytes, no RSS regression on the Laputa oracles (XSH-305). Follow-up found on the way: XSH-319 (interface binding spends as much on per-function lookups as on derivation). **Landed result** (parent verification on the rebased head against `505fa50b6`, all 72 rows, `.work/evidence/lane89/`): the 64-plugin dynamic hit falls from 3,968M to 1,665M instructions (-58%) and from 151.0 to 109.2 MiB peak RSS; the static hit is unchanged (275.6M to 275.4M); Laputa catalog -0.27% off and -1.02% warm, world plan -0.18% off and -0.47% warm; no row above +0.3% and none below -1%; both oracles byte-identical off, cold and warm on both routes; lib 3,407, cache and module-resolution integration 55 on each route, `cli::` 79, soundness 18, the native sweep and the oracle sweep cold and warm with no failure. A stateless import of a dynamic load is one shared unit per process, linked by an import table whose assumed contracts (retained schemas included, by the content rule of item 9h) are compared with the unit's exports when the link is installed; a unit decoded from an image is held to its parsed source, a unit built in this process takes its contracts from the checker that checked it, and a unit is obtained only for an import the importer links. Named arguments link; enum constructors, function values and exports that take or return `Any` keep their import inlined (20 Laputa edges into `pm/make.xsh`, lane 99's target). The fourth review reran every forged-unit and forged-link fixture (all refused and rebuilt, nothing stateful shared) and found nothing to fix before landing; it found that a linked call's arguments are checked only at run time while an inlined call gets the verifier's argument proof, which a verifier defect on master makes visible (an honest literal of a bounded type inside a union parameter is refused when inlined and accepted when linked). Lane 99 takes both first.

13a. **Lane 99, unit links through `Any` (native Opus, two rounds, one review): landed (five commits through `4c13c11ff`); XSH-305 closed.** Exports that take or return `Any` now link like any other: every cross-program call already makes a crossing value independent of its program, positions that are not `Any` keep the content-identity schema rule, and installation still requires an exact kind, signature and schema match, so an `Any` result reaches the importer only as `Any`. All 126 called Laputa import edges now link (20 into `pm/make.xsh` were copied before). Two verifier fixes came first: an in-range literal, negated or not, is accepted for a bounded member of a union or an optional, and a call through a link has its arguments proved against the link contract; any link row now demands that proof, so a forged importer with no other demand is refused too (the review forged one by editing one literal byte). Measured (`instructions:u`, interleaved, against `09654a611`): Laputa catalog -14.2% off, -14.7% cold, -24.6% warm; world plan -10.7%, -11.2%, -10.8%; 64-plugin +0.19% to +0.32%; dynamic closure hit +0.30%; static closure hit +0.73%, which comes from the bounded-literal fix through code layout and not from work (parent ruling: accepted for a correctness fix, tracked as XSH-392). Parent verification on the rebased head: lib 3,415, cache and module-resolution integration 56 on each route, `cli::` 80, soundness 18, both Laputa oracles unchanged on both routes, the native sweep on both routes with no failure, lint 0 findings, every commit compiles. Follow-ups: XSH-385 to XSH-393.
14. **Closure rows and worker DAG on the integrated tree: done (`f97034525` against the pre-stack master `8041e2f60`; user instructions, receipts agree with every label; `.work/evidence/item14/`).** Static closure: off 1,222.8M to 1,222.1M, miss +0.13%, hit 430.0M to 278.6M (-35.2%), edited +0.39%, cache 2.23 MB to 2.25 MB. 64-plugin closure: off 7,645.9M to 7,679.1M (+0.43%), miss +0.74%, hit 4,876.2M to 4,724.2M (-3.1%), edited 8,184.4M to 6,962.3M (-14.9%), cache after a miss 26.9 MB to 27.5 MB and after an edit 53.2 MB to 41.1 MB; peak RSS is bimodal on both sides (about 165 and 200 MiB) with no visible difference. Worker DAG (16 workers): source preparation flat, empty shared cache -13.4% at one job and -9.3% at four, prepared hit 2,338.5M to 1,989.3M (-14.9%), mixed application -14.8%, edited import -13.4%, application hit 11.34M to 11.69M (+3.1%, the entry parse of XSH-310), cache 358 KiB to 379 KiB. The 64-plugin hit still costs 61% of a cache-off run: every plugin's closure has a schema-typed signature, so no tail installs (XSH-308), and each image carries its own copy of the import closure. That is item 13's target.

Wave 3 (lanes 41R, 64 and 58 have landed; lane 49R is parked and its goal moved into item 17, slice (a)):

15. **Idle signal hooks (lane 75, native Opus): landed on local master (`9dc9d3456`, `30b4da622`, `6cb41a7d6`).** SPEC 12.2 gives a hook the bindings captured when it is armed, and the code already runs it against that copy, so an armed hook never needed live publication: the hook term is gone from `indexed_root_publication_pending`, `scalar_fast_path_ready` and `stream_pull_observes_bindings`, and nothing was added. Hooked abstraction rows cost 21% to 92% fewer instructions and now equal their unhooked cost; a hooked plain `sort` -2.7%; 16,000 hooked top-level appends 9,099M to 57.5M; unhooked rows and both oracles unchanged (parent: no harness row above +0.3%, both oracles off, cold and warm on both routes, the hook tests 25 times per route, 3,289 lib tests). Delivery latency in a 50M-iteration loop is unchanged (0.12 to 0.15 ms). A hook's writes stay in its copy; that is pinned by a test and not stated in the SPEC (XSH-281). The deadline, process-handle, live-stream and network-job exclusions remain (XSH-240, XSH-274). Earlier plan: `indexed_root_publication_pending` is true whenever a hook is registered, which keeps hooked loops off the fast routes (8.8% of keyed `sort`, 17.9% of plain). Acceptance includes a growth test that fails today: `on USR1 [] {}` followed by a top-level `var xs: List[Int] = []` and `for i in range(SIZE) { xs += [i] }` must allocate linearly, as `check_publication_growth` in `tests/xsh/top-level-binding-publication-scaling.xsh` measures the other forms (an armed hook still copies the list prefix on each append).
16. **Growing list arguments and record-list publication (XSH-277; lane 77, native Opus): landed on local master (five commits through `c255b177c`); XSH-277 closed.** An append to a list that a holder remembers by identity records the old list as its prefix, so a parameter check that already accepted that prefix checks only the appended items; any other write, or a list built elsewhere, is checked in full. The remembered-inert test on long shared lists now covers records, maps, tags and nested lists of plain values. A verifier-proven argument type was not built: ground programs carry no producer proof, and a binding's static type cannot prove a value inert because records accept extra fields (`test_a_record_list_keeps_a_resource_in_a_wider_record`). `total += count(xs); xs += [i]` at 8,000 items: 5,824M to 132M instructions (record lists 21,526M to 160M); reassigning a record holding 4,096 records 200 times: 113M to 34M in a procedure, 345M to 41M at top level. Parent verification: whole lib suite, both-route sweeps (one known flake, XSH-279), oracles byte-identical, lint clean, 72 rows within -0.09% to +0.12%. The retain probes' peak RSS moved only with the binary's page-cache state (a fresh copy of the base binary shows the same +2 MB; allocator peaks are identical), so that probe compares allocator peaks from now on. **Top-level map accumulation (XSH-225 remainder; lane 72, native Opus): landed on local master (`3eaafc8c9`, `6327463e8`).** A top-level `table = table.set(k, v)`, `table[k] = v`, `seen = seen.add(x)` and path assignments such as `state.seen[k] = v` and `items[i] = v` copied the whole container on every write, because the slot and the published binding shared one payload and the write found it shared. The write now goes through the binding store under exclusive access, as list appends do, with no new value form or instruction. Set `add` was quadratic inside procedures too, because the receiver was never consumed; it is linear now. Parent pairs against the driver-step master: two 8,000-entry top-level loops (`.set` and index assignment) 19,398M to 174M instructions; catalog -0.09%, plan -0.05%; both oracles identical on both routes with the cache off, cold and warm; the new test file ran 60 times on each route without a failure (the lane saw one unexplained `a scoped thread panicked` in 19 runs, which did not recur). Lane numbers at 8,000: `.set` 9,717M to 104M, index assignment 9,713M to 75M, set `add` 2,605M to 99M, a mixed body (trim, helper call, `match`, both write forms, membership and `get`) 10,112M to 485M. Still copying on each write: a map spread `table = {...table, [k]: v}` (by its semantics, in procedures too), containers that hold callables, and growth under trace or inside a context scope. **Shared list payloads and list argument revalidation (lane 71, native Opus): landed on local master (`dc5bfb68d`, `b69dccb57`).** Field reads, index reads, spreads and nested list fields already shared their payload after the binding repair; what still grew with the list was reassigning a binding that holds one, which walked every item twice. Both walks now skip plain values, and a shared list of plain values or an accepted list argument is remembered by a weak identity. Parent pairs against merged master: reassigning a record that holds 4,096 items, 100.3M to 21.6M instructions (-78%); a typed list argument of 4,096 items, 168.3M to 23.1M (-86%); catalog +0.01%; the lane's 72 harness rows moved -0.11% to +0.03%. A list that changes between calls and lists of records are XSH-277. Microprograms are in `.work/evidence/lane71/micro`.
17. **Evaluator core, from lane 61's anatomy (Astra, read-only; report and per-symbol ledger in `.work/evidence/lane61/`).** On lane 58's binary an empty range loop costs 1,588 instructions per iteration in a procedure with no row decoded, no value cloned and nothing allocated: the cost is scheduling and scope ownership (two frame steps, signal service, stream pull, block push, resource release). `x = x + i` costs 3,335, an assigned procedure call 11,178, a captured callable 19,465, and a field read 3,329 at position 0 against 9,649 at position 40. Slices in landing order, each on the integrated head of lanes 41R, 49R and 58 because all but the last rewrite `explicit_run.rs`: (a) immediate statements and loop bodies that advance without pushing a statement record (empty loop to 1,100-1,320, addition to 2,430-2,830), admitted only for bounded, scope-transparent work; (b) rows decoded once at verification and addressed by instruction ID; (c) counted range and list cursors; (d) one typed call entry (XSH-191: procedure call to 6,200-8,700, captured callable to 10,500-14,500; report helper and direct forms in absolute terms under the live contexts of XSH-240); (e) verified field projection. The anatomy's estimate for real programs is modest: slice (a) is worth 1.2-2.3% of the Laputa world plan and 2.2-4.5% of a plain sort, slice (b) 0.8-1.4% and 1.1-1.9%; the world plan spends 7.3% in SHA-256 and most of the rest in preparation, so the cache lanes of waves 1 and 2 stay first for Laputa.
    - **Lane 63, record field lookup by interned name (Sol, finished by a native Opus lane): landed on local master (nine commits through `c1b44a0f2`).** Against master a field read at position 40 costs 66% fewer instructions in a procedure and at top level, position 0 costs 7.5% fewer, `record-return-b` 6.1% fewer, the Laputa world plan 0.35% fewer. Of the second review's three findings, the abort on a returned record and the stale key after a reload did not reproduce on the combined tree (the binding repair re-keys such records at each boundary; pinned by `tests/xsh/record-symbol-boundaries.xsh`, both routes, cache off, cold and warm, through 300 reloads); the wrong owner in `par-map` workers did, as a process abort, and is fixed, as is the same abort for a module's exported `let` record, which the rebase exposed. The ownership assertion is gone (lane 70, native Opus; `2a57ac370`, `91d4e5ff8`): a record that carries another program's names is keyed by spelling instead of aborting the process, a name whose slot was recycled gets a key no field can spell, and twelve boundary tests (collections, callables, streams, queues, `par-map`, unwinding, reloads) found no further missed boundary on either route with the cache off, cold and warm. Instructions are flat (within 0.004% on both oracles). The type-carried owner stays open in XSH-265; the hunt also found XSH-276. The lane's Lean change also repairs master's formal tree, whose `driver_program_cycle_is_rejected` certificate named a symbol ID that the two new preloaded symbols had shifted. Verified by the parent on master: oracles off, cold and warm; 385 native files, of which only `run-argv.xsh` fails, as it does on master on this host's BusyBox shell. Earlier state: Round two fixed the symbol-owner accounting, the foreign-owner race, the Lean reader and the verifier tests, and moved the map-backed spelling lookup to once per program: procedure field 40 -66%, field 0 -7.6%, top-level reads -0.9% (were +3.5%), `record-return-b` -4.3%. The Gemini delta review (`.work/evidence/review-lane63b-gemini.md`) found those sound and three defects where a vector-backed record crosses a program boundary: the new ownership assertion can abort the process when a module function returns a record with a field the parent never names (new); `par-map` workers and direct dynamic calls enter the root program's symbol owner instead of the executing one (older); a returned record keeps no owner, so after a reload a read can match a reused slot (older). The lane writes each as a test on the rebased head, where the binding repair changed what crosses, and fixes what reproduces; no assertion may be reachable from XSH. Earlier state: The spread between positions 0 and 40 in a procedure fell from 6,320 to 200 instructions per read (position 40: -65%); Laputa catalog -0.12%, world plan -0.43%; top-level reads cost +3.5% because a map-backed read now resolves the spelling each time. The review (`.work/evidence/review-lane63-astra.md`) found a symbol-owner accounting defect new in the commit (a shape can register a vacant symbol slot and later release another owner's spelling, so a lookup can match a spelling the record does not hold), an older race in foreign-owner interning, a field operand read from the wrong table in the connected Lean reader, and verifier tests that now write string IDs into symbol words. Round two fixes those and the top-level cost. It lands after lane 41R, whose key ownership at program boundaries it relies on.
    - **Lane 92 slice 1, decoded driver operands (native Opus, reviewed once): landed on local master (`b9d52645b`, `a5418cc3b`).** When the verifier derives a driver row it also decodes the row's in-place operand into a bounded tree of nodes (integer arithmetic and comparison, field reads, list index, byte and text methods, string predicates, `Binary` over plain values, parameters and literals), so the driver no longer decodes IR bytes on every iteration. Per iteration `add` 1,534 to 1,081, `if` 2,919 to 1,894, `let` 1,384 to 928. Against the reconciled master: abs-inline-a -33.0%, abs-bindings-a -33.4%, abs-boolean-a -34.9%, stream-count-n -2.1%, abs-branch-a unchanged (XSH-340: an if-expression with value-block arms is not admitted); in the parent verification on `505fa50b6` Laputa off -0.22%/-0.17%, warm -0.47%/-0.22%, 17 of 72 rows below -1% and none above +0.3%. The review ran 5,704 generated programs on both routes and master with no difference and found one hardening gap: a forged image can make the decode exponential before verification refuses it (XSH-362, P2), plus test coverage (XSH-363). XSH-337 closed: the extra peak RSS was file-backed code pages, not heap. Slices 2 (the statements still handed to frames) and 3 (XSH-191, the call entry) remain.
    - **Lane 90, the loop bodies real programs write (native Opus, three rounds, reviewed twice): landed on local master (ten commits through `a8af81e72`).** Returns, lazy `and`/`or` conditions, path `let`s and assigned procedure calls (`Call` rows) run on the driver, and a statement the driver cannot run is handed to frames alone instead of leaving its whole body there: its block's driver run ends with a block record whose row cursor lets frames run that one statement and resume the driver at the next row, and a pending call keeps its row so frames evaluate only the operand. No statement is replayed. The verifier admits a body when every row is bounded and scope-transparent, and leaves a loop body made only of `Frames` rows on frames (a body that runs nothing in place can only pay for entering the driver; this removed +1.8% to +2.3% on the JSON rows that the first two rounds had added). On lane 88's counter, Laputa list-loop iterations that ran wholly on frames went from 4,891 of 4,891 to 2,316 that hand one statement off on the catalog, and from 16,513 of 18,173 to 11,161 on the plan (round two's counter). Parent verification against `5fe852ec9`: lib 3,379, cache integration 54 on both routes, cli 79, fuzz 18, native sweeps on both routes and both oracle sweeps 0 failures, lint 0; catalog off -0.91%, plan off -1.13%, warm catalog -2.20%, warm plan -1.59%; 37 of 72 rows below -1% (the abstraction `-b` and limit rows -37% to -54%, stream rows -9%, directory rows -2.6%) and none above +0.3%; static hit +0.20%, dynamic hit +0.15%. Both reviews found no route difference (3,404 generated programs identical on the driver, forced frames and master in the second; generators kept in `.work/evidence/lane90/route-differential/`, XSH-344). A regression the lane's own 13-row measurement hid (JSON +2.3%, `core-awk-large` +0.85%, hit rows +0.5%) was found by the parent's 72-row run and removed in round three: the frame route's helpers had lost their inlining, and one decode now derives a statement's row and its call fallback. Open and ticketed: 2 to 5 MiB more peak RSS from the first slice that the row table does not explain (XSH-337), a residual +0.1% to +0.25% on verifier-heavy rows attributed to placement (XSH-338), the lost `abs-branch-a` gain (XSH-340), XSH-341 to XSH-345. Lane 92 takes what remains: decoded integer operands (about 380 of the 1,535 instructions of `x = x + i`) and the plan's hand-offs by kind, Assign 6,985, If 5,463 (conditions that are calls), Let 5,140, AssignPath 3,410, For 742.
    - **Lane 88, list loops and counted ranges on the driver (native Opus): landed on local master (four commits through `623ebd33e`; XSH-297 closed).** A `for` over a list or a record target whose body is admitted now runs its body on the driver (the rows existed; the loop statement never dispatched to them), and a `for` over `range` whose bounds are immediate operands counts in the loop's own work record instead of building and pulling a stream, from a table the verifier derives from the views it checked. Per iteration in a procedure: empty range loop 936 to 438 instructions, `total += x` over a list 2,906 to 1,436, `x = x + i` 2,031 to 1,534, an `if` body 3,418 to 2,921, a string `match` 2,514 to 2,017. Rows: `abs-inline-a` -19.6%, `abs-boolean-a` -17.3%, `abs-bindings-b` -15.9%, `abs-bindings-a` -11.7%, `abs-pipeline-a` -11.5%, `abs-record-return-a` -7.9%, no row above +0.2%. The two undemanded forged images of XSH-297 were reproduced as route differences and now fail alike (a `!singleton` guard, and the operator span on the cold error path of a right-operand read). Parent verification stacked on lane 82: lib 3,365, both sweeps, oracles identical in all modes. **Laputa does not move:** against the pre-82 base the catalog is +0.11% cache off and +0.26% warm (lane 82 accounts for +0.03% and +0.12%; the rest is the verifier recording range candidates) and the world plan -0.04% and -0.09%. The lane's counter shows why: 4,891 of 4,891 catalog list-loop iterations and 16,513 of 18,173 on the plan still run on frames because their bodies are not admitted (`return`, assignment of a call, lazy `and`/`or`, `let v = expr?`, guard forms; sites `pm/recipe.xsh:161`, `pm/policy.xsh:66`, `pm/fingerprint.xsh:123`, `pm/util.xsh:374`). Nothing was deleted from the frame fast paths: a counter over the native suite shows every one is still reached outside loop bodies (642,136 entries to `assign_slot_in_place`), since rows exist only inside loops. The Gemini review of the range table is queued behind its quota. **Lane 90 (native Opus) is next:** rows for `return`, guards and lazy operands by Laputa weight, then a call as a resumable statement operand, then XSH-191 on that entry.
    - **Lane 86, driver rows, second round (native Opus; reviewed by Gemini): landed on local master (four commits through `93fe37e29`).** Rows are derived only inside loop bodies, in walk order with no sort or search, arm keys refer to the verified string pool, and the first install moves the proof instead of cloning it (XSH-298 closed): catalog -0.12%, world plan -0.11%, `core-wc-small` -0.23%, back to within +0.03% of the pre-rows level. A `let` whose slot type is plain data (scalars, strings, bytes and lists, sets, optionals, maps and records of them) now runs on the driver: a plain `let` body 8,074 to 5,492 instructions per iteration, `abs-bindings-a` -32.2%, `abs-record-return-a` -22.9%, no row above +0.04%. Parent verification on the integrated head: lib 3,339, both native sweeps, coverage parity 399 of 399, both oracles identical; catalog -0.14% cache off and -0.22% warm, world plan -0.11% and -0.10%. The review found honest programs equivalent on both routes and three forged-image debts outside the cache trust boundary: the two XSH-297 images are refused only when the slot is demanded (the ticket stays open with the undemanded variants; the runtime guard is the first slice of lane 88), and slot type facts of ground functions are not checked against their writers (XSH-313). The lane's fallback counter set the next slices: every loop body that still runs on frames in the Laputa catalog and plan is the body of `for x in LIST` (4,891 and 17,852 iterations), which never enters the driver, and in the fixtures 4.2M of 5.4M frame iterations assign a direct pure call, which needs slice (d). Slices 4 and 5 of its brief were not attempted. **Lane 88 (native Opus) takes them:** list loops on the driver, range and list cursors, then deletion of the frame fast paths the rows made unreachable.
    - **Scalar callable route parameter checks (parent; XSH-290 closed): landed on local master (`d2b31fd1c`).** A pure function reached as a callable value ran its scalar plan on the arguments as given, and a plan reads only what its body uses. A used module required under a contract that widens a parameter therefore accepted a record with too few fields, or a value of another type the body ignores, where frames raise a type error (reproduced from the lane 68 review: `1 7` against `type-error`). The route now applies the header's parameter checks before the plan and leaves a refused call to frames. All 72 rows within 0.02%, both oracles identical and unchanged in cost (`.work/evidence/xsh290/`).
    - **Lane 76, slice (b), driver rows decoded once at verification (native Opus; reviewed by Gemini): landed on local master (four commits through `5f3e9c436`).** The verifier derives an owned row for each statement of an admitted block (`let`, assignment, list sum, `if`, string and tag `match`, `break`, `continue`), and the driver dispatches on those rows instead of reopening instructions; admission refuses operands that carry a scheme-callable contract, so the hand-off that replayed conditions on frames is deleted (XSH-278 closed). Per iteration in a procedure: empty range loop 1,070 to 973 instructions, `x = x + i` 2,545 to 2,111, an `if` body 26% fewer, a string `match` 62.6% fewer. Over the 72 rows against `344c09682`: `abs-pipeline-a` -25.7%, `abs-boolean-a` -25.4%, `abs-bindings-b` -23.1%, `abs-inline-a` -14.1%, the limit rows -5%, worst row `core-wc-small` +0.28%; Laputa catalog +0.22%, world plan +0.15% (rows are rebuilt at every verification; XSH-298). The review (`.work/evidence/review-lane76-gemini.md`) asked for changes: its `??` finding did not reproduce (probe in `.work/evidence/lane76/`, identical on both routes on master and the lane); its second was real and is fixed with a forged-store test (`5f3e9c436`: unreferenced blocks could repeat an admitted block's statements and make the verifier build a table far larger than the image; a statement now has rows in one block and table sizes are checked); the two forged-image route differences that predate the lane are XSH-297. Parent verification: library suite 3,303, CLI 77, lint 0, oracles identical off, cold and warm on both routes, native sweep clean on both routes. Next on the driver: integer operand trees, lazy `&&` and `||`, pattern `match`, then deleting the frame fast paths the rows make unreachable; then slices (c), (d), (e).
    - **Stored-form span constructor (parent): landed on local master (`b3fe0021e`).** A verified location rebuilt its span through `Span::new`, whose three assertions hold for any 32-bit pair and which had stopped being inlined into the decode paths; `Span::from_start_len` takes the stored form. Abstraction rows -0.5% to -4.8%, stream, JSON and directory rows -0.2%, no row above +0.01%; catalog -0.04%, world plan -0.18% (`.work/evidence/span-inline/`).
    - **Lane 67, slice (a) step 1, the immediate statement driver (two native Opus lanes): landed on local master (nine commits through `23b6081bc`).** Admitted `for`-stream and `while` bodies of scalar `let`, assignment, `if`, `break` and `continue` run without a statement record or a block scope: empty loop 1,590 to 1,073 instructions per iteration (-32.5%), `x = x + i` 3,330 to 2,530 (-24%), `if` -27%, `while` -31%; the parent's mixed `if`/`else` and `while` loop fell 30% (2,380M to 1,663M). Cost: non-admitted rows +0.3% to +0.7%, Laputa catalog +0.19% and world plan +0.18% against merged master, inside the keep rule. Parent verification on the rebased tree: both oracles on both routes off, cold and warm, the native sweep on both routes (one process test failed once and passed on eight reruns, XSH-279), 89 Rust tests, the inventory check. The Gemini review (`.work/evidence/review-lane67-gemini.md`) found the driver sound for source programs and described three differences only a crafted image could reach. The unbounded `if` nesting reproduced and is fixed (a body nested deeper than the height limit stays on frames). The other two, a multi-branch `if` hand-off that would evaluate earlier conditions twice and an immediate `let` under `env` or `cd` recording the enclosing scope, did not reproduce: the verifier refused each forgery tried, those refusals are tests, and the untried shape is XSH-278. The six deadline and signal tests that never enter the driver are named `test_frames_only_…`, and a Rust test counts statement scopes per route so the driver cannot silently stop being used. **Lane 67c (native Opus): landed on local master (`33643bc83`, `294fa2c5e`).** Unchecked slot assignments (`x += i`, `s = s + "a"`) run on the driver through the frame route's own fast arm, now one shared helper: `x += i` 3,069 to 2,328 instructions per iteration (-24%); parent pairs `abs-pipeline-a` -23.2%, `abs-bindings-b` -19.4%, Laputa and all other non-abstraction rows within 0.1%. The XSH-278 variable-read forgery is refused by the verifier and pinned. Cost: 24 other abstraction rows rose 0.6% to 0.95%, the same 4.8M instructions on each, about 24 per driver iteration; adding a statement kind taxes the others because the driver re-derives each statement on every visit. The lane's string/tag `match` gained 33% on its target, cost other admitted rows 1.7% to 2.6%, and was reverted (`.work/evidence/lane67c/`). Generic `let` waits on a verifier-derived value-type fact. **Next, lane 76 (native Opus, in progress on `perf/lane76-driver-rows`): slice (b) for the driver.** The verifier builds owned rows per admitted block that the driver executes without a tag load, cursor or row decode; the 24 rows must return to their earlier cost; admission rejects operands that can answer `Pending` and the hand-off is deleted (XSH-278); then the reverted `match` is retried as the test of the structure, then lazy operands, pattern `match` and deleting displaced fast arms. The remaining live contexts (XSH-240, XSH-274) come after that.
18. **Observer route fidelity (XSH-234; lane 74, native Opus): trace landed (`cb09e12f6`, `344c09682`) and coverage landed on local master for the main routes (lane 79, three commits through `8041e2f60`).** Coverage counts gather in a per-evaluator handle and merge into the shared collector, the immediate driver, inline `if`, value-block and `try` expressions, straight-line scalar plans and pipeline scalars emit the events frames emit, and the scalar route no longer records hits ahead of execution (the coverage item of XSH-273). A covered run of the compute fixture costs 1.21x a plain run, down from 3.06x; the Laputa catalog 1.26x, down from 1.275x. Parity with forced frames: 434 of 434 files in the lane's sweep and 53 of 53 in the parent's independent check (25,609 events). Plain runs over the 72 rows: most abstraction rows -1.6% to -2.3% (the coverage test left `scalar_fast_path_ready`), worst `abs-pipeline-b` +0.27%. Parent verification: library suite 3,312 after the rebase, CLI 78, fuzz soundness 18, native sweep clean on both routes, lint 0. Remaining fallbacks under coverage are in XSH-234 (regex pattern `if`, the stream fast-pattern loop, branching scalar plans, pipeline value blocks). Profile already switched no route (since `721048842`; 37 `profile_bench` cases unchanged). `xsht trace` now takes the same scalar, immediate, pipeline-burst and stream routes as a plain run: calls inside scalar plans are recorded with markers and replayed as `pure.enter`/`pure.exit` or `method.call`/`method.result`, and events from a plan whose result is not kept are discarded. Trace/plain instructions fell from 1.88 to 1.00 on the compute loop, 2.08 to 1.00 on `branch-a` and 12.7 to 1.00 on `pipeline-b`. Scalar plans now also report the methods they compile (`Int.bit_or`, `bit_and`, `bit_xor`, `Str.trim`), which neither profile nor trace reported before; the counts match the frame route, so four rows whose traces had been missing events got more expensive (+11% to +162%) while staying at about 0.6x the frame route. Parent verification: whole lib suite, 77 `xsht` cli tests, both-route sweeps, oracles byte-identical, lint clean, 72 plain rows within -0.24% to +0.10%, and identical trace event sequences on the default and frame routes for 29 scripts. **Next (after lane 76):** coverage still disables the immediate driver, scalar plans, inline expressions and coverage-flagged pipeline scalars (2.25x plain on the compute loop); the design is in XSH-234.
19. **Verified execution boundary (XSH-235):** provenance as a type invariant.
20. **`Bytes.find` and `Bytes.split` (lane 69, native Opus): landed on local master (six commits through `cd41c1812`).** Byte scanning was still material after lane 58: 30% to 65% of the time in `cut`, `join`, `comm`, `uniq` and keyed `sort` with a separator went to per-byte script loops. The two methods return what `Str.find` and `Str.split` return on any bytes (one-byte needles use `memchr`, longer ones `memmem`; split pieces are views, with retention tests), and the five commands use them: `cut -d` -56% to -72%, `join -t` -47% to -52%, `comm` -39% to -43%, `uniq` -36% to -56%, separated keyed `sort` -8% to -29% (lane's pairs, old core scripts against new on one binary); frozen core rows and both Laputa oracles flat. `cut` keeps its character walk where a multibyte character can contain the delimiter byte (GB18030, non-ASCII delimiters). Not adopted: `tac` (backward overlapping scan), `split`, `xargs` and the whitespace-field loops. Verified by the parent: both oracles on both routes, cache off, cold and warm; the native sweep and 24 core test files for the five commands on both routes.

Wave 4, consumers:

21. **usr:** USR-172's launcher stamp landed (usr `26674863`: a stamped launch costs 4.5M instructions against 5,263M for the full check of a 55 MB runtime; macOS unverified). The fingerprint migration to `hash.digest_stream` is filed as USR-173 and waits for a pinned runtime with the call. **Blocked on a release (2026-12-06).** usr pins XSH by release tag (`release-<revision>`, built by the manually dispatched `Release` workflow); the newest, `release-5cafd2c0b`, predates `487ddec75`, so it has neither `hash.digest_stream` nor `FsRoot.read_chunks`. `origin/master` carries both since `a7c0f6b0b`. Dispatching a release is a publication the campaign was not authorized to make: it needs the owner, on `origin/master` at or after `a7c0f6b0b`. Then the usr sync portfolio of item 6 (XSH-228).
22. **Laputa:** the `FsRoot.read_chunks` adoption is filed as LAP-117 and waits for the same pin; the checkout stays read-only.

Wave 5, shipping window (item 7, supplement 5): stop every lane so the host is quiet; build shipping products for the campaign baseline `f7cfd9b05`, the predecessor and the current head; run the complete rows on Linux musl and native macOS arm64 with the oracles; record absolute wall, CPU, memory, preparation state and disposition per row; recheck `abs-record-return-b`; revert any slice that does not hold; then update the scoreboard and close the campaign items that are done.

**Decisions taken while unattended.**

- **Signal rulings (2026-12-07, lane 93).** Any INT or TERM during preparation exits 3 (the hook scan was deleted); a scope's outcome is decided once before cleanup; after a decided success a signal does not cancel the run and defers run under the cancellation-cleanup rules with one wait gate; a hook ending nonzero after a decided success fails the run from that point and `exit 0` keeps success; cleanup `run` forms return real results.
- **`NetResponse` gains `truncated` (2026-12-07, lane 96).** XSH-237 asked for the headers of a response whose body passes the limit. The parent chose an opt-in `truncate_body` argument and a `truncated: Bool` field on every response over a second response type, so one record shape describes every response; the cost is that a typed `NetResponse` literal written out in full must add `truncated: false` (five test files in this repository did). `FsRoot.exists` keeps a link the root refuses to follow as an error under the default, because a refusal is information and not absence.
- **`Path.exists` follows links (2026-12-07, lane 94).** XSH-232 offered two fixes; the parent took the `test -e` meaning as the default, as POSIX, Python and Rust have it, and added `follow_symlinks: false` so consumers keep the entry meaning with one argument. It is a breaking change with the footer; Laputa and usr migrate at their next pin (item 9i lists the sites).
- **Module contract rulings (2026-12-06, lane 91).** A contract entry and an export agree on a retained schema by content where both name one; where only the contract names one, the ground rule alone applies (a parameter admits everything the contract's does, a return is no wider). XSH-286 (an optional entry does not fit a required one) and XSH-299 (a loaded module's value entry that holds a stream is refused at `.require`; no stream hand-off between evaluators) are breaking fixes and carry the footer. XSH-302 is intended behavior and the SPEC now says so: an expected type reaches only a constructor in the position that has it.
- **Cache hits keep full verification (2026-12-05); reversed 2026-12-14 by [XSH-483](rfc/XSH-483-proof-carrying-prepared-images.md).** The evaluator's unchecked accesses (`payload_unchecked`, `verified_string`, `verified_span`, block and instruction ids) rely on the verifier, so a trusted sealed image would turn an encoder bug, a build-identity collision or a shared home directory into undefined behavior. The 2026-12-05 order was cheaper verification, parse-free hits, check-free module hits and unit images, with a revisit only if verification still dominated and then only as a split. It still dominates (60-80% of warm-hit CPU above an empty script), so entry hits take the split: a linear structural verifier that covers every unchecked access runs on every hit, and the semantic proof the first hit derives from the decoded bytes is persisted beside the image and trusted under the owner-only cache directory. Module and unit images keep full verification until XSH-483's later stages.
- **The bounded hashing interface landed (2026-12-05, `487ddec75`).** XSH-241's measurement showed scratch equal to the input, peak RSS growing with file size and 1.65 to 2.12 times the native instructions, so `hash.digest_stream` and `FsRoot.read_chunks` were added; no consumer-specific fingerprint call.
- **`sort -c`/`-m` bulk routes landed in a helper process (2026-12-05).** The in-process form cost +7.0% on every sort; the helper costs +0.33% and its second option parser hands anything unusual back.
- **USR-172: implement the launcher stamp.** Keep the full digest check when the runtime is staged; on launch compare one stat line with a stamp.

Landed and awaiting gate or push: lane 28 (XSH-234, profiling keeps the ordinary routes; `abs-record-return-b` reads +0.84% in the verification build from a lost inline of `lowered_record_field_value`), lane 45 (cache policy at each harness launch), lane 44 (XSH-231), lane 47 (closure and plugin rows: static off 1,212M, miss 1,352M, hit 460M; dynamic off 7,774M, miss 7,928M, hit 6,944M), lane 48 (worker DAG and pinned-launch sentinel: primed hit 44.9% under cache off, four jobs on an empty cache 16% over from concurrent misses, the usr launcher about 2,800 times direct execution on BusyBox, USR-172), lane 51 (`sort -c`/`-m` bulk routes: 84% to 99% fewer instructions on 4,096-line inputs), lane 50 (bounded hashing). macOS arm64 qualified the prepared cache (hit 299M, off 624M, cold 716M instructions).

**Operational supplement (2026-12-05).** The question: does the shipping runtime make short commands, incremental operations and filesystem-heavy automation faster while doing the same work and failing the same way? Generated fixtures only; no fleet checkout, network, daemon or production home. Land in this order:

1. **Evidence repairs.** Every measured XSH launch in `dev/performance/` applies its row's cache policy at the launch call, with a regression test for an unset and an arbitrary absolute `XSH_PREPARED_CACHE` (lane 45). A receipt of the actual cache result (XSH-238); rows whose receipt disagrees with their label are rejected. usr's timed sync validators check complete work against an independent fixture oracle: exact link paths and destinations, launcher bytes, ownership receipts, the full plan inventory, with counterexample tests (usr lane `bench-oracles`). Keep raw per-sample wall, CPU and memory with pair IDs, effective cache state, executable digests, revisions, profile, target and host readiness; interleave and balance baseline/candidate order. State RSS scope; never sum independent peaks.
2. **Focused qualification.** (a) Short-command closure: one entry and 40 modules (8 leaves, 16 intermediates importing two leaves, 16 commands importing two intermediates), emitting one exact JSON record; rows for source preparation, empty miss, proven hit and edited dependency (an edit that changes output; comment-only as an extra control). Dynamic variant: 64 `module.load` plugins sharing a static closure, every record validated. (b) Transition journey added to `tests/runtime/prepared_cache.rs` where missing: same-length edit with restored timestamp; nearer import candidate added, removed or unreadable; plugin edit and an uncalled-function build error caught at load time while the entry image stays warm; concurrent same-key misses with one interrupted writer; unwritable cache. (c) A 16-task DAG (L0–L7, P0–P3, Q0–Q1, F, independent I), each executed task a fresh XSH worker sharing the generated closure, jobs 1 and 4, rows: cache off; initially empty shared cache; primed hit; all outputs current (0 workers); L0, P0, Q0, F missing (4 workers); edited import. Oracle: outputs, receipts, worker count, dependency order, observed concurrency; an untimed barrier control proves overlap and concurrent misses; an untimed failed-leaf control. (d) Occupied-cache miss (XSH-239). (e) A warm pinned-launcher sentinel that checks length and SHA-256 before `exec`, beside direct execution. Native macOS arm64 and Linux musl separately; record a missing platform as unqualified.
3. **Structural acceptance.** XSH-225's mixed inventory and XSH-240's operational contexts judge the binding, call and pipeline slices already under way.
4. **Fingerprinting and confined hashing (XSH-241).** Measure first; change the API only if the cost is material after preparation reuse.
5. **Final shipping window** (item 7 above): baseline, predecessor and current product with application sources fixed; per row the absolute wall and CPU distribution, paired change and uncertainty, memory scope, actual preparation state, oracle result, identities and disposition (improved, regressed, inconclusive, unsupported). Report miss and edit cost and disk occupancy beside hit gains; a portfolio average may not hide a short-command regression. Durability rows state their crash ordering first and compare equal guarantees.

Parked lanes (branches only; each worktree retired):

- `perf/neon-s4a-lazy-module` (`6d6975aa5`): lazy per-function module preparation, catalog -18.6%, world plan -12.5%, rejected as designed under D5. Reuse only for an exact load-time check that reports identical failures.
- `perf/lane31-shared-module-units` (`231a397c1`): reuses lowered imported function units across `module.load` programs, catalog -1.5% instructions, but peak RSS +3.8% catalog and +4.8% world plan and most tests unrun on the final code. Retry after halving the cached unit (sparse per-expression arrays) and evicting never-reused import sets; measure against a same-parent build with transparent huge pages off.
- `perf/lane35-reachable-imports` (`264681bf8`): per-loaded-module import reachability facts, catalog -1.06%, world plan -0.72%, change gate passed on its base. Retry after an independent review of its cache identity (source id, statement range, pinned source buffer), integrated and re-measured.
- `perf/lane21-profiler`: call-site cache under 1%; retry only with XSH-234.
- Rejected: a hand-copied list of registry record names (1.04% on tiny `wc`); retry only if `xsh-registry` exports its name list. A gitignore cache needs the `laputa-ignore` fork (about -1% world plan).

**Post-stabilization closeout (2026-12-04).** The dynamic import cache revalidates import resolution (`c05754ced`, XSH-213); par-map workers hand dynamic module ownership back to the parent (`78c4e12ea`, XSH-211); assertions on dynamic procedure results build (`997020dec`, XSH-208); nullable compound list writes verify against the declared contract (`fd53e6cab`, XSH-209); XSH-207's procedure guard and forwarded-call cases are covered with no implementation gap (`5e31119e3`). XSH-198 has a recorded design and needs a macOS host. The measured stabilized distribution is XSH `ae9c0c31f4c6bb02a31f8cc1cf58c8aaac578176`; its exact products and post-stabilization baseline are recorded in [Testing](TESTING.md#post-stabilization-shipping-baseline-2026-12-04). The performance campaign remains paused; resume at the [next performance checkpoint](#next-performance-checkpoint) with repeated module preparation on top of the repaired cache identity.

- Master incorporates the six-trace Lean/Rust differential and capture-route proofs, initializer observation, profile comparability and benchmark acceptance. Both affected Lean modules passed fresh kernel replay. Inventory passed with 11 of 77 universal obligations closed. Three real warm M1 pairs checked both fetch phases with complete reports and zero workload failures. These runs qualify fidelity only.
- The signal/net-job failures recorded at `728bc60b0` do not reproduce in focused verification-profile integration controls on the integrated tree. The schema-procedure native control passes.
- The closeout repair commits fix the schema ownership expectation, borrowed contract-path allocation, empty-block-pipe parser/grammar drift and structural callable schema identity across module boundaries. The generated grammar reference is synchronized in `2c5a23e28`.
- Frozen Asterinas qualification used XSH `07ff456b9`, kernel `a3fa9d45`, two vCPUs and 4 GiB. Of 10,653 selected IDs, completed batches 1–7, 9–14 and 20–21 reconcile to 7,319 passed, 233 skipped and 29 failed. Batches 8 and 15–19 (3,072 IDs) lack final reconciled results. Batch 17 stopped during bounded cancellation of `test_uu_rm_rm_recursive_very_deep_hierarchy`. Preserve partial disk events and original failures. Resume incomplete batches on fresh disks using the original selection from the December pause at `1e39a054f`. Current-pin qualification is separate.
- Broader proof expansion stays paused.

- `parked/winddown/20261202/{schema-review,xsh-207-owner-prototype,xsh-207-retained-schema}` preserve an earlier review revision and two superseded experiments. Compare with the accepted pure implementation only if a retained-schema case regresses. Branches `parked/archive-boundary-proof` and `parked/stuf148-parity` hold separate archive/codec and STUF-148 edits for those workstreams. The uncommitted December 3–4 experiments are each committed on their own branch (`perf/*-dec03`, `perf/*-dec04`, `fix/*-dec04`, `experiment/zstd-window-hint-dec04`, `perf/plan3-*`); compare one with master only when its item is next.
- Earlier branches `roadmap/control-memory` and `roadmap/xsh-198` retain a failed Lean module split and a rejected Darwin fork experiment. Revisit only for a justified split or an async-signal-safe launch design. `lane/{b2,g2c-verify,s9-origins,typed-tail,g1-lower,mg2}` and `parked/winddown/20261128/*` retain earlier performance hypotheses; require the current baseline or relevant verifier proof before reuse.
- Earlier scope-specific qualification and review work remains on `camp/*`, `campaign/full-inference-*`, `mac/*`, `macos2/uu`, `parked/winddown/20261113/*`, `parked/winddown/source-*`, `feat/fsroot-exec`, `fix/gate-correctness-once`, `integrate`, `integrate-xsh-147`, the other `lane/*`, `perf/*`, `proof/connected-machine-safety`, `qualify/connected-machine`, `refactor/drop-linux-interfaces` and `review/*`. Compare their scoped changes with master when the owning campaign reaches that item.

## Charter

- Decide and keep going. Record a decision here only when a later slice
  depends on it. Park an item that needs authority outside the grant.
- Observation must not change results or execution routes. A profile of a
  parallel stage runs that stage in parallel.
- Extend what exists: `dev/performance/`, `xsht runtime-stats`,
  `xsht frontend-stats`, `xsht trace` and the native-test coverage collector.
  No second benchmark or trace framework.
- Use XSH tooling for all attribution. Remove automatic external-profiler selection from adapters, including `core_bench.py` on hosts with `/usr/bin/perf`. Independent runners may time ordinary processes and verify their results.
- Calibrate every instrument (coverage, profiler, oracle) on fixtures with
  known answers before trusting what it reports on the corpus.
- Parity before optimization. Each optimization lands with five things: what
  costs too much, why the change removes that cost, which behavior must be
  preserved, what verifies it, and interleaved before/after measurements.
  Keep it only if the win survives integration.
- Report end-to-end timings alongside internal attribution, retained memory and cleanup costs. Use the scoreboard targets below.
- Isolate independent experiments in disjoint worktrees under `.work/wt/`. Serialize measurement windows across lanes.
- Conventional Commits, scope `perf`, `profile`, `coverage` or `formal`, with
  the slice ID in the body. Code comments never cite this doc.
- Push each accepted slice to `origin/master` once its gate passes on the
  integrated tree (owner, 2026-11-23). Lane branches are never pushed.
- Fix egregious problems met on the way in their own commit: wrong results,
  route-dependent behavior, or measurement that misreports by more than 10%.
  File anything else in `TODO.md`.

## Crabc-linked XSH on Asterinas

**Promotion (2026-12-19):** the owner switched the Linux release C library
to Crabc, and stock musl stays the fallback (`XSH_LIBC=musl`). [Matched run 50409147603](https://github.com/joshuarli/crabc/actions/runs/50409147603)
tested XSH `2941d0c8`, Crabc `727c97e7d` and Forge `4aafc513` with the
shipping allocator and no LLVM fallback on native x86-64 and AArch64. Under
the owner's skip rulings ([crabc #58](https://github.com/joshuarli/crabc/pull/58)),
both providers had identical outcomes across 17,780 test IDs and no failures
([evidence](https://github.com/joshuarli/crabc/blob/main/docs/evidence/xsh-promotion-2941d0c8.md)).
The release links a Crabc revision with the CRAB-42 fix. RELENG.md lists
each way the shipped build differs from the qualified one and whether the
run covers it ([C library](RELENG.md#c-library)).

Open follow-ups:

- Finish the joint guest gate. Run 50409147603 could not provision the x86-64
  reflink guest, and the ARM reflink case passed only outside a guest.

Follow the [joint guest sequence](https://github.com/joshuarli/crabc/blob/main/docs/roadmap.md#joint-guest-qualification)
without changing the normal XSH build or allocator. XSH owns the
release-shaped consumer recipe, pinned Forge backend, and startup and
SQLite witnesses. Reuse the existing static Crabc link path and record a
clean, fallback-free XSH artifact digest. Asterinas uses those exact bytes
as PID 1 on the control and opt-in Forge-runtime kernels. Keep a
musl-linked build from the same XSH source and settings for the fixed-kernel
runtime comparison, and keep the LLVM distribution control. Add XSH corpus
rows only after the narrow gate passes; route failures to the owning
component. This neither blocks other XSH work nor promotes a new runtime
or default.

The [P0 runtime slice](https://github.com/joshuarli/crabc/blob/main/docs/roadmap.md#consumer-owned-static-runtime-p0) reuses this recipe and existing tests for clock/timer, process, descriptor and file workloads; add only named consumer rows. Compare the same XSH revision and backend, isolate the runtime change, and keep the broad speed/size queue and allocator decision separate. No default or tool pin changes.

The owned-runtime target is Rustix's typed Linux API routed through the
[Crabc libc provider](https://github.com/joshuarli/crabc/blob/main/docs/roadmap.md#consumer-owned-static-runtime-p0) wherever practical, not through raw Linux by
default. Trial the existing libc backend in the opt-in static build only. XSH
pins `laputa-rustix` 1.1.6 and also locks upstream `rustix` 1.1.6; prove the
effective backend and auxv feature for each linked package from the target
build, plus the link providers. Scope any cfg to target artifacts and keep
shipping and non-Linux builds unchanged.

Run the same clock/deadline and descriptor handoff/close/reuse witnesses on
raw + musl, libc + musl, then libc + Crabc on fixed Linux; replay exact
candidate bytes on Asterinas. Record any remaining raw syscall, vDSO or generic
`libc::syscall` paths that bypass retained Crabc wrappers. Keep allocator
and locale changes out of the comparison. Add no second harness.

The [exact static Crabc build `cea5da89…`](https://github.com/laputa-systems/asterinas/blob/c798aeed70a56b3a32ad049fcc2b383c0f0cbf9a/docs/forge-pvh-xsh-consumer.md#exact-crabc-linked-xsh)
passed startup and SQLite as PID 1 on LLVM, recovered mixed Forge and
native Forge core/alloc Asterinas kernels in QEMU TCG, including all
missing-init controls. This qualifies the explicit alternate pair, not
the lost historical candidate or the separate native qualification.
The [process and temporary-filesystem witness](https://github.com/laputa-systems/asterinas/blob/33e4b115ed8d559781b3253581250d080bca27aa/docs/forge-pvh-xsh-step4.md#matching-musl-control) also passed with
both exact runtimes on all three kernels, including wrong-status controls.
Continue with real disk-backed readback; no build or runtime defaults change.

## Sequence

The performance execution order below takes priority over the older slice dependencies in this table. Bring IFC and Lean items forward only for a performance change, an affected proof boundary or a concrete correctness problem. The language definition's move into Lean is not in this table; `formal/SPEC-PLAN.md` orders it.

| ID | Campaign and item | Owned files | Prerequisites | Acceptance command and condition |
|---|---|---|---|---|
| B1 | Performance: complete portfolio baselines and Laputa benchmarks | `dev/performance/`, Laputa `bench/` | M1 met; quiet host | `perf-gate-ready` then the [performance baseline commands](TESTING.md#performance-baseline), and `perf-gate-ready -1` immediately after each measurement; report each workload's median, spread and oracle, or inconclusive. Run Laputa registry rows under its testing instructions. |
| O2 | Performance: evaluate the Stats shape counterfactual | `dev/performance/stats_shape*` | O1; quiet host | `perf-gate-ready`, `xsh dev/performance/cli/stats_shape.xsh`, then `perf-gate-ready -1`; establish whether a field-name cliff exists or retain a general replacement within 5%. |
| F6 | Performance: complete memory views, cross-thread frees and high-water marks | `src/mem_track.rs`, profiler | F4 | `cargo dev gate src/mem_track.rs` and the affected profiler paths; cross-thread-free fixture reconciles and worker peaks are not labelled RSS. |
| O4 / XSH-191 | Performance: investigate remaining helper call and frame cost | `src/runtime/eval/`, `dev/performance/` | B1; attribution and quiet host | `cargo dev gate` on changed paths and interleaved abstraction measurements; preserve call, pruning and traceback behavior. |
| IFC-1 | Functional cores: extend structural membership correspondence | `src/runtime/eval/type_view.rs`, production adapters, `formal/Xsh/Core/Membership*.lean` | finite domain and retained contract assumptions in `formal/README.md` | `cargo dev gate src/runtime/eval/type_view.rs` and `xsh formal/scripts/check-inventory.xsh`; compare production acceptance and rejection with Lean. |
| IFC-2 | Functional cores: extend cleanup boundary only where it removes runner complexity | `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`, `formal/` | accepted pilot boundaries and deadline shielding | `cargo dev gate src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` and `xsh formal/scripts/check-inventory.xsh`; preserve cleanup ordering and failure precedence. |
| L2 | Performance / semantic soundness: bring forward `MODE-EQUIV`, `STREAM-CURSOR` or `CLEAN-ORDER` | `formal/` | dependent optimization slice | `xsh formal/scripts/check-inventory.xsh` and `leanchecker --fresh`; close the relevant obligation in `formal/coverage.json`. |
| MG1 | Performance: migrate excluded lint rules | corpus `.xsh`, `xsht-config.ini` | after M2; complete 2026-11-28 (`583023955`) | `xsht lint --only RULE` and `cargo dev test linux`; rule reports nothing and native suite passes. |

## Campaign: agent-first XSHT tooling

**Goal.** Move substantial tooling and behavioral tests out of Rust, not
just expose Rust behind new wrappers. Put repo policy, selection, planning,
analysis, presentation, and suitable test cases in XSH. Keep one trusted
parser/checker and executor, plus low-level isolation, deadlines,
cancellation, reaping, cleanup, and invariants that require Rust access.
Typed XSH values and operations in tooling modules are the public
contract. Execute that contract in tests. Human CLI output and explicit
machine output are derived views; neither debug text nor JSON field names
define the in-process API. No parallel runner, mirrored parser, duplicate
schema, generic plugin framework, or ordinary runtime dependency.

**Landed.** [#275](https://github.com/laputa-systems/xsh/pull/275) adds typed
test planning and deterministic exact-ID shards over the existing executor;
the native test drives the real runner, including missing IDs and skips.
[#276](https://github.com/laputa-systems/xsh/pull/276) and
[#283](https://github.com/laputa-systems/xsh/pull/283) move 15 black-box CLI
cases into native XSH with exact output/status and copied-product checks.
[#441](https://github.com/laputa-systems/xsh/pull/441) moved the example corpus into native XSH and removed its Rust driver after side-by-side verification.
Keep the independent FIFO rendezvous test in Rust until the descriptor API
can preserve its nonblocking write-only open and cleanup.
[#452](https://github.com/laputa-systems/xsh/pull/452) moved all 16
`xsht check --compare-with` black-box tests into XSH and removed their Rust
driver; the independent internal effect-facts test remains in Rust. The
[exact native gate](https://github.com/laputa-systems/xsh/actions/runs/49647125454)
passed all 16 cases and 17,288 total; lint, Rust and Lean checks also passed.
[#274](https://github.com/laputa-systems/xsh/pull/274) lands typed source
queries behind `xsht ast` and moves redundant alias and import ordering
policy into one checked XSH program, with CLI diagnostics and autofix parity.

**1. Test policy and reporting PR.** Migrate a complete workflow:
discovery/selection, run result consumption, slow and incomplete test
reports, and duration-balanced deterministic sharding. Reuse the existing
inventory, exact-ID execution and event ledger. Expose typed case IDs,
metadata, durations and pass/fail/skip/incomplete results; keep each
recorded run tied to its inventory and treat missing timings as unknown.
Existing CLI switches and machine formats can stay as compatibility
projections, not the contract or a second owner of policy. Compare old
and new end to end on native fixtures and a real corpus slice, including
failed and interrupted runs, stale or unknown selections, missing timings,
and reproducible ties. Each eligible ID must appear in exactly one shard;
explicit skips and incomplete runs remain visible. Keep the one execution
engine and remove legacy policy, report, CLI glue or scripts each migrated
workflow replaces. Don't duplicate a report already in XSH.
[#448](https://github.com/laputa-systems/xsh/pull/448) moved coverage text
rendering to one shared typed XSH renderer used by XSHT and the blended
report tool. Rust still collects observations and writes the unchanged
machine-readable coverage report.
Defer XSH-486 if it would only move the final predicates: current discovery
prunes files before parsing and uses the same selectors for runnable cases
and selected invalid modules. Filtering a completed inventory cannot replace
that boundary. Revisit with a single reusable selection model that feeds
discovery and execution without a second walk or duplicated matching rules.

**2. Syntax, lint and edit policy.** Defer the unused private declaration
port. The callable prototype passed graph fixtures, but would replace
about 17 Rust lines while copying the graph per bundle; name resolution
and signal shadowing would stay in Rust. Constants and types use separate
facts. No PR or new graph bridge; keep the existing rules.
XSH-488's [paired optimized x86-64 pilot](https://github.com/laputa-systems/xsh/actions/runs/49636859279)
preserved ordered lint results and spans on the fixed corpus and focused cases.
With the suffix-copy fix, nine paired runs still put median enabled lint time
at 21.13 s vs 17.33 s for Rust (22.1% paired overhead; median A/A change
below 1%). Peak RSS changed by 0.8% paired. Keep the Rust rules and
preserve `34194b3f` as a correctness reference, not a promotion candidate.

**Next XSH-488 experiment: no measurable overhead, 3% ceiling.** Attribute
the regression first. In separate untimed runs, measure work in re-lexing
statement spans, constructing and copying policy inputs, invoking the
prepared policy, and evaluating it. Count projected blocks, tokens, and
policy calls. The old bridge re-lexes whole candidate blocks, creates a
dynamic record for each token, and copies source text; the wall-time
result alone does not establish which cost dominates. Hold the input and
prepared call fixed and compare the full evaluator with a stub that reads
its input and emits no findings. Use no-finding fixtures for this pass so
formatting does not confound it. Count suffix-window visits for each rule
on a normal corpus slice and a larger candidate-heavy input. The Rust
rules also repeat these scans. If evaluation still matters after the
boundary work, index only the dominant scan in XSH; otherwise skip the
index. Keep this instrumentation out of the acceptance timings.

The [native x86-64 attribution run](https://github.com/laputa-systems/xsh/actions/runs/49812439871)
at `395678c6` held the projected input shape fixed between the policy
and a prepared no-findings stub. On synthetic blocks with 24 and 96
split candidates, median full evaluation grew from 28.2 ms to 384.1 ms;
the stub took 0.33 ms and 1.01 ms, and full input projection took
0.65 ms and 1.34 ms. Three samples per mode and size isolate the
candidate-heavy case, not the corpus regression or the 3% gate. Try
indexing the split suffix in XSH first: one reverse pass per block,
query strictly later uses, then emit in the original forward order.
Keep prefix recognition and the bridge fixed for that comparison.

The [paired suffix-index run](https://github.com/laputa-systems/xsh/actions/runs/49824978039)
at `325fd215` matched ordered output and exit status on the focused
fixture and the repository corpus, excluding only the runtime summary.
Across nine optimized x86-64 pairs, median wall time was 17.62 s indexed,
18.28 s with the original XSH scan, and 18.21 s for the repeat control.
The 96-candidate fixture dropped from 0.51 s to 0.03 s end to end.
This compares two XSH implementations with the same bridge, not XSH
against Rust.

The [direct Rust comparison](https://github.com/laputa-systems/xsh/actions/runs/49831819993)
compared the indexed policy with unchanged Rust at `b8667321`, on one
optimized x86-64 musl runner and its shared baseline corpus. Ordered
diagnostics and exit status matched. The median of nine paired changes
was **+17.00% wall time** and **+0.53% peak RSS**. Five runs with the rule
deselected showed no consistent slowdown. The enabled result exceeds the
3% ceiling: retain the Rust rules. Measure projection, invocation and
evaluation on the actual corpus before changing the bridge; the
synthetic attribution cannot establish which cost explains this gap.

The [instrumented corpus attribution](https://github.com/laputa-systems/xsh/actions/runs/49844509792)
at `edb046ca` found 4,365 projected blocks and 30,410 statement re-lexes
in each projected mode. In three rotated rounds, median wall time was
20.68 s with no bridge, 21.60 s with identical projection and a prepared
no-op, and 25.69 s with the full indexed policy. Median aggregate
projection was about 0.58 s in full mode; invocation plus evaluation was
7.25 s full versus 0.64 s with the no-op. The full instrumented reports
matched the uninstrumented path. These are diagnostic timings, not the
promotion benchmark. First test whether a cheap necessary-condition
filter can skip enough impossible blocks or rule families without
recognizing either rule in Rust. If not, keep the rules in Rust rather
than redesigning the bridge for this port.

The [final literal-absence qualification](https://github.com/laputa-systems/xsh/actions/runs/49857604082)
at `c13f40fa` reduced eligible blocks from 4,350 to 3,530 (3,367
split-family and 625 prefix-family candidates, with overlap). Ordered
diagnostics and exit status still matched unchanged Rust on the focused
fixtures and corpus. Across nine optimized paired runs, enabled wall
time was **+6.05%** and peak RSS **+0.46%**. This misses the 3% ceiling,
so **park XSH-488 and keep both Rust recognizers**. No production code or
defaults changed. Resume only with a measured route to eliminating the
remaining cost without a duplicate recognizer or broad bridge redesign.

The [original-token parity witness](https://github.com/laputa-systems/xsh/actions/runs/49812484226)
passed focused shapes but found one corpus span whose standalone re-lex
produced six tokens while the retained table produced none. Do not switch
to the retained table on this evidence; it still needs a category-exact
witness. Reconsider the bridge only if the algorithmic fix leaves a
measurable end-to-end gap.

If still necessary, try one narrow checked-source view: reuse the existing tokens and checked
facts if their lifetimes permit it, pass compact tags, source spans and
interned names, and invoke XSH once per candidate source rather than once
per block. Preserve block identity, statement order and exact byte spans.
Any cheap host-side filter may only prove that a source cannot match; keep
both recognizers in XSH. No second lexer, eager generic AST export, or
Rust implementation of the same policy hidden in a prefilter.

Compare unchanged Rust with the candidate under the same optimized Linux
build, corpus and runner. Use alternating paired trials and an A/A control,
report median paired wall time and peak RSS, and match exact ordered
diagnostics, spans and suppression in enabled/disabled runs. Keep Unicode
and escape fixtures. Require at most 3% enabled wall-time regression,
no measurable cost when disabled, no material RSS increase, and actual
deletion of both Rust recognizers. Treat results near the ceiling as
inconclusive until repeated. At the historical 17.33 s baseline, 3% is
about 0.52 s; the experiment must recover about 3.3 s of the prior loss.
Return typed parse diagnostics, preserve the source's span convention, and
bind node references to that source snapshot. Don't force a whole-tree
dump, make Rust arena IDs public, or mirror the internal tree.
Reuse the existing invocation,
configuration and diagnostic semantics. Prove rule IDs, severity, spans,
ordering, suppression, and applicable fixes on positive/negative fixtures
and the existing corpus; remove the corresponding Rust rules. Phase
checker-dependent rules and explain/fix policy in as the smallest
typed semantic facts become necessary. Keep edit application centralized:
reject stale spans and overlapping edits and recheck the resulting source.
No mutable AST; reparsing or rechecking alone does not prove semantic
equivalence.

[#504](https://github.com/laputa-systems/xsh/pull/504) moved the nine
portable test-selection CLI cases into XSH and removed 267 lines of Rust
tests. The [additive gate](https://github.com/laputa-systems/xsh/actions/runs/49803192378)
proved all nine originals and replacements at the same revision. The
[final Linux gate](https://github.com/laputa-systems/xsh/actions/runs/49812465797)
passed all nine native cases and 17,323 total. Host and failure-injection
tests stay in Rust. This does not change discovery or selection policy.

**3. Native XSH test conversion PRs.** Audit Rust tests by what they prove,
not by file count. Start with whole suites whose contract is visible from
XSH: applet behavior, language/runtime results and errors, CLI behavior
where the native harness can express the same invocation, and lint
diagnostics once their typed tooling exists. Move the full family in one
PR, including negative and boundary cases, then delete the redundant
Rust tests. Keep a small old-to-new coverage map in the PR: run both on the
same revision before deletion, compare observable results, fixture
behavior and discovery, and verify the existing native Linux gate really
selects the new tests. Keep Rust tests that need internals, fault
injection, ownership/concurrency checks, privileged or platform-specific
conditions, process lifecycle controls, or direct measurement. If a
repeated limitation blocks several otherwise portable suites, extend the
native harness once, only for the demonstrated need. Don't count lost
assertions, skips or less precise checks as migration.

**Integration.** Start all three lanes now, with separate files and one
coordinator for shared tooling entry points. Keep reviewable commits
inside substantial PRs rather than a stream of tiny PRs; each landing
must cover a complete workflow, rule family or test suite and make a legacy
path unnecessary. Reuse the existing Linux gates and differential tests.
Compare representative startup, memory and corpus time before switching
an entry point to its new implementation. Until independent parity and
integration evidence pass, leave default behavior and the allocator work
alone. No new release gate. Expand next into the biggest remaining Rust
policy or black-box test family, based on what the first integration shows.

## Campaign: Git from XSH

**Goal (owner, 2026-12-23).** One typed Git library for XSH programs, run on the
git executable, in place of the wrappers that Stuff and usr each keep.

**G0, approved.** `stdlib/git.xsh`, shipped in the binary and imported with
`use stdlib.git`. It uses plumbing commands and stable machine formats only and
holds only operations with a caller that moved to it. Done when an XSH release
contains it, Stuff and usr have moved their pins, and their wrappers are deleted.
usr's reads of untrusted repositories (`host_git.xsh`) wait for XSH-619.

**G1, an experiment.** Read-only objects and refs in XSH itself. It starts only
after G0's consumers have moved. It continues only if it removes a measured cost
or a subprocess a program must avoid, and it needs a differential test against
the fleet's own Git build.

**G2 to G6 are not approved work.** Index parsing, transport, commit creation,
porcelain commands, a `gh` replacement and a Git engine in Rust are all out of
scope until the owner says otherwise.

## Campaign: Python to XSH

### Goal and state

Repository tooling runs on XSH, not Python. A tool written in XSH tests the language every time it runs. Python tooling also adds an interpreter whose version varies by host: `4d007acfd` had to add `from __future__ import annotations` because the macOS host ships Python 3.9. Planned 2026-12-12. At planning time the tree held 221 Python files with about 54,000 lines (`git ls-files '*.py'`). After P0 it held 212 files with 53,051 lines; after P1, 197 files with 51,271 lines; after P2, 190 files with 50,426 lines; after P3, 183 files with 45,810 lines; after P4, 177 files with 45,577 lines; after P5, 166 files with 37,613 lines; after P6, 161 files with 32,213 lines.

Parked start: branch `port/dev-python-1` (`5df4cff16`) holds an unverified first attempt at slice P1, parked as one WIP commit. It adds `dev/route_differential.xsh`, `dev/tests/test-release.xsh`, `release.xsh` subcommands and edits to `release.yml`, `gates.xsh` and `TESTING.md`. Its native tests were never run, and it deletes no Python. Rebase it onto master and verify it, or discard it and redo P1.

### Bootstrap layering

- **Tooling inside the build** (gates, docs, release packaging, checks, performance harnesses) runs through `cargo dev`. That alias already builds XSH from source and runs `dev/main.xsh`, so it needs no new bootstrap. New entry points become `cargo dev` subcommands or XSH modules under `dev/`.
- **Host-side orchestration that runs before or outside the build** (the host half of `dev/ci_container.py`, setup steps in `.github/workflows/*.yml`) gets a thin POSIX `sh` bootstrap. Copy the pattern of `~/usr/bootstrap/xsh-run` and `xsh-runtime.lock`: a lock file pins a released XSH per target by URL, size, SHA-256 and source revision; the script verifies it, fetches it on a miss, and runs an XSH entry. Pin the release that `repomod release` cut. A broken tree then cannot break the tooling that reports on it, and CI does not compile XSH just to orchestrate.
- No Python may remain as glue: no `python3 -c`, and no Python called from XSH.

### Keep-or-port decisions

Port by default. Keep a file only when Python is the subject or the oracle, and record each kept file and its reason in this section when its slice runs:

- `bench/consolidation/python/*` and the Python side of `bench/codemode` are comparison baselines for "XSH versus Python". They stay, and only their drivers (`run.py`, `prepare.py`, `fixtures.py`, the harness) port. Confirm against `bench/codemode/README.md` before touching the harness, since it is an active experiment (Status: SX clean-room authoring).
- `core/tests/fixtures/http-tls/server.py` needs a TLS server. It is not ported yet; `TcpConnection.tls_accept` can serve it (XSH-407).
- `core/tests/fixtures/util-linux/*` and `core/tests/data/lslocks-*.py` hold SysV IPC objects, POSIX/OFD locks, non-dumpable processes and terminals for `lsipc`, `lslocks` and the contexts tests. Port each one whose syscall XSH exposes. For the rest, file the missing host boundary as a ticket instead of keeping a permanent exception.
- Kept by P4 until XSH has the host boundary that its ticket names. Each file goes when its ticket is fixed. Decided 2026-12-14: none of these boundaries is added only to port a test fixture, because the core stays small ([Design](DESIGN.md)). Each port waits until a product or core command needs the boundary:
  - `core/tests/fixtures/http-tls/server.py`: not ported yet; `TcpConnection.tls_accept` can serve it (XSH-407). Only the server is left; `core/tests/support/http_tls.xsh` probes it with `net.request`.
  - `core/tests/fixtures/util-linux/locks/keeper.py`: POSIX and OFD record locks, leases, and a blocking wait whose kernel record is observed before it is granted (XSH-402).
  - `core/tests/data/lslocks-nondumpable.py`: wraps the lock keeper and clears the dumpable flag (XSH-402, XSH-403).
  - `core/tests/fixtures/util-linux/ipc/keeper.py`, `core/tests/fixtures/util-linux/waiters/keeper.py` and `core/tests/fixtures/util-linux/contexts/identity_ipc.py`: create and use System V and POSIX IPC objects (XSH-404).
  - `core/tests/fixtures/util-linux/races/owner_disappearance.py`: stops `lslocks` with ptrace after it reads the holder's `/proc/locks` row. This one is a permanent exception: a ptrace binding has no consumer outside this test, so XSH-405 is closed.
  - `core/tests/support/syslog_sender.py`: now only the `rights` scenario, which sends `SCM_RIGHTS` descriptors (XSH-406). `core/tests/support/syslog_sender.xsh` sends the other scenarios.
- Kept by P7d, because Python is the subject or the oracle: `dev/performance/core_reference.py` (the standard-library Python rows that `core_bench` compares XSH against), `dev/performance/fingerprint_oracle.py` (the independent `python3 -I` fingerprint oracle, run as a measured row) and `dev/performance/oracle_mutants/service_oracle.py` (a verbatim excerpt of Laputa's Python service oracle that `matrix.py` compares with its source).

- `support/kmod/*` and `tests/kmod/*` run inside `Dockerfile.test`'s build stage before XSH exists. Port them last, using a prebuilt pinned XSH in the image, or keep them with that reason.

### Shrink before porting

Port only what still earns its keep. Every slice starts by deleting, and P0 runs before any port:

- **P0, dead-code pass.** Build the reachability set:
  - Roots are the entry points named in `dev/*.xsh` (gate cases and stages), `.github/workflows/*.yml`, `Dockerfile.test`, `scripts/`, `*.sh`, `xsht-config.ini` and Rust tests.
  - Close the set over Python imports.
  - `unittest discover` patterns count as roots only for the module their tests cover.

  A file outside the set is deleted along with its tests, unless an open item in this roadmap or `TODO.md` names it as its reproduction command.

  A tool that only docs reference (a README or `TESTING.md` command) is deleted when the result it produced is already recorded and no open item needs to rerun it. Otherwise it stays in its slice.

  A rough scan on 2026-12-12 found these candidates, to verify one by one:
  - **No reference outside Python:** `bench/codemode/probes/*_proof.py`, `bench/stdlib-port/{hash-verify-file,tooling}.py`, `dev/reference/locale_metadata.py`, `scripts/ir-layout.py`, `support/kmod/generate-oid-table.py`, `tools/test-execution-report.py`, and `bench/consolidation/python/{directory,spawn,startup}.py`. The last three may be loaded by a directory glob.
  - **Referenced only from docs:** the compression backend, gzip-level and report drivers in `dev/performance/compression/` (P7d ported two to XSH and retired the gzip-level driver), `experiments/millipede-arith/profile.py`, `formal/scripts/check-fresh.py` (XSH-149 names it), and `tools/copied-product-smoke.py`.

  Repeat the scan for `dev/performance/**` harness by harness against the open roadmap items. Many served closed measurements whose numbers are already in this roadmap or `TESTING.md`.

  **P0 result (2026-12-12).** The import and reference graph was built from the roots above. String references inside Python count as edges, so a driver that names another file by path keeps it. Deleted, each unreachable with no open item: `bench/codemode/probes/{reset,resume,separation,usage}_proof.py`, `bench/stdlib-port/{hash-verify-file,tooling}.py` with `tooling-runner.xsh`, which only `tooling.py` ran, `core/tests/fixtures/timeout/fork_signal.py`, `scripts/ir-layout.py`, `tools/test-execution-report.py`, and `experiments/millipede-arith/profile.py`, whose timings the experiment's README records. Kept, each for its slice:
  - `dev/reference/locale_metadata.py` and `support/kmod/generate-oid-table.py` generate committed data (`src/modules/locale/data.json`, `support/kmod/oid-table.inc`). They are the only way to reproduce it, so P9 ports them.
  - `bench/consolidation/python/*` are the Python baselines. They stay Python on purpose: they are the Python arm of a cross-language benchmark, so Python is the subject of the measurement. The harness that loads them by directory is XSH (P8 result).
  - `formal/scripts/check-fresh.py` (named by XSH-149) copies `check-sandbox.py` into its workspace; `formal/tests/test_check_fresh.py` covers both (P6).
  - `tools/copied-product-smoke.py` with its test is the copied-product check that `TESTING.md` documents (P9).
  - `showcase/tests/jq-score.py` is the jq conformance scoreboard (P9).
  - The `bench/codemode` task fixtures are loaded by `harness_xsh/tasks.xsh` and judged through `fixture_host.py` from each task directory; see "P8 codemode result".
  - In `dev/performance`, the reachable harnesses are run by gate cases, and the docs-only ones (the compression backend, gzip-level and report drivers, `profile_bench.py`, `qualified_bench.py`, `fingerprint*.py`, `fresh_source.py`) are imported by reachable harnesses or hold the restore steps for archived evidence. Each P7 sub-slice decides them harness by harness.
  - Test files that no gate runs (`dev/performance/test_{fingerprint,profile_bench,rank}.py`, the compression tests, `dev/tests/test-performance-corpus-check-views.xsh`, `core/tests/origins/test_check_origins.py`) follow their subjects into P2 and P7.
  **P1 result (2026-12-12).** All 15 files are gone. The release runner tests and archive step are `cargo dev release test-runner linux|darwin` and `cargo dev release archive` (`dev/release.xsh`); the route differential is `dev/route_differential.xsh`; the workflow checker is `dev/check_workflows.xsh` and decodes with the YAML codec instead of its own parser; the gate source observer is `dev/gate_source.xsh` (52 differential steps against the Python agreed on status and refusals); the Cargo test runner releases its inherited lock with `flock -u`. `dev/ci_container.xsh` runs on the runner through `dev/bootstrap/xsh-run` (from usr's bootstrap) with `dev/bootstrap/xsh-runtime.lock` pinning release `087ac355`, and mounts that runtime into the container, so neither half needs Python. It carries the Forge build from PR 103: the container copies the mounted Forge install to a root-owned directory and builds every Cargo step with it. The CPython mount stays until P10, since the container's suites still run Python tests. The `dev/performance` adapters that imported `gate_source.py` now run the XSH observer (`laputa_plan.py` takes `--observer`). Gaps: XSH-395 to XSH-398. Not verified here: the release workflow (its Darwin leg runs only in a real `release.yml` dispatch) and the CI container change before PR CI.
  **P4 result (2026-12-12).** Six of the 16 files are gone and two more shrank. The private util-linux outer runner is `core/tests/fixtures/util-linux/contexts/identity_keeper.xsh`: it holds the outside `flock`, exports its identity, runs the command in its own process group and returns its status, with TERM, INT and HUP mapped to 128 + N after it stops the group and removes the lock file. `dev/util-linux/check.py` starts it with the first of `/products/xsh`, `/baseline/xsh` and `/candidate/xsh`, since its differential containers mount the products under those names. Its Python unit test went with it; `test-util-linux-support.xsh` now runs the runner for its exports, statuses, signal handling and cleanup. `identity_lock.xsh` and `terminal_bytes.xsh` replace their Python fixtures, `start_identity_keeper` runs `setpriv` itself instead of `as_owner.py`, and `ul.start_keeper` runs `.xsh` keepers with the test's `xsh`. The `lsipc` merged-column JSON folding is a small parser in `test-lsipc.xsh` with its own test, because `json.decode` rejects repeated keys. The `lsmem` zero-width terminal check runs reference and candidate through `contexts.terminal_stdout_observe`. `syslog_sender.xsh` sends the numbered, flood and stdin datagrams, also as other UIDs under `setpriv`. Kept, with their reasons and tickets, in "Keep-or-port decisions": ten files. Gaps: XSH-402 to XSH-407. The affected suites passed in the pinned image, the util-linux ones inside the private namespaces with the XSH outer runner, with the same counts as before plus the three new tests. Not verified here: the `dev/util-linux/check.py` lanes themselves, which need their leases and qualified products, and the differential containers that select `/baseline/xsh`.
  **P4 follow-up (2026-12-14).** `core/tests/data/lslocks-comm-keeper.xsh` and `lslocks-mount-keeper.xsh` replace their Python keepers. XSH has no `prctl`, so the comm keeper executes a link to the xsh binary named with the requested bytes (the kernel takes `comm` from the executed file name) and the mount keeper clears the dumpable flag by switching its effective UID away and back; XSH-403 now covers only the clean fix and `lslocks-nondumpable.py`. Python and XSH keepers ran on the same inputs in the pinned image and gave the same `comm`, the same `lslocks` output and the same unmount after TERM; `net.listen` and `net.udp_bind` (#238) left the TLS server and the `rights` sender blocked, since neither adds a TLS handshake or ancillary data. `test-lslocks.xsh` passed 69 of 70 in the pinned image's private namespaces; the failing test, `test_lslocks_descriptor_device_collision`, stops before it starts any keeper, on a `tmpfs` inode that did not match `/dev/null`'s.
  **P5 result (2026-12-12).** `dev/util-linux/check.py` is now `dev/util-linux/check.xsh` (`inventory --check`, `harness --self-test`, `qualify-runtime`, `source --check`, `parity`), a thin entry with the TERM and INT hooks over `dev/util_linux.xsh`; the lease and cleanup-fence protocol is `dev/leases.xsh`, which takes the same lock files and markers as the Python copy. Deleted without a port, since their results are recorded (`resources --check` passed on `ad9bb05a4`, `close --check` on 2026-11-18 at `a105f3d73`) and no open item reruns them: the `baseline`, `prepare-baseline`, `resources` and `close` modes with `release.py`, `resources.py`, `batches.py` (its batch runners had no command), `controls.py` (its release-target control tested the deleted `release.py`), the close and resource parts of `acceptance.py` and their tests. The selection, parsing, budget, container cleanup, product qualification and lease behaviors pinned by `test_runner.py`, `test_acceptance.py` and `test_leases.py` are native tests in `dev/tests/test-util-linux-check.xsh` (57 tests), which the three XSH files select in `dev/gates.xsh`. Kept: `dev/util-linux/leases.py` and `test_leases.py`, because `dev/performance/{focused,owned_case,laputa_plan}.py` import the lease module in process from a checkout's `dev/util-linux/` path; they go when P7 ports those callers. Python and XSH ran side by side on a clone of the tree with each pair compared on exit status, stdout and stderr, after normalizing durations, container names and the `dev/util-linux/check.py` and `dev/util-linux/check.xsh` names: `qualify-runtime` (the receipt byte for byte, file modes, and 12 mutations), `inventory --check` (7 cases, on a derived local image), `source --check` (3), `parity` (single cases; the `lslocks`, `lsipc` and `namei` groups with 70, 50 and 25 behaviors passing; the `lsmem` and `mountpoint` groups; positive boundaries; selector errors), 16 usage errors, lease busy (exit 75) in both directions and against `flock(1)`, the cleanup fences, and TERM during a container (exit 143, `cancelled by signal 15`, no container left). Differences: the deleted modes are no longer accepted; `-h` is refused as an unknown argument instead of printing `argparse` help; a container timeout reads `container NAME timed out after N seconds` instead of Python's `TimeoutExpired` text; and a symlinked lease file or lease directory reports XSH's own error text, with the same exit status. Gaps: XSH-420 to XSH-423. Not verified: the pinned image in `bench/consolidation/versions.lock.json`, which was not on the porting host (the comparison used the local `ac0dd7fc` test image, whose util-linux is 2.42.3-r1, and a positive inventory run used an image derived from it with the package version, commit and banners rewritten); the `mountpoint` group, which fails in both implementations on that host, so `parity --all` was not run to the end; and `cargo dev gate` on the changed paths. The private-namespace prelude runs P4's `identity_keeper.xsh` with the first XSH it finds among `/products`, `/baseline` and `/candidate`.
  **P7d result (2026-12-12).** The compression family is XSH: `compression/shootout.xsh` (an entry with the INT, TERM, HUP and QUIT hooks over `campaign.xsh`), `backend.xsh`, `report.xsh`, `corpus.xsh` and `reference.xsh`, with `core_bench.xsh` (CPU pin, window lock, interrupt help) and `fresh_source.xsh` as the shared helpers and P7b's `measure.xsh` for medians and JSON. Nine Python files and `corpus.json` are gone; `gzip_levels.py` went without a port, since the shootout sweeps the same gzip levels and its evidence stays in its commit. GNU gzip replaces Python's `gzip`/`zlib` as the independent gzip decoder and size reference (`--gzip`); its level 6 sizes differ from zlib's by up to one percent, so new budgets differ from the December 4 ones. Reproduced before the Python went: the five corpus files match their pinned SHA-256 (the held-out tar byte for byte with Python's), `report.xsh` prints both archived reports byte for byte, a parity run kept the SHA-256 of 45 recorded compressed streams of the December 4 baseline, and a backend smoke run kept 98 of 106 recorded artifact digests (the 8 others are tiny-recipe zstd archive encodes, which the Python `backend.py` gives byte for byte the same with this probe build, so they come from the probe and not the port). The native tests are `dev/tests/test-compression.xsh` (8) and `dev/tests/test-compression-bun.xsh` (4, run with `BUN_CODEC_TEST_BINARY`). Not verified here: ruzstd itself (the zstd checks ran against a `zstd` stand-in, since ruzstd could not be built offline), the pinned Bun 1.4.6 (stock Bun 1.4.4 fails the truncated-zstd cleanup case under Python and XSH alike), `perf-gate-ready` and a measured run. Gaps: XSH-460 to XSH-464.
  **P7e result (2026-12-14).** The rest of `dev/performance` is XSH. New entries: `focused.xsh` (with `focused_case.xsh`, `focused_driver.xsh`, the container-side driver, and `focused_diagnostics.xsh`), `core_trace.xsh`, `cli/core_bench.xsh` over the benchmark driver now in `core_bench.xsh`, `consolidation_fixtures.xsh` (the XSH port of `bench/consolidation/fixtures.py`, which has since been deleted; the comparative runner uses it), `cli_options.xsh` (the shared argparse-compatible parser), and under `corpus/` the `frozen_witnesses`, `erase_sites`, `apply_spans`, `append_probes` and `compare_tree` entries with `typing/{cohort,validate,view_digest,apply_witness_fixture}.xsh`. `check_views.sh`, `prepare_views.sh` and `inventory.sh` run them with the first `xsh` on `PATH` or `XSH_TOOL`. The Python modules and their unittest files (`check`, `core_bench`, `core_cases`, `core_trace`, `focused`, `fresh_source`, `inference_measurement`, `m1`, `owned_case`, `owned_containers`, `profile_bench`, `resources`, `results`, `workloads`, `test_*` and the corpus tools) are gone; the gate runs native tests for every one (`verification/focused-adapter`, `core-bench`, `corpus-spans`, `corpus-tools`, `erase-sites`, `frozen-witnesses` and the existing analysis cases), and the `python-*` and `core-workloads` cases are removed. Before each file went, Python and XSH ran on the same inputs and agreed (workload registry, 18,012 mutated trace-count cases, 1,503 JSONL files, 935 fake cgroup trees, 1,862 results CLI cases, 1,506 `m1` evaluations, about 100 corpus invocations, 26 focused argument sets). Known differences: values beyond i64, Python tracebacks that become messages, abbreviated options on the `profile_bench` and corpus entries, and Linux-only paths that were not run on the macOS porting host (the full focused driver and `core_trace` against current HEAD, `check_views.sh --frozen` with the accepted digests). Kept: `core_reference.py` and `oracle_mutants/service_oracle.py` (XSH-474). `dev/util-linux/leases.py` and `test_leases.py` now have no caller in `dev/performance`. Gaps: XSH-469 to XSH-473.
  **P8 result (consolidation and stdlib-port, 2026-12-14).** `bench/consolidation/{run,prepare,fixtures,test_harness}.py` and `bench/stdlib-port/{run,parity}.py` are XSH: `dev/performance/consolidation_harness.xsh` and `consolidation_prepare.xsh` behind the entries `consolidation-run.xsh` and `consolidation-prepare.xsh` (fixtures reuse `consolidation_fixtures.xsh`), and `stdlib_port.xsh`, `stdlib_parity.xsh` and `stdlib_run.xsh` behind `stdlib-port-run.xsh` and `stdlib-port-parity.xsh`. `bench/consolidation/python/*` stay Python, since they are the Python arm of the benchmark. The parity checks ran Python and XSH on the same inputs. Fixtures: the manifest was byte-identical for three shapes. Pure functions: 40 of 40 command lines, 600 of 600 orders and 300 of 300 summaries agree. Container: in the pinned image both runners passed 8 parity checks and 16 timing samples, and with timings masked the reports differ only in `resource_scope`. Prepare: 8 command lines against a fake `docker` and fetch gave the same exit codes, JSON and docker calls, except that macOS Python accepts `/tmp` as a destination and XSH refuses it. Stdlib parity: all 25 host workloads gave byte-identical result JSON, as did the six Linux workloads and a fake candidate that differed in output, stderr, files and status. Stdlib timing: the same keys, types and sample orders. Known differences: `cpu_ns`, `max_rss_bytes` and `resource_scope` are null (XSH-476); the XSH runner spawns measured about 2 ms slower; a signalled child reports 128 + N; errors print as `PROGRAM: message`. The Docker Desktop kernel cannot bind-mount `/proc/modules`, so the Linux timing round was exercised only through the fake-docker tests and the effects comparison. Gaps filed: XSH-475 (compile error on `Any == false`), XSH-476, XSH-477 (`Path.resolve` of a missing path) and XSH-478 (`env:` only overlays); XSH-470 already covers sorting floats.
  **P7e result (2026-12-14).** The rest of `dev/performance` is XSH. New entries: `focused.xsh` (with `focused_case.xsh`, `focused_driver.xsh`, the container-side driver, and `focused_diagnostics.xsh`), `core_trace.xsh`, `cli/core_bench.xsh` over the benchmark driver now in `core_bench.xsh`, `consolidation_fixtures.xsh` (the XSH port of `bench/consolidation/fixtures.py`, which stays for the comparative runner), `cli_options.xsh` (the shared argparse-compatible parser), and under `corpus/` the `frozen_witnesses`, `erase_sites`, `apply_spans`, `append_probes` and `compare_tree` entries with `typing/{cohort,validate,view_digest,apply_witness_fixture}.xsh`. `check_views.sh`, `prepare_views.sh` and `inventory.sh` run them with the first `xsh` on `PATH` or `XSH_TOOL`. The Python modules and their unittest files (`check`, `core_bench`, `core_cases`, `core_trace`, `focused`, `fresh_source`, `inference_measurement`, `m1`, `owned_case`, `owned_containers`, `profile_bench`, `resources`, `results`, `workloads`, `test_*` and the corpus tools) are gone; the gate runs native tests for every one (`verification/focused-adapter`, `core-bench`, `corpus-spans`, `corpus-tools`, `erase-sites`, `frozen-witnesses` and the existing analysis cases), and the `python-*` and `core-workloads` cases are removed. Before each file went, Python and XSH ran on the same inputs and agreed (workload registry, 18,012 mutated trace-count cases, 1,503 JSONL files, 935 fake cgroup trees, 1,862 results CLI cases, 1,506 `m1` evaluations, about 100 corpus invocations, 26 focused argument sets). Known differences: values beyond i64, Python tracebacks that become messages, abbreviated options on the `profile_bench` and corpus entries, and Linux-only paths that were not run on the macOS porting host (the full focused driver and `core_trace` against current HEAD, `check_views.sh --frozen` with the accepted digests). Kept: `core_reference.py` and `oracle_mutants/service_oracle.py` (XSH-474). `dev/util-linux/leases.py` and `test_leases.py` now have no caller in `dev/performance`. Gaps: XSH-469 to XSH-473.
  **P8 codemode result (2026-12-14).** The whole `bench/codemode` harness is XSH: `bench/codemode/codemode` runs `harness_xsh/codemode.xsh` for every command (`luna-report` is `luna_report.xsh`), and `codemode-py`, the `harness/*.py` modules, `harness/test_context.py` and `python_rejudge.py` are gone. The last slice added `trials`, `measure-contexts`, `sessions`, `report`, `taxonomy-draft`, `context` and `feedback-replay`. With a fake `pi` and the real containers, Python and XSH wrote the same prompts, replies, tool ledgers and stdout for `trials`, `sessions`, `measure-contexts` and `context`; `report` and `taxonomy-draft` were byte-identical over those runs, a 32-cell four-condition run with thresholds, and recorded Luna runs rearranged into the pilot layout. `replay.xsh` and `replay_judge.xsh` still pass on the recorded runs. **Every task `fixture.py` stays Python, with `harness/fixtures.py` and `harness_xsh/fixture_host.py` that run them.** The `pre`, `pre2` and `pre3` splits are pinned by preregistrations that name each task's digest, so rewriting a fixture invalidates the registered result. The `dev`, `held` and `session` fixtures are named by digest in the plans and manifests of recorded runs, which the report and the resume check read. `harness/service.mjs` stays because the container fixture service runs it. Gaps are ticketed in `TODO.md`.
- **Tests follow their subject.** A Python unit test of Python glue disappears with the glue. Port only the behavior it pinned, as a native test of the replacement.
- **Merge before translating.** Where several harnesses share helpers (process launching, receipts, result tables in `dev/performance`), port the shared helper once into an XSH module and make the remaining harnesses thin callers. Do not translate each copy.
- **Reuse existing XSH modules.** `dev/stage.xsh`, `dev/gates.xsh`, `dev/release.xsh` and `dev/bench.xsh` already own staging, gate cases, packaging and benchmarks. Extend them rather than adding parallel modules.

### Slices

Each slice ports its group's tests too, into native `xsht` tests, and deletes the Python in the same change. Update the `dev/gates.xsh` case and changed-path mappings and the matching `dev/tests/test-gates.xsh` assertions, then the docs that quote the old command (`rg -n 'python3' docs/ dev/*.xsh .github/`). Acceptance for every slice: `cargo dev gate` on the changed paths, the slice's own native tests, `xsht lint` with 0 findings, and `rg` showing no remaining reference to the removed files. Slices that touch the same files run serially.

| ID | Group | Files / lines | Notes |
|---|---|---|---|
| P0 | Dead-code pass over all 221 files | 221 / ~54,000; done, 10 deleted | See "Shrink before porting". Acceptance: every deleted file is shown to be unreachable, or its result is already recorded with no open item that reruns it; `cargo dev gate` on the gate files touched; and every count in the table below refreshed. |
| P1 | Release and CI glue: `dev/release_*`, `dev/test_release_runner_*`, `dev/route_differential.py`, `dev/ci_container.py`, `dev/check_workflows.py`, `dev/gate_source.py`, `dev/unlock_cargo_lock.py` with their tests, including `dev/performance/test_gate_source.py` | 15 / 1,798; done, all deleted | Release steps become `cargo dev release` subcommands; `release_archive.py` needs deterministic tar.xz (uid/gid/mtime 0, mode 0755) and SHA-256 from XSH or core commands. The host half of `ci_container.py` is the first user of the `sh` bootstrap. Verify with a real `release.yml` dispatch, since the Darwin leg runs only there. |
| P2 | Repository contract checks: `dev/checks/*`, `core/tests/origins/*` | 7 / 845; done, 7 deleted | Done 2026-12-12. `dev/tests/test-repository-contracts.xsh` calls `dev/checks/{applets,exclusions,inventory,origins}.xsh` directly; `dev/tests/test-repository-checks.xsh` holds what the Python unit tests pinned. Python and XSH agreed on the tree, with and without a uutils checkout at the pin, and on 21 mutations of it: each pair passed or failed together, with the same messages. `inventory.json` is now written with sorted keys and names its new generator; its content is unchanged. Changes under `core/tests/origins/` select both tests. No file kept. |
| P3 | Test data generators: `core/tests/data/{awk,sed,patch,checksum}/*` | 7 / 4,616; done, 7 ported | Generated outputs are committed; the port must regenerate byte-identical files (`git diff --exit-code` after regeneration). Done: each table is now a `cases.xsh` module beside its generator, and `checksum/generate.xsh`, `awk/regenerate.xsh -- generate --reuse`, `groups` and `check-groups` regenerate the committed files byte for byte. The porting host could not build the oracle image, so the port was first compared with the old Python generators under a host stand-in for `dev/reference/oracle.sh`; the inputs (`cases.jsonl`, `fixtures/`, `in/`, `args`, `stdin`) matched the committed files. On 2026-12-12 the `xsh-oracle` image was built (Alpine edge: GNU sed 4.10, GNU patch 2.8.1). `sed/regenerate.xsh -- oracle` rewrote `cases.jsonl`, `fixtures/` and `expected.txt` byte for byte. `patch/generate.xsh` and the old `generate.py` from master, run against that same image, wrote the same results apart from `in.links.tsv` and the wall-clock mtimes of five `set-time`/`set-utc` cases; both differ from the committed results in 26 cases: the eight `ed-*` cases, because patch 2.8.1 runs `ed` so that `ed.awk` gets no file operand, and the mode, unreadable and set-time cases, whose `chmod` and `touch` setup did not take effect under that host's Docker. The committed patch results stay as they are; regenerating them needs an `ed.awk` that accepts patch 2.8's invocation and a Docker host that keeps the setup modes and times. A fresh awk oracle run was not repeated. The awk `check` and sed `xsh` modes went, as the native tests cover them, and the patch generator now writes `in.links.tsv` as the committed tree does. |
| P4 | Test fixtures: `core/tests/fixtures/*`, `core/tests/support/syslog_sender.py`, `core/tests/data/l*.py` | 16 / 1,924; done, 8 ported, 8 kept | Done 2026-12-12; see "P4 result". The eight kept files wait on host boundaries XSH-402 to XSH-407, and `syslog_sender.py` and `http-tls/server.py` lost the parts that XSH now does. |
| P5 | util-linux release tooling: `dev/util-linux/*` | 13 / 8,830; done, 11 deleted (8,058 lines), 2 kept for P7 | `dev/util-linux/check.py` is a gate lane (`dev/gate_lane.xsh`). Done 2026-12-12: `dev/util-linux/check.xsh` over `dev/util_linux.xsh` and `dev/leases.xsh`; see "P5 result". |
| P6 | Formal inventory: `formal/scripts/*`, `formal/tests/*` | 5 / 5,348; done | `check-inventory.py` parses `xsh-lean.md` and `formal/coverage.json` and is the inventory's verification owner. Keep its output and exit codes identical, and compare old and new on the current tree before deleting. **Result (2026-12-12).** `formal/scripts/check-inventory.xsh` with its library `inventory.xsh`, `check-fresh.xsh` with `fresh.xsh`, and `check-sandbox.xsh` with `sandbox.xsh` replace the three scripts; `formal/tests/scripts/` holds their native tests, which the Formal gate runs. Before the Python was deleted, both inventory checkers ran on the current tree and on 175 broken copies of the coverage record and the source tree: output, stderr and exit status matched except where Python crashed with a traceback or worded a JSON syntax error in its own parser's words. `check-fresh` matched on fake Lake and bubblewrap commands; no real Lean run was possible on the porting host. The checker takes about 12 s where Python took 7 s. Gaps: XSH-424, XSH-425, XSH-426, XSH-427, XSH-396. |
| P7 | Performance harnesses: `dev/performance/**` | 2 kept of 36 / 9,841 after P7a–e | Done 2026-12-14; see "P7e result". The CLI entries live under `dev/performance/cli/`, gate reconciliation uses `results.xsh`, `cargo dev test-health` uses `rank.xsh`, and each harness has native gate cases. Kept with reasons: `core_reference.py` and `oracle_mutants/service_oracle.py` (XSH-474). |
| P8 | Bench drivers: `bench/consolidation`, `bench/stdlib-port`, the `bench/codemode` harness and task fixtures | 53 / 8,893 | Baselines stay (see above). Done for `bench/consolidation` and `bench/stdlib-port`, see "P8 result (consolidation and stdlib-port)", and for the `bench/codemode` harness, see "P8 codemode result". |
| P9 | Remainder: `tools/`, `scripts/`, `showcase/tests/jq-score.py`, `experiments/`, `dev/campaign`, `dev/reference`, `dev/verify/aeneas/mutate.py`, `support/kmod`, `tests/kmod` | 12 / 1,326 | `scripts/setup-dev` installs `python3`; drop it here. |
| P10 | Remove the interpreter | — | Remove `cpython` from `.github/tools.lock.json` and the `buildlib/setup` `tools: cpython` inputs, and drop `python3` from `scripts/setup-dev`. Remove the Python notes in `TESTING.md` (native macOS section) and `DEVELOPMENT.md`. Acceptance: `git ls-files '*.py'` lists only the kept files named in this section, and CI, Lint and a Release dispatch pass. |

XSH gaps found while porting (a missing stdlib operation, a checker or lint defect) get fixed in XSH or filed in `TODO.md` with a minimal reproduction. A Python workaround is never an acceptable substitute. Add reusable lessons to the [Python porting guide](python-porting-guide.md).

For Node scripts, record reusable lessons in the [TypeScript porting guide](typescript-porting-guide.md).

## Campaign: performance and profiling

### Performance scoreboard

Ordinary systems scripts drive language and runtime design. The primary workloads cover fresh-source preparation, Laputa catalog and planning, helper and callback calls, collections, strings, streams, typed JSON metadata, process and filesystem operations, bounded live memory and self-profiling. Full interpreters and query engines such as the XSH implementations of AWK and jq have separate application budgets. Keep their correctness gates and report their timings. Changes to shared machinery motivated by those applications must also show the effect on startup, help, catalog, planning, ordinary calls, data operations and memory. A repeatable regression on those workloads requires a demonstrated benefit to a primary workload.

The [frozen portfolio](TESTING.md#performance-baseline) defines the commands, inputs and oracles. The December results below use the repaired `bc6a40dac` distribution as their campaign baseline and identify later products for each comparison. Refresh the affected rows on integrated shipping products. Record the reference host, available cores, optimization settings, XSH and Laputa revisions and binary digests. Preserve the separate baseline and candidate seeds used by the Laputa scenarios.

| Workload and measure | Main target | Stretch target |
|---|---|---|
| Minimal script in a fresh process | Median ≤1 ms and p95 ≤2 ms | Median ≤0.5 ms |
| Fresh-source `pm --help`, including all preparation, reusable compilation and module caches disabled | Median ≤25 ms and p95 ≤50 ms | Median ≤10 ms |
| Laputa offline `world-plan` and `pm-catalog`, end-to-end wall time for each | ≥3× faster | ≥5× faster |
| Statically resolvable helper, imported and generic forms, runtime divided by equivalent direct form | ≤1.10× | ≤1.05× |
| Ordinary bulk operations with equivalent direct Python and named native implementations | Faster than Python and ≤2× the applicable native-backed operation | Native parity or better |
| Balanced coarse independent CPU work, one versus eight workers on eight available physical cores | ≥6× speedup | Approach linear scaling with bounded memory |
| Two independently attributed major memory hotspots | ≥2× reduction in peak retained bytes or allocation traffic in each | Eliminate the responsible copy or materialization |
| Routine self-profiling on the fixed portfolio | Median overhead ≤5%, with each workload reported | Lower overhead with useful attribution |

Publish direct XSH, direct Python, XSH-hosted AWK and the named native AWK separately for the same record aggregation. Keep the original AWK row and its oracle. The ordinary JSON metadata row stays primary. Interpret the small hash case as an overhead control. With one 64 MiB file and fifteen 256 KiB files, the largest indivisible file bounds ideal compute-only speedup at 1.059×. Compare balanced scaling with native and independent-process controls before changing the scheduler.

#### December 4 planning winddown

The fixed pair used XSH `bc6a40dac` and Laputa `caabb670`. Both newer planners used the same shipping XSH `f6f7eb167` and matching core. The previous Laputa entry was `ab8b8190` and the candidate was `b12ac1f1`, integrated at `ffb50b8b` with identical PM sources. Each entry operated on the frozen `caabb670` repository. Both host-wide readiness checks passed. Values are median wall milliseconds across seven rotating fresh-process samples after the first process.

| Workload | Fixed pair | Previous planner | Integrated planner (range) | Median paired speedup vs fixed |
|---|---:|---:|---:|---:|
| Complete catalog | 398.2 | 342.1 | 332.5 (329.5–335.8) | 1.20× |
| Deployed world plan | 1,039.6 | 708.2 | 651.3 (638.2–665.5) | 1.60× |

All products validated the ordered 92-name inventory and produced identical stdout and plan bytes (91,410 bytes, SHA-256 `18d64ffef25edbc8019bb5e2dff013d788fe33422aa39e43470d98964aeb732b`). The changes index graph dependencies, reduce repeated recipe checks, and reuse validation when writing and rendering a freshly resolved plan. Independent plan reads and writes retain validation. The real `--all --without cmake --without linux` bootstrap control kept its exact 57-node plan. All 117 affected recipe, graph, plan and CLI tests passed.

The deployed plan’s median peak RSS fell from 102,024 to 97,088 KiB against the previous planner. Its managed allocation traffic fell from 687.8 to 660.8 MB, with 15.2 MB live at the end and a 22.1 MB managed peak. Catalog RSS fell from 97,312 to 94,008 KiB. The [winddown evidence commit](https://github.com/laputa-systems/xsh/commit/0b46c1b0e849e9aca06c0617acf6bc6c686f9bf4) contains every sample, separate memory runs and archive restoration instructions. This window changed Laputa alone. The [fixed-source runtime comparison](TESTING.md#native-shipping-comparison-2026-12-04) remains 1.20× for the world plan.

The module inspection prototype (`c001a5e18`, Laputa `351d2172`) passed both frozen output oracles in a verification build. The final stream and resource-handle filtering, source-matched shipping build, and latency still need qualification. The separate batch prototype (`20361490b`) has yet to admit the full cohort. Both remain local. The common binding/return experiment (`9a3edffbe`) remains uncompiled. The capability-pipeline control measured 114,688 capture calls and 112.6 MB of cumulative execution allocations. Its staged controls narrow the cost to matching, capture construction and evaluator work, with the candidate regex implementation still unverified.

#### Performance redesign preflight

1. **Pin one executable reference.** Record the current stock shipping
   x86-64 musl XSH revision, binary digest, toolchain, features and inputs.
   Start with existing offline Laputa plan (or activation), usr bootstrap and
   Stuff planner witnesses, plus a few focused regression cases. Reuse the
   checker-to-runtime, forced-frame and prepared-cache gates. Compare the same
   supported fixtures against the reference on fresh execution and applicable
   cold and warm prepared routes. Check results, exit status, diagnostics that
   callers rely on, and observable effects such as file contents and child
   cleanup. Fail on a missing route or a known wrong effect.
2. **Cover the boundaries likely to move.** Keep a small test each for a
   published view's lifetime and retention, timeout/cancellation cleanup, and
   refusal of prepared artifacts with invalid provenance, stale dependencies
   or mismatched runtime identity. Reuse existing controls where possible.
   Require focused negative tests when changing one of these boundaries.
   Prioritize Lean work that makes a changed trust boundary explicit or lets a
   redundant runtime check go; do not wait for the full formalization.
3. **Migrate intentional differences explicitly.** Name the old and new rule
   and the measured reason to change it. Update the normative Lean or code
   source, migrate affected fleet callers, and accept only the named
   difference in the differential test. Version or invalidate incompatible
   prepared artifacts. Keep rejection, capability and cleanup guarantees;
   do not keep two language modes for a prototype.

Keep the focused check cheap enough to use during redesign. Run the selected
application witnesses at integration checkpoints rather than the full fleet
on every edit. Use the shipping cold-start and Laputa rows to compare size
and speed separately from correctness; no new runner or full-system gate.

#### Next performance checkpoint

Start only after the [Linux allocator cutover](#bun-derived-allocator-experiment).
Refresh the shipping baseline on the replacement allocator, then run the
[redesign preflight](#performance-redesign-preflight) before integrating invasive
changes. Run [shipping binary-size attribution](#reduce-shipping-code-size)
alongside this checkpoint; keep shipping settings speed-optimized.

1. **Repeated module preparation.** Five shipping catalog profiles observed 105 dynamic preparations per invocation. Median parsing, checking and lowering took about 23, 103 and 110 ms. Preparation accounted for about 242 ms of 307 ms attributed to catalog execution. [Dynamic import resolution](#dynamic-import-cache-identity) is now revalidated before reuse; re-attribute preparation on that tree first, since lookup now replays candidate searches and rereads regular sources. Then compare the parked data-inspection and shared-preparation experiments. Retain eager `xsht check`, sound callable requirements, ordered effectful initialization and an explicit diagnostic contract. Measure checking and lowering independently.
2. **Ordinary functions and callbacks.** In the matched shipping window, 200,000 iterations took 68 ms direct, 260 ms with a local binding and return, 257 ms with nested helpers, and 478 ms through a typed higher-order helper. Test shared statement and call machinery against the full [abstraction matrix](../dev/performance/README.md#abstraction-costs). Report the execution route and the absolute direct time. Check guard scope, errors, overflow, cleanup and tracing on the actual execution paths.
3. **Everyday text processing.** The capability generator took 205 ms against Python’s 57 ms and Bun’s 18 ms for 114,688 lines and 335,872 ordered output bytes. Use the original [comparative contract](../bench/consolidation/README.md), along with held-out Unicode, CRLF and optional captures. Separate line iteration, dispatch, regex execution, capture construction and output assembly. The first milestone is beating direct Python with the same output.

Use the [warm two-artifact rebuild](TESTING.md#native-shipping-comparison-2026-12-04) as a cross-check for module preparation changes alongside the frozen catalog and world-plan workloads. Keep the warm store and artifact reuse checks identical across products.

Keep fixed-application and combined XSH/Laputa timings separate. Report absolute wall time, allocation traffic, retained memory, RSS and per-workload profiling overhead. The quiet profiler sweep measured 3.74% median paired CPU overhead, with 13 of 38 cases over 5%. Rank remaining costs by absolute impact and include full world planning and the helper holdouts when qualifying their attribution. Entry preparation is available in `xsht runtime-stats`; the call profile still lacks that phase and fused parallel worker detail.

Balanced eight-core hashing qualified at 6.34×. Callback ownership across par-map workers is repaired (XSH-211); scheduling work (XSH-192) may resume from fresh measurements. Use an interpreted callback control for claims about interpreted parallel work. Keep hosted AWK and jq separately budgeted. Resume codec tuning when actual package publication profiles show material cost. Focus proof work on the changed preparation identities, invocation guards, worker ownership and cleanup boundaries.

Run checkpoint timings in one serialized window on identified shipping products, record readiness, and retain the per-workload times, memory measures and oracle results. Compare both with the fixed campaign baseline and with the immediate predecessor. A portfolio median alone cannot qualify routine profiling or application latency.

#### Reduce shipping code size

Start after the Linux allocator cutover, alongside the next performance
checkpoint. Keep the
speed-optimized shipping profile (O2, fat LTO, one codegen unit, stripped);
do not add a size-first build, lower the optimization level for size, or
remove supported features, verification, or diagnostics to hit a size target.

The [post-cutover Linux x86-64 baseline](RELENG.md#post-cutover-linux-x86-64-size-baseline)
includes a production linker map matched to both baseline `.text` hashes
and sizes. Start with duplicated cold runtime paths and generic
specializations; do not use symbol-bearing builds as shipping attribution.

The SHA-verified [December 13 x86-64 musl prerelease](https://github.com/laputa-systems/xsh/releases/tag/release-439ecf3d859f6cd6bc04fb7d629fa773d35cf8a8)
has 31,393,232 bytes in stripped `xsh`, of which 27,711,916 are `.text`;
`xsht` is 45,654,864 bytes. Against the [December 10 prerelease](https://github.com/laputa-systems/xsh/releases/tag/release-087ac3551db12d6e4a313ee863e8dedfe0851216),
`xsh` added 491,184 bytes, 446,073 in `.text`. These are unpacked artifact
sizes, not source attribution or performance measurements.

1. **Refresh the size map.** Measure the stripped `dist` artifact and
   attribute sections and symbol owners using a source- and flag-matched
   unstripped twin. Recheck the [earlier generic-instantiation audit](RELENG.md#size-investigation-2026-10-29).
   In one separate link experiment, try mold's safe identical-code folding
   and record what actually folds; do not enable aggressive address folding.
   Treat LLVM's earlier no-gain merge-functions test separately.
2. **Generate less cold code first.** Pick one measured large duplicate
   family: name-keyed sort, checker maps over symbol IDs, iterator adapters,
   or repeated cold error construction. Share the non-hot body while keeping
   thin typed wrappers and useful hot specialization. Only consolidate
   evaluator or verifier routes if the new map points there; apply the
   [redesign preflight](#performance-redesign-preflight) before integration.
3. **Measure size and speed together.** Compare identical features and
   inputs on shipping builds: stripped bytes by section, fresh startup,
   the fixed-source Laputa plan, and a representative hot workload. Use the
   existing readiness and paired timing checks; keep measured regressions
   out of the shipping build. Track download size and resident code
   separately from executable size.

[Bun's full-runtime reduction](https://bun.com/blog/bun-in-rust#smaller-binary-size)
is a reference for avoiding excess specialization and folding identical
code. XSH is code-heavy, so do not prioritize compressing small data tables.
Bun's app-specific trimming removes capabilities, not the cost of the full
runtime. Treat [profile-guided linker ordering](https://bun.com/blog/bun-v1.4.3)
as a later startup/page-locality experiment, not a binary-size result.

#### Bun-derived allocator experiment

[Linux `xsh` and `xsht` cut over in #169](https://github.com/laputa-systems/xsh/pull/169)
(`c2cce427`), and [interactive Asterinas `xshi` moved to System in #170](https://github.com/laputa-systems/xsh/pull/170)
(`cd439671`), removing the remaining mimalloc package from the workspace
lock. The no-default guest seed and non-Linux builds keep System. The source
cutover clears the prerequisite for broader performance and binary-size work;
pin and verify exact post-cutover binaries, then run the redesign preflight
before invasive work. The earlier guest receipt is for its pinned builds,
not a current-master guest release. This does not authorize a macOS switch.
The [Bun-derived candidate](RELENG.md#allocator)
changes only the Rust allocation backend. Compare it on matching Linux products
using the frozen startup, JSON, traversal and parallel stream workloads, the
worker DAG with empty and primed caches, and the offline Laputa catalog and usr
layer check. Check exact output before comparing per-workload wall time and peak
RSS; measure RSS again after repeated work and an idle interval. Use the actual
repomod and fleet paths once their ports are ready. Do not treat the worker DAG
as a substitute for those application measurements.

First Linux x86-64 musl comparison (2026-12-10): pinned test image,
`verification` builds on a busy Intel Xeon VM, not release qualification.
Each row is the median of 11 samples per allocator (three for each four-worker
DAG row), with alternating allocator order and the first pair discarded.
Output and subprocess/cache oracles passed. Peak RSS used a separate invocation
for the non-DAG rows; the DAG column is the harness's driver wait4 peak, not
aggregate worker residency. Laputa was `3ef1e24` and usr was `52ae93b`.
Binary SHA-256: mimalloc
`29a6d149d52acc7bfc7ceaa0a484ff7113a33b1316df600ee40fca48ae3608e1`,
Bun `f71da0bf65b6e0868d32db18c5fe138dfa75eab8495981f6d4813c5f595e3250`.

| Workload | mimalloc ms | Bun ms | mimalloc peak KiB | Bun peak KiB |
| --- | ---: | ---: | ---: | ---: |
| Trivial startup | 4.85 | 5.53 | 19,200 | 19,328 |
| Large JSON | 97.53 | 77.72 | 33,280 | 33,664 |
| Large filesystem traversal | 47.42 | 48.87 | 36,352 | 36,352 |
| Parallel stream map | 163.31 | 166.30 | 114,688 | 99,992 |
| Offline Laputa catalog | 539.09 | 519.87 | 73,216 | 67,968 |
| usr sync layer selection | 642.49 | 583.75 | 130,944 | 123,848 |
| Worker DAG, empty shared cache | 423.68 | 437.06 | 81,388 | 81,388 |
| Worker DAG, prepared hits | 323.48 | 320.52 | 81,388 | 81,388 |

After four bursts of 32,000 1-KiB strings through a four-thread parallel map,
median process RSS immediately after the burst and two seconds later was
145,676 → 145,676 KiB with mimalloc and 112,988 → 28,392 KiB with Bun
(three samples per allocator). That is a promising reclamation result for this
probe, not a general retention bound. The slower trivial startup and mixed
workload timings do not justify a default switch. Still needed: quiet-host
release pairs, separate allocation-traffic diagnostics, native macOS tests,
and the real repomod/fleet workloads.

### December optimization results

On the quiet December 4 Linux x86_64 window, shipping XSH `1c934d3ca` met the balanced eight-core hashing target. Sixteen 16 MiB artifacts took 115.70 ms with one worker and 18.41 ms with eight. The median paired speedup was 6.34× (6.02–6.77×, seven pairs); the small and straggler controls reached 1.15× and 1.07×. Eight independent XSH processes reached 6.25× on the balanced input. Every run checked all 16 digests in order and an empty working directory. CPUs 8–15 are eight physical cores on this host; both host-wide readiness checks passed.

The matching offline world plan took 1.049 s on the fixed XSH and Laputa sources, 0.918 s with XSH `1c934d3ca` and the original Laputa entry point, and 0.806 s with the same XSH product and Laputa `b392914c`. Seven rotating fresh-process samples retained identical stdout and the 91,410-byte JSON file (SHA-256 `18d64ffef25edbc8019bb5e2dff013d788fe33422aa39e43470d98964aeb732b`). This is a 1.30× cumulative speedup against the 3× target.

The cheap call and ordinary control-flow work now has three held-out checks. Reusing a successful typed-record argument check cut world-plan instructions 6.74% on the original Laputa entry point. At 128 calls with 4, 32, 256 and 1,024 nested records, instructions fell 3.43%, 18.93%, 57.43% and 73.92%. Changing between distinct records or updating a field kept the result exact and the instruction count within 0.04%. The world plan retained an extra 936 managed bytes. Advancing directly through preflighted statement lists cut inline arithmetic instructions 4.88% and typed JSON 2.03%. Reusing frame-local generic bindings cut constrained-call instructions 6.38% and removed 212.8 MB of cumulative allocations at 200,000 calls. An 8,192-frame recursion control used 0.50 MiB more peak memory. A single cache per frame machine passed the 320-byte frame gate and saved 512 KiB at 8,192 frames. Nested generic calls used 5.95% more instructions and added 3.2 million allocations when the child evicted the caller’s cached projection, so the per-frame design was retained. These are matching verification products. The [shipping window](#december-4-integrated-primary-window) measures application latency separately.

Laputa opts into selected-command preparation. Ordinary runs prepare each selected handler and its dependencies. `xsht check` still checks every body. Omitted imports no longer cause early initialization of dependencies shared with a retained import. With identical warm store contents, the real two-artifact build retired 16.0% fewer instructions, and the complete world plan retired 8.1% fewer. Seven busy-host pairs showed 15.4% and 6.0% median paired elapsed reductions respectively. World-plan peak RSS fell from 123,948 to 96,064 KiB. Standalone catalog instructions changed by +0.02% and `repo check` by +0.79%. The full cases, including output bytes, are recorded at XSH `1b8f7e50f` and Laputa `aed44c899`.

#### Integrated Bun comparison

The Linux x86_64 distribution at `f6f7eb167` and the [pinned Bun release](bun-product-dec04.md) passed the five original glue contracts. Each row gives the median wall time through process exit, with rotating product order, identical inputs and exact output. The sample count is per product. The [evidence archive](../dev/performance/compression/README.md#restore-the-full-shipping-comparisons) contains every sample, its oracle, the observed ranges, separate RSS runs and commands.

| Workload | Samples | XSH ms | Bun ms | Python ms |
|---|---:|---:|---:|---:|
| Minimal startup | 180 | 0.707 | 1.808 | 6.225 |
| 128 sequential children | 90 | 16.754 | 16.322 | 30.679 |
| Capability-name pipeline | 90 | 205.277 | 17.871 | 57.126 |
| Directory traversal | 90 | 8.188 | 8.501 | 22.257 |
| JSON metadata edit | 90 | 6.792 | 7.116 | 15.530 |

On the matched XSH products, the pipeline fell from 234.843 to 204.725 ms. Skipping repeated anchored-regex searches and reusing capture offsets removed work, but the same useful transformation still took 11.49× Bun's time. Next, measure the remaining per-line evaluator dispatch and capture materialization with the same ordered output. For package planning, isolate repeated preparation and execution inside the selected command. The frozen entry fell from 1.014 s to 0.841 s and the deployed entry from 1.005 s to 0.688 s. Both produced the same 91,410-byte plan. The warm two-artifact build fell from 148.625 to 124.636 ms against the pre-redesign control. The [six-product results and replay commands](TESTING.md#native-shipping-comparison-2026-12-04) cover all 17 primary workloads.

The public compression suite ran 200 parity operations, 1,400 measured processes and 600 dedicated RSS processes. At the declared per-file size budget, the fastest measured tuning choices were gzip 5 for XSH, gzip 4 for Bun and zstd 1 for both. All choices fit both held-out files. Laputa's reproducible gzip publication retains level 6. On the mixed logs at gzip 6, XSH took 8.261 ms per warm file operation and produced 300,716 bytes. Bun took 4.714 ms and produced 262,989 bytes. Its gzip backend remains a relevant comparison. On the 8 MiB tar prefix at gzip 1, 11 distinct XSH stream outputs in the integrated run all decoded correctly and exceeded the budget. The report gives their range.

For a known short zstd file, the shared archive encoder can pledge the observed input length at finish while preserving checksums and omitting the frame content-size field. In a separate seven-pair test, the 828-byte recipe fell from 3.727 to 3.507 ms per fresh process and from 0.855 to 0.772 ms per warm synchronized publication. Output shrank from 395 to 390 bytes. The two held-out scripts grew by two bytes each. At 8,192 bytes, warm publication fell from 0.805 to 0.711 ms and output grew from 2,118 to 2,239 bytes. The 8,193-byte, larger-file and stdin controls retained their compressed digests. Dedicated RSS fell about 0.18 MiB on the recipe and rose about 0.6 MiB on the large file controls. The [operation contracts](../dev/performance/compression/OPERATIONS.md) distinguish the public file and stream calls from the shared-backend diagnostics. Brotli remains unsupported by XSH.

#### Bun systems scripting comparison

XSH `1c934d3ca`, the [verified Bun distribution](bun-product-dec04.md) and the pinned Python comparator passed all 15 parity checks. All 1,620 fresh-process timing samples and 45 dedicated RSS measurements passed the same workload oracles. Both host-readiness checks passed. These are medians on Linux x86_64, with rotating product order.

| Workload | Samples per product | XSH ms | Bun ms | Python ms | XSH / Bun peak RSS MiB |
|---|---:|---:|---:|---:|---:|
| Minimal startup | 180 | 0.765 | 1.830 | 6.314 | 14.61 / 28.80 |
| 128 sequential children | 90 | 17.105 | 16.526 | 31.134 | 19.04 / 29.80 |
| Capability-name pipeline | 90 | 221.757 | 18.235 | 57.507 | 28.28 / 62.01 |
| Directory traversal | 90 | 8.347 | 8.123 | 22.403 | 24.84 / 39.08 |
| JSON metadata edit | 90 | 7.094 | 7.246 | 15.746 | 28.88 / 40.53 |

The pipeline processes 114,688 lines and checks 335,872 output bytes in order. The 12.16× gap warrants measuring stream iteration, capture matching and output construction individually on the same bytes. The full Laputa PM, catalog and planning rows retain their independent XSH oracles. The [comparative harness](../bench/consolidation/README.md) records the Bun selector and rotating protocol. Commit `b3acfc6da` contains the losslessly encoded samples, fixture hashes, executable identities and separate RSS runs.

A busy-host native diagnostic found a 5.61× paired median scan ratio between
separately built `regex-lite` and canonical `regex` 1.13.0 binaries on the
capability fixture (range 5.23–6.07, seven pairs). An earlier combined-binary
probe measured 3.98× with different capture materialization. Treat the result
as a four-to-six-times engine difference. Release binaries were 729,408 and
2,936,192 bytes. Both engines matched 413 harvested `rx` literals across a
12-string UTF-8 smoke set. Compatibility controls exposed Unicode `\w`,
case-folding and `\p{Greek}` differences. These busy-host microbenchmarks do
not attribute time in the quiet Bun comparison to regex matching. The
diagnostic compared the capture and feature paths in `src/modules/regex.rs`
using the pipeline source and oracle in `bench/consolidation`.

Baseline host: Ryzen 9 9950X, 16 physical cores, 32 logical CPUs, 60 GiB RAM, x86_64 Linux 7.2.9. Baseline XSH `bc6a40dac` was built with the repository's pinned Docker image and dist profile. The xsh SHA-256 is `1151ffe4289fe5b2188dec14b497dca4978f4e1ab3a524b67f1790ddc3f41806`. Laputa `3b6f0ea0` uses its own package-tools release seed. Its baseline xsh SHA-256 is `1ae5f9ddddab3030a614a3e402c4c465df75707b34861afd4e3430231e1aac8f`. Its seed rebuilt with the module change at `7896482e5` has SHA-256 `e28afc1c0bcb867d34635c0293c609ea9a700d7ab0da01fd0574b04c6278c923`. Both manifests identify clean XSH source. Filesystem pages were warm and processes fresh. Host contention leaves absolute latency and wall-time release gates open.

| Target | Measurement and current status |
|---|---|
| Minimal startup | Baseline median 0.787 ms, p95 0.989 ms, 101 fresh processes after the first invocation. Each printed `hello`. Quiet-host qualification open. |
| `pm --help` | Met the 25/50 ms target on shipping `4cdc73dff` in 31 fresh-process pairs. Median 3.18 ms, p95 3.80 ms, with exact output. The preceding distribution took 139.27 ms median in the same window. The fixed baseline originally measured 174 ms median and 192 ms p95. |
| World plan and catalog | Matched verification builds at `bc6a40dac` and `7896482e5`, five alternating pairs. Median world-plan wall time 1.347 → 1.333 s, catalog 0.521 → 0.514 s. The separately rebuilt Laputa seeds confirmed the RSS saving: 212,060 → 109,332 KiB for the world plan and 170,464 → 91,892 KiB for the catalog. Their median wall times were 4.264 → 4.340 s and 1.137 → 1.198 s on a busy host. No evidence of a 3× speedup. Each host plan contained the same 92 names and had identical bytes; both seeds separately passed five package-tools registry rounds. All 105 dynamic checks and lowerings still execute. |
| Static helper overhead | Baseline at 200,000 iterations: 120 ms median CPU inline, 391 ms through the pure helper. Paired helper/direct ratios were 3.24× locally, 1.03× for the import pair and 1.15× for the generic pair. `f5b956633` removes eight frame dispatches per eligible arithmetic helper call. Imported helper CPU fell 11–16% across five matched verification pairs. The direct-form target remains open. |
| Bulk text | Large baseline median CPU in milliseconds (XSH / Python / BusyBox 1.38): wc 28 / 14 / 46, sort 427 / 16 / 104, AWK 11,047 / 19 / 10. Six interleaved trials per implementation, with exact output and unchanged working directories. Separately, five paired XSH trials at 16,384 AWK records gave 11.89 → 9.98 s median CPU after `6695062c1`; each candidate/base CPU ratio fell between 0.827 and 0.849. At 16 MiB, `0e4cd15d5` cut median paired wc CPU by 12% by reducing command preparation. At 16,384 rows, `4ed790c1d` avoided 16,384 numeric-prefix capture calls; median sort candidate/base CPU was 0.833 (range 0.808–0.873). Target missed. |
| Eight-worker scaling | Ordered SHA-256 of 16 files, each digest checked against independently generated bytes. Seven one/eight-worker pairs pinned to eight physical cores. Median wall speedup 4.92× for sixteen 16 MiB files (range 4.50–6.82×), 1.02× for small files and 1.08× for skewed sizes. A second experiment repeated the identical uniform workload on each group of eight physical cores. Across eleven paired trials per group the median was 4.60× on cores 0–7 (3.39–5.31×) and 6.87× on cores 8–15 (5.59–7.75×). The 6× target was observed on the latter group; contention makes a machine-wide result inconclusive. |
| Two memory hot spots | Met for the measured paths. At 2,048 AWK records, the same 6,144 numeric field classifications allocated 78,315,988 → 19,773,524 bytes (3.96× less traffic). On five matched process pairs, catalog execution peak live bytes fell 109,123,168 → 25,204,254 (4.33×), and world-plan peak live bytes fell 109,766,597 → 25,426,605 (4.32×). Median whole-process RSS fell 201,068 → 113,500 KiB and 227,040 → 139,772 KiB, respectively. |
| Routine self-profiling | The fully validated C-locale baseline measured 16.9% median CPU overhead across 38 fixed cases (`e46f1005a`). Rerunning the 15 core workloads and PM help with the final report validator replaced an earlier 9.8% estimate. The spread between runs limits timing comparisons on this host. The integrated all-C run at `1efbdb590` measured 11.0% across the same 38 cases (`c0dfa8714`). Each case had a first ordinary/profile pair and five alternating pairs with checked outputs, effects and completed reports. Commit `2541b5647` records individual CPU and wall distributions, binary identities and attribution. At `a54d01065`, another 38-case distribution run measured 26.8% with the same validator and per-case pairing. Commit `9be5ef074` records all first and measured pairs. The two zero-call cases completed with empty attribution. The 5% threshold remains open on the busy host. |

Prepared callback validation now visits the schemas present on a function's parameters. At 200,000 typed callbacks this reduced cumulative execution allocation from 260.82 to 228.82 MB and removed 600,000 allocations. Execution still peaked at 13,969 bytes. Three instruction pairs showed 1.0% less work. Each value is still bound and validated against the type and schema for its original slot. Local arithmetic, nested calls, constrained generics, catalog, world, startup, help and typed JSON remain separate controls.

Together, the sparse schema visit and the verified expression type tag reduced 200,000 typed callbacks from 4,000,188 allocations to 2,800,188. Traffic fell from 260.82 to 190.42 MB with the same 14,509-byte execution peak and no live execution bytes after completion. Three matched verification instruction counts fell 3.50%. The ten controls included nested and constrained calls, inline arithmetic, startup, package-manager help, catalog, offline world planning and typed JSON. This qualifies allocation and instruction costs for this formulation. The application latency targets remain open.

A shared immutable representation for lowered regex values removed 229,378 allocations and 9.52 MB of allocation traffic from the fixed 9.63 MB text pipeline, with no meaningful execution-peak change. On five paired verification-product runs after the first, it reduced retired instructions by 0.67% on the original pipeline and 0.60% on a different regex and input; a line-only control also fell 0.36%. Busy-host CPU ratios did not establish a latency improvement. Exact outputs and nine native regex tests passed. The candidate is not shipped; regex engine and capture work remain the larger opportunity. After anchored restart suppression, a literal-prefix rejection prototype reduced standalone capture instructions by 5.56% on the registered pipeline and 2.49% on held-out input. The result fell short of the 10% feasibility threshold, so the engine keeps the existing search.

The combined regex, selected CLI and runtime changes at `833789479` passed all 23 selected Linux verification gates; the qualification commit retains product identities, case counts and the earlier bridge failure context.

The joined guarded-frame, regex and short-zstd source at `77dd8fde3` passed all 33 selected Linux gate cases, its five archive library tests, and 119 focused benchmark-harness tests. Commit `4cbedbe05` identifies the products and gate coverage. The 84 module tests use the verification XSH binary with native test helpers enabled. The shipping XSH excludes those helpers.

#### Matched shipping products, December 4

Three pinned Linux musl distributions ran in rotating order on CPU 12 with warm filesystem pages, fresh processes and no persistent prepared-program cache. The fixed baseline was `bc6a40dac`, the preceding distribution `7c5b67433`, and the candidate `4cdc73dff`. Laputa was `caabb670`. All 13 ordinary workload oracles passed on every repetition, including the complete plan digest. All 39 paired-product/workload memory reports passed. The host was busy. Small differences between adjacent releases remain inconclusive.

| Workload | Fixed median wall (ms) | Previous (ms) | Candidate (ms) | Candidate median peak RSS (KiB) |
|---|---:|---:|---:|---:|
| Minimal | 2.61 | 2.44 | 2.24 | 17,068 |
| PM help | 194.89 | 192.51 | 4.25 | 21,040 |
| Catalog, 92 packages | 835.72 | 789.20 | 806.31 | 99,832 |
| Complete world plan | 1,935.17 | 1,762.13 | 1,786.12 | 123,000 |
| Typed JSON, medium | 20.25 | 17.52 | 16.85 | 23,912 |
| File traversal, medium | 9.60 | 9.08 | 8.47 | 23,852 |
| Process spawning, medium | 11.03 | 10.63 | 10.19 | 22,060 |
| Named wc, large | 32.41 | 30.26 | 29.52 | 41,176 |
| Arithmetic inline | 202.49 | 162.62 | 162.51 | 21,680 |
| Arithmetic helper | 666.75 | 183.77 | 185.34 | 22,764 |
| Local binding and return | 769.90 | 584.43 | 586.12 | 22,764 |
| Nested helper | 1,026.85 | 565.94 | 562.59 | 22,764 |
| Higher-order helper | 1,447.69 | 1,134.26 | 1,109.57 | 22,824 |

Startup and PM help had 101 measured runs each. Their candidate wall p95 values were 2.38 and 5.45 ms. The other rows had seven measured runs per product. The ordinary arithmetic helper took 1.14× its inline equivalent. Catalog and world plan improved 1.04× and 1.08× over the fixed baseline. Their managed execution peaks fell from 109.51 to 25.12 MB and from 110.17 to 25.37 MB, respectively. Candidate cumulative execution allocations were 501.94 and 737.77 MB. The benchmark commit records first runs, per-repetition wall and CPU times, three RSS samples per product and workload, managed memory and preparation timings.

The full 92-package plan at Laputa `bd482bdc` retired 8.354 billion instructions with XSH distribution `14d379ccc`. The same binary and frozen inputs used 8.872 billion instructions with the original `caabb670` planner. Indexing dependents accounts for the first 0.290 billion, and computing canonical proof keys once removed a further 0.228 billion. Against the fixed campaign pair, the combined change reduced instructions from 10.084 billion and cumulative execution allocation from 1,006.00 to 722.20 MB. Every invocation reproduced the same 91,410 plan bytes and stdout. This comparison measures work and memory. The 3× elapsed-time target remains open.

Laputa `a10b22e7` validates a plan once when the CLI saves and renders it. The standalone writer and renderer each still validate their input. In the 92-package plan this removed one canonical digest and 92 node checks. Laputa `b392914c` then narrowed two private recipe path helpers to the repository root they read. Passing the whole catalog had caused 276 redundant argument traversals per plan. In a matched shipping work-count run, the fixed campaign pair retired 10.095 billion instructions, XSH `14d379ccc` with the single validation retired 7.820 billion and the same XSH with the narrower arguments retired 7.360 billion. Each plan matched all original bytes. The fixed and final pairs used 1,006.00 and 700.31 MB cumulative execution allocation. On eight workers a separate package fingerprint prototype used 7.6% more CPU and 8.5% more RSS than simplified serial execution. The planner keeps serial early failure in catalog order.

The historical warm rebuild on Laputa `f9b1245f` reused its two artifacts. Of 1.120 seconds instrumented process CPU at XSH `14d379ccc`, preparation used 1.105 seconds, including 855 ms checking, and execution used 14.35 ms. Preparation allocated 236.72 MB cumulatively with a 41.44 MB peak. Execution allocated 4.26 MB with a 0.49 MB peak. The five uninstrumented process CPU medians per product were 587 ms at the fixed baseline, 642 ms at `4cdc73dff` and 569 ms at `14d379ccc`. Their distributions overlapped on the busy host. This is a warm build with no proof or fetch work; retain the separate M1 two-fetch oracle.

Reusing checked source files for dynamic module invalidation at `5711ca1bd` reduced the catalog's managed peak from 25.12 to 22.07 MB and the world's from 25.37 to 22.31 MB. With 32 modules importing the same 128 KiB source, peak use fell from 5.18 to 1.07 MB. Each load continues to compare exact source bytes. Using the resolved index at frame entry (`23c44830e`) saved 1.9–2.4% of instructions in record-return, local-return, nested and higher-order helpers. Inline storage for the existing typed scalar evaluator (`b31db21f5`) removed 65,540 of 547,276 allocations in large typed JSON. Its managed peak stayed at 4,381,206 bytes and it retired 0.72% fewer instructions. Deep expressions spill to the heap.

On the 16 × 16 MiB balanced hash workload, eight workers retired 0.12% more instructions than one. Seven paired runs on eight contended physical cores gave 2.36× median speedup. Independent XSH processes started before the timer reached 2.43× with floating affinity and 4.51× when pinned to individual cores. Pinned, prestarted OpenSSL 3.5.9 workers reached 5.54× with warm files and 5.69× with memory blocks. Each invocation checked all sixteen ordered digests. Repeat the absolute scaling gate with eight available physical cores before changing scheduling policy.

Decoding ordinary assignment selectors once at `187d0caa5` removed 16,384 allocations from the 16,384-record direct XSH aggregate. The same output took 4.06% fewer verification-product instructions and 1.44 MB less cumulative execution allocation. For 1,024 indexed updates at depths 1, 4, 12 and 24, instruction counts fell 9.9–13.6%. At depths 4–24 the decoded pending selectors increased cumulative allocation by 1.5–2.1%. Measured execution peaks at each depth were unchanged. The AWK implementation and its separate comparator are unaffected by the benchmark design.

The companion aggregation run used the same shipping product, seven measured repetitions and identical input bytes for all four implementations. Each output passed the independent aggregate oracle.

| Records | Direct XSH | Direct Python | XSH-hosted AWK | BusyBox 1.38.0 awk applet |
|---:|---:|---:|---:|---:|
| 256 | 9.66 ms | 25.33 ms | 677.95 ms | 1.54 ms |
| 2,048 | 20.66 ms | 18.71 ms | 1,206.40 ms | 3.17 ms |
| 16,384 | 134.58 ms | 26.74 ms | 7,202.72 ms | 20.78 ms |

On 16,384 records, direct XSH allocated 29.26 MB cumulatively and peaked at 16,990 managed execution bytes. Its profile counted 16,384 field splits and integer parses. On the same 16,384 input rows, counting lines retired 89.6 million instructions, splitting and counting fields 211.8 million, splitting and summing the numeric column 396.7 million, and the complete grouped aggregate 754.4 million. Changing from one to 4,096 fixed-width group keys increased complete-loop instructions from 749.7 to 790.3 million. The next experiment targets the repeated cost of evaluating and assigning one map entry. Seven paired SHA-256 runs on physical cores 8–15 gave 2.27× balanced speedup (range 1.34–3.79×), 1.00× for small files and 1.02× for skewed files. Every ordered digest passed. Balanced scaling remains open.

At `1c934d3ca`, the 38-case profiler sweep passed both readiness checks and every output and report oracle. Median paired CPU overhead across cases was 5.35%; individual cases ranged from -4.92% to 22.54%. The 5% target remains open. The commit records each case and pair; an earlier busy-host `4cdc73dff` sweep is separate.

At `f6f7eb167`, the same 38-case sweep passed host readiness before and after, all output oracles, and all 228 full attribution reports. Median paired CPU overhead across cases was 3.74%, meeting the portfolio median target in this window. Thirteen case medians exceeded 5%; startup-trivial was highest at 21.29%. Per-case medians ranged from -4.94% to 21.29%. The commit retains every report and timing pair.

Running `xsht profile` through the ordinary script entry also reduced the
cost of profiling PM help. On the pinned distribution at `a54d01065`, median
CPU was 424 ms versus 589 ms at `e512ebfa4`. Seven paired ratios ranged from
0.647 to 0.798, with a median of 0.695. Both versions printed all 1,114 help
bytes and reported zero executed sites. The fresh-source ordinary `xsh` help
target is measured separately. Across all 38 frozen workloads, the median of the per-workload paired CPU overheads was 25.6% at `e512ebfa4` and 26.8% at `a54d01065`. Host contention prevents resolving the difference between those portfolio results. At shipping revision `4317c0348`, the same 38-case run measured 24.5% median CPU overhead. At `d18df1f23`, it measured 2.83% median CPU overhead and 3.09% median wall overhead. Twenty-five of 38 cases were within 5% CPU overhead. All reports validated, including the two expected zero-site cases. The next complete shipping run at `5ba819311` measured 16.45% median CPU overhead and 17.42% median wall overhead. Eight of 38 cases were within 5% CPU overhead. All 38 reports and workload oracles passed. The 5% routine profiling target remains open.

Building the dominant stack now visits each captured path once
(`8cc3e2f97`). On the 20,000-level self-recursion fixture, the complete
profiler process retired 642.5 million user instructions, down from 5.64
billion. Median CPU fell from 849 to 333 ms across seven pairs. Mutual
recursion retained all 20,001 alternating frames and used 636.7 million
instructions, down from 5.64 billion. The smaller 2,000-level self-recursion
case went from 120.9 to 70.8 million instructions.

The profiler retains up to 32,768 distinct call paths per evaluator. On a depth-19 branching script with 1,048,576 observed calls, the capped collector reported all site calls and marked the 1,015,808 omitted path calls explicitly. Across five matched runs, median peak RSS fell from 153,064 to 45,832 KiB. Catalog and world-plan profiles stayed complete, retained the same sites and edges, and changed whole-process retired instructions by less than 0.1%.

Profiler JSON output now streams as it is encoded and borrows repeated labels from the site table. For a 20,001-frame stack, the largest observed output write fell from 3,472,841 bytes to 8,285 bytes. Across three hardware-counter pairs, total instructions rose 0.12% for that stack. Whole-process peak RSS varied across repetitions. All 23 profiler CLI tests passed.

At distribution revision `5ba819311`, fresh-process median wall times against the campaign baseline were 4.01 versus 3.96 ms for the minimal script and 529 versus 535 ms for PM help. Catalog took 1.60 versus 1.81 s and the offline world plan 4.40 versus 4.56 s. Each of the seven measured plans and the first plan matched the original bytes. On the three large bulk cases, paired XSH/Python wall ratios were 1.67 for `wc`, 17.72 for numeric sort and 275.37 for AWK. XSH took 0.56 times the native utility's time on large `wc`. On eight physical cores, median SHA-256 speedup was 3.27× for uniform 16 MiB files, 0.98× for small files and 1.01× with a skewed input. The host was busy before and after the run.

Caching the source spelling used to label profiled calls saved 1.93% of total profiled instructions in the 200,000-call arithmetic helper and 0.81% in the higher-order variant. Profiled typed JSON, traversal and sorting moved less than 0.1%. Ordinary inline execution used 0.70% more instructions in this build. The runtime keeps the existing source lookup while profiler work concentrates on costs shared across workloads.

The December 3 serialized shipping window compared fixed baseline `bc6a40dac`, previous distribution `5ba819311`, and `5bb396b9c` with shared arguments, ordered record reads and static name lookup. Laputa `caabb670` used the frozen x86-64 seed. The offline world plan and stdout matched the original bytes. These are fresh-process median elapsed times on core 12. Minimal and help have 101 repetitions, the other rows seven. RSS is the median of three separate process measurements. Host readiness reported contention at both ends.

| Workload | Fixed baseline (ms) | Previous shipping (ms) | Candidate (ms) | Candidate RSS (MiB) |
|---|---:|---:|---:|---:|
| Minimal script | 4.03 | 3.71 | 3.23 | 16.9 |
| PM help | 474 | 477 | 474 | 100.2 |
| Catalog | 729 | 582 | 585 | 91.4 |
| World plan | 4,277 | 4,032 | 3,823 | 116.8 |
| Arithmetic helper | 1,143 | 410 | 383 | 21.1 |
| Inline arithmetic | 357 | 356 | 362 | 19.8 |
| Typed JSON, 2,048 records | 35.17 | 34.43 | 35.09 | 22.3 |
| Traversal, 256 files | 14.43 | 14.36 | 14.51 | 22.6 |
| Process launches, medium | 30.91 | 29.90 | 26.94 | 20.7 |
| Named line count, 16 MiB | 66.48 | 66.09 | 58.72 | 28.8 |

The same candidate removed the duplicate static name table and borrowed ordered record fields during comparison. Relative to the previous distribution, the 8,192-record minimum and maximum each went from 327,871 allocations to 82,142, and from 48.19 MB to 37.18 MB of traffic. Peak live execution memory stayed near 12.92 MB. Minimal startup retired 13.9% fewer user instructions in the full-project configuration. The argument formatting and argument-count controls retained their earlier allocation savings.

The 16,384-record aggregation took 207 ms in direct XSH, 35 ms in direct Python, 10.97 s in XSH-hosted AWK, and 31 ms in the BusyBox 1.38.0 AWK applet. All four read the same bytes and passed the same oracle on every run. All three input sizes and the CPU and elapsed distributions are in the checkpoint commit. On cores 8–15, balanced 16 MiB file hashes scaled 4.03× across eight workers. Small and skewed controls both measured 1.00×. The 3× application latency and 6× balanced scaling targets remain open in this window. A second seven-pair control on the same physical cores measured balanced speedups of 2.88× for `par-map`, 4.07× for independently launched XSH hash processes and 5.08× for BusyBox `sha256sum` processes. Their eight-worker elapsed medians were 130, 119 and 479 ms respectively. The tools have different single-worker throughput. The skewed `par-map` control again measured about 1×. These controls give no basis for a scheduler rewrite.

At `e3da64944`, calls share script arguments and reuse the checked element type of each immutable argument list. In 4,096 calls with 128 words, a formatting helper used 53.6% of its prior CPU and its execution allocation traffic fell from 18.51 to 1.74 MB. A helper reading `args.len()` used 54.4% and allocated 0.58 MB, down from 17.51 MB. Managed execution peak rose about 4.5 KB for both. At zero words the five paired CPU trials showed no clear change. All 132 integrated module, script-path, trace, CLI, argument and signal checks passed, alongside 43 forced-frame checks. The five world-plan pairs produced identical plan bytes and the 92-package catalog matched throughout.

The declarative CLI interface at `4cdc73dff` lets an exact custom-help request check the entry's local declarations before loading command implementations. On the original Laputa `caabb670` package manager, the pinned distribution ran root help in 3.18 ms median and 3.80 ms p95, down from 139.27 ms median. Plan help went from 135.08 ms to 3.09 ms median. These are 31 interleaved fresh-process pairs on core 12. Root help retired 12.80 million user instructions, down from 989.38 million. All 23 declared help responses matched. A complete check and ordinary execution still diagnosed the tested invalid implementations before effects. Generated help, imported interface dependencies and ambiguous local names have dedicated coverage. Five offline plans matched the original bytes. The larger shared shipping window repeats the root-help target alongside the primary workloads.

At `14d379ccc`, the loader reuses the parsed root when a help request needs ordinary preparation. Against shipping `4cdc73dff`, median retired user instructions fell 8.3% for `wc --help`, 8.4% for `sort --help`, and 7.0% for `ls --help`. Root package-manager help fell from 12.81 to 11.81 million instructions. The `sort` and `ls` version controls each moved less than 0.01%. All 23 package-manager help responses still matched. Host contention limits elapsed-time comparisons in this repeat.

The shipping decoder at `7c5b67433` reads verified execution operands directly from the instruction store. Compared with `5bb396b9c`, the median paired user-instruction count fell 18.4% for inline arithmetic, 9.1% for its helper, 11.2% for typed JSON, 10.8% for numeric sort, 2.3% for catalog, and 6.3% for world planning. The paired CPU reductions for JSON, sort and world were 14.4%, 9.0% and 6.5%. Package-manager help instructions moved less than 0.1%. Output and plan bytes matched throughout. These changes keep the existing verified representation and apply to ordinary execution across the measured formulations.

The broader helper comparison at shipping revision `5ba819311` measured each formulation at 20,000 and 200,000 iterations. On the larger input, a local binding and explicit return cost 2.73× the equivalent expression helper, nested helpers 2.59×, and passing the helper as a typed argument 5.36×. Local and imported forms of the same constrained generic were within 2.3% of one another, while the generic cost 1.95× the concrete record helper. At 31 scalar-plan steps the helper cost 0.59× its inline form. At 33 steps it cost 2.27×. Separate call-site profiles confirmed the execution routes. The nested form added about 3 KB of managed allocation traffic, while the higher-order form added 260.8 MB. Several distinct costs remain. Reusing the active frame’s function identity for capture handling and return reduced nested-helper instructions by 2.5% and typed callback instructions by 1.8%. The direct arithmetic instruction control was unchanged. Caching the checked target signature in the callable-membership comparison left the typed callback's 4,000,187 allocations and 260.82 MB of traffic unchanged. We rejected that cache. Allocation stacks on the same program instead identified repeated parameter-schema and expression-type decoding during indirect argument handling.

Reproduce the helper and parallel cases with `xsh dev/performance/cli/abstraction.xsh -- --repeats 5 --size 200000 --xsh XSH --xsht XSHT` and `taskset -c 0-7 xsh dev/performance/par_map.xsh -- --artifact-hashes uniform --repeats 7 --xsh XSH`. Repeat with the small and skewed shapes. For AWK attribution generate `core-awk-medium` with `dev.performance.core_cases.prepare_case`, set `XSH_MODULE_PATH` to the selected revision's core directory, and run `xsht profile --quiet --json REPORT` with the generated workload's script and arguments. Compare the `input` site with 6,144 calls. For catalog and plan memory run `xsht runtime-stats` with the same arguments as `bench/catalog.xsh` and `pm.xsh -- repo plan --repo . --all --target x86_64-linux-musl --output PLAN` from the Laputa root. The standalone process RSS check uses `/usr/bin/time -v` around the corresponding xsh command.

For the first combined pinned distribution (`1efbdb590` versus `bc6a40dac`), five interleaved process pairs per case verified the original 15 core outputs, exit statuses and working-directory effects. Median paired candidate/baseline CPU ratios for small, medium and large inputs were wc 0.932/0.868/0.685, sort 1.001/0.934/0.760, AWK 0.877/0.712/0.671, traversal 0.976/1.023/0.923, and JSON 0.945/0.938/0.945. Contention was substantial. Large AWK ranged from 0.605 to 1.112. Use the per-case spreads in this checkpoint's commit for comparisons. The baseline and candidate must each use their matching core sources.

At `161b711e2`, sorting records with fields already in name order stopped
allocating temporary field vectors for each comparison. On the 16,384-row
numeric sort, `sort_records` made 901,380 allocations, down from 1,404,354.
Whole-process user instructions fell from 3.577 billion to 3.462 billion
across five paired runs (3.22%). Wide and nested record workloads showed
larger instruction reductions. Mixed and unordered internal records passed the
ordering oracle. Timing on the reference host was inconclusive.

Two supplemental workloads exposed gains that the registered cases do not exercise. At `f2b13cd60`, ASCII `wc -w` used 12.88× less CPU for 49,152 bytes and 32.81× less for 196,608 bytes (five alternating pairs). The 49,152-byte case allocated 67,796 bytes in `count_data`, down from 13,834,844. At `6a03969e9`, classifying AWK fields on first read cut median paired CPU by 13%, 26% and 36% across 256, 2,048 and 8,192 selective 64-column records. The 512-row all-field control had a 9% higher median within a wide spread. Commits `f2b13cd60` and `2cc967a99` give the fixtures and oracles.

In the offline world plan, a four-worker prototype for per-package input fingerprints produced identical plan bytes but increased median CPU from 2.99 to 3.32 s. Paired wall ratios ranged from 0.805 to 1.028. Of 128,238,539 file bytes hashed in 1,372 calls, repeated paths accounted for only 68,310 bytes. Further catalog work targets repeated preparation of imported XSH code. A separate guard before escaping canonical fingerprint fields reduced allocations in that helper from 669,237 to 148,762 over 14,871 calls. Its five end-to-end world-plan CPU ratios ranged from 0.967 to 1.009, so the package manager retains the simpler encoder.

On pinned distributions `bc6a40dac` and `f9f19a20c`, all 15 registered core workloads passed their output and filesystem checks. Large AWK used a median 0.543× baseline CPU across five pairs (0.486–0.580), with medians of 28.55 and 16.39 s. Medium AWK used 0.621× baseline CPU (0.576–0.636). On the same busy host, matched catalog and world-plan median wall times were 1.475 → 1.379 s and 4.590 → 4.153 s. The catalog validated all 92 packages and the plan bytes matched. Fresh-process PM help was 510 → 509 ms median over 101 pairs. This checkpoint predates the later AWK field and reader changes.

At shipping revision `4317c0348`, the 200,000-call arithmetic helper used 41.2% of baseline CPU across seven paired trials (39.6–49.1%). Direct arithmetic used 102.0% (95.3–122.0%), bringing the helper/direct ratio from 3.44 to 1.38. The imported/local helper ratio was 1.005 and the generic/monomorphic ratio was 0.917. On the busy host, PM help took 376 ms median and 507 ms p95. Catalog and world-plan median wall times were 0.997 and 3.733 s. Large wc, sort and AWK used 1.69, 18.72 and 342.11 times the Python comparator CPU, respectively. On eight pinned cores, median speedups for uniform, small and skewed file hashes were 2.95×, 1.05× and 0.99×.

The pinned distribution at `d18df1f23` used 53.4% of campaign-baseline CPU on the registered 16,384-record AWK command (five paired ratios, 43.7–65.9%). The 200,000-call arithmetic helper used 36.0% of baseline CPU and took 1.206× the equivalent inline wall time across seven pairs. The import and generic ratios were 0.972 and 0.954. On the same busy host, catalog validation took 0.853 s median, and the identical offline plan took 2.718 s. Fresh PM help took 434 ms median and 509 ms p95 over 101 pairs. The commit records all 15 core cases and both helper sizes.

For the 16-file uniform hash workload on eight distinct physical cores, eight XSH workers achieved 2.72× median speedup, eight independent XSH processes achieved 3.14×, and eight native checksum processes achieved 4.89× on the busy host. In a separate complete XSH profile, parent setup and thread launch took 2.08 ms of a 92.21 ms parallel stage. The later quiet December 4 window reached the sixfold target on cores 8–15.

Combining two checker walks over function bodies saved 0.14% of user instructions on package-manager help, 1.02% on catalog and 0.33% on world planning. Help and catalog median CPU moved by less than 0.5%. We kept the existing checker traversal and shifted preparation work to the command interface. The experiment passed 197 native inference tests and 11 focused Rust tests.

A rejected PM entrypoint experiment replaced the static CLI import with a checked dynamic interface per command. Fresh help fell from 296 ms to 49 ms median across 101 pairs on the same shipping binary. Across seven paired offline world plans the median candidate took 9.2% longer, and help accepted an invalid body that the static entry rejected before execution. The candidate used unchanged package inputs and produced identical plan bytes. It does not qualify the fresh-source target. The experiment also exposed a measurement bug: the three observation tools now preserve the invoked script path, including in workers (`b04c370da`). With the fix, the observed world plan from an unrelated working directory matched the ordinary plan byte for byte. A follow-up at `09d6dc00d` restores the same operand in dynamically loaded module initializers. All four entry points printed the original relative symlink spelling, and the cache, failure, reload and trace-limit controls passed.

A follow-up moved only the world-plan implementation and its nine actual module dependencies behind a checked dynamic interface. Across 101 interleaved trials, root help fell from 367 ms to 59 ms. Deferring even the CLI error constructor brought help to 55 ms. The same seven world plans took 4.04 s, 4.10 s and 4.13 s respectively. The lightest entry reduced world instructions from 9.80 to 9.40 billion but raised peak live execution allocations from 25.4 to 37.3 MB. All 23 help texts, five typed usage errors and the plan bytes matched. The application restructuring remains an experiment. The language-level interface experiment uses the original package manager.

At `1635c293c`, sharing previously checked imports removed another 99.65 MB of allocation traffic on both the real catalog and world plan. The existing checks, all 92 names and the plan bytes were preserved. At `88210e5a4`, `wc -l` counted stdin in bounded chunks. On 32 MiB of binary input, median peak RSS fell from 127,668 to 29,632 KiB when piped and from 127,680 to 27,612 KiB with file stdin. Commit `88210e5a4` records the fresh-process pairs and independent newline oracle.

At `4f56fdea2`, dynamic module preparation projects imported checker facts
directly from their owners. Compared with `2f14c1c7d`, this removed 11.95 MB
of allocation traffic from both catalog and world-plan execution. Catalog
checking allocated 202.74 MB, down from 214.69 MB, for the same 105 fresh
entry checks. On five matched Linux process pairs, median retired user
instructions fell 2.98% for catalog and 1.04% for the world plan. The latter
still produced the same 92-package plan bytes.

At `e4ca5b26d`, defers retain only mutable bindings visible at the capture point. On the 614-body PM help check, checker allocation traffic fell from 214.44 to 206.85 MB. The integrated Linux gate passed its checker, loader, bundle and defer cases. At `a0eefd744`, 128 AWK array traversals following churn with 16 live keys allocated 16.88 MB, down from 97.94 MB before the sparse traversal change. All five ordinary rolling-report pairs favored the change, with a median CPU ratio of 0.839 and a range of 0.739–0.984.

The evaluator now constructs split strings directly in their destination list (`e7d49f756`). Across 8,192 eight-field splits, allocation traffic fell from 12.00 to 8.33 MB. Splitting a 64-column Unicode row through both `split` and `fields` used 79.17 MB, down from 137.89 MB. Registered large sort used 203.43 MB, down from 207.89 MB. Seven native cases, the Rust text helper test and a separate 400 KB Unicode input matched the reference.

Named `wc --lines` now streams its input (`e73093d33`). Across five matched processes per size, median peak RSS on the registered 16 MiB file fell from 48,012 to 35,212 KiB. At 32 and 64 MiB it stayed near 35,250 KiB while the prior implementation reached 64,396 and 97,164 KiB. The 64 MiB command used a median 0.830× the prior CPU (range 0.776–0.853). Its cumulative allocation traffic rose from 67.3 to 136.1 MB. The registered small and medium files showed no CPU improvement.

The combined AWK changes at `e2e6ba280` preserved the registered 16,384-record output and reduced allocation traffic in `run_machine` from 2.387 GB to 2.035 GB. The same 32,768 assignment-target lookups allocated 180.85 MB, down from 476.68 MB. Five paired whole-process CPU ratios ranged from 0.840 to 0.937 with a median of 0.912 on a busy host. On a separate 512-record, 64-column input, default whitespace splitting alone reduced allocation traffic from 68.12 MB to 4.13 MB. Commits `e4e24f2ea` and `aff5e61bb` give the fixtures, formatting and separator controls.

A prototype that returned literal-separated records directly from the AWK reader passed 78 affected cases. On the registered large aggregation it reduced allocation traffic by 0.49%, and five paired CPU ratios ranged from 0.957 to 1.027. The existing reader stays in use.

AWK reads a long record with a one-character literal separator in pieces and joins it once (`025a97de2`). At 1, 4 and 16 MiB per record, allocation traffic in `read_record` fell from 32.56, 431.47 and 6,556.92 MB to 7.87, 30.60 and 121.54 MB. The largest file took the same 258 buffer fills on both versions. All 365 AWK and BusyBox cases passed.

AWK record splitting now stops at the first nonempty regex separator. With 1,024 copies of `item::` and `RS=":+"`, the same 1,025 matcher calls allocated 19.09 MB, down from 1,882.69 MB. Allocation traffic in the whole interpreter fell from 2,053.48 to 174.40 MB. With direct field storage, 512 records of 64 columns allocated 7.99 MB in field construction, down from 22.67 MB. All 366 native and BusyBox cases passed on the combined change, alongside 16 independent separator controls.

At `293bf75a4`, AWK extracts substrings, formatted prefixes and fixed-width ASCII fields without materializing a string per character. On 16 long ASCII records, interpreter allocation traffic fell from 67.00 to 7.76 MB and median whole-process CPU fell 10.5% across six pairs. When storing two-character slices from 512 separate 16 KiB records, managed peak fell from 3.57 to 1.10 MB. All 366 native and BusyBox cases passed.

String slices now seek from the requested end of their UTF-8 view (`ba7f03b02`). Across 200 slices of a 2.5 MiB mixed-Unicode string, median whole-process CPU fell 72% for a three-scalar prefix and about 98% for open-tail and negative-end slices. A short-string control changed by less than 1% in instructions. Six paired process trials and 845 normalized ranges in both frame modes covered the change.

At `7d8335e30`, `group-by` and `unique-by` index positions for scalar keys and retain first-seen order. Across five paired runs on 8,192 input records with 7,919 distinct keys, integer grouping used 29.5% of the previous CPU and string deduplication used 14.5%. Four integer groups used 100.2%. Peak execution memory for string deduplication remained 5.59 MB while allocation traffic grew from 19.42 to 20.50 MB. The 41 list, stream, floating-point, dynamic-key and pstree controls passed on ordinary and forced frames.

At `11204760c`, `sort -u` uses the original bytes to identify identical input records. Across five alternating pairs with 8,192 rows and 7,879 distinct values, median paired CPU fell 88.8% (range 87.4–90.0%). Execution allocated 45.47 MB, down from 673.63 MB. Binary reverse sorting with NUL delimiters used 15.8% less CPU at 512 rows. Four-key input, numeric-key sorting and ordinary sorting showed no clear CPU change. All 122 sort cases passed. The registered bulk-sort workload uses numeric field ordering and is measured separately.

A follow-up kept only the numeric key and UTF-8 text during sorting, then rebuilt the output records. On the registered 16,384-row numeric sort, execution allocated 215.95 MB versus 203.45 MB with the original records. The five candidate/base CPU ratios were 1.042–1.138. Keep the original records.

On 8,192 newline-terminated records, POSIX byte matching at `0603e0102` allocated 8.88 MB, down from 346.36 MB. The whole script used 55% less CPU across six alternating pairs (candidate/baseline range 0.438–0.466). With one additional matching line, `grep -c matched` returned 1 on both versions and used 14% less CPU (range 0.816–0.925). The same five byte searches in grep allocated 18.85 MB, down from 693.93 MB.

The signed-integer call plan at `4ff991c5e` reduced the registered 200,000-call helper's CPU to 45.1% of its prior cost (seven paired ratios, 41.2–45.9%). Helper/direct fell from 2.888× to 1.345×. The ordinary generic call did not share in that reduction. A 1.1× ratio at the same direct-form median would require saving roughly another 170 ns per call. Forced-frame, error, signal and proof checks are recorded with the implementation. Final distribution qualification remains open.

In `25c128fe5`, a generic projection whose verified arguments and return are
all `Int` can reuse that same call boundary. At 200,000 iterations the generic
identity helper used 46.2% of its previous CPU (seven paired ratios,
43.5–47.9%). It went from 2.458× to 1.107× its direct expression. Ground
arithmetic on the same builds measured 1.002× its former cost. Calls whose
type arguments or runtime obligations remain open keep the ordinary frame.

Updating an exclusively owned integer binding now requires one lookup. Across three pinned hardware-counter pairs at 200,000 iterations, the static arithmetic helper retired 2.004 billion instructions, down from 2.257 billion, and the generic identity retired 1.876 billion, down from 2.131 billion. Direct arithmetic stayed at 1.690 billion. A held-out while loop also improved, and a list assignment used 0.2% more instructions. Commit `fdb480e91` records the fixtures and snapshot checks. On seven alternating pairs at 200,000 iterations, median helper CPU fell 10.1% (range 5.5–16.5%). Median paired helper/direct CPU ratios were 1.271 before and 1.217 after. The helper target is based on elapsed runtime.

At `6f388bbd8`, calling an integer helper 20,000 times with 128 command-line words allocated 14,033 execution bytes, down from 81,934,033. Fresh-process CPU fell 76% across six pairs (candidate/baseline range 0.193–0.320). With 16 words the reduction was 30%. A byte-oriented main using 128 arguments allocated 163.72 MB, down from 327.40 MB, and used 44% less CPU. The ordinary and forced-frame products preserved raw non-UTF-8 input, signal snapshots, checked errors and all 20,000 observed calls.

At `09b976ff1`, scalar calls reuse an already synchronized root snapshot. In a 4,096-call loop with 64 or 256 live root bindings, retired instructions fell 17.4% and 14.5%. Median process CPU fell 12.7% and 8.6% across six paired trials. The equivalent inline loop changed by less than 0.1% in retired instructions. The commit records the observed, forced-frame and signal checks.

At `e7770a882`, synchronized mutable root paths retain their existing byte snapshot across calls. For 3,000 calls with a 130-byte path, managed allocation traffic fell from 804 KB to 23 KB. A synthetic 65,538-byte path value fell from 394.76 MB to 1.00 MB. The byte comparison still scans the path, and the latter case showed no clear process CPU change. Both frame modes passed the 17 capture, publication and signal cases.

A separate four-worker experiment loaded the 92 package recipes concurrently. Across seven interleaved process pairs the median wall-time ratio was 0.368 (range 0.202–1.941), and median peak RSS rose from 100,720 to 129,788 KiB. A legal metapackage initializer that wrote a file followed by one that read it succeeded in the ordinary catalog and failed under parallel loading. Keep initialization ordered. Only independently verified preparation is eligible for concurrency, with live resolution and content checked at use.

<a id="dynamic-import-cache-identity"></a>

The dynamic import cache now revalidates import resolution before reuse
(`c05754ced`). A prepared module records each import edge: importer, `use`
path, selected candidate, the identity of the descriptor actually read and the
bytes of a regular source. Lookup replays the candidate search with metadata
only: earlier candidates must still be absent, regular sources must read to the
same bytes, and non-regular sources must keep their identity without being
opened. One per-load read memo serves lookup, preparation and the workspace
stale retry, so a one-writer FIFO is read once and bytes are never attributed
to a replacement installed during the read. `tests/runtime/module_resolution.rs`
covers cold, cached, stale, hot, nested, replaced and recreated FIFOs, fallback
after deletion and an unreadable preferred candidate;
`tests/xsh/dynamic-module-imports.xsh` covers identical bytes with different
relative imports through a copy and a symlink. Preparation reuse may be
extended on top of this identity.

### December 4 integrated primary window

The fixed `bc6a40dac` distribution, immediate predecessor `4cdc73dff`, and integrated `1c934d3ca` products completed one matched 13-case window. Host-wide readiness passed before and after on CPUs 0–31. Sampling used CPU12 with sibling CPU28 reserved. Every process passed its exact output, status, stderr and working-directory oracle. World-plan outputs, including RSS and runtime-stats runs, matched the pinned digest.

Each cell gives wall median and range in seconds for repeated samples, excluding the first `rep=0` process. The two cold-start rows have 101 repetitions and show nearest-rank p95. Other rows have seven repetitions. Per-process CPU, RSS, managed counters and raw samples are recorded in the durable commit message.

| Case | n | Fixed wall median [min, max]; p95 | Previous wall median [min, max]; p95 | Candidate wall median [min, max]; p95 |
|---|---:|---:|---:|---:|
| minimal | 101 | 0.000884 [0.000866, 0.002747]; 0.000932 | 0.000831 [0.000815, 0.001468]; 0.000899 | 0.000786 [0.000773, 0.000935]; 0.000839 |
| pm-help | 101 | 0.128759 [0.126749, 0.132544]; 0.130236 | 0.002854 [0.002431, 0.003486]; 0.003288 | 0.002958 [0.002375, 0.003343]; 0.003051 |
| catalog | 7 | 0.403141 [0.398493, 0.413848]; — | 0.342486 [0.340133, 0.350859]; — | 0.341561 [0.339313, 0.344961]; — |
| world | 7 | 1.015503 [1.004875, 1.018366]; — | 0.882672 [0.880244, 0.894296]; — | 0.882805 [0.878408, 0.887635]; — |
| core-json-medium | 7 | 0.009835 [0.009805, 0.010730]; — | 0.008645 [0.008490, 0.009667]; — | 0.008572 [0.008459, 0.008860]; — |
| inline | 7 | 0.099632 [0.098419, 0.100834]; — | 0.080526 [0.079997, 0.081399]; — | 0.077728 [0.077175, 0.078889]; — |
| inline-b | 7 | 0.351973 [0.351012, 0.361605]; — | 0.100651 [0.099088, 0.104064]; — | 0.098013 [0.096864, 0.103832]; — |
| higher-order | 7 | 0.689535 [0.681839, 0.691571]; — | 0.532874 [0.527571, 0.536796]; — | 0.504834 [0.502024, 0.506615]; — |
| local-return | 7 | 0.367954 [0.362836, 0.372584]; — | 0.284323 [0.281990, 0.286057]; — | 0.281962 [0.279492, 0.287711]; — |
| nested | 7 | 0.505554 [0.503146, 0.513906]; — | 0.272506 [0.270318, 0.277171]; — | 0.275077 [0.273653, 0.277243]; — |
| core-traversal-medium | 7 | 0.004652 [0.004464, 0.005358]; — | 0.004394 [0.004254, 0.005157]; — | 0.004326 [0.004256, 0.004622]; — |
| core-spawn-medium | 7 | 0.006059 [0.005993, 0.006867]; — | 0.005896 [0.005806, 0.006535]; — | 0.005827 [0.005756, 0.006634]; — |
| core-wc-large | 7 | 0.020478 [0.019634, 0.020662]; — | 0.018999 [0.018674, 0.019180]; — | 0.018563 [0.018287, 0.018732]; — |

The fixed binaries are pinned by SHA-256 in the commit message. The complete sample sequence and per-product identities accompany the summary.

### December 4 compression baseline

The pinned XSH `1c934d3ca` distribution and Bun 1.4.6 completed the five-file gzip and zstd corpus on CPU 12. Both host readiness checks passed. Each row has one warmup, seven alternating process pairs, three RSS samples, and independent decode and header validation. The benchmark selects levels on the three tuning files, then evaluates the two held-out files. Commit `4666f7415` includes the per-file table, every raw sample, effective headers and the command to restore them.

Both products selected gzip level 6 and zstd level 1. Gzip level 1 exceeded the size budget for both products on the tiny recipe and Mesa tar, and for XSH on mixed logs. Every selected level met the budgets on both held-out files.

The largest XSH wall-time loss was Mesa tar gzip level 9: 66.639 ms versus Bun’s 48.336 ms, with a paired median ratio of 1.379 and range 1.352–1.448. This is not the selected level. On mixed logs, six repeated gzip level 6 file compressions took 54.879 ms versus 43.581 ms, with paired median ratio 1.268 and range 1.200–1.306. The median warm operation took 8.406 ms versus 4.930 ms. On the held-out already-compressed Mesa bundle, gzip level 6 took 24.680 ms versus 20.718 ms, with paired median ratio 1.217 and range 1.146–1.285. These losses identify gzip backend and repeated-operation work for investigation.

Adding gzip levels 4 and 5 on a quiet CPU 12 window confirmed the choices seen in the earlier busy-host diagnostic. Both readiness checks returned 0. All 50 parity cases and 294 timed observations passed, with seven fresh processes per row. Under the 105% reference-size budget plus 32 bytes per file, XSH selected level 5 and Bun selected level 4. The summed tuning medians fell from 54.284 to 45.026 ms for XSH and from 80.045 to 76.063 ms for Bun against each product's level 6.

| Fixture | Set | Budget B | XSH 5 bytes and median wall ms [min, max] | Bun 4 bytes and median wall ms [min, max] |
|---|---|---:|---:|---:|
| Tiny recipe | Tuning | 434 | 382 / 4.095 [3.934, 4.855] | 385 / 15.665 [15.528, 16.748] |
| Mixed logs | Tuning | 326,568 | 300,605 / 12.986 [12.244, 13.218] | 262,989 / 19.685 [19.450, 21.405] |
| Mesa tar prefix | Tuning | 447,908 | 437,262 / 27.945 [27.277, 29.557] | 442,772 / 40.713 [39.431, 41.586] |
| Source package | Held out | 363,722 | 347,199 / 9.963 [9.802, 10.454] | 342,884 / 17.091 [16.616, 17.725] |
| Already-compressed Mesa | Held out | 1,627,198 | 1,549,689 / 27.296 [27.042, 29.286] | 1,549,547 / 21.377 [20.317, 21.957] |

On the Mesa tar prefix, XSH saved 7.590 ms and used 10,855 more bytes relative to its level 6. Bun saved 3.133 ms and used 30,470 more bytes. Both selected levels fit both holdout budgets. On already-compressed Mesa, the paired XSH/Bun median was 1.283 (1.256–1.379). The [restoration commands](../dev/performance/compression/README.md#restore-the-quiet-gzip-expansion) recover the full table and ledger.

The separate replay of published package contents used a zero-growth budget and selected XSH level 6. In that busy-host diagnostic, XSH gzip 5 used 14% less CPU for CMake and 17.5% less for XSH at 0.23% and 0.29% more bytes. Level 5 changes Laputa’s encoding fingerprint and hence every payload key. Level 6 is the XSH and PM gzip default. Commit `aca649d5b` contains the diagnostic and publication ledgers, replay commands and independently checked tar metadata.

The shared archive backend probe measures compressor setup, first and warmed operations separately. Reused zstd encoder contexts grew from 5,280 bytes to 1.37, 3.66, 5.50 and 15.46 MB at levels 1, 3, 6 and 9. Keeping a high-level context resident carries a material per-worker cost. The gzip decoder kept its 64 KiB buffer after 8 KiB helped the tiny case but cost 18–24% on large inputs. A native zlib-ng 2.3.3 experiment produced byte-identical gzip for all 15 fixture/level combinations, left mixed logs at 300,716 bytes and increased warm Mesa gzip-9 time by 6.7%. Both experiments ran on a busy host. The shared backend and CLI still enforce checksums, multi-member gzip and atomic publication. The [backend driver](../crates/xsh-archive/examples/README.md) gives the build, reproduction and raw-data commands.

A bounded short-file zstd window-cap experiment was rejected because a stale positive size hint grew held-out output by 7.74% without repeatable memory or instruction benefit; the commit introducing this sentence embeds the patch, exact inputs, raw samples and reproduction commands under the `ZSTD-WINDOW-HINT-EVIDENCE-TAR-GZIP-BASE64` marker.

The distinct-image catalog experiment reused 79 imported functions across 14 verified prefix matches in each full workload. Catalog and world still prepared and initialized all 105 recipes. Catalog retired 0.094% fewer instructions and world 0.248% fewer, while both allocated 3.40 MB more and grew peak live memory by 0.984 MB. XSH retains the existing preparation path for these dynamic modules.


### Original campaign sequence

The [next performance checkpoint](#next-performance-checkpoint) sets the current order of work. The original sequence below records the measurement and acceptance requirements.

1. **Repair the measurements.** Reproduce each remaining defect on integrated products and qualify the parked repairs in **Status**. Use focused negative controls for lost profile, trace or coverage observations during dynamic initialization, including errors, reuse and reload. Check output, progress, status and profile for every M1 repetition and retain every report. Mutate a nonfinal repetition. Reject malformed attribution. Make incomplete or incomparable observations inconclusive, and distinguish missing child observations from unexecuted code. Run timed adapters against mutations of every condition their matrix oracle claims.
2. **Freeze the portfolio before tuning.** Register inputs, sizes, held-out corpus cases, comparators and oracles in the existing [workload matrix](../dev/performance/MATRIX.md). Keep the original cases when adding new ones. Include imported CLI preparation, text pipelines and utilities, JSON, filesystem processing, ordinary abstractions, graph reuse and invalidation, uniform, skewed, nested and small parallel tasks, and long-running resource use. Exercise small, realistic and demanding sizes. Compare output, diagnostics, effects, ordering and cleanup.
3. **Measure the baseline.** Use the [baseline commands](TESTING.md#performance-baseline) and Laputa registry. The second real operation, `pm-catalog`, loads the production x86_64-musl package catalog without a package build. Freeze its expected package inventory as well as the offline world plan. Verify substantial XSH cost in both operations through `xsht` before tuning. Record absolute wall time, tail latency, throughput, allocation traffic, peak retained bytes and RSS separately where applicable. Control filesystem warmth. Report first run, cache hit, cache miss, source edit, dependency edit, invalidation failures and explicitly precompiled runs separately. Authenticate prepared artifacts to all relevant inputs and semantics.
4. **Pursue XSH-191 early.** Reproduce the helper/direct gap on runtime-varying inputs at multiple sizes. Investigate typed scalar value forms together with the verifier and certificate. Exercise scalar and record helpers, imports, generics, argument and return positions, nested calls, recursion, callbacks and pipeline stages. Check early returns, errors, overflow and cleanup. Report eliminated, surviving and higher-order calls separately and track absolute direct-form time. Look for repeated publication, materialization, validation, decoding and ownership work. Keep meaningful XSH implementations in the portfolio. Benchmark-specific recognition, external utilities or Rust rewrites of fixtures cannot qualify a language gain.
5. **Integrate and keep measuring.** For each experiment record the measured cost, proposed cause, mechanism, semantic impact, before/after wall time and memory, correctness evidence and integration result. Use uninstrumented, interleaved runs for speed claims, with readiness immediately before and after. Apply focused edit/change gates and affected scenarios at checkpoints. Full qualification stays at its manual milestone. Push verified improvements and retire superseded machinery after migration. Continue against the dominant measured cost.

### Redesign and evidence requirements

The campaign may change IR, instruction encoding, value and frame representation, specialization, inlining, escape analysis, checker facts, elaboration, module interfaces and preparation timing. It may redesign pipelines, closure ownership, worker reuse, scheduling, backpressure and standard-library interfaces. Verified caches, AOT, JIT, SIMD and small audited unsafe hot paths are eligible. Compare major backend, cache and scheduler alternatives on startup, memory, product size, maintenance and portability.

Preserve observable behavior by default. A measured redesign may change the language contract under this directive. Assess corpus use, specify the change, migrate XSH and Laputa, update tests and provide diagnostics or automated migration where useful. Keep a separate comparison of equivalent useful work. Preserve capability enforcement, rejection of invalid programs, failure reporting and resource cleanup. Lazy module preparation needs a self-contained interface that accounts for body-derived requirements. A streaming parallel primitive needs explicit ordering, effects, failure selection, cancellation and cleanup. Bound in-flight work and measure first result, throughput, cancellation latency and memory scaling separately from retained output.

Use focused proofs and production comparisons for affected typed IR, specialization, module contracts, ownership, cleanup, scheduling and profiler accounting. Prototypes may precede proof integration. Integration requires the affected trust boundary to hold, including its negative cases, without new admissions or weakened rejection properties.

Extend `xsht` where attribution is missing. Include entry preparation, dynamic initialization and optimized or fused routes on their ordinary execution paths. Report worker work, blocking, overlap, opaque regions, allocation, retention and buffering. Bound profiler memory and report truncation. Document precision, overhead and completeness by mode. Label aggregate hot paths as such. A critical-path claim requires dependency and timing evidence.

Publish every fixed row at each checkpoint with absolute baseline and candidate results, comparisons, met, missed or unmeasured status, real-workload regressions, startup and memory tradeoffs, migrations, the limiting cost and the next experiment it motivates. Keep missed targets open. If a target appears unattainable, demonstrate the limiting mechanism and compare alternatives. Historical measurements below remain context.

### Historical slice record

Moved from Status at the 2026-11-28 pause; newest summaries first in each list.

- Reopened slices (2026-11-27, `pm --help` instructions, 3 interleaved runs, each with an unchanged world plan digest, byte-identical `xsht check` over tests, core, examples and Laputa, and a green `cargo dev gate`): lexer token ends kept instead of rescanning, -1.71% (`3a3e5bfad`); return-inference references shared per source, -1.36% (`1cf5fc139`); builder statement spans in a vector, -0.85% (`65d7b9cc6`); import alias owners memoized per lowering pass, -0.34% (`4277c5b65`); stream return summaries copy-on-write, -0.63% (`6456e3d27`); builtin error-family variant tables shared between checkers, -0.81% (`3a2aa6d35`); qualified names built without `format!` and the unnarrowed-union message formatted only for unions, -0.53% (`7488bdf02`); a verifier table insert with one lookup, -0.003% (`c930375ab`). SQL1 integration adds +0.21% (one more standard module, receiver and error family registered per checker). Measured and rejected: inserting module facts one at a time instead of `BTreeMap::append` (+0.6%).
- **Landed (2026-11-27):** SQL1, the `sqlite` standard library, integrated at `09bff6d96` after the full `cargo dev test linux` suite passed (cargo 3182 lib and 168 xsht integration tests, 15,453 native tests, split resource tests); see its campaign section. Adding `SqliteDb.close` means a receiver whose only use before assignment is `.close()` is no longer inferred from the method name; `core/sort.xsh` now annotates that variable.
- Earlier close record: M1, M2, B1, O1, O2, F6 and L2 pass; O4/XSH-191, S9 and `infer_proc_return` are parked with their causes below. B1b recorded Laputa's nine registry rows on 2026-11-24 in [performance baseline](TESTING.md#performance-baseline), every oracle passing and every scenario median within its anchor tolerance, but as busy-host observations during the openorange cutover (owner, 2026-11-24). The scenario rows time the Laputa seed's `xsh` (XSH `c8b46f54`), so XSH gains reach them only after a seed rebuild.
- B1 `1893ad502`: quiet-host baselines at `706a9c4b` in [performance baseline](TESTING.md#performance-baseline) for every XSH-side family. That covers the 15 core cases through `dev.performance.core_bench`, comparative directory 9.31 ms and JSON 7.52 ms (fastest of seven interpreters), and `tooling-check` 0.0699 s. That last row's anchor regression is not in the checker: a cycle A/B against the anchor revision matches instructions within 0.3%.
- O1 is published as the eight-pair ranking in [performance README](../dev/performance/README.md#abstraction-costs): inline/pure helper 1.888x, stage builtin/helper 1.454x, local/imported helper 1.035x. O2 (`2026-11-26`) ran `python3 -B -m dev.performance.stats_shape` with `perf-gate-ready` 0 before and after: exact 4.239G cycles, renamed 4.320G (1.019x), `exact-blob` 3.497G (0.825x), verdict `no cliff (cycles)`, so the existing specialization stays. F6 gate (`cargo dev gate src/mem_track.rs crates/xsht/src/cli/profile.rs`) passes; F6a (`4b51d3efa`) reports retained par-map input/result bytes and `worker_alloc_peak_bytes` as thread-local pressure rather than RSS, and cross-thread frees debit the freeing thread, as `xsht help profile` documents. L2's `PAR-BOUND` closure stands in [formal coverage](../formal/coverage.json). A current `dev/verify/aeneas/check.sh` passed (exit 0, `leanchecker --fresh XshImpl` wall 135.30 s, user 131.14 s), and its refreshed harness identities plus the G2c indexed type-pool owner row make `python3 formal/scripts/check-inventory.py` exit 0: `inventory ok: 91 owner sets, 1316 Lean fragment roots, 15 artifact certificates, 77 theorem obligations (9 closed), 2 implementation proofs`. The inventory's verification owner is that script; `cargo dev gate` has no path mapping for `formal/coverage.json`.
- O4 slices since B1 (cycles:u, interleaved, oracles pass):
  - `wc --lines` 16 MiB: -99% (`3348708b5`).
  - `sort -k2,2n` 16k rows: -95.5% (`a2f880723`).
  - Checked integer compound assignment: `n += b.byte_at(i) ?? 0` now lowers to the integer path, -93% on that probe (`cd88b63d0`).
  - `Bytes.len()` lowering: `line_ends` -11.4%, `rev` about -8% (`147e0976d`).
  - Helper call arguments decoded once: helper fixture -7.9%, `awk` -5.3% (`5b17d2e58`).
  - Integer records validated without rebuilding schemas: record-argument fixture -31.2%, one allocation fewer per construction (`7a529f46b`).
  - Byte comparisons and constant byte membership lowered to integer compares: `awk` -7.3% (`7a529f46b`).
  - Stream loops step in place and skip publication for host streams: empty top-level `range` loop -28%, inline fixture -4% (`f807f42f4`).
  - Slot-only expressions and parameter operands skip root publication unless scopes changed, a signal hook is registered or tracing is on; identity equality compares offsets first: abstraction fixtures -3.5% to -6.5% (`3d929f69f`).
  - Typed integer and boolean lets and assignments skip the per-statement root publication under the same conditions: inline fixture -33%, typed callable -6%, record -4% (`d3539f3d7`).
  - Calls into the running program skip the namespace lease, and prunes with only always-live namespaces return early: call fixtures about -2% instructions (`826c84c78`).
  - Real workload, Laputa's offline world plan (`pm repo plan --all`, identical plan): binding prunes skip their scan when keys and live namespaces are unchanged, -14% instructions (`14f78998a`); function membership uses the cached identity map instead of a decoding scan, -6.7% (`3ab9d9a9d`).
  - Producer-proof expression facts use hash maps: eighty import-heavy module loads -2% instructions (`60a346d72`).
  - Loaded modules lower and verify only the import functions they reach, and the load workspace no longer accumulates earlier entries: world plan -20.4% instructions, 80-load probe -70.6% (`8e0317b64`).
  - Checking reuses merged import facts per module record, skips default-parameter probes when no parameter infers its default, and skips facts for sources without checked facts: world plan -8.9% instructions, `pm --help` -14.3%, 80-load probe -18.8% (`2e52ea3f6`).
  - Binding prunes check only the key namespaces no dynamic function or the running program covers, cached by key and dynamic-function revisions: world plan -4.3% (`7c2429b02`).
  - Preparation slices S1 to S6a, S7, S8a, S10, S11, L1, M1, W1, W2, W3 and G2a (`pm --help` 3.77G to 1.92G, world plan identical): preloaded names compare as bytes, -2.7% (`f60ff8862`); arena spans and kinds read without decoding whole nodes, -4.5% (`d3a8f996f`); the checked pass closes stream-origin loop fixpoints instead of replaying whole modules, -10.3% (`58d320f12`); lowering indexes globals by namespace, reuses function scratch and per-use module exports, -4.4% (`399402b21`); the parser lexes once and matches grammar terms by token class, -3.4% (`ae2e96860`); the verifier decodes each instruction view once, resolves call owners from one table and instantiates builtin method signatures once per receiver, -4.6% (`968131db1`); the checker builds each imported module type and identity scheme set once, skips parameter probes once every default is resolved, and shares scope snapshots across branch joins, -3.9% (`c6b56dcf0`; the scope undo journal measured slower than shared snapshots and was dropped); one verification shares decoded views, materialized semantic types, return analysis and script effect rules across all decoders of an owner, and lowering derives producer read contracts without re-walking or re-canonicalizing types, -8.7% (`2b89e52a4`); the checker stores expression types and propagating-error facts in dense slots, one per distinct span so generated pattern arms keep sharing their condition's facts, -0.95% (`2e9f55143`; per-module output merge and rebase remain); the checker interns expression types once per session, finalizes only types that still hold inference variables or exceed the resolver depth, and keeps small type searches inline, -3.1% (`d6c5a6dcb`; carrying type ids through lowering and verification is S6b, after G2b). Top-level lowering shares the per-namespace global binding index instead of scanning every program binding per statement, -2.2% (L1, `587e117b2`); stored values without scheme callables keep their type without rebuilding a materialization plan, -2.8% (M1, `4e89738d4`); checked facts reach compact body facts by walking each fact map against one span index of expressions, -2.4% (S11, `54b3be794`). W1 ranks preloaded names at build time and compares dynamic spellings eight bytes at a time from a per-thread cache, -3.43% (`9b066f252`); W2 records each finished statement's control flow and reuses it in parent walks, -1.05% (`c5e09f738`; the later query sites number about 88,000, not the 120,000 in its commit message); W3 prepares constants and module bindings from the owner's own entries and indexes record shorthands once per bundle, -2.50% (`be8a03ef4`; the module-merge shortcut compares map sizes rather than contents, so test builds assert equality with a full merge, a wider run covered tests, core, examples, Laputa and the world plan, and a missing original binding falls back to the full merge). Profile after these: module checks are body checking in callee-first order (each module converges in one effect-probe round), so the remaining checker cost is per-expression work for G1; lowering is flat; verification is G2b's.
  - G1, checker half (`d91a03909`, `pm --help` 1.922G to 1.839G, -4.30%; world plan -1.19%, identical): `Type::may_hold_resource` searches without allocating a worklist and visited set, and the opaque stream-origin fallback is built only when needed, -1.20% (`27b769444`); declaration inference states and schema origins are looked up by hash and the resource-scope declaration index is built per analyzed source, -1.68% (`e23143872`); resolutions of types with no inference variables, inferred callable effects or near-bound depth are skipped, -0.43% (`c6fba7aaa`); fact finalization filters before sorting, -1.06% (`14508b104`). Remaining checker profile (`check_modules` 741M): function body checks 301M; `infer_proc_return` 111M, which checks a proc body with an inferred value return twice, the largest structural lever, but removing the second check changes inference, so it needs its own design; `generalize_pending_function` 101.5M; `prepare_owner` 88.5M; `record_checked_expression_origins` 55M; `into_output` 23M, mostly `expr_types.into_map` for `CheckOutput`'s BTreeMap contract, which goes away once lowering reads checker facts directly (G1's lowering half, after G2b, since it shares `src/runtime/eval/`).
  - G2b (`206ec3c13` to `8196734dc`, verifier only; `pm --help` 1.922G to 1.861G, -3.19%, and with G1 1.778G, -7.51%; world plan identical): producer owners, derivations, obligations and statement positions live in dense per-owner or per-instruction tables; cached instruction views are borrowed instead of cloning 312 bytes; the producer index shares the verification type cache; single obligations stay inline; return analysis takes one ascending pass when children precede parents. Verification is about 230M against its 30M budget: producer proof 95M (`verify_expression` 70M), `GroundProducerIndex::record` 40M, structural row verify 20M, callable facts 14M, return analysis 13M. G2 as designed does not hold: `pm --help` has 21,876 expression obligations over 20,782 instructions, 95% with exactly one and none above two, and derivations are cached per instruction, so the proof is already linear. The cost is about 8k instructions per IR instruction (28,815 in 1,449 owners) across about seven passes. Per-instruction annotations can replace derivation only if checking one yields the old derived type, but derivation depends on narrowing, prefix and contextual-aggregate context and pushes obligations, so replacing it rewrites the producer rules against about 1,500 forged-IR rejection assertions. Decision (owner, 2026-11-26): rewrite the producer rules (lane G2c, `lane/g2c-verify`). The bar is zero accept/reject changes: everything accepted today stays accepted and every forged or malformed IR rejected today stays rejected; only rejection messages may change, each listed in the slice. G1's lowering half (`lane/g1-lower`) runs in parallel on disjoint files; `infer_proc_return`'s double body check follows it, since both touch the checker.
  - G2c and G1 lowering landed together (`6e90a53a0` to `3006f7a6c`): `pm --help` 1.778G to 1.669G (-6.10%), world plan digest unchanged. G2c's five wins are 1.778G to 1.712G (-3.70%): intern strings, bytes, locations and bindings by hash; borrow decoded views in completion and effect walks; skip the executable type rebuild when no recovery type is present; validate each imported module's source boundary once; reuse interned ids of shared record, module and callable types. The producer rules themselves were not rewritten: the completion-source shortcut was tried and measured no gain (1.7127G against 1.7124G), so it was not integrated, and the IR hash corpus (466 files), help and world-plan hashes, gate and lib tests hold zero accept/reject changes. G1's lowering half is 1.778G to 1.735G (-2.42%): lowering borrows the checker's dense expression fact types through a lowered contract, canonicalizes only shared facts that require it, and shares one memo of module exports, top-level known bindings, script arguments and function call edges across passes; the span packing used for fact ordering has an order-equivalence unit test. The next check-slice is `infer_proc_return`'s double body check, which now has no parallel lowering lane.
- Next performance levers (2026-11-27 attribution at `148556815`, frame-pointer profile of `pm --help`, instruction-sampled): checking 61%, lowering 13%, verification 12%, encoding 3%, parse 7.5%. Instrumented counts show 21,389 checked expressions and 610 checked function bodies, each checked once (1,302 body entries, the rest return early), so the cost is per-node overhead, not repeated checking: about 79k instructions per expression end to end, 48k in the checker. A synthetic file of 800 eight-line functions scales linearly (about 460k instructions per function), so there is no hidden quadratic at that size. Within checking, body walks are 29% and work outside them 32%: module record preparation 6.4%, generalization 6.3%, output merging and rebasing 4.2%, resource scopes 1.8%, per-module `Checker::new` 1.5%. Self time is diffuse: B-tree operations 11%, arena accessors 7.8%, `Name` 7.6%, allocation 7.5%, copying 5.6%, hashing 5.5%. Reaching 200M therefore needs data-model changes (interned types carrying cached flags, dense per-expression facts in place of Span-keyed maps in `CheckOutput`, shared builtin prelude tables), not local tuning. Measured and rejected: inserting module facts one at a time instead of `BTreeMap::append` (+0.6%).
- `infer_proc_return` is parked (2026-11-28 measurement: skipping the second check saves 0.02% and changes the world plan digest, so it is not a lever): a defaulted-return proc's body is checked once to infer its return (`src/sema/check/infer_return.rs:689`) and again with that return known (`:411`); removing the second check changes inference. No design that records the final facts during inference is available without changing checker results, so the 111M remaining checker cost stays.
  - S6 (`bd3b71df1`, `pm --help` 1.55491G to 1.51811G, -2.37%, identical output; world plan 11.0073G to 10.9232G, -0.77%, digest `e0f712ad` unchanged): record fields, module types and typed callables are `Composite<T>`, an `Arc` wrapper that lazily caches the subtree's inference and scheme-callable flags with its walk and resolution heights; `make_mut` is the only mutable access and drops the summary. `contains_inference`, `contains_scheme_callable`, `resolves_unchanged` and the interned fact flags read the summary, and `has_inference` skips inference-free composites while still raising `TypeDepth` where the full walk would (a differential test checks both against the unpruned walks). Before it, those predicates cost about 4% of `pm --help`, mostly re-walking large shared module and record types; after it the summary walk is about 2%, now spent on first summaries of freshly built records and on `rebase::output` walking non-composite fact types. Interned `TypeId`s through lowering and verification remain S6b.
  - S12 (`dd4398f66`, `pm --help` 1.51811G to 1.50132G, -1.11%, identical output; world plan digest `e0f712ad` unchanged): an output whose scheme callable table is empty is not rebased. All 36 module outputs in `pm --help` have empty tables, so the rebase only computed type summaries and rebuilt scheme allocations without changing an id; test builds assert that such an output's fact types hold no scheme callable.
  - S13 (`74ed7cf25`, `pm --help` 1.50132G to 1.49443G, -0.44%, identical output and world plan): generalization's five passes over a body's expression types test the stored expression tag (`AstArena::expr_tag`) before decoding the full kind.
  - S14 (`ee4020556`, `pm --help` 1.49443G to 1.49194G, -0.17%; peak RSS unchanged for `pm --help` and 224 MB to 215 MB for the world plan, digest unchanged): binding hash maps reserve the source's length before merging a dependency's resolved bindings.
  - S15 (`2dfe755cd`, `pm --help` 1.49194G to 1.48274G, -0.62%, identical output and world plan): the IR builder's lowered function identities are an `FxHashMap` instead of a `BTreeMap` compared by name spelling (-0.57%; nothing iterates it), and compact body fact collection reads spans and tags instead of decoding every expression. Measured and rejected the same day: caching stream-origin projection domains per record allocation (-0.1%, not worth the retained domains, since most parameter and loop types are freshly built records).
  - S9 is parked on `lane/s9-origins`: a type predicate that skips origins for scalar values saves only 0.68%, and width-compatible records mean declared scalar fields do not prove a value carries no resource. S6 added no resource flag because none would help: `may_hold_resource` already answers true at the first record, module or callable, so the walk is short and the limit is semantic. Retry once a type can prove a record value holds no resource, which width-compatible records cannot today.
  - Module records start their bindings from the dependency that already covers the most modules, and generalization body facts are built in bulk: `pm --help` -3.1%, world plan -1.1% (`0452279b6`).
  - Ground functions capture only the top-level bindings they read (plus the typed script arguments), and binding identities hash without their source path: world plan -3.7% (`cc44618e7`). This also fixed a top-level initializer that called a later function failing with `unknown captured name`.
  - Laputa's plan groups dependency edges by source once instead of scanning every edge per node: world plan -6.8% (Laputa `7c220954`).
- Release `dev.performance.core_bench` on master (busy host, cycles:u) against a release product built after `3348708b5`: `wc` -24%, `sort` -23%, `awk` -22%, JSON -29%, traversal -24% on the large cases.
- Defects are fixed when found, not ticketed: membership in an empty list literal failed the IR verifier and now compiles (`7a529f46b`). Gate containers mount `kache-engine` beside `kache` (`a1e85fcdf`), the docker-gate test supplies a fake engine (`638f7d95c`), and cargo-step fixtures copy `unlock_cargo_lock.py` (`aeeebb19e`). The last two cargo-step tests had failed on master since `2b06f9690` (2026-11-25), hidden while the image lock was stale; both now pass, and all three gate failures found on 2026-11-26 were distinguished from the W1-W3 slices by reproducing them on the pre-slice tree.
- Top-level script loops paid to publish every changed binding to its scopes before each statement and expression; that publication, not dispatch, was the largest per-statement cost in the abstraction fixtures. A 2026-11-24 rerun of the abstraction suite on master ranks inline/helper first (2.47x by cycles), then loop/pipeline 1.46x and direct/typed callable 1.24x; same-build cycle counts show no regression against base `e6228e79f`.
- Superseded decision (2026-11-25): no persistent prepared-program cache. Preparation must be fast by design; caching would hide the checker's cost from `pm` while every first run, edit, `xsht check` and test still pays it, and would add invalidation and a trust boundary for cached verified IR. Target (owner, 2026-11-25): `pm --help` preparation, parse through verification, at 200M instructions, about 16k per line; it was 3.8G at `cc44618e7`. The workload is `../laputa` `pm.xsh -- --help` with `XSH_MODULE_PATH=$PWD:XSH/core`; Laputa's `pm/` is unchanged from `7c220954` (its dependency-edge index, world plan -6.8%) through `ca7106c4`, so slice deltas stay comparable; the world plan reference digest at `ca7106c4` is `cf8f4566c8b4f62293da25dfd1db0fc0d06291bbdd6063759ed6ba10c0366822` (`0605d4bd…` at `7c220954`), and a Laputa `pm/` change requires re-baselining master before the next comparison. Measured budget at `2c04e6f3b` (3.77G): parse 6%, name resolution and module records 8%, module checks 48% (of which 5 repeated whole-module stream-origin rounds 11%), entry check and merge 4%, lowering 17%, verification 15%. Cross-cutting: arena decoding 10%, `Type` clone/drop 7%, `Name` ordering 6% (`str::from_utf8` on every preloaded-spelling compare), Span-keyed BTrees 6%, allocator 8%.
- Preparation slices, each gated by the native corpus, byte-identical `xsht check` diagnostics over tests, core, examples and Laputa, and an identical world plan (predicted cumulative instructions): S1 `Name` spelling fast paths (3.58G); S2 decode-once arena views and span accessors (3.35G); S3 one stream-origin fixpoint pass per module, with origin-dependent diagnostics deferred in order (3.04G); S4 imports built once per record, defaults in the signature pass, a scope undo journal (2.88G); S5 `ExprId`-dense facts with no module output merge (2.68G); S6 interned `TypeId`s (2.24G, at most 1.8G with recursive children); S7 lowering indexes (2.16G); S8 verifier decode-once and obligation memo (1.92G, the 2G milestone); S9 stream origins only for resource-capable values (1.84G); S10 one-lex parser (1.72G). Beyond S10 the profile is flat: G1 a fixed-cost per-expression path with lowering reading checker facts (about 1.0G), G2 a linear verifier over per-instruction type annotations, which regenerates the raw-IR export documents and retargets their certificates (about 0.5G, decided 2026-11-25), G3 per-phase budgets of parse 30M, names 15M, check 80M, lower 35M, verify 30M (0.2G). S1, S2, S7 and S10 own disjoint files and can run in parallel.
- Largest remaining real-workload lever (XSH-188): before `8e0317b64` the world plan's 104 recipe `module.load` preparations took 1.55 s of 3.04 s, mostly re-verifying and re-lowering imports. Reached-function lowering removed most of that, and `2e52ea3f6` cut repeated checking. `pm --help` still costs 3.8G instructions to check and lower 12.3k lines on every invocation; the remaining checking cost is return inference re-checking root bodies and merging imported module outputs per load.
- Next helper lead (XSH-191): helper bodies such as `value * 2 + 1` lower to the generic `ExprBinary`, because no expression form carries a typed integer value; the typed in-place path the inline form uses needs a new IR value form and its proof update. A worker attempt (parked on `lane/typed-tail`, 2026-11-24) only regenerated the raw IR export: that export fails two `Certificate.lean` rejection proofs and 42 lowering tests, so the value form must be designed together with the certificate, not generated after it.
- The 152-byte `FrameWork` copy per evaluator step is not a lead: ten candidate layouts and in-place pops moved instructions under 0.2% and cycles within noise (2026-11-24).
- Host: niceforge containers and the stats and venus VMs were stopped, swap was cycled, and stale temporary files and Docker data were removed with the owner's approval (2026-11-24). Workers run on Codex only: Command Code has no credits and OpenCode Go is at its monthly limit.
- The owner resumed the broad semantic-soundness campaign on 2026-11-29. That campaign owns IFC-1 and IFC-2. The performance campaign uses focused proofs when an optimization requires them.
- `xsh-lean.md` stays unchanged because the formal inventory checker and its tests read it.

### Dynamic recipe preparation attribution (2026-12-03)

XSH `4f56fdea2` checked 105 fresh recipe entries in both Laputa's catalog and offline world plan at `3b6f0ea01`. The plan used the x86_64 seed from XSH `70790e881`. Each entry needed one effect-inference pass. The checker visited 202 entry function bodies and allocated 50.1 MB in catalog local-return inference. Copying the workspace arena prefix allocated 24.1 MB. Across two catalog runs the diagnostic build measured 138–174 ms of thread CPU in local-return inference and 6–8 ms in prefix copying.

On a diagnostic build of `d126cf8e3`, 179 procedure checks accounted for 32.52 MB of catalog local-return inference allocation traffic. The 22 pure checks accounted for 0.84 MB. Across all 202 body checks, checking the statements allocated 28.07 MB, including 10.03 MB in 1,575 outermost call checks. On eleven recipes sharing imports, procedure and pure checks accounted for 4.62 MB and 0.14 MB. Two runs reproduced the allocation counts and validated the expected package outputs. A separate experiment scanned shared scopes before narrowing invalidation and skipped copying scopes with no matching bindings. PM help preparation saved 4.24 MB, but whole-process instructions fell less than 0.4% on help, catalog and world plan. The experiment remains outside the runtime.

The checker now releases branch scopes as soon as a return rules out fallthrough (`d58a6c9d4`). With 512 checked dispatch arms the construction peak fell from 186.94 MB to 7.53 MB. Across six fresh processes median maximum RSS fell from 211,090 to 36,672 KiB and paired elapsed time fell 42% (range 38–44%). At 128 arms construction peak fell from 13.60 MB to 2.67 MB. On real PM help and world-plan construction, allocation traffic fell 9.65 MB each. The PM help process RSS changed by less than 1%.

| Workload | Entry roots | Lowered function instances | Distinct source functions | Repeated imported instances | Bytes allocated lowering, encoding and verifying repeated owners |
|---|---:|---:|---:|---:|---:|
| Catalog and world plan, each | 105 | 1,345 | 285 | 1,060 | 47,821,436 |
| Eleven recipes sharing `pm.make` and `pm.util` | 11 | 506 | 93 | 413 | 21,536,522 |

The catalog and world plan each spent 13,219,494 bytes lowering repeated functions, 11,621,656 encoding them and 22,980,286 verifying their individual owners. These counts exclude whole-image verification. Absolute source paths contribute to allocated bytes. Requiring the same ordered set of selected imports across two roots reduces that opportunity to 6,205,455 bytes. Matching the selected bodies independently per module accounts for 20,082,768 bytes. Two fresh-process runs reproduced the counts, the 92-package catalog, the canonical world-plan digest and the eleven package names.

A candidate for reuse within the same checked generation required a monomorphic imported body with an empty capture list. Across the repeated functions above, zero met that condition in any of the three workloads. Reusing these bodies would require accounting for their captured bindings in each destination image. Root-first function numbering, checked callable relationships and binding namespaces also belong to each image. The diagnostic harness and counters are at `68c73e955`.

### Historical checker design comparison (2026-11-29)

Requested by the owner on 2026-11-29: a checker design that can reach the `pm --help` 200M target, compared across structurally different designs, approved before any code.

Grounding (frame-pointer instruction profile of `pm --help` at `d1b816450`, 1.483G): checking 58% (function bodies 21%, the defaulted-return second body check 9%, generalization 7%, module record preparation 5.5%, output merge 3.8%, the rest 11%), verification 16%, lowering 12%, parse and loading 6%, compact facts 3%. All 610 checked bodies are also lowered, because `pm.xsh` reaches every function statically. `--help` itself executes no user function: `cli main` prints its help string (trace: one script frame, 0.9 ms). Each expression costs about 48k checker instructions and is walked once, so the cost is per-node work, not repeated passes. SPEC 13 requires checks of code that never runs ("including bounds inside functions that are never called", `docs/SPEC.md:6039`), and the owner ruled out a persistent prepared-program cache on 2026-11-25.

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

B1 state (2026-11-29): `lint.declare-export-signature` (run only when named) inserts each export's inferred return type, effect clause and non-defaulted parameter types, and offers a fix only when the file's checked facts and body contracts are preserved. Checked body preservation now accepts adding a redundant effect clause, mirroring its existing acceptance of removing one. The core migration declares 36 files and `xsht check --compare-with` qualifies all 1760 callables. Still undeclared in core: 6 effect clauses and 9 return types whose fixes would change checked facts (exported streams among them), and generic exports. Laputa (owner go-ahead, 2026-11-29) is migrated at Laputa `5d2d8f59`: 35 files under `pm/`, `system/`, `seed/`, `installer/` and `guest/` (942 callables qualified). Package recipes are excluded: `module.load` loads them, so declarations gain nothing and would change recipe hashes. Because `pm/` is a proof input, that commit regenerates the basic-aarch64 plan fixture; 8 recipes that import `pm.env`, `pm.ninja` or `pm.util` and their dependents (44 artifact keys) get new keys. New baselines at XSH `124ee6634` with Laputa `5d2d8f59`: `pm --help` 1.48233G instructions (1.49268G with Laputa `ce3b009c`, -0.69% from the declarations alone), world plan digest `47a2337a` (was `e0f712ad`; it moves because of the changed proof and recipe keys). Later slices compare against these.

B2 audit (2026-11-29): an importer takes three kinds of facts from a module record. The prepared facts (resolved bindings, assignment facts, return-inference index, local inference, record constructors, prepared constants) come from declarations and never need its bodies. The signature (`UserModuleSig`: values, procs, pures, streams, types, tag variants, error families) can be built from declarations when every export is declared. Stream-origin summaries cannot: a callee without one yields a pending origin in the importer's fixpoint. B2's eligibility rule is therefore: every exported function declares its signature, no exported parameter or return type can carry a stream origin, and the module exports no `let`. Any other module stays eager.

B2 finding (2026-11-29, parked on `lane/b2`): a worker built the eligibility predicate, a declaration-only module check mode (off by default) and an ignored corpus test. Over core `lib/` and Laputa `pm/`, all 73 eligible modules give the same signature both ways. The approach is still unsound in general, for two reasons. First, a defaulted parameter's type can come from a call into a body-inferred function; the predicate now excludes calls in defaults, and none of the 153 exported defaults has one. Second, and decisively, a fully declared function with no type parameters still carries body-derived requirements in its scheme: a `UInt`-keyed `Map.get` in the body adds a map-key operation and a key-validation wrapper. Callers instantiate those (`src/sema/check/args.rs:515` takes another path when an instance has wrappers or operations), so an importer checked against declarations alone can get different facts than one checked against the full scheme. Options for the owner: (a) keep checking every body before the entry runs and defer only lowering and verification of imported modules to first use; this keeps the SPEC rule, and is bounded by lowering 12%, verification 16% and compaction 3%, about 1.0G; (b) change the checker so a declared function's scheme exposes no body-derived requirements to callers, which needs its own design and a proof that caller results do not change; (c) stop design B here. Retry condition for `lane/b2`: the owner picks (b).

**Decision (owner, 2026-11-29): option (a), then S.** An independent read-only design review of deferring lowering and verification to first call found it buildable but not local. The IR is one dense, immutable store; some producer proofs read callee bodies (`producers.rs:5378`, `:4890`, `:5629`); and a body lowered later needs a separate unit program with a new cross-program boundary for generic calls (`explicit_run.rs:4353`). Estimated saving 0.34 to 0.42G at high complexity. The owner approved the cheaper alternative S: the runner parses argv against the CLI signature before lowering, selects the entry command, and lowers and verifies only what the root's non-function statements and the selected entry reach. It reuses the reachability pruning `module.load` already uses (`lower/reachable_imports.rs`). Nothing is lowered or verified at run time, and the program that runs is the program that was verified. Contract change: `xsh` no longer reports lowering or verifier failures in code the selected invocation cannot reach; `xsht check`, `xsht test` and the native suites stay fully eager. Estimated saving 0.37 to 0.43G for `pm --help`; real subcommands save less, so both are reported. Deferred verification (V) and first-call lowering (L) are parked: V until measurements show unexecuted verification matters for real subcommands, L until its cross-program design is approved.

S landed (`44ca3cb0c` to `f78486b08`, 2026-11-30). `xsh` parses argv against the signature CLI before lowering and lowers and verifies only the root statements and what the selected entry reaches; a help request or parse error selects none, and the evaluator asserts the same selection at run time. A follow-up stops the reachable-import walk from visiting module `use`, `const`, type, enum and error declarations, which cannot run code. Before it, a record field named like a function kept that function and its call graph, and `--help` still kept 310 of 525 imported functions. Measurements on the verification profile, 3 interleaved runs against `master` at `3a2bb7f78` with Laputa `5d2d8f59`: `pm --help` 1.48242G to 1.09146G (-26.4%), output identical; `pm repo plan --all --output F` 10.7765G to 10.4840G (-2.7%, the narrower walk also serves `module.load`), digest `47a2337a` unchanged; `xsht check` identical over tests (467 files), core (957), examples (12) and Laputa (610); path gate 3850 cases; core native suite 10,023 passed, 0 failed, 29 namespace skips.

The December directive supersedes these November approval and cache restrictions. A new design may revisit any alternative under the scoreboard and soundness requirements above.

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
  2026-11-29 and paused again on 2026-12-02. Its most
  productive output has been differential probes of the binary against the
  model, which found XSH-184 and XSH-185. Proofs come forward when an
  optimization needs them.
- **D4 (owner, 2026-11-23).** Performance and profiling succeeds the earlier performance and deployment campaign; focused Lean work supports it.
- **D5 (owner, 2026-12-05).** Keep the module error contract: every build
  failure of a loaded module stays a catchable `module.load` error reported
  at load time, because operational tools such as usr sync depend on precise
  failure handling and recovery. Lazy per-function preparation that moves
  failures to the first call is rejected (XSH-233). Repeated preparation is
  reduced by a persistent verified prepared-program cache (XSH-229), which
  replaces the 2026-11-25 no-cache decision. Fresh-source preparation must
  still get faster, and cached and fresh runs are measured separately.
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

### Historical baseline and remaining work

M1 profiled a warm Laputa source fetch with `python3 -B -m dev.performance.m1 --laputa-root ../laputa`, with identical summaries and progress, a complete profile and eight overlapping workers. The recorded five-pair medians were 2.80 s plain and 3.15 s profiled. B1a accounted for all 18 matrix rows, but only tooling-check had a timed baseline; the other rows were correctness-only or inconclusive. See [performance baseline](TESTING.md#performance-baseline) for qualification and reproduction.

O3 added dynamic claiming to plain `par-map`, preserving eager buffering; fused `par-map |> reduce-by` retains static partitioning. Its captured-state copying and nested oversubscription experiments were inconclusive. XSH-192 tracks repeated stage overhead. XSH-188's parsed and checked import reuse landed; imported body caching failed its gate, and further lowering gains require reworking the producer proof. XSH-191 remains open for call and frame costs after the integrated frame changes. L2 closed PAR-BOUND; nine of 77 universal obligations were then closed. L3's event-model theorems and profiler correction were integrated later.

The following is the historical pre-campaign baseline at `b2db8559b`, not a claim about current behavior:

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
- [Using streams well](DESIGN.md#using-streams-well) advises built-in methods over small helpers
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
  profile identifies preparation cost and aggregate hot paths, explains
  allocation and buffering, and lists what it could not observe. It fails if
  the run serializes (the F1 rendezvous), if the results differ between
  traced and untraced runs, or if the profile claims completeness after
  dropping data.
- **M2.** B1's baselines exist for every C4 family, and O1's ranked
  abstraction penalties are published in `docs/TESTING.md#performance-baseline`.
- Use the performance scoreboard for campaign acceptance. Record corpus frequency, replacement, migration evidence and machinery removed for language or concurrency redesigns.

### Needs environment

- Laputa boot, publish and service-startup workloads need the Laputa VM
  harness. The owner runs the registry workloads per Laputa's
  `docs/TESTING.md`.
- SEC1 and SEC2 on aarch64: proven only where the host can cross-build and
  run the proof; otherwise named as unverified in the slice.
- macOS profiler clock and resource adapters are qualified on the m1-max host
  only. Physical suspend qualification for XSH-35 needs real hardware.

### Execution boundary and non-goals

- Authorized work includes XSH implementation and specification changes, Laputa workload qualification and migrations across both repositories. Use the existing owned containers.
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
- Report changes to language semantics, capabilities, diagnostics, profile formats and migration requirements with the accepting slice.

## Campaign: semantic soundness

### Goal and state

Whole-core expansion is paused again as of 2026-12-02. The accepted inventory at pause is 11 of 77 universal obligations. Focused proofs may proceed for a performance change, an affected boundary or a concrete correctness defect. The [formal inventory](../formal/coverage.json), [formal README](../formal/README.md) and [implementation evidence](../formal/IMPL.md) own the current proof limits.

### Decisions, baseline and acceptance

The kept [semantic-soundness plan](../xsh-lean.md) contains the decisions, baseline, sequence G0–G10, connected milestone, acceptance commands and proof limits. It remains at its original path because the inventory checker and its tests parse it. Its status and links to the former campaign and roadmap are historical; this roadmap is the resume point. Resume broad work only when campaign priority changes. The L2 item in **Sequence** covers obligations needed by performance work.

### Needs environment, execution boundary and non-goals

Use the proof and host-boundary requirements in the kept plan and formal README. Do not claim universal refinement from finite differential agreement. Preserve the existing language and host contracts; a proof or functional-core extraction does not authorize new syntax or a replacement runtime.

### Reference

[Formal README](../formal/README.md), [formal implementation](../formal/IMPL.md), [inventory](../formal/coverage.json), and [ticket backlog](../TODO.md).

## Campaign: internal functional cores

### Goal and state

**Deferred during the primary performance campaign**, except for affected boundaries or concrete correctness problems. Make small semantic functions and explicit state
transitions an organizing principle inside the implementation. Semantic
functions receive their operands, relevant state, and observations explicitly.
Adapters acquire observations, perform host operations, and attach diagnostics
and source blame. Owned mutable storage remains an implementation choice.

Apply narrow gates to bounded fixes without requiring an unrelated full baseline.

The source basis is the owner's assessment of SX
[`9e9e4e5`](https://github.com/joshuarli/sx/tree/9e9e4e5bf3fcb834748eafedd227e22f5c95b527)
and XSH `45974c96a`, rechecked against the current implementation. SX's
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

## Campaign: native compilation

### Goal and state

Compile XSH ahead of time into specialized native code, so that expressive
XSH runs close to handwritten loops and fleet policy and algorithms can stay in
XSH instead of moving to Rust for speed. Approved by the owner on 2026-12-17
as a major architectural research priority. It starts after the
[stabilization phase](#status) meets its acceptance. Nothing here is measured
yet: the attainable speedup and the right code generator are unproven.

XSH already has most of a compiler frontend: parser, checker (types, effects,
inference, overload resolution) and a verified indexed IR with layouts,
ownership and call identities. Today the indexed interpreter executes that IR.
Inference carries generic substitutions, producer identities, capture types,
ownership and effects into prepared execution, which a native backend can use
directly. Several interpreter optimizations (scalar fast paths, static call
binding, specialized collection operations) are hand-written versions of what a
compiler does systematically.

### Prerequisites from stabilization

The stabilization tickets are compiler groundwork, not chores before it:

| Ticket | What it establishes for a native backend |
| --- | --- |
| XSH-273: execution routes disagree | Backend-independent observable semantics |
| XSH-235: verified store provenance | A trustworthy compiler input boundary |
| XSH-465: unverified pattern bindings | Static type evidence that code generation can trust |
| XSH-274: deadline and signal liveness | Cancellation semantics for optimized native loops |
| XSH-376: module identity loss | Sound static linking and specialization |
| XSH-483: prepared-image verification | Reusable compilation and verification infrastructure |
| XSH-191: scalar function overhead | A benchmark for zero-cost abstraction |

XSH-273 shows the risk: routes already disagree on tracebacks, resource
lifetimes, method observations and call-depth limits, and a further backend
would multiply that. The binding store owns every script variable, so
compiled code has one place to read and write it. The interpreter and the
compiler may use different physical
representations, but they must agree on value identity, mutation, aliasing,
ownership and publication.

Keep investing in typed intermediate representations, canonical storage, static
callable identities, accurate semantic summaries, allocation elimination and
differential correctness tests. Avoid overinvesting in hand-written scalar
interpreter specializations, more dispatch shortcuts, interpreter-only inlining
and fast-path exceptions, which native inlining solves more generally. XSH-191's
1.25× helper-to-inline target stands, but meet it with reusable work. The
interpreter stays fast; it no longer has to reach near-native speed by itself.

When stabilization work touches the relevant code, record what the effect
system does not express. An empty effect bound does not imply purity: `print`
and `eprint` stay observable without an effect. Note failure, divergence,
allocation, output, cancellation, resource release and mutation in internal
summaries as they come up, without new syntax or a separate effect redesign.

### Two separate costs

[XSH-483](rfc/XSH-483-proof-carrying-prepared-images.md) found decoding and
verification to be roughly 80–100% of the excess CPU of some warm Buildlib
invocations over an empty script. That is a preparation cost. Native code
removes it only if the product skips repeated parsing, checking, lowering and
verification. Treat preparation elimination and native execution as separate
objectives, each with its own measurement. Amdahl's law bounds the gain: when a
workload spends 20% of its time in interpreted execution, replacing the
interpreter cannot speed it up by more than 1.25×.

Expected benefit by workload: high for Buildlib dependency resolution, Laputa
package planning, XSHT linting and AST processing, and repomod transformations;
very high for pure collection-heavy computation; moderate for coreutils
orchestration; low for compression, cryptography and network- or disk-bound work.

### Sequence

Deliver one end-to-end vertical slice early rather than building horizontal
layers: compile one small, realistic XSH utility completely before compiling
every pure expression. This exposes runtime-integration and deployment mistakes
while they are cheap.

1. **Stabilize XSH:** canonical storage, route equivalence, verifier
   integrity, liveness and consumer correctness ([Status](#status)).
2. **Baseline:** measure preparation, execution, allocation and host-operation
   costs separately on real consumer workloads.
3. **Minimal native vertical slice:** typed SSA, scalar computation, direct
   calls, one host operation, checked failure with cleanup, and an executable.
4. **Qualify on fleet workloads:** interpreter parity, generated code quality,
   startup, throughput, memory and binary size.
5. **Expand optimization:** generics, native layouts, escape analysis,
   ownership inference, collection and stream fusion.
6. **Expand deployment:** complex resources, dynamic modules, standalone
   binaries and runtime trimming.

A lexer for XSH, written in XSH, is the preferred workload for the step 4
qualification and a candidate for the step 3 slice (owner, 2026-12-22). It is small, does scalar byte work and direct calls, and needs one
host operation to read a file. The Rust lexer and the corpus that already
compares it with `formal/Xsh/Syntax/Grammar/Lexer.lean` check its output. It is a test program
for the backend and does not replace the Rust lexer; see
[XSH in XSH](#xsh-in-xsh) for what would have to hold first.

Target Linux x86-64 and AArch64 first, with the interpreter as the reference
backend. Evaluate Cranelift, generated Rust and Bun's AOT architecture before
choosing a backend. Generated Rust can serve as an early feasibility oracle and
a Forge workload without becoming the production backend. Do not write an
assembler, register allocator or optimizer from scratch before the semantics and
representation model have shown the gains.

### Correctness

The interpreter and compiler implement one language. Checked arithmetic,
ordered maps, collection snapshot semantics, errors, deferred cleanup, resource
ownership, source-order effects and dynamic modules must agree exactly. The
interpreter, differential tests and fleet benchmarks are the practical oracle;
Lean correspondence proofs for selected lowering and optimization passes
supplement them. `xsht compile --explain` should report why a function was not
specialized, why an allocation remains, which values need a dynamic
representation and which pipelines did not fuse.

### Design questions

These come from the campaign but are language design, each needing its own RFC:

- **Zero-cost abstraction.** A pipeline such as `items |> where .enabled |> map .size |> sum`
  should compile to one checked loop with no intermediate collections, callback
  dispatch or reference counting where the semantics allow. This needs
  specialization, inlining, fusion and escape analysis together, and selective
  monomorphization of profitable generic instances. Prefer this to adopting
  TypeScript's type-level programming.
- **Representation.** Statically known records become native structs,
  nonescaping records need no allocation, an optional integer becomes a value
  and a presence bit, and enums become compact tagged unions. This needs no new
  syntax.
- **A compiler effect algebra.** Keep the language-level effects (`fs`, `net`,
  `process`, `env`, `time`) concise and inferred. Underneath, infer reads and
  writes per region, may-fail, may-allocate, may-block, may-call-back,
  consumes-resource and observes-identity, which decide whether reordering,
  elimination, fusion, parallelization and allocation placement are legal.
  `xsh-registry` and the Lean effect definitions are the starting point.
  Language-level effect handlers were
  [rejected](rfc/XSH-530-host-effect-handlers.md#consumer-gate-result-2026-12-22)
  for lack of a consumer. The IR should not rule them out.
- **Capabilities, not only effects.** An effect says what kind of operation code
  may perform; a capability says which authority it holds. Move toward code
  whose authority comes from the resources passed to it (`FsRoot`, `FsLock`,
  process handles) rather than ambient process authority. This serves
  agent-written code, deterministic tests, build isolation, caching and safe
  concurrency.
- **Ownership.** Static consumption tracking excludes aliases, resources in
  containers, projections and several indirect control-flow cases. Investigate
  inferred uniqueness, escape analysis and light affine resource semantics to
  move instead of copy, allocate on the stack, reuse storage and drop redundant
  checks. Do not add a Rust-style borrow checker to ordinary XSH. Include
  in-place reuse in the style of Koka's Perceus and FBIP work: an update to a
  collection that has one owner mutates its storage instead of copying it,
  with no observable difference. The binding store allows this.

### Principles

Source files stay directly executable. High-level code need not cost more at
run time. Types, effects and ownership are inferred where possible. Host
interactions and resource access stay legible. Optimization preserves the
executable language contracts. Deployed executables do not need the full
compiler. A feature that adds syntax ships only after `bench/codemode`
measures it against the frozen baseline, and features the compiler infers
without new syntax are preferred.

### Execution modes

Immediate execution is a defining property of XSH; interpretation is not.
`xsh script.xsh` always works, and the user need not know whether it runs the
interpreter, a prepared image or cached native code. Three modes implement
exactly the same language:

| Mode | Purpose |
| --- | --- |
| Interpreted | Immediate execution, development and the reference semantics |
| Cached native | Repeated execution of stable scripts |
| Standalone AOT | Deployment, system utilities, services and performance-critical programs |

## Campaign: shared filesystem engine (approved 2026-12-19)

### Goal and state

Closed on 2026-12-20; the donor revision is pinned in **Status**. The goal was to make one Rust filesystem
engine own traversal, metadata observation and deletion, with `xshi`, `fdu`, `fs.scan`,
`Path.remove()` and usr's `sweep` as thin consumers, and policy, orchestration and terminal UI in
XSH.

| Component | At approval | Direction |
|---|---|---|
| `fs.scan` | sequential native traversal, one record per entry | done: the engine's index, returned as one list |
| `fs.walk` | general streaming traversal | stays: it streams lazily and needs the `ignore` crate's gitignore rules, so the engine would replace nothing |
| `Path.remove()` | sequential descriptor-relative deletion | done: the shared deletion engine |
| `core/lib/fdu_scan.xsh` | builds a tree in XSH from records | done: converts the nodes of `fs.scan` |
| `core/lib/fdu_delete.xsh` | deletion planning in XSH | stays: the plan skips single entries, which tree removal does not |
| `crates/xshi/src/interactive/rmrf.rs` | separate scan and retirement | stays while it is journaled, since the shared remover cannot resume after a crash |

The donor is ish: its compact tree arena, bulk metadata enumeration (`getattrlistbulk` on macOS,
`getdents64` with selective metadata on Linux), parallel scanner and deletion paths.

### Slices

FS-0 to FS-2 form an early end-to-end slice and do not wait for `xshi` parity.

| ID | Priority | Work | Prerequisites | Acceptance |
|---|---|---|---|---|
| FS-0 | done | Profile `sweep` by phase on the owner's Mac. | none | [Recorded below](#fs-0-profile) |
| FS-1 | done | Port the scanner, pruned discovery and the deletion mechanism into `crates/xsh-fs`. | FS-0 | [Recorded below](#fs-1-deletion) |
| FS-2 | done | Add a native tree predicate that stops at the first violation without building paths, records or an index. Move `sweep` validation and removal onto the engine. | FS-1 | `sweep` targets below, with its eligibility and staged-removal guarantees unchanged. [A full run is recorded below](#full-sweep) |
| FS-3 | done | Refresh `xshi` parity from `c30a151` to `90ba1f58d3fd`. Every Linux scenario matches a live ish; [the record](rfc/xshi-ish-catchup.md#resumption-on-2026-12-20) lists what differs. | none | `cargo test -p xshi --test parity` with `XSHI_PARITY_ISH_BIN` |
| FS-4 | done | Hold a scanned tree in the engine behind `FsTree`, and plan and delete there. | FS-1 | [Recorded below](#fs-4-fdu): peak memory within 1.25× of ish on a million entries |

Consumers may stream, test or index, but share one traversal engine.

### FS-0 profile

Measured on 2026-12-19 on the owner's M1 Max Mac with usr's `sweep` at `6c6f0a83`, four jobs and
warm caches. Discovery, validation, `lsof` and Git checks ran read-only on the real home directory.
Deletion and `git gc` ran on disposable copies. CPU includes child processes.

| Phase | Wall | CPU | Work |
|---|---:|---:|---|
| Discovery | 8–10 s, 16 s on the first run | 32–35 s | `fd` visits 4.29 million entries and is nearly the whole phase |
| Git checks | 19–22 s | 56–64 s | 658 markers, 626 accepted; several `git` processes each at about 10 ms |
| `lsof` | 0.4–0.8 s per batch | 0.4–0.5 s | one batch per four eligible caches |
| Cache validation, 7-day cutoff | 0.06 s | not separable | 166 caches, 2 eligible |
| Cache validation, no age limit | 1.4–2.2 s | about 3–5 s | 11 caches, 72,021 entries |
| Deletion of one 13,344-entry, 803 MB cache | 1.15–1.27 s | 0.9 s | `Path.remove()`; ish's fast engine took 0.79–0.91 s and `rm -rf` 1.16–1.73 s |
| `git gc` on a clone | 0.07–0.25 s, 1.1–1.3 s for a 254 MB clone | similar | runs for every accepted repository |

A preview at the default cutoff spends about two thirds of its time on Git checks and one third on
discovery. At the clone rate, `git gc` over 626 repositories would add at least 10 s; that is an
estimate, since the profile did not collect real repositories. Package-cache cleaning was not
measured.

What follows for FS-2:

1. A faster engine alone could not make `sweep` twice as fast here, so the Git checks came first. usr
   `567de64a` shares them between repositories. A preview fell from 28–40 s to about 12 s with
   identical output over three paired runs. The time for a full run with `git gc` is still unmeasured.
2. Discovery is now about three quarters of a preview and the filesystem work that matters. Eight `fd` threads were no faster than four and
   used 1.5 times the CPU, so the gain has to come from cheaper enumeration.
3. The native tree predicate and deletion matter after a long gap between sweeps, not on a routine
   run.

### FS-2 predicate

`fs.tree_is_stale` covers owner, mount, modification and change times, rejected names and entry kinds.
It is discovery with a `stat` per entry, two workers per tree. Against `sweep`'s XSH version, warm, on
the M1 Max with APFS on 2026-12-19, with the same answers:

| Tree | Entries | XSH version | `fs.tree_is_stale` |
|---|---:|---:|---:|
| `node_modules` | 36,045 | 592–601 ms | 90 ms |
| `node_modules` | 13,344 | 231–232 ms | 35–36 ms |
| Cargo `target` | 8,914 | 191–193 ms | 37–39 ms |
| `node_modules` | 4,195 | 60–61 ms | 8 ms |

### FS-4 `fdu`

`fs.scan` returns an `FsTree`: one immutable value that holds the engine's index, 64 bytes and a name
per entry. A script reads it through batched queries (`summary`, `nodes`, `children`, `ancestors`,
`removal`) that return only the rows it asks for. `fs.remove_scanned` deletes chosen entries with two
workers and returns the updated tree, which shares unchanged chunks with the old one. `FsTree` is a
type of its own, like `Digest`, not a general native-object mechanism.

On 2026-12-20 on the M1 Max, APFS, a tree of 1,001,010 entries, peak footprint / resident memory:

| Operation | XSH | ish | Footprint ratio |
|---|---:|---:|---:|
| Delete everything through the browser | 175 / 197 MB, 84.8 s | 141 / 150 MB, 88.9 s | 1.24 |
| `fdu --summary` | 110 / 131 MB, 2.4–2.7 s | 3 MB, 2.3 s | – |

ish's summary streams and keeps no tree. An XSH applet starts at about 35 MB, and the node list in
XSH values cost about 2.3 KB per entry. After a browser scan macOS reports 115 MB for XSH and 61 MB
for ish, but it leaves out the pages that `realloc` moved: the same arrays allocated up front take
106 MB in ish. On Linux musl (ARM64 VM, XFS), the browser with 1,001,001 entries peaks at 120 and
126 MB for XSH and 108 and 101 MB for ish, 1.18 times as much.

### FS-1 deletion

`Path.remove()` and temporary-directory cleanup remove trees with two workers (one on [XFS](#xfs)), through open
directories, in inode order and without `fsync`. Trees under a few hundred entries stay on the calling
thread. Measured on 2026-12-19 on the M1 Max, APFS, 30,000 entries, on a busy host:

| Tree | Engine / `rm -rf`, wall | `Path.remove()` before | After |
|---|---:|---:|---:|
| Flat | 0.66× | 2.61 s | 1.82 s |
| Wide | 0.69× | 1.82 s | 1.34 s |
| Mixed | 0.75× | not measured | 1.63 s |
| Deep | 0.58× | 2.40 s | 1.44 s |

The pinned ish took 1.58, 1.39, 1.86 and 1.52 s, so XSH is 15% slower on the flat tree and faster on
the others. On ext4 the engine took 0.45–0.64× the time of `rm -rf`, but that host was running out of
PIDs, so remeasure before relying on it. Reproduce with
`cargo run --release -p xsh-fs --example remove_bench SHAPE ENTRIES ROUNDS`.

### XFS

Qualified on 2026-12-20 with static musl builds in a disposable ARM64 Alpine VM, never on a shared
host:

- The `fs` and `path` stdlib tests pass: 208 as root, and 143 of the `fs` tests as an ordinary user.
- `fs.discover` returns what `fd` returns, in 4–12 ms against 12–15 ms. `fs.tree_is_stale` gives the
  right answers.
- `xfs_repair -n` finds nothing after the deletions.

Two bugs were found and fixed. `fs.copy_file` with `sparse: "never"` kept the holes, because XFS
shares extents. Deletion took up to 3.5 times as long as `rm -rf`, because two threads that unlink on
XFS wait for each other in the kernel; the engine now uses one worker there. Time relative to
`rm -rf`, 40,000 entries on an in-memory disk, median of 8 alternating rounds:

| Tree | Two workers | One worker |
|---|---:|---:|
| Wide | 1.67× | 0.87× |
| Flat | 3.50× | 0.93× |
| Mixed | 3.30× | 0.97× |

In a container whose overlay sits on XFS, the engine sees overlayfs and still uses two.

### Full `sweep`

Timed on 2026-12-20 on the M1 Max on disposable copies of a fixture: 30 repositories to collect, 90
stale caches, 221,000 files, and npm, uv and Go caches. The host was busy, with loads up to 40.

| `sweep` | Runs | Wall |
|---|---:|---|
| Before the engine | 6 | 43–87 s, median 63 s |
| With the engine | 6 | 39–65 s, median 54 s |

Deleting the caches takes 19–48 s of a run and dominates it. Git GC takes 4–11 s for 30 repositories,
and npm and uv together 3–10 s. Nested worker concurrency did not show up as a cost. `lsof` runs once
per four caches; usr #254 cuts it from 0.39 to 0.28 s. A preview of the owner's home went from 34.0 to
14.1 s, so the 2× target is met for a preview and not for a full run.

### `xshi` on macOS

Done 2026-12-20: `cp`, `mv`, `rsync` and `rmrf` use the same journaled engine as on Linux, and all
373 macOS parity scenarios match ish. Retiring ish there needs the owner's decision. One gap remains
on both systems: ish's newest `rmrf` journals a batch in one `.group` record, which `xshi` does not
read. It refuses that directory and keeps every file until ish recovers it.

`xshi -c` refuses control flow and functions, which `ish -c` accepts through its POSIX engine. That
is deliberate: `xshi` does not get a second shell evaluator.

### Targets

| Workload | Target |
|---|---|
| Metadata traversal | match or beat the pinned ish scanner |
| Pruned discovery | beat `fd` on equivalent discovery workloads, with no greater CPU cost |
| Stale-tree validation | at least 3× faster than `sweep` at FS-0 |
| Recursive deletion | beat native `rm -rf` on representative development trees |
| `sweep` end to end | at least 2× faster on representative home-directory fixtures |
| `xshi` `fdu` | match the pinned ish in behavior and throughput |

### `fd` retirement gate (owner direction, 2026-12-19)

Native pruned discovery is the first FS-1 deliverable. It beats `fd` on APFS and ext4:

| Home directory, `sweep`'s rules, 4 workers | Entries | Matches | Wall, XSH / `fd` | CPU, XSH / `fd` | Peak memory, XSH / `fd` |
|---|---:|---:|---:|---:|---:|
| M1 Max, APFS | 4.10 million | 836 | 9.09 / 10.46 s | 32.5 / 37.7 s | 3 / 25 MB |
| Ryzen 9950X, ext4, static musl | 7.52 million | 1,652 | 0.92 / 2.67 s | 3.6 / 10.6 s | 1 / 109 MB |

These are medians of five alternating rounds on 2026-12-19 with warm caches, on hosts that were also
running other work. The results were byte-identical. Reproduce the XSH side with
`cargo run --release -p xsh-fs --example discover_bench PATH 4 cost`. The 1.5× goal is met on ext4 but
not on APFS, where about three quarters of the time is the kernel opening 502,000 directories at
about 30 µs each; bulk attribute listing, inode order, more workers and `searchfs` were all slower
or no better. [XFS](#xfs) is measured separately; do that only in a disposable VM, because
benchmarks on a test XFS mount exhausted a shared host's PIDs. Through the public `fs.discover`, with
process startup included, the same APFS home took 7.61 against 8.84 s, 30.0 against 34.8 s of CPU and
22 against 31 MB.

**Owner decision, 2026-12-19: managed `fd` stays installed.** First-party callers still move to
`fs.discover`. The gate below applies if removal is reconsidered.

Once XSH beats `fd`, retire the
external `fd` dependency rather than keep two traversal engines. Qualify the exact
options and semantics used by `sweep` first: roots, pruning, ignore/hidden policy,
name/type matching, symlinks, mount boundaries, raw filenames and errors. Compare
identical result sets and equivalent work on native APFS and Linux musl (XFS and
ext4), with wall time, total CPU, peak memory and visited-entry counts. The real
4.29-million-entry home-directory discovery fixture is the primary macOS gate.
Target at least 1.5× faster wall time and no greater CPU than `fd`, as a stretch
beyond the required measured win. Do not force index materialization for discovery.

Consume the qualified native discovery in usr immediately; audit other first-party
fleet `fd` callers and migrate them incrementally. Remove managed `fd` installation
and lock entries only after all required callers and supported hosts qualify; do not
reimplement unused `fd` features or remove a user's independently installed tools.

### Boundaries

The donor's measurements show that parent `fsync` costs nothing measurable on APFS but makes fast
deletion take 1.6–18× as long as `rm` on ext4, against 0.51–0.73× without it. On 2026-12-19 the owner
accepted non-durable unlink for fast deletion on Linux, matching `rm`. macOS keeps the sync. See the
[donor evidence](https://github.com/joshuarli/ish/blob/master/docs/fdu-apfs-handoff.md#lean-fast-deletion-2026-12-19).

FS-2 follows the order that FS-0 found. The owner prefers `xshi` to
become the successor to ish; retiring ish needs a separate decision.

## Later

- XSH-66: remaining inference comparison drift; see [inference evidence](PERFORMANCE-INFERENCE.md#campaign-close).
- LAP-20: remain parked by owner choice to retain gnu-stubs.
- LAP-52: owner-deferred platform work.
- LAP-87, LAP-88: complete the aarch64 musl and zlib security proofs where the host can run them.
- LAP-16: physical sound and wireless hardware enablement remains out of scope.

### XSH in XSH

An XSH frontend (lexer, parser, checker and lowering) written in XSH, compiled by
XSH's own native backend. The owner wants the idea kept but not started until nearly
everything it stands on has matured (2026-12-22). No work is authorized here.

The appeal is a demanding consumer with strong oracles, and a language that carries its
own implementation. Rust would keep the runtime, the Lean definitions would stay
independent, and the language would gain nothing that exists only to make a compiler
convenient.

Why not now:

- Interpreted XSH is too slow for it. A minimal lexer without f-strings, command syntax or
  diagnostics read `core/lib/awk.xsh` (229,444 bytes, 53,883 tokens) in 106 to 120 ms on an
  Apple M5 Max, about 2 MB/s. In a hosted Linux arm64 Lint run the Rust frontend read,
  lexed, parsed and resolved imports for 2,276 files in 1.80 s of thread time. The hosts and
  inputs differ, so this only shows a gap of several times.
- The frontend still changes daily, so a second implementation would chase it.
- The runtime is larger than the frontend and stays in Rust, so the port would not remove
  the Rust toolchain from the build.
- [XTS](https://github.com/laputa-systems/xts) already is a compiler written in XSH and finds
  the same deficiencies.

Revisit its viability when all of these hold:

1. The [stabilization phase](#status) has ended.
2. [Native compilation](#campaign-native-compilation) is qualified on fleet workloads.
3. The natively compiled XSH lexer agrees with the Rust lexer on the whole corpus at a speed
   close enough to replace it.
4. The grammar and checker have settled enough for a port to finish.
5. The port would delete its Rust counterpart, component by component, rather than leave two
   to maintain.

Then start with the lexer and parser alone, and decide on the checker from that result.
