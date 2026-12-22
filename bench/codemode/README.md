# Code mode experiment

Measures how well a model writes XSH from documentation, compares contexts, and compares
XSH with TypeScript on the same tasks. [DESIGN.md](DESIGN.md) explains the harness;
[contexts/README.md](contexts/README.md) the contexts and the baseline rule;
[defects/README.md](defects/README.md) the product defects found.

## Local development trials

With the frozen toolchain and judge images qualified below, start a trusted oMLX
server on 127.0.0.1 port 8000. From the repository root, pass a fresh output
directory, the exact served model ID and one or more development task IDs.

```sh
bench/codemode/codemode omlx .work/codemode-runs/local-a "$MODEL" dev-audit-errors
xsht test bench/codemode/harness_xsh/tests
```

Each selected XSH cell gets one sample with up to three stateless programs.
The adapter uses curl with no credentials, proxy or redirects. It requests low
effort. The response verifies the model and token counts, leaving actual effort
unknown. Keep raw replies private. Compare the trial records and inputs across
runs separately from registered Luna comparisons. FX agents use a separate test.

For a differential module test, stage a trusted `main.xsh` importing `solution`
and a small `input.json` passed as its first argument. Run
`bench/codemode/codemode module DIR` to test an existing `solution.xsh`.
Supply a model ID after DIR to author one from `prompt.md` in a fresh directory.
Append `--off` after the model ID to request disabled thinking for a module
diagnostic. Check reported usage separately. Development trials stay on low.
Only the prompt goes to the model. Only the two source files enter the read-only
task mount. XSH checks and runs the driver in the offline image with no writable
host workspace. Compare `execution.json` with an independent reference outside
the container. An empty answer leaves a reply record and no execution.

`bench/codemode/codemode module-feedback DIR` prints a stateless repair prompt
only for a static rejection. This separate offline check sees the submitted
source alone, never the private driver, test inputs or execution output.

Module diagnostics on Linux arm64 can select the toolchain at
`bcdf9b71c45a7617005ab7ddee4e40a87d749646` with CODEMODE_MODULE_REVISION
set to that full commit and CODEMODE_TOOLCHAIN pointing at its executable pair.
Use Setup with that source revision and SOURCE_DATE_EPOCH=1797969554.
This checker also handles a single immediately matched binding in
`lint.try-result-match`. For the previous diagnostic use the entire
harness at `5c0abaf4a9b504b2652282c23b03820ea9ee052f` with its own pair.
Both binaries must match their independent pins. Unset CODEMODE_MODULE_REVISION
for the frozen module route. Registered trials and the original development
split always require the frozen pair.

Pair the module toolchain with the generated `docs/agent-context.md` from
its source revision. Query `xsht api` inside that same judge image. A newer
guide can teach Float sort keys that an older checker rejects.

The current module guide includes the following advice. To reproduce the
original pair without it, use the harness at
`aadc9cab8a6330712048ff75741599877cec728c` with its corresponding tools
at `61a68cd9f4e18931cd198e584bf93bf8f06a10f1`.

> Use ##! for module documentation, ## immediately before an export, and ordinary # comments for private helpers.

Both local authors initially used export documentation on a private
helper in a reduced scoring defect. Both passed the 400 input histories
with the reminder. On a second defect involving Markdown fences, only
Glimmer passed with the reminder. Each result comes from one submission.
Use `xsht lint` in the new guest to explain a discarded inner error
when a match on a `try` block takes the outer `Ok(_)` arm.

## Luna Medium checkpoint

The [historical HY4 pilot](results/REPORT.md) requested medium and recorded
`max`. On eight held-out tasks the selected XSH guide reached 25.0% first
program correct and 91.7% within three, versus 91.7% and 95.8% for TypeScript.
Selected-guide XSH used about 2.3 times TypeScript's tokens per solve. These
figures describe that pilot. The selected guide, historical report, and
historical manifests still carry their original evidence.

```sh
bench/codemode/codemode luna-plan --out .work/codemode-runs/luna-dev
bench/codemode/codemode luna-report --out .work/codemode-runs/luna-dev
bench/codemode/codemode luna-smoke --out .work/codemode-runs/luna-smoke
bench/codemode/codemode luna-trials --out .work/codemode-runs/luna-dev --task dev-audit-errors
xsht test harness_xsh
```

