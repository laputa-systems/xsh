# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

**Performance campaign active (2026-12-05). Persistent prepared programs (XSH-229) landed in `4c98de932`; qualifying them and the operational supplement below come next.** Parallel lanes were each gated on the integrated tree before push. Against base `f7cfd9b05` (verification build, `instructions:u`, interleaved pairs, both Laputa oracles byte-identical at Laputa `b0258d17`), the Laputa catalog fell from 4,004M to 3,525M instructions (-12.0%) and the world plan from 5,934M to 4,987M (-16.0%) at `678eb278b`. These are verification-build counts, not shipping wall time: link-time optimization in the shipped profile already removes part of what the inlining slices save (lane 33: catalog -2.55% verification, -0.63% shipping). No shipping timing window has run since the December 4 winddown; run one before any headline claim. Accepted on master: the consumed-receiver and named-callback fixes (`f7cfd9b05`, `66d0ab533`); whole-input sort for integer keys and key columns (`770f129d3`, `2c92eebef`); one-allocation string results and static call binding (`03c1a5b25`, `f97f5e4ac`); source-row and span lookup sharing (`9839e5e72`..`8ccc70b62`); inline index/try/fallback stores (`df33c9256`, `f47b48fad`); main's argument domain and identical-expectation checks (`a564c5bb3`, `abf6f4bd7`); in-place JSON `require` (`492607c3a`); typed wide returns (`490b9e295`); integer pipeline callbacks, -91% on the abstraction pipeline pair (`a2f13d566`, `4f5f4b3dd`); the inline-call panic fix (`7f35d82d9`); checker call-instance and record-domain reuse (`82d01bad8`, `eaabcc5da`); one-pass plain JSON decode with incremental limits, -12% on core-json-large (`eb7ab0717`, `b3d1f5021`); per-variant instruction decode and verified field reads, -5.5% world plan (`1a1e65888`..`de0e16492`); in-procedure list appends, -90% to -98% at 8,000 appends (`9689dab2a`, `890071db8`); frame-call identity and lease reuse (`4af6d3bac`, `34eefd4d9`, `70e33c488`); packed span-key sorting (`1d8c09406`); linear top-level appends without published readers, with failed-assignment atomicity (`0a4032ccb`, `29cdb0153`); typed integer trees by bounded recursion (`8c41f699b`); sorted owned host-scope parents (`8b1d397f2`); mutable-capture-only refresh after calls, -23% on the capture fixture (`99c48c58c`); inlined arena and symbol accessors (`5be8e051c`, `2abde4b37`); shared module body fact rows, -2.9% catalog (`678eb278b`).

**Owner steering for the next phase (2026-12-05).** Prefer structural improvements that remove machinery over narrow fast paths. Planned split: module preparation and reusable artifacts about 35%, binding and value representation 30%, general calls, expressions and pipelines 20%, profiler fidelity and qualification 15%. Defer specialist utility tuning, scheduler redesign (XSH-192) and marginal instruction-count reductions. Instruction counts are supplementary evidence; results qualify on shipping products in a quiet timing window. Keep the scoreboard's primary targets open and specialist applications separately budgeted. In order:

1. **Persistent verified prepared programs (XSH-229), landed in `4c98de932`; not yet qualified.** Default on under the user cache directory; `XSH_PREPARED_CACHE=off` keeps fresh-source rows. A hit still loads and parses the source closure, digests it, decodes the image and runs the full verifier. `module.load` is not covered yet (lane 40). The landing's numbers are verification-build instruction and task-clock counts; the macOS runtime-identity path (Mach-O `LC_UUID`) passed on native macOS arm64 at `0a2154958` (macOS 27.2.1, verification build: its unit test, the seven `prepared_cache` and three `module_resolution` integration tests, and an end-to-end pass over first store, unrewritten hit, edit and restore, four kinds of damage, off, the default `~/Library/Caches/xsh/prepared` directory and a copied binary; a hit ran 299M instructions against 624M off and 716M cold). Qualify on shipping products per the supplement before any headline claim. The module error contract stays (D5, XSH-233).
2. **Binding publication architecture (XSH-225).** Compare selective publication from verified read sets, shared collection representations, and one canonical binding representation with indexed access. Acceptance is linear collection construction with calls, branches, `match` and transformations in the loop body. The ticket's mixed-inventory workload is the acceptance.
3. **Profiler route fidelity (XSH-234)** before adding execution routes. Required attribution stays in `xsht`; hardware counters stay optional.
4. **Natural abstraction.** Common typed execution machinery for procedures, pure functions, callbacks and stages. Report absolute performance of both helper and direct forms; the ratio alone does not judge a change. Include the live operational contexts of XSH-240.
5. **Verified execution boundary (XSH-235).** Make payload/store provenance a type invariant; focused formal work only on boundaries that justify unchecked access, publication elision, prepared-program reuse and ownership transfer. Broad Lean expansion stays paused.
6. **usr sync in the primary portfolio.** Compare the XSH implementation with its Python predecessor on short commands, warm reuse, filesystem work and large syncs; separate computation, preparation and host operations; compare equal durability guarantees (XSH-228). XSH-230 (umask) is fixed.
7. **Shipping measurement window.** Fixed campaign baseline, immediate predecessor and the current XSH/Laputa pair, with complete oracles, absolute latency and memory.

**Unattended operation (owner, 2026-12-05).** The owner is away and takes the parent's recommendation on every open decision; the goal is to finish this roadmap. Record each decision taken on the owner's behalf under **Decisions taken while unattended** below.

