# Code mode experiment

Measures how well a model writes XSH from documentation, compares contexts, and compares
XSH with TypeScript on the same tasks. [DESIGN.md](DESIGN.md) explains the harness;
[contexts/README.md](contexts/README.md) the contexts and the baseline rule;
[defects/README.md](defects/README.md) the product defects found.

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
python3 -B -m unittest discover -s bench/codemode/harness -p test_context.py -v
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

Provider availability is **unverified**. The plan does not launch a provider.
`luna-trials` runs the development cells against the live route through
`model.ask_luna`, which calls `pi` with the registered provider, model and
reasoning, the same isolation flags and system prompt as every other author,
plus a per-run `--agent-dir` whose `auth.json` maps the `openai` provider to
the `CODEX_API_KEY` vault entry, so no `OPENAI_API_KEY` is needed; the command
refuses to start when the vault holds no such entry. Each call keeps its raw
JSON events beside the reply, and attestation uses only that
provider-reported identity: a requested setting or client echo cannot
supply missing provider evidence. The plan budget lives in
`harness/config.py` and the adapter enforces it the same way on both arms: a
call past 180 seconds is killed and scored `author-budget-error`, output past
8,192 tokens scores `author-budget-error`, and a reply with no reported output
tokens scores `attestation-unavailable`. Provider outages back off and retry
inside the same 2-hour budget as the HY4 runner; anything else that leaves a
cell not done stops the run (exit 3) so a misconfigured route cannot burn
further calls. Resume after fixing the cause, removing that cell's trial
directory to retry it.
Use the XSH and TypeScript products and images pinned in `harness/config.py`.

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

For the next measured comparison, qualify the adapter on one matched
development pair (`luna-trials --task <id>` attested in `luna-report`), then
run the 12 development cells as the bounded smoke. Freeze the aids and
preregister fresh tasks before scoring a larger matrix. The proposed matrix
has 12 native and 12 shared-capability tasks, three samples per language and
alternating arm order within pairs. Cover paths, process boundaries, filtering,
JSON, input failures and persistent effects. Keep the old held-out tasks for
historical comparison. Report the first-shot difference as primary, with
task-clustered matched bootstrap intervals and per-task rows. Report correctness
within three, repairs and tokens per solve separately. Set the comparison
margins before seeing the fresh outcomes. Interactive sessions and discovery
remain a separate study.

The named-argument examples are a candidate for the next guide edit. Put one
working `Path.rename(to: ...)` and one `csv.encode(..., headers: ..., columns: ...)`
call beside the existing call syntax advice. These cases come from the HY4
diagnostics. Release checker `087ac355` accepted the labeled calls and rejected
their unlabeled counterparts with `check.named-arg`. Keep any edit outside the selected guide until
`verify-guide` passes on the pinned boundary and fresh hidden tasks qualify it.

The 2026-12-11 offline checkpoint used `usr` at
`52ae93bc9e18eea444fb7bd0fe7b2d41ed140384`. The pinned `test-audit` and
`self-contained-prompt` guidance informed the negative controls and the public
prompt boundary. Validation used the three commands above, `xsht api --strict
method:Path.rename module:csv.encode`, `xsht check` on the labeled and unlabeled
examples, and `verify-guide selected.md` through its frozen-toolchain preflight.

## Setup

```sh
image=oci.17166969.xyz/xsh/test@sha256:fed05abfa97c947798fd88621278a2ecd9c7334a840ac638a2c7719b461bb0c6
docker pull "$image"
git worktree add .work/wt/codemode-base ded677340
(cd .work/wt/codemode-base && CARGO_HOME="$OLDPWD/.work/codemode-cargo" cargo fetch --locked)
docker run --rm --network none -v "$PWD/.work/wt/codemode-base:/src" -v "$PWD/.work/codemode-cargo:/cargo" \
  -e CARGO_HOME=/cargo -e SOURCE_DATE_EPOCH=1795239675 -w /src "$image" \
  cargo build --offline --locked --profile verification -p xsh --bin xsh -p xsht --bin xsht
mkdir -p .work/codemode-runs/toolchain
cp .work/wt/codemode-base/target/verification/xsh .work/wt/codemode-base/target/verification/xsht \
  .work/codemode-runs/toolchain/
docker build -t xsh-codemode-ts:local bench/codemode/ts
```

The toolchain is the lane base built statically for musl inside the pinned image, so it
does not depend on the host's libc. The binaries embed the `/src` and `/cargo` mount
paths and the build clock, which `SOURCE_DATE_EPOCH` (the lane base's commit time)
fixes; keep all three to reproduce the pinned SHA-256. Build natively on each
run machine: the pins in `harness/config.py` are per architecture, and a native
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
`harness/config.py`. The base node image must be pulled by its pinned digest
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

## Tasks

A task is a directory `tasks/SPLIT/ID/` with `task.json`, `fixture.py` (`setup` and
`judge`), `reference.xsh`, `reference.mts`, and `wrong/` programs its judge must reject.
Splits: `dev` (12 development tasks), `held` (held-out), `session` (session workflows).