The offline plan freezes OpenAI `gpt-6-luna` at `medium`, six matched development
tasks, one sample per arm, a fresh stateless author on every call, and at most
three programs per cell. It hashes the harness, task definitions, and both language aids.
Every pair receives the same public brief, service capabilities where present,
repair rules, and resource limits. XSH keeps the frozen selected guide and its
API facts. TypeScript receives a compact aid of its own and its task's Node
modules. The aids cover corresponding task concepts without requiring equal
token counts. Qualification on the pinned images must establish executable
and service parity before measuring.

The offline smoke uses a deterministic author and scratch execution stubs with
the real fixture judges. It exercises matched path and JSON inventory,
process argv and failure, and shared service filtering. It checks that public
checker feedback allows repair while hidden output and unauthorized effects end
the trial without leaking judge feedback. A separate control stops model or
effort drift, missing provenance, provider unavailability, and tool calls before
the checker. Synthetic records stay outside measured aggregates. A plan-only
report exits 2 and shows missing cells. A measured report requires both arms at
the same task and sample, with complete attestation for every call. Program
failures remain in those pairs and all their tokens count toward tokens per
solve. Missing, unscored, and unmatched cells are listed separately.
`luna-report --first-executed` adds a section that counts a trial as correct when the
first program that actually ran was correct, so a static rejection before it is repaired
for free; it reports each condition and the XSH − TS difference with the first-shot intervals, and without the flag the report is unchanged.

Provider availability is **unverified**. The plan does not launch a provider.
`luna-trials` runs the development cells against the live route through
`model.ask_luna`, which calls `pi` with the registered provider, model and
reasoning, the same isolation flags and system prompt as every other author,
plus a per-run `--agent-dir` with no `auth.json`. `luna-trials` reads the
`CODEX_API_KEY` vault entry once at launch and gives it to each `pi` call as
`OPENAI_API_KEY`, so a run that outlasts vault's 15-minute idle cache, as a long
provider backoff does, never waits on a vault prompt; the command refuses to
start when the vault holds no such entry or does not answer within 20 seconds. Each call keeps its raw
JSON events beside the reply, and attestation uses only that
provider-reported identity: a requested setting or client echo cannot
supply missing provider evidence. The plan budget lives in
`harness_xsh/config.xsh` and the adapter enforces it the same way on both arms: a
call past 180 seconds is killed and scored `author-budget-error`, output past
8,192 tokens scores `author-budget-error`, and a reply with no reported output
tokens scores `attestation-unavailable`. Provider outages back off and retry
inside the same 2-hour budget as the HY4 runner; anything else that leaves a
cell not done stops the run (exit 3) so a misconfigured route cannot burn
further calls. Resume after fixing the cause, removing that cell's trial
directory to retry it.
Use the XSH and TypeScript products and images pinned in `harness_xsh/config.xsh`.

The real-boundary smoke, `luna-smoke`, replays fixed programs as the author with
fixture evidence, so its records are synthetic and never scored. Everything after
the author is real: extraction, the pinned checker and images, fixture services,
judges and repair feedback. For each of the six tasks and both arms, the reference
must be correct on its first program, a reply the checker rejects must allow a
repaired second program, and every wrong program must end its trial as wrong with
no judge feedback. It makes no model call.