- **Protocol (throughput mode).** Lanes prove a slice with the verification build, focused tests and interleaved `instructions:u` pairs; they do not run the gate. The parent integrates lanes in batches without squashing, runs one change gate per batch in `.work/wt/gate` with paths from the last gated commit, fetches, and pushes the batch when it passes. Prose-only commits to this file and `TODO.md` take the native `mdtool` check. Wall-clock acceptance is deferred to the shipping window, where a slice that does not hold is reverted. A risky runtime change is not integrated until an independent adversarial review and a differential run of base against candidate have both reported; review claims are proved or refuted with a test before they are acted on.
- **Codex is exhausted (2026-12-05 22:56 UTC; resets 2026-12-12 13:01).** Its usage limit stopped lanes 57, 58 and 66 mid-run. As the owner's plan says, lanes are native Claude Opus lanes (medium effort) from here, and reviews stay with Gemini while its five-hour quota lasts. Lane 66 was finished by the parent, lanes 57 and 58 were handed to Opus lanes with the previous agents' notes. Until then the rest of this paragraph is history.
- **Who does the work.** The parent (Claude Fable) orchestrates, integrates and verifies; no other Fable lanes. New lanes run through the Codex CLI until its usage runs out: `gpt-6.2-astra` at high effort for the hardest structural work, `gpt-6.2-sol` at high effort for expert lanes, `gpt-6.1-terra` at high effort for worker lanes (the newest Terra available). Driver: `.work/tmp/codex/run.sh NAME WORKTREE MODEL EFFORT PROMPTFILE`, one non-interactive `codex exec` per lane with stdin closed, rules in `.work/tmp/lane-common-codex.md`, results in `.work/tmp/codex/NAME.N.{md,jsonl}`; continue a lane with `run.sh ... resume THREAD_ID`. When Codex is exhausted, fall back to native Claude lanes (Opus, medium effort), sparingly. Adversarial reviews and design consultations go to Gemini (`agy`, `gemini-4-neon-xhigh`, read-only in a detached worktree) while its five-hour quota lasts (exhausted 18:06 UTC on 2026-12-05, resets about 20:45 UTC); otherwise to a read-only Codex run of the other model (`CODEX_SANDBOX=read-only run.sh ...`: Sol reviews Astra's lanes, Astra reviews Sol's). Codex stops reviews of changes to the verifier's acceptance rules and to the in-place method classification: the provider's content filter ended five runs on lanes 58 and 55 with no report, whatever the wording. Those reviews wait for Gemini; do not retry them on Codex. A delta review of lane 41R was stopped the same way after three earlier reviews of that lane went through, so treat any Codex review of evaluator or verifier internals as likely to fail and have the Gemini route ready.
- **Evidence.** Raw results worth keeping go under `.work/evidence/` (reviews, the sort anatomy and its microprograms, paired closure rows, the hit design consultation); summaries go in commit messages and here.

**Work queue (2026-12-05, in order within each wave; waves overlap where files do not).**

Wave 1, in flight:

