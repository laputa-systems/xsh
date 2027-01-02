# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

Finished work is not kept here; Git holds it. The version before the December 23 trim is
`git show 059e43450:docs/roadmap.md`.

### Release and runtime handoff (2026-12-31)

At `1aa04d219`, #1872 has landed the month-end `find -daystart` fix,
the profile changes and the XSH-753, XSH-759, XSH-760 and XSH-761 records.
The previous [Linux prerelease](https://github.com/laputa-systems/xsh/releases/tag/release-82c0f8037fe2991fd9175463bff5958a47241e33)
has 14 assets. Check [the Darwin retry](https://github.com/laputa-systems/xsh/actions/runs/52843599246)
before updating consumers that require both platforms.

Keep the native-kit changes in dependency order. Check each current head
against master before merging #1846, #1850, #1847, #1848 and #1856.
Retarget #1848 from the consumer branch after #1847. Buildlib #202 and
#203 have landed. For the first green integrated revision R, verify that
`release-<R>` points to R. Run the native-kit producer at that tag. Check
the independent producer outputs against the handoff, install offline with
Buildlib, then stage and reverify the five additional release assets. Give
XTS the exact revision and verified pins only after publication.

A rehearsal with [producer run 52863538319](https://github.com/laputa-systems/xsh/actions/runs/52863538319)
used the earlier PR merge revision `333d7a6558e10a5544f5d210df85a10212b95b78`.
The 110,540,912-byte archive installed with Buildlib `7a613f95`. All 616
member hashes and the four payload checksums from #1856 matched. In the
pinned Linux x86-64 image with networking disabled, #1847 built
`experiments/native-kit/probe.xsh` as a static PIE. It and the installed
interpreter both printed `6`. A wrong manifest digest stopped compilation
before output. That package used full verification.

Keep #1858 and #1859 open for composed source and installed comparisons,
embedded proof and width parity, and a same-run producer feeding two
independent fresh consumers. Verify canonical offline installation, actual
dispatch, ratchets and XTS qualification before claiming deployment parity.
The diagnostics in #1861 do not change those gates.

For #1849 and #1857, the Stuff #815 pin passed fleet policy. Refresh the
branches with the calendar repair and check Test and Lint again. For
#1852, check fallible byte allocation and the existing allocation bounds
together. A separate allocation outside the counter cannot prove the
single-buffer requirement.

### Continuous qualified evolution

The owner lifted the general feature freeze on 2026-12-27. Stabilization closed
on 2026-12-25 with the [published release and consumer results](#stabilization-results).
Stability remains a requirement for every change. Track later defects as ordinary
tickets and hold affected changes until they pass. Language work can start before
a downstream project is blocked.

| Change | How it reaches production |
| --- | --- |
| Correctness fix | Reproduce the failure, keep a regression test and deliver as soon as the applicable checks pass. |
| Runtime or compiler optimization | Prove equivalence against the reference, including failures and visible effects. Measure the benefit and check for regressions on real fleet workloads. |
| Additive API or capability | Exercise the public contract and failure paths in a real consumer. |
| Compatible language improvement | Review an RFC, define the semantics in the [formal model](../formal/SPEC-PLAN.md), and qualify the implementation against existing programs and representative new uses. |
| Breaking language change | Also obtain explicit owner approval and test the fleet migration before merging. |
| Radical change to language semantics | Explore independently in [Lab](https://github.com/joshuarli/lab/blob/master/docs/roadmap.md#breakthrough-research). Require independent qualification before applying the relevant production criteria above. |

Keep the existing correctness, formal, differential, performance, release and
downstream checks for each change. Test and Lint must pass on the integration
candidate. Record experimental evidence, qualification, publication and adoption
separately. A release alone says nothing about which consumers use it.

**Era V priorities.** Bring inferred ownership, compact representations and
effect analysis together in [native compilation](#campaign-native-compilation).
For XLD, check which relocation records can reuse storage without losing fields
or changing evaluation order. Measure allocation and end-to-end cost separately.
Promote fusion and specialization one proven transformation at a time.
In parallel, measure incremental preparation across XTS worktrees. Recheck
source identity, import resolution and invalidation before reusing prepared work.
Compare against clean preparation on both unchanged and edited sources.

### Language and library proposals

**Owner direction, 2026-12-22: what XSH takes from Blood.** Blood is a young language with
effect handlers, generational references and a query-based compiler. Approved, in this order:

1. **Exhaustive model checking as a library.** Done for the first consumer
   ([iac #28](https://github.com/joshuarli/iac/pull/28), `tests/support/explore.xsh`). Move it to a
   shared place only when a second project uses it.
2. **Profile the checker before designing anything.** Done. A query
   engine is not justified. Reusing the results of tests without host effects is dropped: in Stuff
   they take 0.7% of test time.
3. **Effect handlers on paper first.** Done and [rejected](DESIGN.md#leave-these-out):
   rewriting real Stuff tests with them saved too little.
4. **Trailing blocks on paper first.** Done and [rejected](DESIGN.md#leave-these-out), for cleanup,
   transactions and polling and for libraries that describe something: five real programs got
   little or no shorter with them.

**HTML is not a campaign (owner, 2026-12-24).** Typed templates, HTML parsing, selectors and
reversible templates were considered and not started. A function with typed inputs that returns an
`f"..."` string is already checked, `template.render` has two users outside tests, and an `Html` type
found no mistake in Stuff's dashboard for 7% more code. Programs that have to parse HTML came up in
[#1789](https://github.com/laputa-systems/xsh/issues/1789), so `stdlib.html` parses, reads and writes
it. Typed and reversible templates still wait for a consumer.

**Library ideas (owner, 2026-12-25).** Approved: a deadline stops a wait for a file lock, decoding can
refuse unknown fields, and one redaction helper replaces the fleet's copies. Waiting for a consumer:
structured logging, progress output, a persistent result cache, a binary layout library, and browser
control or WebSocket. A `Secret` type is a language change and waits too. Recording and replaying
host effects stays rejected, for the reasons in [XSH-530](DESIGN.md#leave-these-out).

Consider performance budgets in tests, benchmarks shared with Blood and a
Blood arm in the authoring comparison. Each needs its own case. Ownership syntax, general macros
and a compiler rewrite remain out of scope.

**Record composition (owner, 2026-12-26).** Revisit
[Blood #7968](https://github.com/anomalyco/blood/issues/7968) in this order.
These are research questions. Apply the [language gates](#continuous-qualified-evolution) before promotion.

1. **Can the checker prove a field absent?** Today `{...{a: 1}, ...{b: 2}}` fails
   with `check.spread-hides-field` even though both literals are visible. Start with
   exact literals. A structural schema gives a lower bound, so a missing name
   alone proves nothing. Keep negative tests for width conversion and branch
   joins that hide a conflicting field. Preserve source evaluation order,
   last-writer precedence and the remainder of a leading inferred spread.
2. **Can two independently inferred rows compose?** Model absence and disjointness
   alongside [QuantifiedRows](../formal/Xsh/Calls/QuantifiedRows.lean). Keep
   disjoint shape union separate from ordered value spread. Try existing syntax
   on a Buildlib or IaC workflow that carries a revision through building and
   qualification. Reject deployment before qualification and verify the receipt
   against the actual artifact. A field alone cannot authenticate its origin.
   Consider explicit row parameters only for a useful case inference cannot express.
3. **Which facts survive lowering?** Coordinate with [#1655](https://github.com/laputa-systems/xsh/issues/1655)
   and XSH-558. Require the verifier to check shape evidence independently.
   A fixed layout must preserve extra fields or decline the conversion. Compare
   interpreter and native results, preparation cost, specialization count,
   code size and runtime on the same consumer.
4. **Would typed traversal of heterogeneous fields remove enough code?** Try
   a schema encoder, redaction or an XMCP schema on paper first. Revisit typed
   SQL projections, aliases and joins only with an xsqlite consumer. Assess
   these separately before adding compile-time machinery or embedded syntax.

### Stabilization results

XSH is the center of the fleet's
[consolidation campaign](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-consolidation-around-xsh-approved-2026-12-17)
and takes its largest share of engineering. XSH is to become the
fleet's sole first-party scripting, automation and orchestration language
([XSH-native fleet](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-xsh-native-fleet-approved-2026-12-17));
the Python, TypeScript, Rust, shell and Makefile ports report the deficiencies they find here. The
[Rust](rust-porting-guide.md), [shell](shell-porting-guide.md), [Python](python-porting-guide.md) and
[TypeScript](typescript-porting-guide.md) guides say how to port each kind.
Open tickets by area:

| Area | Tickets |
| --- | --- |
| Performance | XSH-558, XSH-483 |

These are also the groundwork for [native compilation](#campaign-native-compilation).

**Stabilization is complete (2026-12-25).** The qualified revision is `36d6927d6`, published as
[`release-36d6927d`](https://github.com/laputa-systems/xsh/releases/tag/release-36d6927d690a1cff29f300c1b5cd4e19c5e3b39f).
Its x86-64 and AArch64 Linux packages passed every release test, and it contains the fix of XSH-633.
The acceptance tests ran on the published x86-64 files, on a native Linux host:

| Consumer | Passed | Failed | Skipped |
| --- | ---: | ---: | --- |
| Stuff `a8cd4c7c` | 1,715 | 0 | 0 |
| Buildlib `c01da19d` | 543 | 0 | 0 |
| Laputa `067e119f` | 1,290 | 0 | 7, which need Tailscale's source, a Debian image or Firecracker |

The following platform issues had separate dispositions at the checkpoint.

| Issue | Disposition |
| --- | --- |
| No macOS files in this release: one test used `/bin/true`, which macOS keeps elsewhere | Fixed in the test (#1577). The next release has all three platforms |
| XSH-640: an atomic write to a long name can fail on macOS | Being fixed on `fix/macos-open-files` |
| The full `xsht` run on macOS can exhaust its 256 open files | Being investigated on the same branch |
| XSH-221: the development gate on macOS loses test programs that Kache collected | Fixed: a gate run lets Kache collect only before its first test program |
| XSH-35: physical suspend | Waits for real hardware |
| Native Asterinas qualification and Crabc-linked XSH | Stay under **Pending gates**; they qualify other systems, not Linux |

XSH-632 is a missing Linux capability, not a defect. Laputa's service manager needs it.

### Everyday commands and the interactive shell: handoff

Stopped by the owner on 2026-12-27. Commands in `core/` and the shell were run beside the usual
Linux tools and bash, and what differed was repaired with a test. #1704
is merged; the rest waits on branches. "Read" below means that another agent session read the change and
found no fault. The owner has not reviewed it. **A merge to master publishes a release by itself** once Test passes.

Merge in this order. Each branch holds the one above it.

| Branch | Head | What it holds | State |
| --- | --- | --- | --- |
| `claude/xsh-shell-enter`, draft #1740 | `73a84098991a5751c6556fa055666f8fb6e704b7` | Four sets of everyday commands, resizing the terminal, long lines, tmux, a terminal that goes away | Read. Lint and Test passed on this head (Test run 52148210402). It still merged cleanly with master `885fe93aa1` on December 27, but that merge itself has not been tested |
| `claude/xsh-shell-words` | `d882b23e55fcae88386690c854c8cac6a20d9662` | Quoting and word splitting, as bash has them | Read. Tested on one machine, not by GitHub |
| `claude/xsh-shell-ends` | `37ac021e3f902573f0ba46297b3fc5cc2707ac7c` | `denv` where `sh` is dash; a race when a signal ends the shell | Read. Tested on one machine, not by GitHub |
| `claude/xsh-everyday-5` | `491d2a978617f186a80998819cf276c3339857ef` | Fifth set: tar, lsof, tree, curl, date, printf, pipes; seq, cut, fold, od, fmt and sort faster | Unreviewed. The full test run was before its last four commits; those ran only the tests of the commands they touch |

- **#1740 takes the place of #1724, #1727, #1729, #1730, #1732 and #1733.** All their work is in it.
  Close them when it is merged; merge none of them beside it. #1740 also corrects how
  SHA-512 password hashes are made, which #1727 describes.
- **Next step:** the owner decides on the merge of #1740 and with it the release. If master moved, take it in only when it conflicts. Then join the next branch with master.
- **Laputa waits for a release** that contains #1704 (`156c51eba2`). `release-12ec751e` does not. Laputa's
  pull request 230 goes in together with that pin.
- **Not tested:** macOS, arm64 and real terminals on real machines. An old prompt row can still stay on
  a nearly empty screen when the first change of size pushes a long line's first row off the screen.

Two loose ends. Nothing above needs them:

- `claude/xsh-grep-lines-unfinished` at `589911f504bd3f58a1b44aa628e0eaeba462a2d2`, on the fifth set. **Unfinished,
  no command uses it, no tests.** For 200,000 short lines grep takes 1 to 5 seconds, sed 3 to 9 and awk
  8 to 17. One native search for whole lines took under 0.1 seconds for the same lines. The commit
  message says what is left.
- `claude/owner-exit-glibc` at `c034d5490ab31a3e37e4706f418f9213b36a8571`, on an older master: the test helper
  `owner_exit.rs` compiles with glibc too. Not run by GitHub.

Open choices for the owner, nothing built for any of them:

1. **`grep -P`.** It is refused on purpose today. The existing regex engine takes most patterns that
   people type. `\K`, `\Q…\E`, `\h`, `\R`, `\g{1}` and a few others need a rewrite inside grep, and
   `\v`, `\<` and `\>` would be read wrongly without one. `\p{L}`, atomic groups, conditionals and
   recursion would be refused with a plain message. No new dependency, about one commit, core only.
2. **tar over files that exist.** GNU tar replaces them, ours stops with "destination exists", which the
   help and a test state on purpose. Keep it, or do as GNU tar does? `--delete` and `--transform` are
   missing too.
3. **A root job in Test.** 162 script tests are skipped by GitHub for want of root: 120 ask for private
   namespaces (`dev/util-linux/check.xsh`, which no workflow starts) and 42 need only user 0, among them
   chroot, setpriv and `process_credentials.xsh`. Proposal: one more job with `HOST_UID=0` and
   `HOST_GID=0`, only the files that hold those tests, one at a time, without CAP_SYS_TIME, and failing when a listed
   test is still skipped for want of root. Four of them were run on one machine as root and pass there.
4. **Links for 134 commands on Laputa's Workstation.** They can't be started by name there. The branch is
   in Laputa, `claude/workstation-commands`; its roadmap has the details.

### Delivery and engineering priorities

**Owner direction, 2026-12-17: XSH leads the shell track and delivery latency.** Port XSH's own
development, release and qualification tooling first, then Stuff, Buildlib and usr, while the
fleet's remaining shell is inventoried in parallel. Fix the bootstrap boundary before mass
conversion. XSH's exact-green, Linux-first release model is the template for
[continuous foundational delivery](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#campaign-continuous-foundational-delivery-approved-2026-12-17);
keep its release latency low and report regressions in it as defects.

**Owner priority, 2026-12-16: Forge is on the critical path.** Qualify the owned Forge backend on
native Linux XSH builds, with exact Buildlib toolchain provenance, no target fallback, the existing
release correctness gates and a pinned reference/rollback artifact. Fix backend defects in Forge;
promote only the reviewed, qualified candidate. Do not block unrelated correctness work or waive
gates to switch the compiler. [What is missing](DEVELOPMENT.md#forge-status-and-open-work) before
`dist` and the Release workflow move.

**Owner order, 2026-12-13.** Fix obvious, reproducible correctness bugs from [work/tickets](../work/tickets) on
Linux first: disjoint fixes in parallel, a reproduction before the change, and a check of the route
actually affected. Leave macOS-dependent fixes parked, and do not turn this into a backlog burn-down
or a language redesign. Land the small [redesign preflight](#performance-redesign-preflight) before
integrating invasive performance work; then refresh the shipping baseline and start the
[performance checkpoint](#next-performance-checkpoint). The
[binary-size work](#reduce-shipping-code-size) remains secondary. No new release gate.

**Language definition in Lean (owner, 2026-12-12).** Nothing in XSH is defined in prose: every
normative rule moves into Lean or into a table in code that a test ties to the implementation, and
the prose that stated it is deleted. [`formal/SPEC-PLAN.md`](../formal/SPEC-PLAN.md) orders the work and
records what is done. It runs in parallel lanes and does not wait on the performance order in
**Sequence**. Apart from it, broader proof expansion stays paused ([semantic
soundness](#campaign-semantic-soundness)); 11 of 77 universal obligations were closed at the pause.

**Git from XSH (owner, 2026-12-23).** `stdlib/git.xsh` is on master. Next: a release that contains
it, then the Stuff and usr pins and the deletion of their wrappers ([campaign](#campaign-git-from-xsh)).

**Agent-first XSHT migration (owner, 2026-12-14).** Three lanes run in parallel: test policy, syntax
and lint policy, and conversion of Rust black-box tests ([campaign](#campaign-agent-first-xsht-tooling)).
Deliver large, coherent PRs that remove the Rust paths they replace. Typed XSH values are canonical;
CLI output is derived. No allocator, release-gate or performance-sequence change. XSH-488 is parked
and XSH-486 deferred, with their retry conditions in the campaign.

**Python to XSH.** P0 to P8 are done; P9 and P10 of [the campaign](#campaign-python-to-xsh) remain.
P1 on master replaces the parked branch `port/dev-python-1`.

**SX clean-room authoring (paused 2026-12-14; resume only when the owner explicitly asks).** The
[README](../bench/codemode/README.md) holds the setup and the three scored matrices: XSH is worse than
TypeScript first shot in each (−63.9, −25.0 and −37.5 points), inconclusive within three, at 2.7 to
4.7 times the tokens. Preserve the [historical report](../bench/codemode/results/REPORT.md), its frozen
guide and corpus, and the [offline draft](https://github.com/laputa-systems/xsh/tree/draft/sx-luna-offline).
Comparative scores after master adopted the accepted forms (#246) remain unverified. When the owner
resumes it, work in this order (owner, 2026-12-14); steps 1 and 2 use runs already on disk:

1. Classify the 14 wrong programs of `luna-explore-10-branch` as surprising stdlib behavior, a missing
   guide fact or an author reasoning error. The first two are fixable on our side.
2. Count how many wrong programs use a forgiven construct (`?` or `??` on a plain value, a Result field
   read, `Ok`/`Err` patterns on a plain value). If they cluster there, a lint warning at those sites
   would bring the signal back without the rejection.
3. Improve repair hints for the wrong-output cases from steps 1 and 2.
4. Cut token cost: shrink the guide without losing its checked facts, and cut repair-turn overhead.
   Report tokens per solved task per change, from concurrent runs.
5. Re-pin the toolchain on a master revision with the adopted forms and register a fresh `pre4` matrix
   reporting first shot and first executed, with a concurrent muse-ember arm.

Rules that hold on resumption: attest the actual model and reasoning; give both arms the same task,
capability and repair budgets; keep provider and infrastructure failures apart from program failures;
prove the oracle with known-good and wrong-effect controls first; freeze the candidate and register
margins before loading fresh held-out tasks; do not claim parity from repairs alone; do not start a
paid model run without authorization. Compare guides only in concurrent runs, because TypeScript alone
moved between 81% and 95% from run to run. Guide text no longer reduces misapplied Result and Optional
operators: `luna-6` targeted them and scored the same as `luna-5`.

**Checker-to-runtime release contract (2026-12-11).** A bounded Linux checkpoint that takes the same
supported sources through check, lowering, IR verification and each applicable execution route, and
fails on a missing route or a differing result. It extends the existing soundness and route gates, not
a new runner; it links Lean evidence only for the cases that evidence covers, and it is not yet a
release gate. The first slice is the unmerged branch
[`draft/xsh-release-contract-forced-frames`](https://github.com/laputa-systems/xsh/commit/01b8084f9e18b3878c40b07a0b0bd1571dffd1a6),
whose five focused tests passed. Next: rebase it and run `cargo dev gate --case test-soundness` on the
pinned Linux verification profile before wiring a release requirement. The sandbox clears the worker
environment, so pass the forced-frames marker only to the explicit forced-frames worker.

**Performance campaign (2026-12-05).** The runtime slices have landed. What is left:

- **Shipping window, not run since December 4.** No headline claim before it: the recorded gains,
  persistent prepared programs included, are verification-build counts. On a quiet host with every
  lane stopped, measure shipping products of the campaign baseline `f7cfd9b05`, the predecessor and
  the current head on Linux musl and native macOS arm64, with application sources fixed. Report per
  row the absolute wall and CPU distribution, paired change and uncertainty, memory scope, the
  preparation state from the cache receipt, the oracle result and a disposition (improved, regressed,
  inconclusive, unsupported). Reject a row whose receipt disagrees with its label, never sum
  independent peaks, put miss and edit cost and disk use beside hit gains, compare durability rows
  only at equal guarantees, and do not let a portfolio average hide a short-command regression. An
  unavailable platform is unqualified. Recheck `abs-record-return-b`, revert any slice that does not
  hold, then update the scoreboard.
- **usr sync portfolio.** Compare XSH with its Python predecessor on short commands, warm reuse,
  filesystem work and large syncs, separating computation, preparation and host operations. Python's
  `os.fsync` on macOS is weaker than both `.Barrier` and `.Full`.
- **Tickets.** XSH-483 (the full verifier's cost on cold runs and first hits),
  XSH-558 (calls and records; the scalar helper target of XSH-191 is met). The one planned evaluator
  slice without a ticket is verified field projection.
- **Owner steering, 2026-12-05.** Prefer structural improvements that remove machinery over narrow
  fast paths: module preparation and reusable artifacts about 35%, binding and value representation
  30%, general calls, expressions and pipelines 20%, profiler fidelity and qualification 15%. Defer
  specialist utility tuning, scheduler redesign and marginal instruction-count reductions.
  Instruction counts are supplementary evidence. Keep the scoreboard's primary targets open and
  specialist applications separately budgeted. The module error contract stays (D5, XSH-233).
- **Integration.** Do not integrate a risky runtime change until an independent adversarial review and a
  differential run of base against candidate have both reported; prove or refute each review claim with
  a test before acting on it. Codex's content filter stopped most reviews of verifier acceptance
  rules and evaluator internals, whatever the wording, so send those to another reviewer.
- [Approaches measured and rejected](#rejected-approaches-december-5-to-8), with retry conditions.

**Unattended operation (owner, 2026-12-05).** While away, the owner took the parent's recommendation on
every open decision. Nothing recorded here ends or renews that grant.

**Pending gates.**

- Native Asterinas qualification, frozen at XSH `07ff456b9` and kernel `a3fa9d45` (two vCPUs, 4 GiB): of
  10,653 selected IDs, batches 1–7, 9–14 and 20–21 gave 7,319 passed, 233 skipped and 29 failed.
  Batches 8 and 15–19 (3,072 IDs) have no final result; batch 17 stopped while cancelling
  `test_uu_rm_rm_recursive_very_deep_hierarchy`. Resume them on fresh disks with the original selection
  from `1e39a054f`, and preserve the partial disk events and original failures. Current-pin
  qualification is separate.
- The [joint guest gate](#crabc-linked-xsh-on-asterinas) for Crabc-linked XSH.

**Parked branches.** Compare one with master only when its campaign reaches that item; require the
current baseline or the relevant verifier proof before reuse.

- On origin: `camp/*`, `campaign/full-inference-*`, `parked/winddown/20261113/*`,
  `parked/winddown/source-*`, `feat/fsroot-exec`, `fix/gate-correctness-once`,
  `proof/connected-machine-safety`, `qualify/connected-machine`, `refactor/drop-linux-interfaces` and
  `review/*`.
- Recorded earlier but on neither origin nor the fleet host on 2026-12-23:
  `parked/winddown/20261202/*` (superseded XSH-207 experiments; needed only if a retained-schema case
  regresses), `parked/archive-boundary-proof`, `parked/stuf148-parity`, `roadmap/control-memory` (a
  failed Lean module split), `mac/*`, `macos2/uu`, `lane/{b2,g2c-verify,s9-origins,typed-tail,g1-lower,mg2}`,
  `parked/winddown/20261128/*` and the December 3–4 experiments (`perf/*-dec03`, `perf/*-dec04`,
  `fix/*-dec04`, `experiment/zstd-window-hint-dec04`, `perf/plan3-*`). `perf/bun-product-dec04` is
  on origin.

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
  File anything else in `work/tickets/`.

## Crabc-linked XSH on Asterinas

**Promotion (2026-12-19):** the owner switched the Linux release C library
to Crabc, and stock musl stays the fallback (`XSH_LIBC=musl`). [Matched run 50409147603](https://github.com/joshuarli/crabc/actions/runs/50409147603)
tested XSH `2941d0c8`, Crabc `727c97e7d` and Forge `4aafc513` with the
shipping allocator and strict no-LLVM-fallback codegen on native x86-64 and
AArch64. The first judgment was NO-GO under the December 18 skip ruling; the
owner re-judged the same run under the December 19 classes, after which both
providers had identical outcomes across 17,780 test IDs and no failures
([evidence](https://github.com/joshuarli/crabc/blob/main/docs/evidence/xsh-promotion-2941d0c8.md)).
This is native qualification, not qualification of the production release's
exact Crabc archive, codegen or linker. `dev/crabc.lock` pins Crabc release
`d783a6435c41f0878d7556039c93f2fdb12867ba` for both Linux x86-64 and AArch64;
the shipped Rust release uses LLVM and links through `dev/crabc-linker.sh`,
whereas the matched run used Crabc `727c97e7d`, Forge `4aafc513` without LLVM
fallback, and Crabc's own linker wrapper. Native macOS keeps its native ABI.
The [adoption recipe](forge-adoption.md) and [release comparison](RELENG.md#c-library)
list the exact pins and remaining differences.

**P0: maximize fleet dogfooding.** Keep qualified Linux Crabc and strict Forge
on real consumer workloads, with Buildlib owning the pinned build environment.
The release-shaped consumer gate and native runtime production gate remain
first-priority work; route shared runtime defects to Crabc and codegen defects
to Forge. A green native comparison does not close the guest or exact-production
artifact gaps below.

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
usr's reads of untrusted repositories (`host_git.xsh`) move to `git.untrusted`.

**G1, an experiment.** Read-only objects and refs in XSH itself. It starts only
after G0's consumers have moved. It continues only if it removes a measured cost
or a subprocess a program must avoid, and it needs a differential test against
the fleet's own Git build.

**G2 to G6 are not approved work.** Index parsing, transport, commit creation,
porcelain commands and a Git engine in Rust remain out of scope.

**Owner direction, 2026-12-30.** The exclusion of a `gh` replacement is
superseded. [XSH-764](../work/tickets/XSH-764.json) belongs to
[Native Utility Displacement](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#native-utility-displacement), independently of Git engine work
and filesystem search. Reuse typed Git operations and consolidate existing
clients, starting with usr's `tools/ci-campaign/src/ghapi.xsh`. First-party
applications import a shared GitHub module over direct HTTP. The thin `gh`
command serves people and agents. Neither external `gh` nor `curl` may be a
production transport. Qualify interpreted source before retiring binaries.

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
- `core/tests/fixtures/util-linux/*` and `core/tests/data/lslocks-*.py` hold SysV IPC objects, POSIX/OFD locks, non-dumpable processes and terminals for `lsipc`, `lslocks` and the contexts tests. Port each one whose syscall XSH exposes. For the rest, file the missing host boundary as a ticket instead of keeping a permanent exception.
- Done 2026-12-24 (XSH-403): the lock, IPC, semaphore-waiter and unprivileged-IPC keepers and the ptrace observer of `core/tests/fixtures/util-linux` are Linux modes of `xsh-test-helper` (`tests/helpers`). A compiled test program needs no public binding, so the test fixtures no longer wait for one.
- Kept by P7d, because Python is the subject or the oracle: `dev/performance/core_reference.py` (the standard-library Python rows that `core_bench` compares XSH against), `dev/performance/fingerprint_oracle.py` (the independent `python3 -I` fingerprint oracle, run as a measured row) and `dev/performance/oracle_mutants/service_oracle.py` (a verbatim excerpt of Laputa's Python service oracle that `matrix.py` compares with its source).

- Deleted 2026-12-24 (XSH-403): `support/kmod/*` and `tests/kmod/*`, with the signature reader that they patched into the test image's kmod. No test used it, so the image builds kmod 34.2 unpatched and without OpenSSL; `core/modinfo.xsh` has its own reader.

### Shrink before porting

Port only what still earns its keep. Every slice starts by deleting, and P0 runs before any port:

- **P0, dead-code pass.** Build the reachability set:
  - Roots are the entry points named in `dev/*.xsh` (gate cases and stages), `.github/workflows/*.yml`, `Dockerfile.test`, `scripts/`, `*.sh`, `xsht-config.ini` and Rust tests.
  - Close the set over Python imports.
  - `unittest discover` patterns count as roots only for the module their tests cover.

  A file outside the set is deleted along with its tests, unless an open item in this roadmap or `work/tickets/` names it as its reproduction command.

  A tool that only docs reference (a README or `TESTING.md` command) is deleted when the result it produced is already recorded and no open item needs to rerun it. Otherwise it stays in its slice.

  A rough scan on 2026-12-12 found these candidates, to verify one by one:
  - **No reference outside Python:** `bench/codemode/probes/*_proof.py`, `bench/stdlib-port/{hash-verify-file,tooling}.py`, `dev/reference/locale_metadata.py`, `scripts/ir-layout.py`, `support/kmod/generate-oid-table.py`, `tools/test-execution-report.py`, and `bench/consolidation/python/{directory,spawn,startup}.py`. The last three may be loaded by a directory glob.
  - **Referenced only from docs:** the compression backend, gzip-level and report drivers in `dev/performance/compression/` (P7d ported two to XSH and retired the gzip-level driver), `experiments/millipede-arith/profile.py`, `formal/scripts/check-fresh.py`, and `tools/copied-product-smoke.py`.

  Repeat the scan for `dev/performance/**` harness by harness against the open roadmap items. Many served closed measurements whose numbers are already in this roadmap or `TESTING.md`.

  **P0 result (2026-12-12).** The import and reference graph was built from the roots above. String references inside Python count as edges, so a driver that names another file by path keeps it. Deleted, each unreachable with no open item: `bench/codemode/probes/{reset,resume,separation,usage}_proof.py`, `bench/stdlib-port/{hash-verify-file,tooling}.py` with `tooling-runner.xsh`, which only `tooling.py` ran, `core/tests/fixtures/timeout/fork_signal.py`, `scripts/ir-layout.py`, `tools/test-execution-report.py`, and `experiments/millipede-arith/profile.py`, whose timings the experiment's README records. Kept, each for its slice:
  - `dev/reference/locale_metadata.py` generates committed data (`src/modules/locale/data.json`). It is the only way to reproduce it, so P9 ports it. `support/kmod/generate-oid-table.py`, kept then for the same reason, went with the kmod patch (XSH-403).
  - `bench/consolidation/python/*` are the Python baselines. They stay Python on purpose: they are the Python arm of a cross-language benchmark, so Python is the subject of the measurement. The harness that loads them by directory is XSH (P8 result).
  - `formal/scripts/check-fresh.py` copies `check-sandbox.py` into its workspace; `formal/tests/test_check_fresh.py` covers both (P6).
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
  **P8 codemode result (2026-12-14).** The whole `bench/codemode` harness is XSH: `bench/codemode/codemode` runs `harness_xsh/codemode.xsh` for every command (`luna-report` is `luna_report.xsh`), and `codemode-py`, the `harness/*.py` modules, `harness/test_context.py` and `python_rejudge.py` are gone. The last slice added `trials`, `measure-contexts`, `sessions`, `report`, `taxonomy-draft`, `context` and `feedback-replay`. With a fake `pi` and the real containers, Python and XSH wrote the same prompts, replies, tool ledgers and stdout for `trials`, `sessions`, `measure-contexts` and `context`; `report` and `taxonomy-draft` were byte-identical over those runs, a 32-cell four-condition run with thresholds, and recorded Luna runs rearranged into the pilot layout. `replay.xsh` and `replay_judge.xsh` still pass on the recorded runs. **Every task `fixture.py` stays Python, with `harness/fixtures.py` and `harness_xsh/fixture_host.py` that run them.** The `pre`, `pre2` and `pre3` splits are pinned by preregistrations that name each task's digest, so rewriting a fixture invalidates the registered result. The `dev`, `held` and `session` fixtures are named by digest in the plans and manifests of recorded runs, which the report and the resume check read. `harness/service.mjs` stays because the container fixture service runs it. Gaps are ticketed in `work/tickets/`.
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
| P4 | Test fixtures: `core/tests/fixtures/*`, `core/tests/support/syslog_sender.py`, `core/tests/data/l*.py` | 16 / 1,924; done, 9 ported, 7 kept | Done 2026-12-12; see "P4 result". The kept files have been ported since: XSH-403 and XSH-407 are done. `syslog_sender.py` went once `linux.sendto` could send descriptors. |
| P5 | util-linux release tooling: `dev/util-linux/*` | 13 / 8,830; done, 11 deleted (8,058 lines), 2 kept for P7 | `dev/util-linux/check.py` is a gate lane (`dev/gate_lane.xsh`). Done 2026-12-12: `dev/util-linux/check.xsh` over `dev/util_linux.xsh` and `dev/leases.xsh`; see "P5 result". |
| P6 | Formal inventory: `formal/scripts/*`, `formal/tests/*` | 5 / 5,348; done | `check-inventory.py` parses `xsh-lean.md` and `formal/coverage.json` and is the inventory's verification owner. Keep its output and exit codes identical, and compare old and new on the current tree before deleting. **Result (2026-12-12).** `formal/scripts/check-inventory.xsh` with its library `inventory.xsh`, `check-fresh.xsh` with `fresh.xsh`, and `check-sandbox.xsh` with `sandbox.xsh` replace the three scripts; `formal/tests/scripts/` holds their native tests, which the Formal gate runs. Before the Python was deleted, both inventory checkers ran on the current tree and on 175 broken copies of the coverage record and the source tree: output, stderr and exit status matched except where Python crashed with a traceback or worded a JSON syntax error in its own parser's words. `check-fresh` matched on fake Lake and bubblewrap commands; no real Lean run was possible on the porting host. The checker takes about 12 s where Python took 7 s. Gaps: XSH-424, XSH-425, XSH-426, XSH-427, XSH-396. |
| P7 | Performance harnesses: `dev/performance/**` | 2 kept of 36 / 9,841 after P7a–e | Done 2026-12-14; see "P7e result". The CLI entries live under `dev/performance/cli/`, gate reconciliation uses `results.xsh`, `cargo dev test-health` uses `rank.xsh`, and each harness has native gate cases. Kept with reasons: `core_reference.py` and `oracle_mutants/service_oracle.py` (XSH-474). |
| P8 | Bench drivers: `bench/consolidation`, `bench/stdlib-port`, the `bench/codemode` harness and task fixtures | 53 / 8,893 | Baselines stay (see above). Done for `bench/consolidation` and `bench/stdlib-port`, see "P8 result (consolidation and stdlib-port)", and for the `bench/codemode` harness, see "P8 codemode result". |
| P9 | Remainder: `tools/`, `scripts/`, `showcase/tests/jq-score.py`, `experiments/`, `dev/campaign`, `dev/reference`, `dev/verify/aeneas/mutate.py`, and `support/kmod` and `tests/kmod` (deleted, XSH-403) | 12 / 1,326 | `scripts/setup-dev` installs `python3`; drop it here. |
| P10 | Remove the interpreter | — | Remove `cpython` from `.github/tools.lock.json` and the `buildlib/setup` `tools: cpython` inputs, and drop `python3` from `scripts/setup-dev`. Remove the Python notes in `TESTING.md` (native macOS section) and `DEVELOPMENT.md`. Acceptance: `git ls-files '*.py'` lists only the kept files named in this section, and CI, Lint and a Release dispatch pass. |

XSH gaps found while porting (a missing stdlib operation, a checker or lint defect) get fixed in XSH or filed in `work/tickets/` with a minimal reproduction. A Python workaround is never an acceptable substitute. Add reusable lessons to the [Python porting guide](python-porting-guide.md).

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

#### Runtime substrate campaign (2026-12-26)

The lab studies LAB-9/LAB-10/LAB-11 (`joshuarli/lab` docs/research and `xld-perf/`) measured the xld runtime-fixture link in XSH and ranked generic substrate proposals: P0 non-copying aggregate reads and iteration, P1 dense typed arrays, P2 zero-copy byte views, positioned mutable byte builders and in-place integer writes, P3 allocation-free checked scalar reads, P4 symbol interning and borrowed map keys. Linker-specific intrinsics, PGO and interpreter-dispatch tuning are out of scope.

**Landed.** PR #1669, merged to master at `2e7444b0a` (`perf(runtime): share lists built by comprehensions and literals`): lists of 16 or more items from list comprehensions, list literals and record-update replacements are frozen as copy-on-write shared lists at construction, matching existing record and list-element sharing. Paired xld runtime fixture (xld main `ab69a58`, aarch64 closure 1,309 objects / 36,718,024 B, base `d3eddeef4` vs the patch, alternating order, shared arm64 host): execution allocation bytes 47.69 → 15.88 GB (-66.7%), instrumented CPU 60.46 → 49.34 s (-18.4%, emit 26.76 → 18.94 s, -29.2%), user median 53,302 → 46,370 ms (-13.0%), wall median 55,588 → 51,442 ms (-7.5%), execution peak and RSS unchanged, all 12 outputs byte-identical, `compare.xsh` equivalent against mold, preparation unchanged. Added tests: `tests/xsh/shared-list-values.xsh` (threshold, aliasing, containers, observers, par-map, record-update replacement), Rust unit tests for the threshold and copy-on-write detachment, and the allocation ratchet `tests/runtime/collections.rs::comprehension_and_literal_list_reads_do_not_copy_rows` (unpatched master copies the row per read, 4.2 MB over 16 passes at 1024 sections; patched stays flat).

**Landed, byte and path surface.** PR #1686, merged at `65cb98da1` (`feat(path): preserve raw filename bytes in spelling accessors`): `Path.name_bytes()`, `basename_bytes()`, `ext_bytes()`, `ext_bytes_or(fallback)`, `with_ext_bytes(ext)` and `FsEntry.name_bytes` are the raw-byte counterparts of the lossy text spelling views (`name`, `basename`, `ext`, `ext_or`, `with_ext`, `FsEntry.name`), sharing the same path helpers so both families agree on every UTF-8 path; the existing byte argv entry (`proc main(...argv: List[Bytes])`, `args: List[Bytes]`), `Path.parse_bytes`/`bytes` and byte-preserving path methods already cover xld's `pack-non-utf8` cases. `RuntimeOp::PathName`/`PathExt`/`PathWithExt` are reused, so no formal coverage or runtime-op change was needed. Tests: `tests/xsh/byte-paths.xsh` (non-UTF-8 spellings, text parity, separator/NUL rejection, generic and record bodies, `FsEntry.name_bytes`) plus Rust helper tests and the regenerated API surface fixture.

**Landed, P0b iteration borrowing.** PR #1688, merged at `197d3da62` (`perf(runtime): borrow shared lists during list iteration`): `for` loops and list comprehensions iterate a shared list by index (`LoweredListItems::Owned(IntoIter)` / `Shared { items, position }`) instead of cloning it once through `lowered_list_items`; the pipeline/collect callers keep the owned vector. A 500,000-element comprehension list's `for` and comprehension walk now allocate and peak exactly like `len` alone: loop peak 32,783,804 → 16,784,924 B, allocation 32,791,596 → 16,791,540 B (debug build); on lab's 1,000,000-element probe `for` peak 65.56 → 33.56 MB. On the paired xld runtime fixture the win is small — execution allocation bytes 15.88 → 15.79 GB (-0.56%), timing within noise — because #1669 had already removed the row copies; its value is removing the 2× loop peak and providing the borrow-only iteration base that dense storage relies on. Ratchet: `tests/runtime/collections.rs::for_and_comprehension_iteration_borrow_shared_lists`.

**Landed, P3 optional integer reads and method arguments.** PR #1689, merged at `863b874e7` (`feat(bytes): add allocation-free optional integer reads`): `bytes.read_le(data, width, offset = default)`, `bytes.read_be(...)` and `bytes.read_signed(data, offset, width, endian)` return `Int?` with the same width/endian/sign rules as `unpack_le`/`unpack_be`/`unpack_signed`, which now wrap shared helpers so the two families cannot disagree; failures return null. On the reduced kernel a `bytes.read_le` read is constant at 0 B / 0 allocations per read (15,996 B / 212 allocations at every N from 1000 to 4000, the fixed cost of the loop harness) while `bytes.unpack_le` costs 32 B / 1 allocation per read. Ratchet: `tests/runtime/collections.rs::optional_byte_reads_allocate_within_a_constant_of_an_empty_loop`. PR #1690, merged at `f59d274f3` (`perf(runtime): keep small method argument lists inline`): method dispatch accumulates arguments in one `MethodArgs = SmallVec<[LoweredValue; 4]>` (`MethodArgState` keeps it inside the boxed `MethodArgTail` so `FrameContinuation` stays ≤ 112 B and `FrameWork` ≤ 152 B); calls with up to four arguments allocate nothing (two-argument `data.slice(1, length: 4)` 64 B / 1 allocation → 0 / 0, one-argument `data.slice(1)` 32 B / 1 → 0 / 0), larger arities spill. Ratchet: `tests/runtime/collections.rs::method_call_arguments_allocate_within_a_constant_of_an_empty_loop`. `bytes.slice` already returns a borrowed byte view (0 B for bracket slices; the method-call form only paid the argument vector removed here).

**Landed, P2 in-place copy-on-write byte writes.** PR #1691, merged at `12107b5fc` (`feat(bytes): add in-place copy-on-write byte writes`): `bytes.with_le(data, value, width, offset = default)`, `bytes.with_be(...)` and `bytes.with_bytes(data, offset, patch)` return `Bytes?` equal to `pack_*` + splice, null on invalid width/value/offset or a field past the end. `Bytes` values are `Arc<[u8]>`, so the write uses `Arc::make_mut`: an unshared buffer is patched in place and a shared one is cloned once, preserving value semantics; `BytesView` receivers are copied first. The indexed hand-over pass recognizes `slot = bytes.with_*(slot, ...) ?? slot` statements whose only reader is the owner and hands the slot value to the call, restoring it on a null failure in both the inline and frame routes (`tests/xsh/byte-with-writes.xsh` compares default and `XSH_INTERNAL_TEST_FORCE_FRAMES=1` runs). Allocation ratchet, 1 KiB buffer, N=500 vs 1500 (debug): in-place update 0.05 B and 0.001 allocations per iteration versus 2,884 B and 13 allocations for the `bytes.concat([data[0..at], bytes.pack_le(...), data[at+4..]])` rebuild — the pattern xld's relocation application uses. Registration: `RuntimeOp::BytesWithLe/Be/BytesWithBytes`, `formal/coverage.json` owner set, regenerated `formal/Xsh/IR/Raw/Exported*.lean` and `standard-api-surface.jsonl`; ratchet `tests/runtime/collections.rs::in_place_byte_writes_allocate_within_a_constant_of_an_empty_loop`.

**Landed, P1 dense scalar lists.** PR #1693, merged at `96ab6516f` (`perf(runtime): store scalar list literals in dense storage`): `LoweredValue::DenseList(DenseList { Ints(Arc<Vec<i64>>), OptInts(Arc<DenseOptInts { values, present: Vec<u64> }>) })` at 8 B per `Int` and 8.125 B per `Int?` with a presence bitmap and threshold 16; `LoweredListBuilder` builds dense from comprehensions and list literals, degrades to an ordinary list on non-scalar/splice, reads are borrow-only (index, get/len/first/last, slice, equality, membership, iteration through P0b's `LoweredListItems::Dense`, JSON encode, pipeline flat_map, type checks, require schema, argument lists), and writes copy-on-write through `Arc::make_mut` (push/extend, element assignment, compound paths). The prepared image aliases dense lists to `List` for now (one materialization on a warm hit; round-trip covered by `dense_lists_encode_through_the_plain_list_image_alias` and the native prepared-cache test), with the tagged encoding and malformed rejection filed as XSH-717. Measured on master `12107b5fc` + the patch (macOS aarch64 verification profile, `xsht runtime-stats`): 1M `Int` list peak 33.57 → 8.40 MB (4.00×), allocation 33.57 → 8.40 MB (3.99×); 1M `Int?` 3.94× peak and allocation; 10k × 40 `Int?` rows peak 24.55 → 8.79 MB (2.79×), allocation 1.53×; `sum`/`for` over 1M 7.8× lower. Tests: `tests/xsh/dense-list-values.xsh` (aliasing/writes, equality and JSON round trip, require and patterns, slices/negative index/nested rows, prepared-cache cold miss → warm hit), the Rust ratchet `tests/runtime/collections.rs::scalar_list_comprehensions_use_dense_storage` over `tests/fixtures/runtime/dense-list-scalar-scaling.xsh` (asserts <10 B per element peak+allocation for the 1M lists and <32 B per cell peak for rows), the wildcard audit arms, `LoweredValue` size assertion (32 B), and full `cargo test -p xsh --lib` (3735 passed) and `xsht check` (2408 files). Next: `UInt`/`Float`/`Bool` dense variants, XSH-717's tagged image encoding, and P4 symbol interning and borrowed map keys.

**Landed, dense scalar list images (XSH-717).** `LoweredValue::DenseList` is a tagged prepared-image value (`FullValueTag::DenseList = 20` with a `DenseListPayload`: kind word, element width in bytes, element count, elements, and for an optional list the presence bitmap word count and bitmap words), and prepared constants carry tags 15/16 with the same shape. Decode and the structural pass (`verify_dense_value`) refuse a width other than eight bytes, a kind other than 0/1, or a bitmap that is not `ceil(n/64)` words; `lower_prepared_literal` builds a `List` constant literal of 16 or more `Int`/`Int?` values dense through `lowered_constant_list`, while other lists and images written before the change (the plain `List` alias) still decode as `List`. Measured in `dense_constant_image_values_decode_into_the_dense_buffer` (20,000 cells, counting allocator): a 20,000-`Int` constant encodes to 160,009 B dense against 180,005 B plain (-11.1%) and decodes into 160,040 B against 720,040 B (4.5x less), and 500 x 40 `Int?` rows (one third null) encode to 170,505 B against 129,169 B (+32.0%, a plain list spends one byte on a null) and decode into 212,040 B against 678,472 B (3.2x less). Tests: `dense_lists_encode_as_tagged_dense_image_values`, `dense_image_values_refuse_a_foreign_width`, `dense_image_values_refuse_a_short_presence_bitmap`, `dense_list_constants_round_trip_through_the_prepared_constant_codec`, `dense_list_constants_refuse_a_foreign_width_or_short_presence_words`, `dense_value_rows_relate_their_presence_words_to_the_element_count`, `a_constant_list_is_dense_at_the_threshold_regardless_of_length`, `prepared_literal_list_constants_are_dense_at_the_threshold`, `dense_constant_image_values_decode_into_the_dense_buffer`, the native `test_dense_list_prepared_cache_round_trip` (a `const MAYBE: List[Int?]` added), regenerated `formal/Xsh/IR/Raw/Schema.lean` and `formal/coverage.json` (`formal/scripts/check-inventory.xsh` ok), and `cargo test -p xsh --lib` (3765 passed). Next: `UInt`/`Float`/`Bool` dense variants, and P4 symbol interning and borrowed map keys.

**Landed, optional fallback inline expressions.** PR #1696 (`perf(runtime): inline optional fallback matches in expressions`): `value ?? fallback` on an optional lowers to the two-arm `null`/present match that the inline expression proof rejected, so `Ok(bytes.read_le(data, 8, at) ?? 0)` inside a Result-returning proc ran on frames and copied the `Bytes` receiver on every call; the proof and inline evaluator now admit the optional-fallback match (with arm-selection coverage). XLD field-reader shape, 4096-byte receiver, 5000 calls: `read_le(..) ?? 0` 13,666,793 B / 35,208 allocations (2733 B/call) → 587,425 B / 15,201 (117 B/call), below `unpack_le(..) ?? 0` at 747,057 B / 20,191; outputs identical. Ratchet: `tests/runtime/collections.rs::result_proc_optional_byte_reads_do_not_copy_the_receiver` over `tests/fixtures/runtime/optional-fallback-proc-read.xsh`, plus leaf-classification and forced-frames equivalence cases. `bytes.with_bytes` hand-over is in place for a direct proc-loop assignment, a proc match arm, a proc parameter and a helper proc that returns `bytes.with_bytes(data, ...) ?? data` (the parameter fallback hands the receiver over; helper fixture `byte-with-helper-scaling.xsh` ratchet `byte_writes_through_a_helper_proc_allocate_within_a_constant_of_an_empty_loop`). A top-level driver match arm and a `let`-then-`??` relay still copy the buffer (~4113 B/iter on a 4096-byte buffer); they stay open as follow-ups.

**Landed, `for index, item in list` without enumerate records.** `for index, item in source` is sugar for `for {index: i, value: v} in source |> enumerate()`, and the `enumerate` stage built an `Arc<BTreeMap>` `{index, value}` record per item: the loop that XLD's indexed-write repro measured cost 974 B / 6.02 allocations per iteration, none of it the indexed write itself (dense list element writes allocate nothing). The frame driver now binds such a loop's index and value targets directly: when the loop target destructures exactly `index` and `value` and the pipeline's last stage is `enumerate`, the stage is dropped and the loop counts the index into the target slots itself (`IndexedSerialPipeline` pipeline helper `indexed_for_enumerate_input`, `FrameWork::ForPipeline` `PipelineLoopBinding::Counted`). Measured with `xsht runtime-stats` on macOS aarch64 (dev profile, `XSH_PREPARED_CACHE=off`): XLD `dev/perf-frame-repro.xsh indexed-write 20000` 974.4 B / 6.02 allocations per iteration → 38.9 B / 0.04; a bare `for index, length in lengths` over a 300-item list 973.4 B / 6.01 → 37.9 B / 0.03; over `range(300)` 944.5 B / 6.05 → 9.0 B / 0.07. Outputs unchanged; `tests/xsh/for-index.xsh` (10 tests), XLD `tests/xsh/substrate_semantics_test.xsh` (5 tests). Ratchet: `tests/runtime/collections.rs::for_index_loops_allocate_within_a_constant_of_plain_loops` over `tests/fixtures/runtime/for-index-scaling.xsh` (indexed loop within 128 B / 0.25 allocations per item of a plain loop, and > 256 B / 1 allocation per item below a destructured `enumerate` record). Remaining: the loop body still runs on frames because the proof does not admit the `ForRecord` statement, so the counted loop keeps the 37.9 B / 0.03 per-item frame cost of a `for` over a pipeline.


**Landed, enum values on the immediate driver.** The checker's proof kept `Type::Tag` out of `holds_plain_data`, so an enum-typed `let` or `if` expression was never admitted to the in-place driver and the whole loop body fell to frames; each enum value also boxed a `LoweredTagValue` and allocated an `Arc<str>` variant name per construction. Four changes: (1) `holds_plain_data` / `holds_scoped_value` consult the declared variant layouts (`declared_pattern_variants`, now populated for every declared tag variant, not only those a pattern binds) so an enum whose every declared variant holds plain data counts as plain data; (2) `ExprTag` joins the in-place class, with `ImmediateNode::Tag` (proof format 2) decoded, verified and evaluated by the driver, and `eval_indexed_expr` evaluating `ExprViewKind::Tag` in place; (3) a single-value block whose `StmtValue` the checker conservatively marked as transferring a resource is admitted when the value's type is plain data (`gives_single_value`, `single_value_block_tail`, cached per statement), so `if i % 2 == 0 { A } else { B }` is an immediate `let`; (4) `LoweredValue::Tag` holds `Arc<LoweredTagValue>`, sharing the value on clone instead of deep-copying the box. Measured with `xsht runtime-stats` on macOS aarch64 (dev profile, `XSH_PREPARED_CACHE=off`, per iteration, 20,000 or 2,000 iterations): XLD `dev/perf-frame-repro.xsh` `enum-match-bool` 2,369.1 B / 11.01 allocations → 169.0 B / 3.01; `enum-match-payload` 193.2 B / 3.01 → 137.3 B / 2.01; `match-or-inline` 153.1 B / 3.01 → 169.1 B / 3.01; a loop binding `let e = if i % 2 == 0 { A } else { B }` and comparing it 2,216.5 B / 10.01 → 168.0 B / 3.00 (13.2× bytes, 3.3× allocations); either shape through a pure match helper 2,368.0 B / 11.00 → 168.0 B / 3.00 (14.1×). Outputs identical; `tests/xsh/enum-value-expressions.xsh` (3 tests) and XLD `tests/xsh/substrate_semantics_test.xsh` pass. Ratchet: `tests/runtime/collections.rs::enum_value_expressions_stay_on_the_immediate_driver` over `tests/fixtures/runtime/enum-value-scaling.xsh` (within 256 B / 4 allocations per iteration of the integer control). Follow-up on the same lane (the next entry) admits lazy `and`/`or` in place, which also removes the `match e { A => x == 1 or x == 2, B => false }` frame cost. A fieldless enum variant is now interned (one shared `Arc<LoweredTagValue>` per variant name, `unit_tag_value`): after the leaf-call fast path above, `enum-match-bool` and `enum-match-or` cost 1.1 B / 0.01 allocations per iteration and `match-or-inline` 0.6 B / 0.01 (a payload variant still allocates its tag, 65.3 B / 1.01 for `enum-match-payload`).

**Landed, lazy `and`/`or` expressions in place.** A lazy boolean in an expression value position (`let hit = if x == 1 or x == 2 { 1 } else { 0 }`, a match arm value such as XLD's `match e { A => x == 1 or x == 2, B => false }`) could not join the in-place expression tree: the proof forced every `ExprBinary` `and`/`or` to the `Scheduled` class with an unmarked height, so any enclosing `Operands` instruction lost its in-place mark and the whole loop ran on frames. `and`/`or` now keep the `ExprBinary` `Operands` class and carry a normal height, so an expression tree containing them is marked in place when its operands are; the in-place evaluator and the inline tree evaluator short-circuit them with the frame route's coverage outcomes (both operand outcomes pre-counted, each evaluated operand's decision recorded). The statement-operand path still uses the driver's lazy rows unchanged. Measured with `xsht runtime-stats` on macOS aarch64 (dev profile, `XSH_PREPARED_CACHE=off`, per iteration): XLD `dev/perf-frame-repro.xsh enum-match-or` 2,009.2 B / 6.01 allocations → 169.1 B / 3.01, `match-or-inline` 153.1 B / 3.01 → 96.6 B / 2.01; `let hit = if x == 1 or x == 2 { 1 } else { 0 }` in a loop 160 B / 2.00 → 0 B / 0; a helper whose match arm is an `or` called per iteration 2,981.3 B / 12.00 → 168.0 B / 3.00 (17.7×). Outputs identical; `tests/xsh/coverage-decisions.xsh` (11 tests, including a new in-place vs `--force-frames` report parity test for lazy booleans) and related coverage/boolean/in-place error parity tests pass. Ratchet: `tests/runtime/collections.rs::lazy_boolean_expressions_stay_on_the_in_place_driver` over `tests/fixtures/runtime/lazy-boolean-scaling.xsh`.

**Landed, leaf calls on the fast expression path.** `try_eval_fast_expr` treated a call to a leaf function as a frame operation (`InlineExpr::runs_on_frames`), so an operand that was a leaf call — an `if` condition such as `if f(i)` where `f` has an early return or an `if`/`match` body — returned pending and pushed a boxed continuation (~72 B and one allocation per call) even though `eval_inline_child` already had the direct `eval_leaf_operand` path for a leaf call inside an expression tree. `try_eval_fast_expr` now takes that path under the same gates as the frame route's `leaf_row` (no active leaf, no coverage, no scheme callables, fast path ready). Measured with `xsht runtime-stats` on macOS aarch64 (dev profile, `XSH_PREPARED_CACHE=off`, per iteration, XLD `dev/perf-frame-repro.xsh`): `early-return` 73.1 B / 1.01 allocations -> 1.1 B / 0.01; `enum-match-bool` 169.0 / 3.01 -> 97.0 / 2.01; `enum-match-or` 169.1 / 3.01 -> 97.1 / 2.01; `enum-match-payload` 137.3 / 2.01 -> 65.3 / 1.01; `binary-control`, `push-int` and `map-insert` unchanged. `tests/xsh/coverage-decisions.xsh` (11 tests, including the in-place vs `--force-frames` report parity test) and `tests/xsh/{boolean-guards,in-place-error-parity,enum-value-expressions,lazy-boolean-expressions,for-index}.xsh` pass; `cargo test -p xsh --lib` passes. Remaining on this lane: a helper call inside a match arm (`match e { A => g(x), B => false }`) still runs on frames at 2,008.9 B / 6.01 allocations per iteration, because a direct pure call in an expression value position stays `Scheduled` (no in-place height, so the enclosing value block and match are unmarked and the row is `Frames`).

Reduced-kernel baselines on the current tree, `xsht runtime-stats`, 78,053 symbols, 311,448 relocations, 5,716 loaded sections (6,827,608 B) and 241,766 loaded relocations: parse symbols 129.7 MB / 1.95M allocations, parse relocations 361.7 MB / 6.10M, emit load 279.6 MB / 4.74M, emit relocation 477.5 MB / 6.63M; a single `bytes.unpack_le` read allocates 32 B (88 B through a helper, 176 B through a helper returning `Result`) on the verification build while `bytes.read_le` returns `Int?` at 0 B, and method calls with up to four arguments no longer allocate their argument vector. Data generator and kernels: `lab/xld-perf/repro/`.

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
changes. Keep shipping settings speed-optimized; the
[binary-size work](#reduce-shipping-code-size) remains secondary.

1. **Repeated module preparation.** Five shipping catalog profiles observed 105 dynamic preparations per invocation. Median parsing, checking and lowering took about 23, 103 and 110 ms. Preparation accounted for about 242 ms of 307 ms attributed to catalog execution. [Dynamic import resolution](#dynamic-import-cache-identity) is now revalidated before reuse; re-attribute preparation on that tree first, since lookup now replays candidate searches and rereads regular sources. Then compare the parked data-inspection and shared-preparation experiments. Retain eager `xsht check`, sound callable requirements, ordered effectful initialization and an explicit diagnostic contract. Measure checking and lowering independently.
2. **Ordinary functions and callbacks.** In the matched shipping window, 200,000 iterations took 68 ms direct, 260 ms with a local binding and return, 257 ms with nested helpers, and 478 ms through a typed higher-order helper. Test shared statement and call machinery against the full [abstraction matrix](../dev/performance/README.md#abstraction-costs). Report the execution route and the absolute direct time. Check guard scope, errors, overflow, cleanup and tracing on the actual execution paths.
3. **Everyday text processing.** The capability generator took 205 ms against Python’s 57 ms and Bun’s 18 ms for 114,688 lines and 335,872 ordered output bytes. Use the original [comparative contract](../bench/consolidation/README.md), along with held-out Unicode, CRLF and optional captures. Separate line iteration, dispatch, regex execution, capture construction and output assembly. The first milestone is beating direct Python with the same output.

Use the [warm two-artifact rebuild](TESTING.md#native-shipping-comparison-2026-12-04) as a cross-check for module preparation changes alongside the frozen catalog and world-plan workloads. Keep the warm store and artifact reuse checks identical across products.

Keep fixed-application and combined XSH/Laputa timings separate. Report absolute wall time, allocation traffic, retained memory, RSS and per-workload profiling overhead. The quiet profiler sweep measured 3.74% median paired CPU overhead, with 13 of 38 cases over 5%. Rank remaining costs by absolute impact and include full world planning and the helper holdouts when qualifying their attribution. Entry preparation is available in `xsht runtime-stats`; the call profile still lacks that phase and fused parallel worker detail.

Balanced eight-core hashing qualified at 6.34×. Callback ownership across par-map workers is repaired (XSH-211); scheduling work (XSH-192) may resume from fresh measurements. Use an interpreted callback control for claims about interpreted parallel work. Keep hosted AWK and jq separately budgeted. Resume codec tuning when actual package publication profiles show material cost. Focus proof work on the changed preparation identities, invocation guards, worker ownership and cleanup boundaries.

Run checkpoint timings in one serialized window on identified shipping products, record readiness, and retain the per-workload times, memory measures and oracle results. Compare both with the fixed campaign baseline and with the immediate predecessor. A portfolio median alone cannot qualify routine profiling or application latency.

#### Reduce shipping code size

**Owner direction, 2026-12-24:** `xshi` is folded into `xsh` first; that is done, also in
Laputa, and XSH-639 holds what is left to remove. The
rest of this section is separate from the next
performance checkpoint. It has no size target.

**Done on 2026-12-26: folding and unwind tables.** Safe folding saves 0.41 MB of x86-64 `xsh`, and leaving out
the unwind tables, which nothing read, 1.46 MB: 5.7% together
([settings](RELENG.md#profiles)). Folding without the address rule would save another 0.09 MB and is
not worth its risk. Graviola at `opt-level=s` would save 0.25 MB, less than a TLS measurement is worth.

Candidates, best first. The byte estimates are from the
[2026-10-29 investigation](RELENG.md#size-investigation-2026-10-29) and have not been refreshed.

| Candidate | Expected on `xsh` |
| --- | --- |
| `#[optimize(size)]` on code that rarely runs: help text, diagnostics, setup | Unknown. All of XSH at `opt-level=s` saved 18.4% for 5 to 15% more CPU; this aims for part of the saving without the CPU cost |
| Fewer `BTreeMap` types on cold paths: one shared `u32` map with the values beside it, or sorted vectors where a map is small or never changes | Up to 1.5 MB, but spread over 972 types: the largest group, the checker's maps by `Span`, is 0.16 MB and would save about 0.1 MB |
| Table-driven host-call errors | 0.2 to 0.4 MB |
| What ZXSH does differently | A stripped ReleaseSafe build of `c6eddc12` is 16,531,920 bytes, about half of `xsh`; compare the two by subsystem before drawing conclusions |

**The standard library's small algorithms (2026-12-24, `7be068933`).** Shipped by the owner's decision. Two `dist` builds of `xsh` for
x86-64 musl that differ only in `-Zbuild-std-features=optimize_for_size`: 33,210,440 bytes against
30,996,552. Sorting code falls from 2.25 to 0.24 MB, and nearly all of the saving is there, because every
sorted type otherwise carries its own copy of the large stable sort. Output was identical in every
workload. Instructions are the medians of 7 alternating runs, 3 for the cold ones and 5 for the last
four rows; the host was busy, and times varied more between runs than between the builds.

| Workload | Instructions |
| --- | --- |
| Empty script; `pm --help`; `core/sort` of 200 lines | +0.5% |
| `core/sort`, `wc` and `uniq` of 200,000 lines | -0.1% to +0.03% |
| Laputa `pm repo plan --all`, warm; cold | +1.1%; +2.3% |
| `pm --help`, cold | +4.7%, which is 0.6 million |
| Building 200,000 integers and `f"k{x}"` texts | +3.4%, from the smaller number formatting |
| 20 sorts of 200,000 integers, that building included | -5.6% |
| 20 sorts of 200,000 texts, that building included | -9.5% |

A separate test of 48 key types at the same flags gives the code for each extra type: standard `BTreeMap`
6.6 KB, `bbtree` 0.2.2 7.1 KB, a shared `u32` map with a vector 1.1 KB; the standard stable sort 7.0 KB,
the same with `optimize_for_size` 0.8 KB, one shared index sort 0.9 KB. In that test the small sort was
about 26% faster at 100 items and 22% slower at 20,000. `bbtree` is rejected: it is no smaller or faster
here and brings its proof crates along. A shared index sort, or a name-keyed sort helper, would add nothing to the flag.

`#[optimize]` is stable since Rust 1.101, and the pinned nightly accepts it without a
feature gate. On that nightly a summing loop compiled to 43 instructions at `-O2` and
10 with `#[optimize(size)]`. The opposite does not follow: at `-Os`, the same loop
with `#[optimize(speed)]` was 11 instructions and not unrolled. So mark cold functions
in the speed-optimized build, rather than hot ones in a size-optimized build. Use a
Cargo profile override where a whole crate is cold.

Keep the
speed-optimized shipping profile (O2, fat LTO, one codegen unit, stripped);
the standard library's small algorithms are the one exception. Do not add a
size-first build, lower the optimization level for size, or remove supported features, verification, or diagnostics to hit a size target.

The [post-cutover Linux x86-64 baseline](RELENG.md#post-cutover-linux-x86-64-size-baseline)
includes a production linker map matched to both baseline `.text` hashes
and sizes. Start with duplicated cold runtime paths and generic
specializations; do not use symbol-bearing builds as shipping attribution.

The SHA-verified [December 13 x86-64 musl prerelease](https://github.com/laputa-systems/xsh/releases/tag/release-439ecf3d859f6cd6bc04fb7d629fa773d35cf8a8)
has 31,393,232 bytes in stripped `xsh`, of which 27,711,916 are `.text`;
`xsht` is 45,654,864 bytes. Against the [December 10 prerelease](https://github.com/laputa-systems/xsh/releases/tag/release-087ac3551db12d6e4a313ee863e8dedfe0851216),
`xsh` added 491,184 bytes, 446,073 in `.text`. These are unpacked artifact
sizes, not source attribution or performance measurements.

1. **Refresh the size map** as code changes: sum the symbols of an unstripped `dist` twin with the same
   source and flags ([last totals](RELENG.md#where-the-size-goes)).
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

### Rejected approaches, December 5 to 8

Percentages are verification-build instruction counts from that campaign. The slices themselves are in
Git; the record is Status at `059e43450`.

- **One liveness budget charged on every route** (`ac8edbe71`). It fixed the missed polls but cost up to
  2.3% on rows without a deadline, hook or owned child, and 0.68% on the world plan. Adding polls site
  by site before that kept missing sites. `bc8517449` later kept the fast routes under a deadline.
- **One cache image with a process table of verified sections**, instead of linked units. It keeps every
  duplicate byte and rebuilds the unit boundaries inside one store.
- **Reusing lowered imports without linking** (`231a397c1`): catalog -1.5%, but peak memory up 3.8% on
  the catalog and 4.8% on the world plan. Retry after halving the cached unit and evicting import sets
  that are never reused, against a same-parent build with transparent huge pages off.
- **Import reachability per loaded module** (`264681bf8`): catalog -1.06%, world plan -0.72%, not landed.
  Retry after an independent review of its cache identity (source id, statement range, pinned source
  buffer), measured again on the integrated tree.
- **Indexing the prepared cache for misses.** A miss beside 1,000 unrelated entries costs 0.27% more, so
  the directory scan stays.
- **A shared route for statement values evaluated in place**: 0.5% to 0.75% on six abstraction rows.
- **Running a loop body made only of `Frames` rows on the statement driver.** Such a body can only pay for
  entering the driver; it added 1.8% to 2.3% to the JSON rows.
- **Deleting the frame fast paths that statement rows replaced.** The native suite still reached every one
  outside loop bodies.
- **Skipping list argument checks on a verifier-proven type.** Ground programs carry no producer proof,
  and records accept extra fields, so a binding's static type cannot prove a value inert.
- **`sort -c` and `sort -m` bulk routes in the main process** cost 7% on every sort. The helper process
  costs 0.33%.
- **A fingerprint call for one consumer.** `hash.digest_stream` with `FsRoot.read_chunks` serves them all
  without a scratch copy.
- **`Bytes.find` and `Bytes.split` in `tac`, `split`, `xargs` and the whitespace-field loops** were not
  adopted: `tac` scans backward with overlap. `cut` keeps its character walk where a multibyte character
  can contain the delimiter byte.
- **A profiler call-site cache** gains under 1%; retry only if a covered suite starts to forward calls. **A hand-copied list of registry
  record names** gains 1.04% on tiny `wc`; retry only if `xsh-registry` exports its names. **A gitignore
  cache** needs the `laputa-ignore` fork for about 1% of the world plan.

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

### Deferred pilot: one contract, two byte searches

Owner decision, 2026-12-24: deferred until XSH is stable. The question is whether one Lean contract can let an implementation be replaced without a change to its users. Byte search is the candidate, because the fleet already has two: `find_bytes` in [`text_bytes.rs`](../src/runtime/text_bytes.rs) uses the `memchr` crate, and Crabc has its own `memmem`. [`Search.lean`](../formal/Xsh/Strings/Search.lean) defines `findByteOffset` and proves that it returns the first match, but nothing links it to either implementation. The pilot holds both to that contract with one shared corpus, exchanges one, and stops if the contract finds nothing that the two test suites miss. No package resolver, new language feature or proof of machine code belongs to it.

### Needs environment, execution boundary and non-goals

Use the proof and host-boundary requirements in the kept plan and formal README. Do not claim universal refinement from finite differential agreement. Preserve the existing language and host contracts; a proof or functional-core extraction does not authorize new syntax or a replacement runtime.

### Reference

[Formal README](../formal/README.md), [formal implementation](../formal/IMPL.md), [inventory](../formal/coverage.json), and [ticket backlog](../work/tickets).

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
as a major architectural research priority. The [baseline](#baseline) measures
how much time native code could remove from real programs. How much of that a compiler
would reach is measured for [two functions](#native-lex). On 2026-12-25 the owner approved
translating verified IR to Rust and compiling it with
Forge when a program is built or released. The interpreter gets no compiler: no JIT, and no embedded
Cranelift or LLVM. [The first native program](#the-first-native-program) is the current step.
[Replacing the production frontend](#xsh-in-xsh) has separate prerequisites.

XSH already has most of a compiler frontend: parser, checker (types, effects,
inference, overload resolution) and a verified indexed IR with layouts,
ownership and call identities. Today the indexed interpreter executes that IR.
Inference carries generic substitutions, producer identities, capture types,
ownership and effects into prepared execution, which a native backend can use
directly. Several interpreter optimizations (scalar fast paths, static call
binding, specialized collection operations) are hand-written versions of what a
compiler does systematically.

**No profile-guided optimization (owner, 2026-12-25)** in any shipped build, and no tuning for it, until
native compilation has landed. It would hide structural costs and make builds harder to compare.
Profiling, counting instructions and ordinary compiler optimization stay in use.

### Prerequisites from stabilization

The stabilization tickets are compiler groundwork, not chores before it:

| Ticket | What it establishes for a native backend |
| --- | --- |
| XSH-465: unverified pattern bindings | Static type evidence that code generation can trust |
| XSH-376: module identity loss | Sound static linking and specialization |
| XSH-483: prepared-image verification | Reusable compilation and verification infrastructure |
| XSH-191: scalar function overhead | A benchmark for zero-cost abstraction |

Execution routes have disagreed on method observations and call-depth limits,
and a further backend would multiply that risk; `tests/xsh/effect-replay.xsh`
compares the default route with forced frames. The binding store owns every script variable, so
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

When work touches the relevant code, record what the effect
system does not express. An empty effect bound does not imply purity: `print`
and `eprint` stay observable without an effect. Note failure, divergence,
allocation, output, cancellation, resource release and mutation in internal
summaries as they come up, without new syntax or a separate effect redesign.

### Two separate costs

[XSH-483](rfc/XSH-483-proof-carrying-prepared-images.md) found decoding and
verification to be roughly 80–100% of the excess CPU of two warm Buildlib
invocations over an empty script. Those two did no work. On the
[baseline](#baseline) build the share is 74% for them, and 31% and 47% for
Buildlib invocations that do some. That is a preparation cost. Native code
removes it only if the product skips repeated parsing, checking, lowering and
verification. Treat preparation elimination and native execution as separate
objectives, each with its own measurement. Amdahl's law bounds the gain: when a
workload spends 20% of its time in interpreted execution, replacing the
interpreter cannot speed it up by more than 1.25×.

Expected benefit by workload: high for Buildlib dependency resolution, Laputa
package planning, XSHT linting and AST processing, and repomod transformations;
very high for pure collection-heavy computation; moderate for coreutils
orchestration; low for compression, cryptography and network- or disk-bound work.
The baseline does not support this for Buildlib planning, and for Laputa planning
only in part.

### Baseline

Measured on 2026-12-25 on a shared 32-thread Ryzen 9 9950X (load 6 to 34), with the static
`dist` build of `36d6927d6`: `xsh` SHA-256 `49a81ef7…bede349`, `xsht` `a493e19a…7a4d876`.
The programs are real and ran without a network, except where noted. Totals are medians of user
instructions of the shipped `xsh` and its children, in millions: seven interleaved rounds, five
for Stuff. They vary by less than 0.2%; CPU time varies by up to 35%, so shares use instructions.

| Workload | Warm total | Preparation, warm | XSH code | Native library, host, children | If XSH code were free, warm / cold | If preparation were free, warm / cold | CPU ms, warm / cold | Peak MiB, warm / cold |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stuff: render the dashboard of one repository | 114,998 | 1% | 86% | 13% | 7.2× / 4.3× | 1.01× / 1.13× | 11,459 / 13,804 | 239 / 662 |
| Stuff: 72 repomod rules on Laputa | 125,015 | 0% | 60% | 39% | 2.5× / 2.3× | 1.00× / 1.07× | 9,893 / 11,185 | 57 / 248 |
| XSH: Rust scanner of `dev/source_metrics.xsh` on `crates/xsh-fs` | 10,004 | 0% | 94% | 6% | 17× / 11× | 1.00× / 1.04× | 1,162 / 1,185 | 24 / 38 |
| Laputa: `pm repo plan --all` | 2,896 | 18% | 51% | 32% | 2.0× / 1.4× | 1.2× / 2.1× | 492 / 892 | 45 / 58 |
| Freight: plan Crabc | 1,383 | 2% | 32% | 66% | 1.5× / 1.3× | 1.02× / 1.3× | 175 / 253 | 66 / 66 |
| usr: `policy.xsh generate --check` | 822 | 6% | 87% | 7% | 7.7× / 1.8× | 1.07× / 2.1× | 94 / 219 | 21 / 62 |
| Laputa: `bench/catalog.xsh` | 726 | 53% | 43% | 4% | 1.8× / 1.2× | 2.1× / 6.9× | 132 / 499 | 41 / 54 |
| Buildlib: `tools cached mold` | 37 | 31% | 41% | 27% | 1.7× / 1.1× | 1.4× / 5.8× | 6 / 28 | 15 / 28 |
| Buildlib: plan Stuff's `lint` task | 17 | 58% | 34% | 8% | 1.5× / 1.05× | 2.4× / 17× | 5 / 25 | 15 / 28 |
| Empty script | 2 | | | | | | 1 / 2 | 7 / 12 |

The "free" columns are upper limits. Cold means an empty prepared cache.

Preparation is a run of the same program that exits before its first statement; execution is the
rest. Laputa also loads 125 recipe modules while it runs, and there the profile supplies the split.
The profile divides execution into XSH functions and native calls, by wall time without waits. It
adds up to 90–120% of the uninstrumented execution CPU, but to 69% for Freight and 135–155% for the
Buildlib runs, so those rows are rough. XSH code includes pulling from native streams such as
`fs.walk` and the profiler's own cost, so its share is an upper limit too.

**What follows.**

- Native code helps most in the dashboard, the policy generator and the Rust scanner. A dashboard of
  the whole fleet took 10 minutes of CPU. `dev/ratchets.xsh check` runs the scanner; XSH-558
  measured it at 1,285 billion instructions.
- It would not help Buildlib, which executes for 1 to 3 ms, or Freight, where `rustc` is 59%. The
  repomod rules gain at most 2.5×: regular expressions are about a third of them, 31% in `Regex.find`
  alone. Fewer patterns per line would help there without a compiler.
- Buildlib and `bench/catalog.xsh` gain more from cheaper preparation, and so does every cold run of
  Laputa's planner and usr's generator. A cold `repomod` prepares for 2.1 s, a warm one for 0.1 s.
- On this build the prepared cache declined some programs, which then always started cold. A relative
  entry could reach one module as `lib/a.xsh` and `./lib/a.xsh`, which counted as a conflict; Laputa's
  Makefile starts `pm.xsh` that way. An import of `stdlib.git` declined when an identical copy of the
  library was on the search path, as in this checkout. Both are fixed after the baseline.
- The cost is in calls and data, not arithmetic. The integer call plan ran 2,207 of the 9 million
  function calls. The dashboard makes 7.6 million calls at about 13,000 instructions each, mostly
  short helpers that read a key from an `Any` map and check its type. Passing a map (3,600), reading
  a key (5,000) and requiring a `Str` (2,300) cost nearly the same at 10 and 100,000 entries. Only
  `require(Map[Any])` grew with the map; doing that in one pass afterwards saved the dashboard 1.7%. No
  function of the interpreter takes over 7% of the run. The scanner loops over a list
  of characters: `List.get`, `Str` comparison, small calls. The profile does not separate closures.
- Allocation is unlikely to be the main cost: the four heaviest users of XSH code allocate once per
  2,100 to 3,500 instructions (41 million times in the dashboard).

**Recommended first program:** `lex` of `dev/source_metrics.xsh`, 160 lines that the ratchet gate
runs today. The XSH lexer has yet to be written in XSH and suits step 4 better.

| | `lex` in `source_metrics.xsh` | XSH lexer |
| --- | --- | --- |
| Input | the Rust files in `src` and `crates` | the tracked `.xsh` files, 24.6 MB |
| Oracle | the interpreter on the same source, `dev/tests/test-ratchets.xsh` | the Rust lexer and the Lean corpus |
| Needs | one file read, one write, loops, direct calls, `Str`, lists, records, one `Map[Int, Int]`, `collect`, typed errors with `?` | the same, probably also enums and nested modes |

Proposed end: stop if the native `lex` gives the same tokens and errors but does not run in a fifth
of the interpreter's instructions: a smaller gain there would leave less than 3.2× for the dashboard,
and cheaper calls in the interpreter (XSH-558) would be the better investment. Stop too if it needs a
second implementation of strings, lists or maps.

**Facts for the choice of a backend**, which is still open: calls into the runtime for strings, lists,
maps, records and `Any` checks have to be cheap from the first slice on. Compile time comes on top of
a cold preparation of 0.02 to 2.1 s. Laputa loads modules at run time, so native code has to call
prepared modules or compile them.

**Limits.** Freight cannot plan XSH yet (it refuses `registry` in a manifest), so its row plans its
Crabc fixture. `repomod lint` asks GitHub for the repository's visibility, so a small program calls
the same rules. `bench/catalog.xsh` ends with status 3: its expected list is out of date. The usr row
leaves out the shell launcher.

**To reproduce**, copy Laputa `4c19df1a` with its `vmlib` and `.out/seed/x86_64` to `$LAPUTA`, and
`xsh/` and `xsht-config.ini` of Stuff `a8cd4c7c` to `$SOURCES`. The other variables name checkouts of
Buildlib `a0f9d54`, Stuff, usr `026fb9f4`, Freight `e983a37` and a second Laputa.

```sh
REPOMOD_CATALOG=$STUFF/fleet/catalog.toml $XSH dev/performance/native_baseline.xsh -- $XSH \
  $PWD/dev/performance/native_baseline.json $SCRATCH $SCRATCH/baseline.json --runs 7 \
  --root laputa=$LAPUTA --root linted=$LAPUTA_CHECKOUT --root buildlib=$BUILDLIB --root stuff=$STUFF \
  --root sources=$SOURCES --root usr=$USR --root freight=$FREIGHT --root tools=$HOME/.cache/laputa-tools \
  --root toolchain=$HOME/.rustup/toolchains/nightly-2026-11-09-x86_64-unknown-linux-musl
```

With the entries and arguments of that JSON file, `xsht profile --quiet --json` gives the split,
`xsht runtime-stats --json` the allocations, `XSH_PREPARED_CACHE_RECEIPT` the decode and verification
time, and `perf record -e instructions:u -c 2000003` with `perf report --sort comm` the children.

### Native `lex`

The recommended first program passed on 2026-12-25. `lex` of `dev/source_metrics.xsh`, which is
`lex_scalars` there now, runs as native code on Linux x86-64, translated from its verified IR to Rust by
`experiments/native-lex`. No product contains that code: it sits behind the `native-lex` Cargo feature,
which is off by default. The results equal the interpreter's on every Rust file in `src` and `crates`
and on texts that reach every error of `lex`, spans included.

| `lex` on `crates/xsh-fs/src`, `release` profile | Interpreter | Native |
| --- | ---: | ---: |
| User instructions, millions | 6,757 | 253 |
| Time, ms, on a busy host | 742 | 33 |
| Peak memory of the process, MiB | 46 | 46 |

- Native code used 3.7% of the interpreter's instructions; the limit was 20%. It uses the evaluator's
  own strings, lists, records and maps, no unsafe code, and keeps checked arithmetic, bounds checks and
  the signal check of every loop.
- About 94% of those instructions are in the runtime: copying and dropping values, list appends,
  records, allocation and the map. Faster machine code would gain little. Fewer copies would gain more.
- The translator unboxes integers and booleans and knows record layouts, because the verified program
  carries those types.

**Second program: work that is mostly in the runtime.** `parse_repository` reads the dependency
inventories of the dashboard, the largest workload of the baseline: decoded JSON, a `require` for every
field, `?`, records, optionals and comprehensions. It passed as well.

| Instructions, millions, `verification` profile | Interpreter | Native | Share |
| --- | ---: | ---: | ---: |
| 5.7 MB inventory, Linux x86-64 | 5,050 | 346 | 6.8% |
| 1.7 MB inventory, Linux x86-64 | 1,030 | 72 | 7.0% |
| `lex` in the same build, Linux x86-64 | 6,819 | 265 | 3.9% |
| 5.7 MB inventory, arm64 macOS | 5,138 | 385 | 7.5% |
| 1.7 MB inventory, arm64 macOS | 1,043 | 80 | 7.7% |
| `lex` in the same build, arm64 macOS | 3,968 | 184 | 4.6% |

- 44% of the native samples are inside `require`, mostly turning each decoded JSON object into a map
  before a few keys are read from it. Dropping values takes 8% and building records 8%.
- A faster runtime helps native code most. When `require` of an object became cheaper on master, native
  code went from 11.4% to 7.5% of the interpreter.
- Copies do not dominate. Borrowing loop items and lists, and moving a value at its last use, saves 2.5% of
  the instructions here and 3% in `lex`.
- Both hosts were busy, so instructions are compared and not time. On Linux they are medians of five
  interleaved runs that differ by less than 0.01%. The profile and the effect of copies were measured on
  the Mac.

**Correctness.** `experiments/native-lex/programs.xsh` writes random programs from the accepted
constructs. Two sets of ten seeds gave 1,200 programs on Linux: 1,150 were translated and agreed with the
interpreter on 32,200 inputs, half of which end in an error, and 50 were refused by name. The second set
adds `ends_with` and a `match` on null. One seed of the first set caught seven of nine errors planted in
the generated code. It missed a swapped operand order and `ends_with` in place of `starts_with`;
`cases.xsh` now checks both. Twenty later seeds, whose programs also pass errors through several calls,
compared tracebacks as well: 1,152 of 1,200 programs were translated and agreed on 32,256 inputs, 17,186 of
which end in an error. Six errors planted in the recorded frames and spans were all caught. A `UInt`
parameter, result or field, a module-level `var` and recursion are refused.

**Build cost of a runnable program.** The runtime is built once, without LTO, which takes about 11 minutes
of CPU. Each program is then a small crate linked to it. For `lex` on x86-64:

| Program compiled with | Instructions to compile and link, billions | CPU, s, on a busy host | `lex`, millions |
| --- | ---: | ---: | ---: |
| LLVM, `-O2` | 31.0 | 8.8 | 283 |
| Forge, `-O2`, runtime included | 9.3 | 5.5 | 297 |
| LLVM, `-O0` | 10.6 | 2.9 | 749 |

With thin LTO the same program takes 23.5 minutes of CPU, because the release library holds only bitcode.
It then needs 253 million instructions, 11% fewer than without LTO. Cranelift 0.128 compiles code of the
same shape in about 20 ms on arm64: the same branches, runtime calls and drops, without linking. The speed
of its output is not measured. It cannot inline the runtime's small operations, and the `-O0` row shows
what that costs.

**Code generator.** Recommended: keep generating Rust and compile it with Forge, for programs that are
compiled when they are built or released. It needs no unsafe code and no new dependency, `Drop` cleans up
on every error path, and it gives a static musl binary. Its price is a Rust toolchain, a prebuilt runtime
library and seconds of compile time. Revisit Cranelift when a machine without that toolchain has to
compile XSH, or when seconds are too slow. Cranelift would need stable layouts for the evaluator's
values, unsafe code where compiled code meets the runtime, and our own cleanup on errors; its size in
`xsh` is not measured. Bun wrote its own instruction selection and register allocation,
which this campaign rules out for now.

**Interruption and observability.** Every native loop checks for signals and deadlines, as the interpreter
does. The comparison stops an endless loop of each engine with a deadline and with a signal, and both
report the same error. A failing native run also reports the interpreter's traceback. Nothing else about a
running program is visible in native code yet:

| Today | In native code | What it should do |
| --- | --- | --- |
| `xsht test --cov` | counts nothing | Keep interpreting. Coverage never runs native code. |
| `xsht trace` | shows no calls | Keep interpreting. Effects in the runtime still appear. |
| `xsht profile` | shows no calls | Keep interpreting, and use `perf` with symbol names for native code. |

**Tracebacks.** They have the interpreter's frames, spans and text. A `?` or a statement that propagates an
error records its span, and each call the error leaves then adds a frame. This happens on the error path
alone. Against the build before it, `lex` needs 0.09% more instructions and the two inventories 0.16% and
0.14% fewer: medians of five interleaved runs, on Linux x86-64. Handling an error drops its record, as in
the interpreter.

CI does not build the feature. After a change to the evaluator or the verified IR,
`cargo check --features native-lex --bin native-lex` shows whether it still compiles. Once built,
`native-lex compare` without files fails when a committed translation is out of date.

To reproduce, build with `cargo build --profile verification --features native-lex --bin native-lex`. Then
`native-lex compare FILE..` checks results against the interpreter for Rust files and JSON inventories.
`native-lex run ENGINE COUNT FILE..` under `perf stat` measures one engine; subtract a run with count 0.
`native-lex translate MODULE FUNCTION` prints the Rust or names the construct it refuses. For random
programs, write `xsh experiments/native-lex/programs.xsh -- SEED COUNT` to a file, put the output of
`native-lex translate-cases FILE` in `generated_cases.rs`, rebuild, and run `native-lex compare-cases FILE`.

### The first native program

One command builds a program: `cargo dev native PROGRAM.xsh [--out FILE]`. The first one is
`experiments/native-lex/inventory.xsh`, which reads a dependency inventory of the dashboard. No product
contains native code, and no consumer runs it by default.

**Build.**

1. The builder prepares the program with the code `xsh` runs: the same loader, checker, lowering and full
   verifier. It keeps the prepared image, which is what the prepared cache stores, and the sources.
2. It translates every function of that image that it covers to Rust and writes the Rust, the image and
   the sources to one directory.
3. Cargo compiles that directory with Forge into one static executable, which links the runtime of this
   checkout.

The build runs where the program is built or released, on a machine that has the Rust toolchain and an
XSH checkout. A machine that runs the program needs neither.

**The program is interpreted, except for what is compiled.** The executable starts like `xsh`: the same
signal handlers, stack, output buffering and driver. It takes the image from itself instead of from the
prepared cache and verifies it in full. When the interpreter calls a function that has native code, the
native code runs in place of the body, and then the call returns as any other call does.

**One XSH revision.** The generated Rust uses private types of the runtime, so it compiles only against the
checkout that wrote it, and image, Rust and runtime end up in one file. Nothing is looked up at run time, so
nothing can be out of date. The image names each native function by its index, and the start checks the name
that belongs to it.

**What the translator refuses is interpreted.** A function is native only if the translator covers it and
every function it calls. The build prints each other function with the construct that stopped it. It fails
when it can compile none.

**What stays equal, and how.**

| | How it stays equal |
| --- | --- |
| Effects | A function that performs an effect is refused, so the interpreter performs all of them, in order |
| Limits | Recursion is refused. A native function is interpreted when the calls below it could pass the limit on open calls |
| Cancellation, deadlines, signals | Every native loop checks for them, as the interpreter's loops do. While one is pending, a call is interpreted. The error can name the loop where the interpreter names the call around it |
| Tracebacks | The call is on the interpreter's call stack, and the native frames below it are added when an error propagates |
| Coverage, trace, profile | They run `xsh`, which has no native code |

**Rejected.**

- A loadable unit: it needs a dynamic loader in a static binary, a stable interface and unsafe code.
- Native code beside the prepared cache: it needs the Rust toolchain wherever a script runs.
- A crate of its own for each program: a second lock file, and Cargo already rebuilds one binary target.
- Native `main`: it gains nothing while the calls below it are native, and it needs every effect.
- Native code that calls back into the interpreter for a refused function: useful later, not needed here.
- Trusting the embedded image without verifying it: this program doesn't need it. The Git hook below does.

**The second program: startup instead of throughput.** After the inventory, the owner approved the fleet's
Git hook, `tools/owned-git-hook/hook.xsh` in usr, which runs on every commit. Compiling its functions would
not make it noticeably faster. With nothing staged it took 10.8 ms on a busy x86-64 host on 2026-12-25, with the pinned
release and a warm prepared cache (medians of 41 interleaved runs):

| Part | ms | What native code changes |
| --- | ---: | --- |
| The two `git` commands it runs | 5.4 | Nothing |
| The shell launcher that finds the pinned `xsh` | 2.8 | Nothing, unless Git runs the executable directly |
| `xsh`: process and runtime start | 1.1 | Nothing |
| `xsh`: the rest, of which 1.1 is decoding and checking the image | 1.5 | The few statements that run are a small part of it |

As designed for the inventory, an executable would be slower than today's warm start: the full verifier takes
the `xsh` process from 7.3 to 22.0 million instructions and adds 2.6 ms. It would still beat a cold start, 60.4
million, and it would never be cold. So the hook needs two more steps:

1. The build embeds the proof that the prepared cache stores beside an image, and the start checks it instead
   of running the full verifier. That matches the warm start.
2. The start decodes only what the interpreter runs. With `main` native too, that is nothing, and at most about
   1.5 ms of the 10.8 goes away.

Running the executable without the launcher could save more, up to 2.8 ms, and so could one `git` command fewer.
Neither needs native code. Those numbers decide whether the hook is worth compiling.

**Results on 2026-12-26.** Both programs give output identical to `xsh`. The interpreter is the shipped build with a
warm prepared cache, on the x86-64 host:

| Program | Interpreted | Native | |
| --- | ---: | ---: | ---: |
| Inventory, 18 files, 3.2 MB, whole run | 0.36 s | 0.036 s | 10 times faster |
| Inventory, one small file | 3.8 ms | 3.6 ms | Same |
| Inventory, no input | 2.1 ms | 3.3 ms | Slower: the start verifies the image in full |
| XTS scanner, 463,300 tokens, whole run | 7.0 s | 0.15 s | 47 times faster |

The inventory run peaks at 30 MB of memory instead of 25 MB. After the runtime is built, a changed program builds
in about 3 s.

The scanner is XTS's own source at commit `7f12fb2`, unmodified: every scanner function compiles, and all 2,776
rows of XTS's scanner oracle match. A small program calls it on 190 files.

**A record is handed over, not copied.** The scanner passes one record of 48 fields from call to call, and each
function copies it to change the copy. The first native version took 0.40 s, and four fifths of that was copying
this record and dropping the copies. The rule that removed most of it: a function whose body says `var own = param` takes the record
itself, after reading the fields of `param` that it needs later. A caller whose last use of a record is that call
moves it. The caller cannot see the difference, because it never reads the record again. What still costs most
is the first write after a copy that this rule doesn't cover. Typed native record layouts, PR #1663, would make each remaining copy
cheaper instead of removing it, so they wait until a profile asks for them.

**The first program to ship: `dev/ratchets.xsh check`.** It was approved from this table, on the conditions
below it:

| Program, x86-64, pinned release | User instructions, billions | What limits a gain |
| --- | ---: | --- |
| `dev/ratchets.xsh check`, before the fix below | 1,355 | 94% runs in XSH code; the translator covers 67% |
| repomod lint of xsh, Laputa and Stuff | 1,353, 464 and 415 | Repeated scans in the lint's own source come first |
| Dashboard render of one repository | 11 | Already short |
| XTS on its external corpus | 8.4 | 98% runs in XSH code, 44% of it in recursive functions |
| XTS check | 0.24 | Already short |
| Current dependency inventory of Stuff | 0.51 | Already about 60 ms |

1. Wasteful source is fixed first, and the fixed source is the interpreted baseline. One pass is done:
   `lex` now splits a file with one regex, and `lex_scalars`, the old lexer, reads what the regex does not cover
   and reports every lexical error. The check went from 1,353 to 541 billion user instructions, 181 to 76 s of CPU, with the same report.
   Seven files of `src` still need `lex_scalars`.
2. The gate's total decides: native build and run against the interpreted run, for a cold build and for a
   rerun with unchanged source. Under twice as fast, stop and report instead of widening the translator.
   Building the runtime takes about 11 minutes of CPU and the interpreted check now 76 s, so a build
   that compiles the runtime loses. The runtime has to come prebuilt.
3. A stale binary never judges new source. The binary's key is the hash of the program's sources and of the
   revision of its builder and runtime. That runtime is pinned: `src` changes in most pull requests, and a key over
   the checkout would make every build cold.
4. Output, exit status and error text are identical on the real tree and on a planted failure of each kind of
   ratchet.
5. The translator gains four more constructs for it: indexing a map by integer, constant records, paths with
   interpolation, and the optional joins and pipelines of small functions.

**How it fits the interpreter.**

- The table of native functions belongs to the loaded program, so the workers of a parallel map share it. An
  entry has the function's index and name, the depth of the calls below it and whether it can fail.
- The interpreter enters native code in `push_resolved_target` of `explicit_run.rs`, before it tries a leaf call.
  It does so only when no signal, deadline or coverage needs the slower path, the calls fit the limit
  on open calls, and the function captures nothing.
- The interpreter keeps the traceback of a caught error until the next call. Native code has to record
  one where it catches an error, and only functions that catch need to follow their calls for that.
- The program that starts the image prepares it with every entry lowered and refuses a program that loads
  modules at run time.

**Next.**

1. The four constructs for `dev/ratchets.xsh check`, and the prebuilt runtime that its second condition needs.
2. The proof beside the embedded image, so that a small input is not slower than `xsh`.
3. The rest of XTS. It needs recursion: a depth counter that reports the interpreter's stack overflow at 100,000
   open calls, and a native stack reserved for that depth.

### Sequence

Deliver one end-to-end vertical slice early rather than building horizontal
layers: compile one small, realistic XSH utility completely before compiling
every pure expression. This exposes runtime-integration and deployment mistakes
while they are cheap.

1. **Stabilize XSH:** canonical storage, route equivalence, verifier
   integrity, liveness and consumer correctness. [Done](#status) on 2026-12-25.
2. **Baseline:** measure preparation, execution, allocation and host-operation
   costs separately on real consumer workloads. [Done](#baseline) on 2026-12-25.
3. **Minimal native vertical slice:** one real program as an executable that behaves like the
   interpreter: [the first native program](#the-first-native-program).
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
backend. The owner chose generated Rust compiled with Forge, as the [native `lex`](#native-lex)
experiment recommends. Do not write an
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
  [rejected](DESIGN.md#leave-these-out)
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

Closed on 2026-12-20; the donor revision is ish `ea84f3e`. The goal was to make one Rust filesystem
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

**Owner direction, 2026-12-30.** [XSH-763](../work/tickets/XSH-763.json)
supersedes the December 19 managed `fd` retention decision. Keep the discovery
gate below. Share `fs.discover`, ignore rules and typed streaming search across
thin `fd` and `rg` commands. Qualify human, agent and application usage under
[Native Utility Displacement](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md#native-utility-displacement) before removing each managed binary.

The shared ish and xshi aliases pass `-S` to `rg`. The `rgh` alias also
passes `--hidden -g '!.git'`. Smart case uses one decision across patterns.
The last of `-i`, `-s` and `-S` wins. The current smart-case subset rejects
non-ASCII folding, property and hexadecimal escapes, escaped backslashes,
POSIX classes and special groups except `(?:...)`. Compare Unicode classes
and folding against the pinned ripgrep before retiring the managed command.
Basename exclusions filter descendants below a search root. They do not
prune the walker or exclude an explicit root.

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
everything it stands on has matured (2026-12-22). These prerequisites apply to
production replacement. [Lab self-hosting research](https://github.com/joshuarli/lab/blob/master/docs/roadmap.md#breakthrough-research)
continues independently.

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