On 2026-12-12 a Claude Cloud session (Ubuntu 24.04 host, Docker 29.10.1) rebuilt the
toolchain by the [Setup](#setup) recipe; three independent builds, one from a clean
target, gave the pinned SHA-256. On that toolchain and the pinned images:
`isolation` showed no network but the fixture service, no Python or Perl and a
read-only root; `references` passed all 40 references (20 development and held-out
tasks, both arms) on every variant; `judges` rejected all 86 wrong programs; `verify-guide selected.md` held 50 of 50
checks; `context` reconstructed the baseline and matched the selected guide's
digest; and `luna-smoke` held 46 of 46 controls.

On 2026-12-12 the boundary was rebaselined on `468300e4`. That revision adds
`parse.not-prefix`, which names `!` when a program uses `not` as prefix
negation: both XSH failures in the first Luna dev run had that cause. The XSH arm
moved from `selected.md` to `luna.md`, which adds three lines: prefix `!`; labeled
library arguments (`Path.rename(to: ...)`, `csv.encode(..., headers: ..., columns: ...)`),
from the HY4 diagnostics; and reserved keywords such as `stream` as binding names, from
the rerun below. `selected.md` stays frozen
with its historical evidence. On this Mac (native arm64), on the rebaselined
toolchain: `verify-guide luna.md` held 55 of 55 checks and `selected.md` 50 of
50; all 40 references passed; all 86 wrong programs were rejected; isolation
held; and `luna-smoke` held 46 of 46 controls. The pinned arm64 binaries come from two
clean-target builds that are bit-identical. The x86_64 pins come from one clean
emulated build. An incremental build over an older target keeps stale build
clocks, so always build from a clean target. The six dev pairs were then rerun with the
first two lines in place. All six pairs were attested. XSH was correct first shot
on 4 of 6 and TypeScript on 5 of 6; both arms were correct within three on 6 of 6.
The XSH misses were `stream` bound as a name, which gave the third line, and `+=` on a
`let`, which the guide already covers. TypeScript's miss was implicit `any`.
Tokens per solve were 2.05 times TypeScript's. That rerun used an incremental build of
the same revision, whose binary differs from the pin only in stale build clocks. `luna.md` is now frozen by digest in
the preregistration.

The fresh `pre` split holds the preregistered 24 tasks (12 native, 12 shared). Four
authors wrote them without reading either aid; an independent review found no
unfair task, and its three wording and timing fixes landed before any scored call.
Two authors hit the same internal verifier error on valid XSH, a top-level `var`
string that is reassigned and then compared. `0aedae48` fixes it (reviewed sound)
and is now the pinned toolchain. On it: both guides hold (55/55, 50/50); all 88
references across dev, held and pre pass; every wrong program is rejected
(177 in pre); isolation held; and `luna-smoke` holds 46/46 on dev and
273/273 on pre.

```sh
bench/codemode/codemode luna-trials --split pre --out <runs>/luna-pre
bench/codemode/codemode luna-report --out <runs>/luna-pre
```

### Preregistered result (2026-12-13)

The `pre` matrix ran 144 cells on toolchain `0aedae48` with the frozen aids. All 72
pairs were attested and none was excluded. It was scored by `luna-report` from the
harness the plan pinned (commit `0db1ddc0`):

| Measure | XSH − TS [95% CI] | Margin | Reading |
|---|---|---|---|
| First-program correct (primary) | −63.9% [−76.4, −51.4] | −10% | worse |
| Correct within three | −11.1% [−19.4, −2.8] | −5% | inconclusive |
| Tokens per solved task, ratio | 4.67 [4.07, 5.40] | 1.25 | not established |
| Primary without the four hidden-file tasks | −61.7% [−75.0, −48.3] | −10% | worse |

XSH was correct first shot on 27.8% and within three on 84.7%. TypeScript scored
91.7% and 95.8%. Static rejection ended 77 of XSH's 149 programs. Classes:

- 16 were `try`/`retry` syntax or pattern alternations split across lines.
- About 12 used a Result without unwrapping it.
- 7 were internal verifier errors on valid programs (`compact.indexed-build`).
- The rest were single habits: mixed `and`/`or`, module-name shadowing, labels.

An exploratory run (`--split explore`, 20 dev and held tasks, five samples, 200
cells) agreed: 40.0% against 90.0% first shot.

[preregistration.json](preregistration.json) fixes the next matrix before its tasks exist:
12 native and 12 shared-capability fresh tasks, three samples per arm with
alternating arm order, and first-shot correctness (XSH minus TypeScript) as the
primary measure, with a 0.10 margin on task-clustered matched bootstrap
intervals. Within-three uses a 0.05 margin and tokens per solve a 1.25 ratio.
Interactive sessions and discovery remain a separate study.

### Second preregistered result (2026-12-13)

The `pre2` matrix ran 144 cells on toolchain `0d432a80` with `luna-5.md` and
`typescript-sx.md` frozen by [preregistration-2.json](preregistration-2.json).
All 72 pairs were attested and none was excluded. It ran six cells at a time
from harness `3cda987a` and was scored by `luna-report`; the XSH port of the
report (`harness_xsh/luna_report.xsh`) gives byte-identical output:

| Measure | XSH − TS [95% CI] | Margin | Reading |
|---|---|---|---|
| First-program correct (primary) | −25.0% [−37.5, −12.5] | −10% | worse |
| Correct within three | −2.8% [−8.3, +2.8] | −5% | inconclusive |
| Tokens per solved task, ratio | 2.74 [2.40, 3.17] | 1.25 | not established |
| Primary without the nine guide-twin tasks | −20.0% [−33.3, −6.7] | −10% | inconclusive |

XSH was correct first shot on 56.9% and within three on 91.7%; TypeScript scored
81.9% and 94.4%. Static rejection ended 29 of XSH's 100 programs and 10 of
TypeScript's 82, with no runtime failures in either arm. The shared track was
75.0% against 94.4% first shot, the native track 38.9% against 69.4%. Both arms
failed `pre2-ini-merge` on every sample. Against the first matrix, the first-shot
gap narrowed from −63.9 to −25.0 points and the token ratio from 4.67 to 2.74,
but XSH is still below the margin on first-shot correctness.

Two earlier starts are kept unscored. The first made no model call: the vault
identity was locked, so pi found no key (`luna-pre2-aborted-nokey`). The second
completed 29 serial cells and could not be resumed, because the harness rejected
the registered guide when it rebuilt the plan; the fix also lets preregistered
plans run cells concurrently (`luna-pre2-aborted-resume`). The scored run started
fresh on the fixed harness, with no change to tasks, aids or analysis.

### Third preregistered result (2026-12-13)

The `pre3` matrix ran 144 cells on toolchain `e5f24f65` with `luna-7.md` and
`typescript-sx.md` frozen by `preregistration-3.json` (run `luna-pre3`, plan written
by the XSH harness at `efbbdf1c`). All 72 pairs completed; none was excluded.

| Measure | XSH − TS [95% CI] | Margin | Reading |
|---|---|---|---|
| First program correct (primary) | −37.5% [−50.0, −25.0] | −10% | worse |
| Correct within three | −2.8% [−13.9, +9.7] | −5% | inconclusive |
| Tokens per solved task, XSH over TS | 3.37× [2.75, 4.28] | 1.25× | not established |
| Primary without the ten sensitivity tasks | −38.1% [−52.4, −23.8] | −10% | worse |

XSH solved 51% of first programs (native 36%, shared 67%) and 90% within three; TypeScript
89% and 93%. The checker rejected 38 of 108 XSH programs and 2 of 75 TypeScript ones; 28
rejected XSH programs were repaired to correct. By the codes in the rejected programs,
Result and Optional operators applied where they do not fit dominate: `?` on a value
that is not a `Result` (14 programs), `?` in a function declared `-> T` (7) and `??` on
a plain value (4). The remaining rejections spread over parse errors (`else` on its own
line, quoted record labels, reserved words in patterns). TypeScript failed every sample of
`pre3-empty-dir-prune`, which XSH solved after repair. The XSH and Python report outputs
were not compared: the Python reporter refuses a plan the XSH harness wrote.

### Conventional-syntax branch (2026-12-13)

The `lang/conventional` branch, which is never merged to master, accepts the habits behind
most XSH rejections:

- `?`, `??`, `?.` and `Ok`/`Err` patterns on plain values, `?` in any function,
  and a field or method of a `Result` unwrapping it;
- `List<T>`, `else` on the next line, quoted record labels, `//` comments, `try expr`,
  `_ =>`, keywords as names, `and` before `or`, and redundant parentheses as a lint;
- module and built-in type names as bindings and types, `print x`, `map .method`,
  optional conversions and `for (k, v) in m`.

Its toolchain is `361926b9` (aarch64 pins only, branch commit `f058046c`). `luna-8.md` is
`luna-7.md` without the lines the branch makes unnecessary; its 72 checks hold.

| Run | XSH first shot | XSH within three | XSH − TS first shot | XSH static rejections |
|---|---|---|---|---|
| explore, branch + `luna-8` (`luna-explore-9-branch`) | 77% | 90% | −11% [−21, −2] | 17/118 |
| explore, master `e5f24f65` + `luna-7` (`luna-explore-9-master`, concurrent) | 73% | 87% | −16% [−29, −4] | 16/122 |
| pre3, branch + registered `luna-7` (`luna-pre3-branch-1`, exploratory) | 75% | 97% | −13.9% [−26.4, −1.4] | 16/90 |
| pre3, `e5f24f65` (`luna-pre3`, the registered result) | 51% | — | −37.5% [−50.0, −25.0] | 38/108 |

TypeScript scored 88–89% first shot in all four runs. Explore rarely exercises the Result
and Optional class, and the branch changed little there. On pre3, where that class caused 25
of the 38 rejections, XSH first shot rose by 24 points and the gap shrank to 13.9 points.
The pre3 runs were not concurrent, and the branch run read pre3 after its result was
known, so it is exploratory.

The branch's remaining rejections on both splits are led by:

- `List[T>`, which the branch diagnoses but does not accept;
- non-exhaustive value `match` on an error;
- `exit N if cond`;
- `Ok(_) => ()`;
- printing a `Str?`;
- a function named after a module.

One branch run hit a `compact.indexed-build` verifier error on a valid-looking program.

Round 2 (branch `c1d3318a`, toolchain pinned in `404aba42`) accepts `List[T>` in declared
types, `exit N if c` and the other guarded control statements, `()` as Unit, `var x: T?`
without a value, `path / name`, a runtime top-level `const`, `print` of a `Str?`,
functions named after modules, and Bool statements with a warning. A non-exhaustive
value `match` on a Result now names the re-raise arm to add instead of adding it, because
a `pure` function without a Result return has no boundary to raise to. `luna-9.md` is
`luna-8.md` with the `exit 4 if bad` line corrected; its 71 checks hold.

| Run (2026-12-14) | XSH first shot | XSH within three | XSH − TS first shot | XSH static rejections | XSH completed but wrong |
|---|---|---|---|---|---|
| explore, round 2 + `luna-9` (`luna-explore-10-branch`) | 77% | 86% | −17% [−30, −5] | 8/109 | 14/109 |
| explore, round 1 + `luna-8` (`luna-explore-9-branch`) | 77% | 90% | −11% [−21, −2] | 17/118 | 9/118 |
| pre3, round 2 + registered `luna-7` (`luna-pre3-branch-2`, exploratory) | 84.7% | 93.1% | −4.2% [−16.7, +8.3] | 8/81 | 5/81 |
| pre3, round 1 + registered `luna-7` (`luna-pre3-branch-1`) | 75% | 97.2% | −13.9% [−26.4, −1.4] | 16/90 | 2/90 |

TypeScript scored 88.9% on pre3 in both branch runs and 94% (round 2) against 88% (round 1)
on explore; the runs were not concurrent. Round 2 halved static rejections on both splits.
On pre3 the first-shot interval now includes zero. On explore the XSH first-shot rate did
not move: the rejections it removed came back as programs that ran and were wrong
(`dev-log-bundle` 3 of 5, `held-dns-plan` 3 of 5, `held-deploy-waves` and
`held-hosts-block` 2 of 5 each). A wrong program gets no repair feedback. Among the
remaining rejections are a missing `use svc`, an ignored `Path` value, `Bytes.byte_len`, an
assignment to a `let`, and a value `match` that is not exhaustive. Both pre3 branch runs
read pre3 after its registered result was known, so they are exploratory.

### muse-ember on explore (2026-12-13)

`muse-explore-1` ran the explore split through `--route muse-ember` on `e5f24f65` with
`luna-7.md`: 97 of 100 pairs scored. XSH first shot was 79% [65, 91], TypeScript 95.5%;
XSH − TS −16.5% [−30.5, −3.5]; XSH static rejections were 14/113. Three XSH cells on
held-log-rotate exceeded the 8192 output-token cap, which muse cannot enforce. Each call
took 162 s on average and used about 28k tokens per solved XSH task, of which roughly
12.5k is muse's own run context. muse scored higher than Luna on TypeScript but not on
XSH; the run was not concurrent with a Luna run.

### Checker feedback replay (2026-12-13)

Does better checker feedback repair more XSH programs? `feedback_replay.xsh` (`codemode feedback-replay --cases feedback-replay-1 --variant current --variant improved --out DIR`) took the
30 pre3 trials whose first XSH program the checker rejected and sent Luna each trial's first
prompt, program and feedback in the standard repair prompt, twice per case: once with the
checker's output as recorded (`current`), once with a rewrite of the same diagnostics that
adds only what a checker knows: the offending value's type and the declaration it comes
from, the rule in one sentence, and a concrete edit (`improved`, written by a separate model
pass that verified each fix with `xsht check`). Programs and both feedback texts are in
[feedback-replay-1](feedback-replay-1/); the run is `feedback-replay-1`.

| Feedback | Next program correct | Rejected again | Tokens |
|---|---|---|---|
| current | 44/60 (73%) | 15 | 488,053 |
| improved | 52/60 (87%) | 7 | 492,151 |

Improved minus current: +13.3 points, 95% bootstrap over cases [+3.3, +23.3]; 9 cases
improved, 1 regressed. Feedback cannot change first-shot correctness, the primary measure;
it shortens repairs.

## Setup

```sh
image=oci.17166969.xyz/xsh/test@sha256:fed05abfa97c947798fd88621278a2ecd9c7334a840ac638a2c7719b461bb0c6
docker pull "$image"
git worktree add .work/wt/codemode-base e5f24f65022171410e375b6353622608fc9285c5
(cd .work/wt/codemode-base && CARGO_HOME="$OLDPWD/.work/codemode-cargo" cargo fetch --locked)
docker run --rm --network none -v "$PWD/.work/wt/codemode-base:/src" -v "$PWD/.work/codemode-cargo:/cargo" \
  -e CARGO_HOME=/cargo -e SOURCE_DATE_EPOCH=1797159461 -w /src "$image" \
  cargo build --offline --locked --profile verification -p xsh --bin xsh -p xsht --bin xsht
mkdir -p .work/codemode-runs/toolchain
cp .work/wt/codemode-base/target/verification/xsh .work/wt/codemode-base/target/verification/xsht \
  .work/codemode-runs/toolchain/
docker build -t xsh-codemode-ts:local bench/codemode/ts
```

The toolchain is the revision `TOOLCHAIN_REVISION` names in `harness_xsh/config.xsh`, built statically for musl inside the pinned image, so it
does not depend on the host's libc. The binaries embed the `/src` and `/cargo` mount
paths and the build clock, which `SOURCE_DATE_EPOCH` (that revision's commit time)
fixes; keep all three to reproduce the pinned SHA-256. Build natively on each
run machine: the pins in `harness_xsh/config.xsh` are per architecture, and a native
build reproduces them. To reproduce another architecture's pins, add
`--platform linux/amd64` (or `arm64`) to the `docker run` and `docker build`
commands; with emulation, export `DOCKER_DEFAULT_PLATFORM` to match for every
harness command. Host-side `xsht` calls (API facts, baseline rebuild) route
through the pinned container automatically when the host binary cannot execute,
so only trial execution constrains the run machine: scored runs need real
x86_64 (or native arm64 with `aarch64` pins), because the emulated vCPU lacks
the `adx` feature the runtime's crypto and TLS paths require.
Run trials from a case-sensitive filesystem: the harness bind-mounts run
directories into its containers, and tasks such as `dev-file-inventory` need
case-distinct names (`Zeta/` versus `zeta/`) that collide on case-insensitive
APFS. Keep the frozen toolchain anywhere and point `CODEMODE_RUNS` at the
sensitive volume; `CODEMODE_TOOLCHAIN` overrides the toolchain location when
it does not sit under the runs root:
```sh
export CODEMODE_RUNS=/Volumes/CodemodeRuns/runs
export CODEMODE_TOOLCHAIN=$PWD/.work/codemode-runs/toolchain
```
Behind a TLS-intercepting proxy, give `cargo fetch` the proxy's CA
(`CARGO_HTTP_CAINFO`) and the TypeScript build `--secret id=ca,src=CA_FILE`.
Every command refuses a toolchain or image whose digest differs from
`harness_xsh/config.xsh`. The base node image must be pulled by its pinned digest
before `verify-images`, or the pinned base layers are not registered locally.
Records go under `.work/codemode-runs/` (`CODEMODE_RUNS` overrides). Run the
harness as an ordinary user: the boundary runs programs with the runner's uid
and gid.

## Commands

```sh
bench/codemode/codemode references [--split dev] [--task ID]   # qualify both references on every variant
bench/codemode/codemode judges [--split dev] [--task ID]       # each judge must reject its wrong programs
bench/codemode/codemode isolation                              # what a program can see in the boundary
bench/codemode/codemode context                                # rebuild-and-compare the baseline, print digests
bench/codemode/codemode verify-guide candidate.md              # check every guide claim and example
bench/codemode/codemode prompt --task ID --condition xsh-candidate
bench/codemode/codemode trials --out .work/codemode-runs/NAME --phase dev \
  --condition xsh-baseline --condition xsh-candidate --condition ts --samples 2 --jobs 2
bench/codemode/codemode trials --out .work/codemode-runs/NAME --resume
bench/codemode/codemode report .work/codemode-runs/NAME [MORE_RUNS...] [--taxonomy FILE]
```

`trials` writes `manifest.json` (schema `manifest.schema.json`) with the shuffled
schedule, toolchain, image, context and task digests, then one directory per cell under
`trials/TASK/CONDITION-SAMPLE/`: prompts, raw pi events, replies, extracted programs,
checker and run records per variant, service ledgers, tree effects, verdicts and usage.
`--resume` runs only cells with no finished record. Exit status 3 means the provider
stayed unavailable past the backoff budget; the manifest is kept for a later resume.

`codemode` runs the XSH harness in `harness_xsh/` for every command (`luna-report` is `luna_report.xsh`). It runs the checkout's
`target/debug/xsh` (`cargo dev build`), or the `xsh` that `CODEMODE_XSH` names, because the
`xsh` on `PATH` can be too old to load the harness. The Python harness is retired. Only
`harness/fixtures.py` and `harness/service.mjs` remain beside `harness_xsh/`, because the
task fixtures import `fixtures.py` and the fixture service runs `service.mjs`. Task fixtures
stay Python: the preregistered splits (`pre`, `pre2`, `pre3`) pin their digests, and recorded
runs of every other split pin theirs too. A plan pins the harness files by SHA-256, so a plan
written before a harness file changed cannot resume; start a fresh run.

`luna-plan` and `luna-trials` take `--route muse-ember` with `--split explore` only: each author call
then runs `muse exec` with `muse-ember-1.1` at `medium` effort, the empty preset and the harness
system prompt (`-c run.system_prompt`), and the plan records the route for resume and `luna-report`.
muse cannot cap output tokens, so the 8192-token cap is checked after each call, as on the Luna route;
it reports no reasoning effort, so that effort is requested but not attested; and it adds its own
run context, about 12.5k input tokens on an empty prompt, which the route cannot remove.

## Sessions

```sh
bench/codemode/codemode sessions --split session --out .work/codemode-runs/NAME \
  --condition xsh-baseline --condition xsh-selected --samples 1
bench/codemode/codemode sessions --out .work/codemode-runs/NAME --resume
```

A session gives the model the condition's context, the public task, and four actions it
writes as fenced blocks: `api` (`xsht api` selectors), `xsh file=NAME` (write a file),
`check`, and `run` (arguments one per line). The harness executes them inside the same
boundary against one persistent copy of the public fixture (and one persistent fixture
service), returns their results in the next turn, and stops after 8 model turns, 10
minutes of model and tool time, or a reply of `DONE`. The workspace's `main.xsh` is then
judged on every variant. `session.json` counts turns, actions per tool, returned `xsht api`
bytes, usage, model and tool seconds, the session's effects on the fixture and service,
and the final verdict. pi's native tool calls are not used: with
`opencode-go/hy4-flash-free` the provider returned the model's tool calls as raw text
(`<tool_calls:...>`) in both validation sessions, so no tool ever ran.

## XSH report

`harness_xsh/` replaced the Python harness in slices; the first was `luna-report`. `luna.xsh`
scores the run, `pyrandom.xsh` reproduces CPython's `random.Random` (MT19937, `random()`,
`choices()`) for the bootstrap, and `pynum.xsh` reproduces `statistics.mean`, float `sum()`
and the format specs the tables print. Python was the reference each slice was compared with; `golden/` and `judge-golden/` keep what it printed for the recorded runs.

```sh
xsh bench/codemode/harness_xsh/luna_report.xsh -- --out <runs>/luna-pre
CODEMODE_RUNS=<runs> xsh bench/codemode/harness_xsh/replay.xsh
xsht test harness_xsh
```

The XSH report reads the stored plan as written. It does not rebuild the plan from
`harness/`, so it does not repeat Python's check that harness, toolchain, task and context
digests still match the current checkout. It requires `codemode-luna-plan/1` and two
conditions, one of them `ts`. A preregistered plan must name the digest of a
`preregistration*.json` beside this file. A plan that fails these checks is blocked with
exit status 2, as in Python, with different message text. `replay.xsh` reruns every run that
has a `golden/RUN.txt` and requires byte-identical output and exit status 0. Each golden file
is Python's `luna-report` output from the harness revision whose `harness/` digests the
run's plan pins.

The second slice judges recorded programs. `evaluate.xsh`, `boundary.xsh` and `bindings.xsh`
judge a program, with the program preparation and the
snapshot of `fixtures.py`; `parity.xsh` holds the repair prompt, its section sizes and the
continuation rule of a trial. Task fixtures stay Python: `fixture_host.py` runs a task's
`setup` and `judge` for the XSH judge.

```sh
xsh bench/codemode/harness_xsh/rejudge.xsh -- --run <runs>/luna-pre --out <runs>/port-judge-NAME \
  --toolchain .work/codemode-runs/toolchain-0aedae48
CODEMODE_RUNS=<runs> CODEMODE_TOOLCHAINS=.work/codemode-runs xsh bench/codemode/harness_xsh/replay_judge.xsh
```

`rejudge.xsh` re-judges every recorded program of a run with the toolchain its plan pins and
compares statuses, details, verdicts, feedback, the repair prompts rebuilt from that feedback,
whether each trial would ask for another program, and the tokens each cell counts. Only the
timings on the closing `xsht check: ...` line of a rejected program's feedback may differ; such
entries are listed apart and fail nothing. `replay_judge.xsh` requires each run with a
`judge-golden/RUN.txt` to re-judge with no other difference and the same summary.

The third slice plans and runs trials. `plan.xsh`, `prompts.xsh`, `tasks.xsh`, `model.xsh`,
`trial.xsh` and `smoke.xsh` port `luna-plan`, the Luna author call with its budgets,
attestation and backoff, the trial loop, `luna-trials` and `luna-smoke`. `pyjson.xsh` writes
Python's `json.dumps(indent=2)` layout and key order, and `pyrandom.xsh` adds
`random.shuffle`. A plan written by `codemode.xsh` equals Python's except for its `harness`
map, which pins the XSH harness files, so Python's `luna-report` refuses it; score such a run
with `luna_report.xsh`.

```sh
xsh bench/codemode/harness_xsh/codemode.xsh -- luna-plan --split dev --out <runs>/port-trials-NAME
xsh bench/codemode/harness_xsh/codemode.xsh -- luna-smoke --split pre --out <runs>/port-trials-NAME
xsh bench/codemode/harness_xsh/codemode.xsh -- luna-trials --out <runs>/port-trials-NAME --jobs 4
```

The fourth slice ports qualification and guide work and switches `codemode` to the port.
`qualify.xsh` runs `references`, `judges` and `isolation`, `guidecheck.xsh` checks guides,
and `codemode.xsh` adds `verify-guide`, `prompt` and `failures`. On toolchain `0d432a80` both
harnesses gave the same verdict on all 136 `references` rows and all 428 `judges` rows over dev,
held, pre and pre2, the same isolation report, the same output for every authored guide, and
byte-identical `prompt` output for 165 task and condition pairs and `failures` output for three Luna
runs. Judge details that quote measured milliseconds, container hostnames or set order differ from
run to run in either harness.

The fifth slice ports the pilot route and retires `codemode-py`: `pilot.xsh` (`trials`,
`measure-contexts`), `session.xsh` (`sessions`), `report.xsh` (`report`, `taxonomy-draft`),
`contexts.xsh` (`context`), `manifest.xsh` and `feedback_replay.xsh`. With a fake `pi` for
the author and the real containers, both harnesses wrote identical prompts, replies, tool
ledgers and stdout for `trials`, `sessions`, `measure-contexts` and `context`, and byte-identical `report` and `taxonomy-draft` output over those
runs and over recorded Luna runs rearranged into the pilot layout. The XSH `report` of a
32-cell, four-condition run takes minutes in the debug build because the bootstrap runs
4,000 rounds in the interpreter. Differences from the retired Python: `trial.json` and `session.json` keys are sorted,
`manifest.json` records `host.platform` as `SYSNAME-RELEASE-MACHINE` without a Python version, a provider backoff prints a
`provider unavailable, backing off` line, a zero denominator in a token reduction prints `null` where Python raised, and a runtime
failure exits 3 where Python exited 1 with a traceback.

## Tasks

A task is a directory `tasks/SPLIT/ID/` with `task.json`, `fixture.py` (`setup` and
`judge`), `reference.xsh`, `reference.mts`, and `wrong/` programs its judge must reject.
Splits: `dev` (12 development tasks), `held` (held-out), `session` (session workflows).