1. **Batch gates.** Batch 1 (lanes 28, 45, 44) passed 43 of 44 cases. The failing one, `test-tooling-unit`, fails on one test, `lint_callable_alias::…callable_aliases_keep_schema_contexts_and_preserve_default_values`, which also fails at `6a1c3632f`, before the batch: it is older than this campaign's lanes, and lane 62 (Terra) is fixing it. Another session pushed local master through `470b23783` and added four commits of its own (`3b057e039`..`e0f3e5322`: `argv[0]` for children, no creation of a missing home for the cache, a lint fixture). Local master is rebased on that; the gate for everything since `e0f3e5322` is running. Assume origin can take whatever is on local master, so only reviewed work goes there. The lint regression came from `4e9b8ea1b` (structural aliases made transparent to callable-contract equivalence); lane 62 fixed it in `a37162515` by comparing declared schema contexts in the lint only. **The gate needs a quiet host.** Its runtime budget is fixed per tier: at load 90 the batch-2 run finished 17 of 52 cases before the budget expired, and a rerun in chunks at load 100 to 145 timed out in `source`, `test-runtime-unit` and `test-lowering` (explicit `--case` also rejects some plan entries, such as `test-formal-raw-export` and the `native-*` prefixes, so chunking by case is not a way around it). No case failed on an assertion except two tests since fixed: the `FsRoot` registry census (`cf9b1fcf7`) and the staged-marker race in the interrupted copy test (`133791549`). Run the gate over `e0f3e5322..master` only when no lane is compiling, then fetch and push; hold new build lanes for that window.
2. **Lane 40, `module.load` image reuse: landed on local master (`62dabdf18`, `9e6ba79ad`).** Rebased over the cache trust rules by a Sol lane: `is_published_name` also admits `<64 hex>.module.xshprep`, with tests for module eviction, writable and hard-linked images and foreign names; warm Laputa catalog -13.72%, plan -7.86%, cache off +0.03%; each cold oracle stores 105 module images and warm runs leave their inodes, mtimes and bytes alone. The rebase found a failing fixture on master (the Lean record document still held the symbol IDs from before `digest_stream` and `read_chunks`); the parent refreshed it. The review fixes are in: the cache handle is a field of the evaluator instead of a process static, a warm decode interns into the parsed module's symbol owner, and the tests prove reuse by unchanged inode, mtime and bytes; two of them fail with the fix reverted. Warm Laputa catalog -13.77%, plan -8.02%; a miss costs +6.45% and +4.46%; 727 native tests over the 35 `module.load` files pass off, cold and warm. The rebase has to make master's cache trust rules (`is_published_name`, eviction, permission and link checks) cover module image names. The author found a verifier gap, filed as XSH-256.
3. **Lane 41R, binding publication repair (XSH-225; Astra): landed on local master (26 commits through `b0225b6bf`); follow-up lane 66 landed too (`0cfa1ea4f`, `0d9721a58`, `b68457173`, `8e22209c6`).** Lane 66: a view of at most one eighth of a backing buffer of 64 KiB or more is copied once when it enters a binding (XSH-264: 300 small slices of distinct 1 MiB buffers peak at 32 MB instead of 340 MB, for `Bytes.slice` and both bracket forms); eight plugin variants of the review's stale-slot scenario ran clean and a guard test pins the namespace invariant; two failing slots, a changed failure and a root write after a failure are now reported and cleared correctly, and a `defer` no longer reads a failed slot's stale value; `xs = xs + suffix` with a leased callback in the prefix was quadratic and now appends in place; the untested hunks have tests. No row above +0.1%; verified by the parent on master (oracles off, cold, warm; 143 focused tests). On the integrated tree (with lanes 40, 60 and 65) the six binding-publication files, both Laputa oracles with the cache off, cold and warm, and the live-context witnesses pass; loops -95% to -99.5%, catalog -1.09%, world plan -0.80%. The Gemini delta review (`.work/evidence/review-lane41r4-gemini.md`) made three claims, which the parent ran: the stale-slot scenario after a failed root refresh did not reproduce (right output, nothing on stderr, base and candidate); the retention claim is real but narrower than stated, since bracket slices already pinned their buffers on master and only `Bytes.slice` changed (XSH-264); the missing tests are missing. Lane 66 (Astra, `fix/lane66-binding-followup`) adds one retention rule at publication, settles the reachability question with a trace, fixes the refresh failure state for two failing slots, and adds the tests. Earlier state: The third repair fixed the unwind after a failed refresh, shares byte slices instead of copying them (4,000 appends of a record with a sibling buffer allocate 1.0 MB against 39.9 GB on the base), and commits in place with a leased callback in the prefix (0.96 MB against 770 MB). Loops -94.9% to -99.5%, controls -5.2% and -6.5%, catalog -0.95%, plan -0.65%. Still open and recorded with a skipped scaling test: appends copy while a hook is armed, under trace, or in a context scope (item 15). The 25 commits merge onto master without textual conflict; backup at `backup/lane41-repair-f085f7334`. Third review: The review (`.work/evidence/review-lane41r3-sol.md`) asks for four things: a failed root refresh must not block unwinding (a suspicion, treated as a defect); normalizing a compact view copies its sibling fields and backing buffer on each append; a leased callback in the prefix sends every append to the copying fallback; and appends still copy while a signal hook is armed, which is item 15. After this round the new commits get a delta review and the lane lands. Second repair: All three second-review findings reproduced and are fixed (refresh by per-binding write revision; compact representations normalized at publication; the suffix transfers ownership, so a live `FsRoot`, stream or callback lease no longer makes appends quadratic: allocation grows 2.2x to 3.4x for 4x the appends). The review's suspicion also reproduced, on the pre-lane base too: after 270 dependency reloads a retained record showed another key's spelling, because `module.load` dropped the old program's symbol owner; records crossing programs now own their dynamic key spellings. Accumulation loops -94.9% to -99.4%, the two controls now -3.6% and -5.0%, Laputa catalog -0.96%, plan -0.67%; 1,389 native tests and 99 differential programs pass. Second review: The review (`.work/evidence/review-lane41r-sol.md`): a scope write that replaces a callable with another specialization of the same declaration is not seen by the root frame, because the refresh test uses language equality; a compact record representation now stays in the store and nested path assignment through it fails; a live host capability in scope (an `FsRoot`, a stream, a callback lease) disqualifies every in-place append, so the loop is quadratic again. List evaluation order, failure atomicity, uniqueness and snapshots held up. The second repair also has to bring the two regressed controls within 1%. Earlier result: Four of the review's six claims reproduced with tests (tombstone visible at block-exit cancellation, during error unwind, to `module.load` children and through `+=`); the two shared-representation claims did not. The binding store now holds the complete list through argument evaluation, dispatch, cleanup and unwind, a successful self-append commits its validated suffix through the store, and all four append forms share one take gate. Top-level accumulation loops -94% to -99%; Laputa catalog -0.78%, plan -0.63%; two already-linear controls regress against the pre-lane base (match in `let` +4.54%, interpolation +2.07%), which the second review is asked to explain before integration. 0 of 99 differential programs diverge.
4. **Lane 49R, live-context liveness repair (XSH-240; Sol): parked on `perf/lane49-live-contexts` (`ac8edbe71`); not landed.** Round three reproduced all eight findings of the second review and fixed them with one evaluator work budget on every route, each charge proved by a mutation (`.work/evidence/lane49r/`). With the exclusions lifted the gains held (helper -39% to -40% under a deadline or an owned child, integer pipeline -91% under a hook, deadline or owned child), but every no-context row exceeded +0.5% (up to +2.3%) and the world plan cost +0.68%. The fallback that restores the base exclusions and keeps the liveness fixes still costs +0.96% on a no-context integer pipeline and +0.66% on the world plan, over the campaign limit, so it is parked too. Cause: a per-route budget charge with no cheaper place to sit. Retry condition: slice (a) of item 17, whose statement driver has one checkpoint per statement and loop turn; that lane takes this branch's tests, route audit and mutation list as acceptance. The measurement harness (`439794ae7`, `b137452e2`) is on master; the liveness gaps that are older than the lane are XSH-263 (a `within` deadline does not interrupt a materialized `sum` or `repeat`; a pending signal waits behind a later fault). History: The first repair added polls where the first review pointed; the second review (`.work/evidence/review-lane49r-astra.md`) found the next unpolled sites: a direct scalar call after a swallowed deadline, `any`/`all` predicates ahead of a pending signal, materialized stages drained between polls (older than the lane, against SPEC 10.4), a 256-step bound that does not compose across expression entries, a duplicate cleanup diagnostic, and a re-armed cancellation that interrupts an abandoned worker's own deferred action. It also found that the measurement harness wrapped three fixtures wrongly. The third round replaces per-site polls with one evaluator-owned work budget that every unit of unpolled work charges, zeroed by events that make a poll due, with interruption mode as evaluator state. If that cannot keep both the bound and at least half of the measured gains (helper -40%, pipeline -91% under a deadline) with no-context rows within 0.5%, the lane restores the base exclusions and its goal moves into evaluator slice (a) of item 17.
5. **Lane 57, parse-free and check-free cache hits (Astra, then a native Opus lane): rebased onto master with three module commits through `a12f0e3e7`; the review asks for changes; fixes and the check-free hit in progress.** The Gemini review (`.work/evidence/review-lane57b-gemini.md`) found the module key and its ID remapping, the manifest replay and the failure paths sound, and three defects: entry dispatch still reads the `main` call's arguments, the ordinary-tail case and `main`'s declaration span from the image without checking them against the verified driver; the module search context now includes the raw operand path, so one file loaded as `plugin.xsh`, `./plugin.xsh` or through a symlink runs its top level again; the profiler's preparation phases are entered twice or early, so profile counts differ fresh and warm. Each gets a failing test first. A `module.load` image is now keyed by the plugin's own closure and validated from file bytes before the plugin is parsed: on the 64-plugin catalog the edit row fell 17.4%, a miss 0.6%, and a hit only 4.5% (4,601M to 4,395M), because a warm run still parses and checks all 64 plugins to obtain their export interfaces. The remaining slice stores that interface in a module image tail, checked against the verified program at installation, so a hit runs neither parser nor checker; target -15% on the 64-plugin hit. Earlier state: The three review findings are fixed with tests (one opened entry shared by locator and loader; conflicting observations of one import path refuse publication; entry dispatch derived from the verified driver); the hit costs +0.15% for them (274.14M, still -35.3% against lane 40). A static hit no longer parses: 423M → 274M instructions (-35.4%), miss +0.29%, edit +0.50%; warm Laputa catalog -6.24%, plan -1.56%. The review (`.work/evidence/review-lane57-sol.md`) asks for changes: the locator and the loader observe the entry separately, so a symlink repointed between them publishes one tree's closure under another's locator; a path resolved twice during one load can keep one winner in the manifest and two edges in the image; the run-plan facts read from the image (auto-main, skipped final step) are not checked against the verified driver. Decided: a dangling and an absent candidate stay interchangeable on replay, since the fresh loader treats both as "try the next" and no output differs. The module check-free hit still needs a per-plugin closure manifest and a module image tail, after lane 40's follow-up lands.
6. **Lane 60, decoder and verifier cost (Sol): landed on local master (`1068b358c`, `1f44bf0ad`, `d2bff5b73`), reviewed clean (`.work/evidence/review-lane60-astra.md`).** After the rebase: static hit -7.61%, 64-plugin hit -7.52%, Laputa catalog -0.42% off and -2.37% warm, plan -0.27% off and -1.36% warm. Cached payload descriptors, no return-flow rebuild for owners with no try or loop, packed producer ancestry reused: static hit -7.54%, 64-plugin hit -7.44%, cache off -1.50%; warm Laputa catalog -2.34%, plan -1.39%. A test-only replay of the old scanner and full return analysis gave 88,892 identical verifier and image-error events. No remaining removable item reaches 2%: the rest of verification is proof work, so the next step is verifying shared modules once (item 13). The 64 plugin loads make 424 import occurrences of 40 distinct modules; a unit must export callable contracts, producer summaries keyed by return projection, and binding evidence.
7. **Lane 58, in-place evaluation of pure builtins (Astra, then a native Opus lane; item 4): landed on local master (nine commits through `35a43e64b`); the delta review's two items are recorded in XSH-234 and XSH-262, not fixed.** The follow-up found that one shared route for in-place statement values costs +0.5% to +0.75% on six abstraction rows (patch kept in `.work/evidence/lane58/`), and could not build a verified program for the wrapper-mode gap. Against master before it (parent's pairs): Laputa world plan -4.20%, catalog -0.76%; the lane's rows against its pin: directory rows -6.3% to -6.8%, abstraction branch -6.1%, stage -2.7%, `core-traversal` -4.2% to -5.7%, JSON about -1%, no row above +0.04%. The keyed-sort gain it was written for no longer shows because master's `sort` rewrite removed that cost first (with the older core it is still -15% to -16%). The rebase kept master's three-way inline outcome in place of the lane's own escape fix (the test stays), classified `FsRoot.read_chunks` as effectful, and added one commit: in-place comparisons, value methods and byte lengths run on the inline tree, because on master they had left it for the in-place evaluator, which repeats root publication and stream registration at every node (+2.8% and +1.7% on two abstraction rows before the commit). The Gemini delta review (`.work/evidence/review-lane58c-gemini.md`) found no reachable panic and no semantic difference, and two things now with the lane: trace and coverage choose the inline tree for `let`, assignment and `if` values where normal and profile runs use the in-place evaluator (same results and counts; new), and a verified image could evaluate `Result[T]? ?? fallback` in place without its wrapper mode (older; not producible by the compiler). Verified by the parent: both oracles on both routes, cache off, cold and warm; the native sweep on both routes (only `run-argv.xsh` fails, environmentally). Earlier state: The repair round proved the `?` escape defect (ten cases leaked the cleanup context and dispatched `get` twice on the default route) and fixed it, kept ranges scheduled, and found the generic `??` case not reproducible (pinned by a parity test); 2,711 native tests passed and no measured row rose more than +0.08%. The rebase has to reconcile its escape fix with lane 64's three-way inline outcome, which solves the same problem on master. Earlier state: The Gemini review (`.work/evidence/review-lane58-gemini.md`) found the registry classification, the verifier's independent derivation of the in-place marks, the depth bound and receiver handling sound, and four defects: a `?` that escapes inside an in-place expression is reported to its caller as a declined fast route, so the expression runs two or three times and a `ctx` label stays on later cleanup reports (older than the lane, widened by it); `??` on an optional `Result` in an inferred generic function ignores the wrapper mode in place and returns the fallback instead of the present `Err` (the bare form is wrong on master too); an in-place range evaluates its end before validating its start; in-place prefixes are evaluated again when a later sibling is scheduled. The author proves each with a failing test and fixes the first three now; the fourth is lane 64's preflight, checked again when lane 58 rebases over lanes 41R and 64. The registry classifies each method overload once and the verifier marks a call in place only when every overload of the name is synchronous native value work: keyed sort -19% to -20%, Laputa catalog -1.10%, world plan -5.56%. Three Codex review runs were stopped by the provider's content filter; a fourth, narrowed to evaluator semantics, is running, and the image and verifier-rule part goes to Gemini after its quota resets.
8. **Lane 59, `sort` key restructuring (Terra): landed on local master.** Each key computed once, key options resolved in the plan, field boundaries shared across keys: keyed check -67% to -70%, plain check -20%, keyed merge -43%, two-line sort +0.45%; fixes a failure on valid UTF-8 input with a numeric key.
9. **Native lanes:** 52 landed on local master (the plain JSON route no longer attempts a fast expression that cannot complete: `json-*` -15% to -17%); 54 landed (XSH-247: a stage value polled during shutdown now unwinds instead of panicking); 53 is done (XSH-242, XSH-245) and being rebased over the concurrent cache fix by a Sol lane; 55 (XSH-248 to XSH-250) and lane 40's fixes are still building.

9. (continued) **Lane 55, module boundary values (native Opus): landed on local master (eight commits through `1c6a45858`); XSH-248, XSH-249 and XSH-250 closed.** The repair round proved review findings 1, 3 and 4 with failing tests and fixed them: the checker refuses a type pattern that binds an unrequired module, a pattern-bound module is proven only from a proven source, a pattern condition holds only where it captures, and a loaded module gets byte arguments without having to read `args`. Finding 2's self-proving cycle is fixed; its unchecked-fact claim did not reproduce. A curried callable returned across a module boundary is still rejected at build time (XSH-266). The rebase needed one change: the verifier's field view now carries an interned name (lane 63). Verified by the parent on the rebased head: both oracles off, cold and warm; the native sweep (only `run-argv.xsh` fails, environmentally) and the module files cold and warm. Earlier state: The Gemini review (`.work/evidence/review-lane55-gemini.md`) found no regression for programs accepted before, and that the new verifier rules accept IR the checker would not produce: a type pattern naming a module contract proves a module slot without `require`; the capture rule trusts unverified checked types on block, match, capture and retry subjects and lets a slot take part in proving itself; a slot can be read in an arm that did not capture it. It also found XSH-250 fixed only for a loaded module that reads `args`. Each is to be proved by a failing test first; a rule that cannot be made sound is removed and its ticket restored. XSH-250: a loaded module reads `args` as `List[Bytes]` under a byte entry. XSH-248 and XSH-249 add verifier rules: a module slot bound only by match-arm captures on `require` is proven, and a dynamic call's result is accepted when it equals the return type of the callee's proven contract or of a non-optional callable export of a derived module receiver. New tests fail on the base; both Laputa oracles identical. Leftovers filed as XSH-257 and XSH-258.
9a. **Lane 64, effect replay (XSH-255; Sol): landed on local master (`0508484b3`, `3e19b6156`, `9df0286cd`).** The integration round reproduced the one review finding against it after the rebase (default route at the 32-machine limit where forced frames print `0`) and fixed it: the inline proof admits a scalar child only when its plan can complete, and no inline child opens a second machine. All 72 rows stay under +0.5% against the binding repair (`abs-branch-a` -18.8%, `abs-stage-b` -23.3%, `abs-pipeline-b` -17.1%, Laputa catalog -0.51%, world plan -2.05%). On master the parent ran both oracles off, cold and warm, 136 focused native tests and its replay and scalar probes on both routes. The Gemini delta review of the memo and the last fix (`.work/evidence/review-lane64b-gemini.md`) found both commits sound; its four findings are older than the lane (generic `??` in place, owned by lane 58's repair; `trim` observation and the call-depth boundary, in XSH-262; trace and coverage switching routes, XSH-234). With eligibility memoized per verified instruction no row is above +0.14% against its base and most improved (`json-*` -2.8% to -3.4%, `abs-branch-a` -13.3%, `abs-pipeline-b` -16.9%, Laputa catalog -0.53%, world plan -2.11%). History: The fix decides before evaluating any child whether an inline route can finish; its 56 default-against-frames comparisons pass. Measured by the parent against its base it costs `json-*` +8.3% to +10.1%, `abs-branch-a` +19.8%, `core-traversal` up to +6.0%, `directory-*` +3.5% and about +1.5% on most abstraction rows (`.work/evidence/lane64-pairs.txt`), because it replaced lane 52's per-site memo with a walk on every execution. The follow-up computes the answer once per site; target no row above +0.5%. A review by Astra is running. Original defect: A defect on master, found by the lane 49R review and reproduced on the campaign base: `{a: q.push(2), b: [n for n in [1]]}` pushes twice, because the speculative record route runs the method, meets a field it cannot evaluate and restarts on frames. The lane audits every "try fast, restart" site and makes abandonment after an effect impossible.

9b. **Lane 65, scalar route arguments (XSH-259, XSH-260, XSH-261; Astra): done, on master in `277ee4faf`, `2b5933c57`, `8ec29b81d`.** Arguments now bind by parameter slot, forwarded calls share one argument capacity (16), and inline `if` conditions accept `Status`; no measured row moved more than +0.1%. The parent reran its own reproductions on the candidate, on both routes. Defects on master found by the review of lane 64 (`.work/evidence/review-lane64-astra.md`) and reproduced on the campaign base: a `pure` function with two string or two callable parameters reads the wrong one on the scalar route (`label(" first ", " second ")` returns `second`; `apply_first(inc, dec, 8)` returns 7), a forwarded call with nine arguments panics the interpreter, and an `if` on a `Status` expression fails. Forced frames are right in each case. The lane adds a generated differential test over scalar plan shapes. The same review's lower-severity differences (lost traceback frame, eager coverage hits, unobserved `trim`, a value block that keeps a resource past its scope) are XSH-262, and its one finding against lane 64 itself (an admitted record whose scalar child declines opens an extra frame machine) goes into lane 64's next round.

Wave 2, after lane 40 lands (shared cache files; rebase lanes 57 and 60 first):

10. **Cache receipt (XSH-238) and occupied-cache miss (XSH-239).** Wire `effective_state` in `closure_rows.py` and `runtime_receipt` in `worker_dag.py`; reject rows whose receipt disagrees with their label; measure a miss at 0, 100 and 1,000 entries. Worker lane.
11. **Decode hardening (XSH-243, XSH-244).** Verify the run state and CLI plan; bound pre-verification work, including `semantic_symbol_positions` and module images. Expert lane; coordinate with lane 60.
12. **Transition journey (supplement 2b) and XSH-246** in `tests/runtime/prepared_cache.rs`. Worker lane.
13. **Unit images.** Store and verify shared import closures once per process, from lane 60's description and the parked `perf/lane31-shared-module-units` and `perf/lane35-reachable-imports` evidence. Astra. Acceptance: the 64-plugin hit and cache bytes; no RSS regression on the Laputa oracles.
14. **Rerun the closure rows and worker DAG** on the integrated tree; record hit, miss, edit and cache bytes beside each other.

Wave 3 (lanes 41R, 64 and 58 have landed; lane 49R is parked and its goal moved into item 17, slice (a)):

15. **Hook publication only on delivery (XSH-240 remainder; with slice (a) of item 17, which owns the live-context exclusions and XSH-263).** `indexed_root_publication_pending` is true whenever a hook is registered, which keeps hooked loops off the fast routes (8.8% of keyed `sort`, 17.9% of plain). Acceptance includes a growth test that fails today: `on USR1 [] {}` followed by a top-level `var xs: List[Int] = []` and `for i in range(SIZE) { xs += [i] }` must allocate linearly, as `check_publication_growth` in `tests/xsh/top-level-binding-publication-scaling.xsh` measures the other forms (an armed hook still copies the list prefix on each append).
16. **Top-level map accumulation (XSH-225 remainder).** `table = table.set(k, v)` stays quadratic; then shared list payloads and borrowed receivers (XSH-254) and list argument revalidation (XSH-253).
17. **Evaluator core, from lane 61's anatomy (Astra, read-only; report and per-symbol ledger in `.work/evidence/lane61/`).** On lane 58's binary an empty range loop costs 1,588 instructions per iteration in a procedure with no row decoded, no value cloned and nothing allocated: the cost is scheduling and scope ownership (two frame steps, signal service, stream pull, block push, resource release). `x = x + i` costs 3,335, an assigned procedure call 11,178, a captured callable 19,465, and a field read 3,329 at position 0 against 9,649 at position 40. Slices in landing order, each on the integrated head of lanes 41R, 49R and 58 because all but the last rewrite `explicit_run.rs`: (a) immediate statements and loop bodies that advance without pushing a statement record (empty loop to 1,100-1,320, addition to 2,430-2,830), admitted only for bounded, scope-transparent work; (b) rows decoded once at verification and addressed by instruction ID; (c) counted range and list cursors; (d) one typed call entry (XSH-191: procedure call to 6,200-8,700, captured callable to 10,500-14,500; report helper and direct forms in absolute terms under the live contexts of XSH-240); (e) verified field projection. The anatomy's estimate for real programs is modest: slice (a) is worth 1.2-2.3% of the Laputa world plan and 2.2-4.5% of a plain sort, slice (b) 0.8-1.4% and 1.1-1.9%; the world plan spends 7.3% in SHA-256 and most of the rest in preparation, so the cache lanes of waves 1 and 2 stay first for Laputa.
    - **Lane 63, record field lookup by interned name (Sol, finished by a native Opus lane): landed on local master (nine commits through `c1b44a0f2`).** Against master a field read at position 40 costs 66% fewer instructions in a procedure and at top level, position 0 costs 7.5% fewer, `record-return-b` 6.1% fewer, the Laputa world plan 0.35% fewer. Of the second review's three findings, the abort on a returned record and the stale key after a reload did not reproduce on the combined tree (the binding repair re-keys such records at each boundary; pinned by `tests/xsh/record-symbol-boundaries.xsh`, both routes, cache off, cold and warm, through 300 reloads); the wrong owner in `par-map` workers did, as a process abort, and is fixed, as is the same abort for a module's exported `let` record, which the rebase exposed. The ownership invariant is still an assertion (XSH-265). The lane's Lean change also repairs master's formal tree, whose `driver_program_cycle_is_rejected` certificate named a symbol ID that the two new preloaded symbols had shifted. Verified by the parent on master: oracles off, cold and warm; 385 native files, of which only `run-argv.xsh` fails, as it does on master on this host's BusyBox shell. Earlier state: Round two fixed the symbol-owner accounting, the foreign-owner race, the Lean reader and the verifier tests, and moved the map-backed spelling lookup to once per program: procedure field 40 -66%, field 0 -7.6%, top-level reads -0.9% (were +3.5%), `record-return-b` -4.3%. The Gemini delta review (`.work/evidence/review-lane63b-gemini.md`) found those sound and three defects where a vector-backed record crosses a program boundary: the new ownership assertion can abort the process when a module function returns a record with a field the parent never names (new); `par-map` workers and direct dynamic calls enter the root program's symbol owner instead of the executing one (older); a returned record keeps no owner, so after a reload a read can match a reused slot (older). The lane writes each as a test on the rebased head, where the binding repair changed what crosses, and fixes what reproduces; no assertion may be reachable from XSH. Earlier state: The spread between positions 0 and 40 in a procedure fell from 6,320 to 200 instructions per read (position 40: -65%); Laputa catalog -0.12%, world plan -0.43%; top-level reads cost +3.5% because a map-backed read now resolves the spelling each time. The review (`.work/evidence/review-lane63-astra.md`) found a symbol-owner accounting defect new in the commit (a shape can register a vacant symbol slot and later release another owner's spelling, so a lookup can match a spelling the record does not hold), an older race in foreign-owner interning, a field operand read from the wrong table in the connected Lean reader, and verifier tests that now write string IDs into symbol words. Round two fixes those and the top-level cost. It lands after lane 41R, whose key ownership at program boundaries it relies on.
18. **Profiler fidelity remainder (XSH-234):** trace and coverage still switch routes.
19. **Verified execution boundary (XSH-235):** provenance as a type invariant.
20. **`Bytes.find` and `Bytes.split` (XSH-252; lane 69, native Opus): landed on local master (six commits through `cd41c1812`).** Byte scanning was still material after lane 58: 30% to 65% of the time in `cut`, `join`, `comm`, `uniq` and keyed `sort` with a separator went to per-byte script loops. The two methods return what `Str.find` and `Str.split` return on any bytes (one-byte needles use `memchr`, longer ones `memmem`; split pieces are views, with retention tests), and the five commands use them: `cut -d` -56% to -72%, `join -t` -47% to -52%, `comm` -39% to -43%, `uniq` -36% to -56%, separated keyed `sort` -8% to -29% (lane's pairs, old core scripts against new on one binary); frozen core rows and both Laputa oracles flat. `cut` keeps its character walk where a multibyte character can contain the delimiter byte (GB18030, non-ASCII delimiters). Not adopted: `tac` (backward overlapping scan), `split`, `xargs` and the whitespace-field loops. Verified by the parent: both oracles on both routes, cache off, cold and warm; the native sweep and 24 core test files for the five commands on both routes.

Wave 4, consumers:

21. **usr:** USR-172's launcher stamp landed (usr `26674863`: a stamped launch costs 4.5M instructions against 5,263M for the full check of a 55 MB runtime; macOS unverified). The fingerprint migration to `hash.digest_stream` is filed as USR-173 and waits for a pinned runtime with the call. Then the usr sync portfolio of item 6 (XSH-228).
22. **Laputa:** the `FsRoot.read_chunks` adoption is filed as LAP-117 and waits for the same pin; the checkout stays read-only.

Wave 5, shipping window (item 7, supplement 5): stop every lane so the host is quiet; build shipping products for the campaign baseline `f7cfd9b05`, the predecessor and the current head; run the complete rows on Linux musl and native macOS arm64 with the oracles; record absolute wall, CPU, memory, preparation state and disposition per row; recheck `abs-record-return-b`; revert any slice that does not hold; then update the scoreboard and close the campaign items that are done.

**Decisions taken while unattended.**

- **Cache hits keep full verification (2026-12-05).** The evaluator's unchecked accesses (`payload_unchecked`, `verified_string`, `verified_span`, block and instruction ids) rely on the verifier, so a trusted sealed image would turn an encoder bug, a build-identity collision or a shared home directory into undefined behavior. Order instead: cheaper verification, parse-free hits, check-free module hits, unit images. Revisit only if verification still dominates afterwards, and then only as a split in which a linear structural verifier always runs and semantic proofs are trusted under an owner-only local directory.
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

## Sequence

The performance execution order below takes priority over the older slice dependencies in this table. Bring IFC and Lean items forward only for a performance change, an affected proof boundary or a concrete correctness problem.

| ID | Campaign and item | Owned files | Prerequisites | Acceptance command and condition |
|---|---|---|---|---|
| B1 | Performance: complete portfolio baselines and Laputa benchmarks | `dev/performance/`, Laputa `bench/` | M1 met; quiet host | `perf-gate-ready` then the [performance baseline commands](TESTING.md#performance-baseline), and `perf-gate-ready -1` immediately after each measurement; report each workload's median, spread and oracle, or inconclusive. Run Laputa registry rows under its testing instructions. |
| O2 | Performance: evaluate the Stats shape counterfactual | `dev/performance/stats_shape*` | O1; quiet host | `perf-gate-ready`, `python3 -B -m dev.performance.stats_shape`, then `perf-gate-ready -1`; establish whether a field-name cliff exists or retain a general replacement within 5%. |
| F6 | Performance: complete memory views, cross-thread frees and high-water marks | `src/mem_track.rs`, profiler | F4 | `cargo dev gate src/mem_track.rs` and the affected profiler paths; cross-thread-free fixture reconciles and worker peaks are not labelled RSS. |
| O4 / XSH-191 | Performance: investigate remaining helper call and frame cost | `src/runtime/eval/`, `dev/performance/` | B1; attribution and quiet host | `cargo dev gate` on changed paths and interleaved abstraction measurements; preserve call, pruning and traceback behavior. |
| IFC-1 | Functional cores: extend structural membership correspondence | `src/runtime/eval/type_view.rs`, production adapters, `formal/Xsh/Core/Membership*.lean` | finite domain and retained contract assumptions in `formal/README.md` | `cargo dev gate src/runtime/eval/type_view.rs` and `formal/scripts/check-inventory.py`; compare production acceptance and rejection with Lean. |
| IFC-2 | Functional cores: extend cleanup boundary only where it removes runner complexity | `src/runtime/eval/lowered_run/indexed_run/explicit_run.rs`, `formal/` | accepted pilot boundaries and deadline shielding | `cargo dev gate src/runtime/eval/lowered_run/indexed_run/explicit_run.rs` and `formal/scripts/check-inventory.py`; preserve cleanup ordering and failure precedence. |
| L2 | Performance / semantic soundness: bring forward `MODE-EQUIV`, `STREAM-CURSOR` or `CLEAN-ORDER` | `formal/` | dependent optimization slice | `formal/scripts/check-inventory.py` and `leanchecker --fresh`; close the relevant obligation in `formal/coverage.json`. |
| MG1 | Performance: migrate excluded lint rules | corpus `.xsh`, `xsht-config.ini` | after M2; complete 2026-11-28 (`583023955`) | `xsht lint --only RULE` and `cargo dev test linux`; rule reports nothing and native suite passes. |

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

#### Next performance checkpoint

1. **Repeated module preparation.** Five shipping catalog profiles observed 105 dynamic preparations per invocation. Median parsing, checking and lowering took about 23, 103 and 110 ms. Preparation accounted for about 242 ms of 307 ms attributed to catalog execution. [Dynamic import resolution](#dynamic-import-cache-identity) is now revalidated before reuse; re-attribute preparation on that tree first, since lookup now replays candidate searches and rereads regular sources. Then compare the parked data-inspection and shared-preparation experiments. Retain eager `xsht check`, sound callable requirements, ordered effectful initialization and an explicit diagnostic contract. Measure checking and lowering independently.
2. **Ordinary functions and callbacks.** In the matched shipping window, 200,000 iterations took 68 ms direct, 260 ms with a local binding and return, 257 ms with nested helpers, and 478 ms through a typed higher-order helper. Test shared statement and call machinery against the full [abstraction matrix](../dev/performance/README.md#abstraction-costs). Report the execution route and the absolute direct time. Check guard scope, errors, overflow, cleanup and tracing on the actual execution paths.
3. **Everyday text processing.** The capability generator took 205 ms against Python’s 57 ms and Bun’s 18 ms for 114,688 lines and 335,872 ordered output bytes. Use the original [comparative contract](../bench/consolidation/README.md), along with held-out Unicode, CRLF and optional captures. Separate line iteration, dispatch, regex execution, capture construction and output assembly. The first milestone is beating direct Python with the same output.

Use the [warm two-artifact rebuild](TESTING.md#native-shipping-comparison-2026-12-04) as a cross-check for module preparation changes alongside the frozen catalog and world-plan workloads. Keep the warm store and artifact reuse checks identical across products.

Keep fixed-application and combined XSH/Laputa timings separate. Report absolute wall time, allocation traffic, retained memory, RSS and per-workload profiling overhead. The quiet profiler sweep measured 3.74% median paired CPU overhead, with 13 of 38 cases over 5%. Rank remaining costs by absolute impact and include full world planning and the helper holdouts when qualifying their attribution. Entry preparation is available in `xsht runtime-stats`; the call profile still lacks that phase and fused parallel worker detail.

Balanced eight-core hashing qualified at 6.34×. Callback ownership across par-map workers is repaired (XSH-211); scheduling work (XSH-192) may resume from fresh measurements. Use an interpreted callback control for claims about interpreted parallel work. Keep hosted AWK and jq separately budgeted. Resume codec tuning when actual package publication profiles show material cost. Focus proof work on the changed preparation identities, invocation guards, worker ownership and cleanup boundaries.

Run checkpoint timings in one serialized window on identified shipping products, record readiness, and retain the per-workload times, memory measures and oracle results. Compare both with the fixed campaign baseline and with the immediate predecessor. A portfolio median alone cannot qualify routine profiling or application latency.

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

Reproduce the helper and parallel cases with `python3 -B -m dev.performance.abstraction --repeats 5 --size 200000 --xsh XSH --xsht XSHT` and `taskset -c 0-7 python3 -B -m dev.performance.par_map --artifact-hashes uniform --repeats 7 --xsh XSH`. Repeat with the small and skewed shapes. For AWK attribution generate `core-awk-medium` with `dev.performance.core_cases.prepare_case`, set `XSH_MODULE_PATH` to the selected revision's core directory, and run `xsht profile --quiet --json REPORT` with the generated workload's script and arguments. Compare the `input` site with 6,144 calls. For catalog and plan memory run `xsht runtime-stats` with the same arguments as `bench/catalog.xsh` and `pm.xsh -- repo plan --repo . --all --target x86_64-linux-musl --output PLAN` from the Laputa root. The standalone process RSS check uses `/usr/bin/time -v` around the corresponding xsh command.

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
- O1 is published as the eight-pair ranking in [performance README](../dev/performance/README.md#abstraction-costs): inline/pure helper 1.888x, stage builtin/helper 1.454x, local/imported helper 1.035x. O2 (`2026-11-26`) ran `python3 -B -m dev.performance.stats_shape` with `perf-gate-ready` 0 before and after: exact 4.239G cycles, renamed 4.320G (1.019x), `exact-blob` 3.497G (0.825x), verdict `no cliff (cycles)`, so the existing specialization stays. F6 gate (`cargo dev gate src/mem_track.rs crates/xsht/src/cli/profile.rs`) passes; F6a (`4b51d3efa`) reports retained par-map input/result bytes and `worker_alloc_peak_bytes` as thread-local pressure rather than RSS, and cross-thread frees debit the freeing thread, as [XSHT](XSHT.md#profile-a-script) documents. L2's `PAR-BOUND` closure stands in [formal coverage](../formal/coverage.json). A current `dev/verify/aeneas/check.sh` passed (exit 0, `leanchecker --fresh XshImpl` wall 135.30 s, user 131.14 s), and its refreshed harness identities plus the G2c indexed type-pool owner row make `python3 formal/scripts/check-inventory.py` exit 0: `inventory ok: 91 owner sets, 1316 Lean fragment roots, 15 artifact certificates, 77 theorem obligations (9 closed), 2 implementation proofs`. The inventory's verification owner is that script; `cargo dev gate` has no path mapping for `formal/coverage.json`.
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

## Later

- XSH-66: remaining inference comparison drift; see [inference evidence](PERFORMANCE-INFERENCE.md#campaign-close).
- LAP-20: remain parked by owner choice to retain gnu-stubs.
- LAP-52: owner-deferred platform work.
- LAP-87, LAP-88: complete the aarch64 musl and zlib security proofs where the host can run them.
- LAP-16: physical sound and wireless hardware enablement remains out of scope.
