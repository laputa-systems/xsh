# Performance tools

This directory holds the workload catalogues, the focused, Tokei and Laputa
measurement adapters, and their shared helpers. `check.xsh` owns those helpers:
strict JSON reading, explicit absolute paths, bounded Git queries, SHA-256
digests, and `checked_docker`, which runs one owned container and resolves its
cleanup. It needs no Python and adds no production dependency.
`xsht runtime-stats` supplies phase diagnostics.

XSH-19 retired the campaign receipt validators that `check.xsh` (then `check.py`) used to
dispatch: functional close, the inherited baseline close, the representative
measurement, and the inference performance runner. Each validated
consolidation receipts through the former campaign gate tools. The owner-approved
[performance baseline](../../docs/TESTING.md#performance-baseline) replaces
them with ordinary readiness-checked interleaved measurements. Their code is in
Git history at `d03e90f45`.

The [workload and oracle matrix](MATRIX.md) maps production activities to
workloads, checks, held-out cases, and gaps. Run `xsh dev/performance/cli/matrix.xsh -- --check` to check local references.

## Affected-test selection

Measured on 2027-01-02 with a release `xsht` on x86-64 musl, 8 jobs, over Stuff at
`c8f13f84d` (2,033 tests, one of which was removed first because it cannot pass in a clone).
Each row is the range of two or three runs of `xsht test`.

| Run | Tests run | Wall time |
| --- | ---: | ---: |
| Full run | 2,033 | 50.5 to 56.2 s |
| `--record-impact` | 2,033 | 51.9 s (one run) |
| `--affected`, unchanged tree | 2,033 | 47.4 s |
| `--affected`, edit to `xsh/repomod/topics.xsh` | 1,390 | 47.9 to 51.3 s |
| `--affected`, edit to `xsh/fleet/github.xsh` | 1,638 | 48.2 to 50.9 s |

Selection missed no failure and saves no useful time there. Tests longer than 5 s take about half
of the 258 s of test time; they start the whole fleet command line, so nearly every edit selects
them, and the slowest ones set the wall time. Shortening those tests helps both kinds of run. Do
not use `--affected` as a CI gate.

Buildlib's module tests at `b62cdee4` (623 tests, without the two files that need a packaged
runtime, 4 jobs) gave the same answer. A full run took 14.7 to 18.5 s and recording 18.5 s. An edit
to `lock_text.xsh` selected 566 tests and took 22.3 s. Three more runs each changed the first `==`
of a module to `!=`. The full run and the selected run were compared on the same broken tree:

| Changed module | Tests selected | Failures, full run | Failures missed |
| --- | ---: | ---: | ---: |
| `lock_text.xsh` | 566 | 4 | 0 |
| `safe_extract.xsh` | 556 | 0 | 0 |
| `elf_file.xsh` | 559 | 17 | 0 |

usr has eight native tests. They are all in one file and test one program, and the longest takes
0.8 s. `xsht` does not run its other suites, so there is nothing to select.

## Owned containers

`owned_containers.xsh` labels each container with an owner and stage, writes a
cidfile, and removes exactly the labelled container after the command exits,
times out or is cancelled. `checked_docker` keeps the child's status and output
with any cleanup failure. Unresolved cleanup retains the cidfile under the
caller's scratch directory and fails.

## Runtime phase diagnostic

`xsht runtime-stats --json REPORT SCRIPT` reports allocation, status, output
size, and phase durations. Wall time uses a monotonic clock. CPU time counts
threads in the XSH process and excludes descendants. Both clocks include
observer overhead, so use the fields for attribution only. Ordinary execution
does not collect phase data. A `null` phase was not reached; zero is an observed
zero-length phase. `run_inclusive` spans the whole measured run, and
`unattributed` is what the top-level phases (`preparation_inclusive`,
`execution_finish_exclusive`, `diagnostic_finish_exclusive`) leave of it: the
measurement's own setup and teardown. It is `null` when those phases do not fit
inside the run. `execution_exclusive` is the evaluator's run of the script
inside `execution_finish_exclusive`, and `finish_exclusive` is the rest of it:
route-witness and coverage-trace writing and output finishing. The report schema and callable boundaries live in
`crates/xsht/src/stats.rs` and `src/runtime_stats.rs`.

## Separate process-tree attribution

Use a representative `SCRIPT` and the profiling build described in
[Profiling](../../docs/TESTING.md#profiling). Run each command separately, never
with a measured sample:

```sh
perf record -g --inherit -o .work/tmp/tree-perf.data -- "$PROFILING_BIN/xsh" SCRIPT
valgrind --tool=massif --trace-children=yes --massif-out-file=.work/tmp/massif.%p "$PROFILING_BIN/xsh" SCRIPT
strace -f -c "$PROFILING_BIN/xsh" SCRIPT
```

`perf` samples process-tree CPU with sampling overhead. Massif attributes heap
allocations in each traced process with substantial instrumentation overhead;
it does not measure a simultaneous tree-wide memory peak. Inspect its per-process
files with `ms_print`. `strace` counts syscalls across the tree with tracing
overhead. None of these instrumented runs is a timing sample.

## Inference measurements

`inference_workloads.xsh` generates annotated and reduced source maps for the
nine inference families at 64, 128, 256, and 512 units. The original eight
families and 36 cases are unchanged. Named generic constructors add four shapes:
independent binders, shared defaults, ground return carriers and explicitly
anchored phantom contexts, for 52 cases in total. Deep-record
constructors and projections keep each syntax expression shallow while the
named record types retain the requested semantic depth. The 64, 128, and 256
depth outcomes remain pending probes. The 512 deep-record input must reach the
semantic type-depth rejection with documented check exit status 2 for both
source variants and both compilers. It has no runtime distribution.

The module-diamond source sums its `2 * size` imported values through `size`
shallow accumulator bindings, so the source measures shared imports without a
single expression reaching the parser nesting limit. The stream sizing source
uses one `Stream[Int]` producer with inputs 7 and 9; it has one item type.
Native inference capability fixtures cover independent `Int` and `Str` stream
instances separately.

`workloads.xsh` keeps the original fifteen cases first: two startup cases, six
streaming cases, three JSON cases, three directory cases, and one 128-child
spawn case. It appends six demanding data cases: JSON and directory workloads
at package-range sizes 16,384, 32,768, and 65,536. Case names and shapes
include the package-range size. The JSON fixture adds one duplicate input
record, and the workload adds one new record. `completed_records` reports the
exact output count. `dev/performance/consolidation_fixtures.xsh` owns the fixture bytes,
modes, links, and goldens.

The largest directory fixture contains 34,309 entries, including 32,768
regular files. The JSON and directory fixtures use synthetic package data and
a warm filesystem.

Only the original fifteen cases have R13 provisional observations. The six
demanding cases require a new same-source diagnostic and timed cohort. Reports
from the R13 run retain their original fifteen-case denominator.

Every case requires status zero, empty stderr, exact stdout, and unchanged
working-directory effects. Useful output is the first complete expected stdout
line on the host pipe, not first-byte latency. Timing ends after process exit
and full stdout and stderr capture. Failed checks, timeout, or unresolved
cleanup receive no timing credit.
Helper attribution checks pipeline completions against explicitly declared
segment counts and distinct trace event IDs. It rejects incomplete pipelines
and mixed pipeline and ordinary helper traces. An incomplete pipeline trace cannot establish a zero-helper count.
Ordinary run completions must match distinct starts. Successful non-detached
spawns must match their ready and wait events; a no-op cancel after wait is
accepted. Live cancellation, detached children, `wait_any`, and `wait_ready`
remain incomplete. Trace records are streamed from regular files, with a 128 MiB
file limit and a 1 MiB record limit. Missing root events, event-ID gaps,
truncated, changed, or malformed streams are incomplete.

Common and demanding names do not assert a measured cost. The later accepted
baseline must establish which substantial cases exceed 50 ms of CPU and qualify
resource, allocation, syscall, and completed-work counts. Post-inference source
and products remain the final measurement baseline.

### Canonical inference work

`xsht frontend-stats --json` reports an `inference_work` object with exactly
these twenty nonnegative integer fields on each entry-root record. Solver counts
cover parse, load, checker, imported-module, and speculative-probe work in one
measurement invocation. Cloned constraint probes share that invocation's
counters, so failed and rolled-back work contributes once. The collector is
invocation-scoped; ordinary checks do not retain a global statistics record.

| Field | Counted work or output |
|---|---|
| `fresh_variables` | Type, row, and effect inference cells created, including cells created by failed probes. |
| `generated_constraints` | Submitted type and row constraints and effect predicates, including speculative work. |
| `representative_hops` | Parent links traversed while finding type and row representatives. |
| `compression_writes` | Type or row parent links changed by path compression. |
| `unifications` | Type and row unification pairs processed. |
| `occurs_visits` | Type nodes visited by occurs checks. |
| `row_field_visits` | Record fields inspected while solving row constraints. |
| `scheme_instantiations` | Callable schemes instantiated by the checker. |
| `successful_generic_call_resolutions` | Generic user-call resolutions that completed successfully. |
| `worklist_wakeups` | Type and row solve steps processed plus effect predicates and callable applications enqueued for solving. |
| `host_candidate_trials` | Host overload candidates whose constraints were tested. |
| `host_obligation_requeues` | Host method obligations requeued while receiver types remain unresolved. |
| `rollbacks` | Constraint transactions and candidate probes whose journal was undone. |
| `rollback_changes` | Journal entries undone by those rollbacks. |
| `level_adjustments` | Type, row, or effect cell levels lowered during solving. |
| `effect_edge_visits` | Effect dependency edges inspected during deduplication, binding, fixed-point solving, and contract walks. |
| `candidate_tests` | Calls to the canonical constraint-trial operation, including failed probes. |
| `diagnostic_work` | Diagnostic records constructed across the source invocation, including discarded checker probes and reveal types cleared before publication. |
| `output_type_nodes` | Structural `Type` and `SchemeType` nodes in the final compact declaration and body outputs, including call-instantiation type and row arguments; shared `Arc` payloads count once. |
| `evidence_nodes` | Final compact effect facts, static callable aliases, stream-stage plans, body evidence records, and nested call-instantiation evidence. |

Each retained scheme-body expression fact, tail fact, registered-call plan,
read binding, constructor role and Proc return site counts as one evidence node.
Constructor roles and return-site IDs do not create output type nodes. Runtime-owned callable substitutions remain
outside these frontend output counts.

The same record reports `function_body_check_entries` separately. It counts
actual Pure, Proc, Stream and signal-hook body entries across the root,
imported modules and checker probes; repeated generic calls may increase `scheme_instantiations` without
increasing source body checks. `output_type_nodes` and `evidence_nodes` are
counted from the final merged compact output once, not reconstructed from
solver counters or intermediate checker snapshots. `semantic_retained_bytes`
remains a separate retained-typing measure.

### Fixture qualification scope

The 2026-10-18 check used the immutable `laputa-xsh-seed-1` products from clean
source `892a6de064aed78ae3c9f5285cd84b1547dcf0b9`, with the seed manifest's
`release, lto=false, incremental` profile and declared net, tools, and native-test
features. All fifteen frozen cases passed exact stdout, zero status, empty
stderr, useful-line observation, and unchanged working-directory checks.
Both timing fields remained null. Product hashes matched the existing seed
manifest before, inside, and after the pinned offline container.

The original 2,048-record fixture retained its pinned manifest. The earlier
tranche using mutable shared product paths remains unqualified because those
paths changed during verification. Its passing outputs do not supply source
credit. This qualification covers the selected fixture behavior on the seed
products; it does not establish current canonical acceptance, CPU thresholds,
observed helper counts, first-output latency, or a performance baseline.

## Tokei Rust corpus projection

`dev/performance/tokei_corpus.xsh` projects tracked, regular, non-hidden `.rs`
files from uutils commit `e7c9f3194280835c4487c2945c68d5f01ccacc8d`. It
requires at least 500 files and limits Git entries, source bytes, report bytes,
and projection traversal. The selected revision must be available in a local
uutils checkout.

Run it from inside the checkout with `XSH_MODULE_PATH=$PWD/dev xsh
dev/performance/tokei_corpus.xsh -- project-uutils-rust --source-root ROOT
--output PATH`, with a fresh output path under this checkout's `.work/tmp`.
Run `reconcile-uutils-rust` with `--source-root ROOT`, `--projection PATH`,
`--xsh-json XSH_REPORT`, and `--tokei-json TOKEI_REPORT` to compare selected
paths with the pinned Git objects. The helper does not execute or identify the
binaries, and its result does not qualify timing or memory measurements.

Each call gives its Git subprocesses a shared 60-second deadline. Projection
writes and report processing have byte and file limits but no end-to-end time
deadline. A staging-cleanup failure is attached to the original error.

## Run the Tokei Rust correctness scenario

Set `XSH_TOKEI_REFERENCE` to a Linux x86-64 Tokei executable that runs in the
pinned test image. Set `XSH_TOKEI_CORPUS_ROOT` to a local uutils checkout that
contains the pinned commit. Then select the scenario:

```sh
XSH_TOKEI_REFERENCE=/absolute/path/to/tokei \
XSH_TOKEI_CORPUS_ROOT=/absolute/path/to/uutils \
cargo dev gate --case showcase/tokei/uutils-rust-correctness
```

The scenario checks the full Tokei `--version` output, captures both executable
hashes and modes, and checks that the products remain stable during the run.
Tokei runs with `RAYON_NUM_THREADS=2` and `--no-ignore`. Both scanners run once
in the pinned network-disabled container. The scenario records exact file-set
reconciliation and no timing.
It also reports Rust code, comment, and blank-line counts for each scanner and
their differences. Different counts do not fail the file-set check.

The expected Tokei source commit is
`8cdd6fa3a54f8cd69442d2f00effb29aa3110353`, but the scenario cannot prove that
the executable came from that commit. It reports Tokei source provenance and
P0 qualification as unqualified.

The scenario command is `XSH_MODULE_PATH=$PWD/dev xsh
dev/performance/tokei_scenario.xsh -- --config FILE`, a thin entry with the
TERM and INT hooks over `tokei_case.xsh`. Inside the container,
the XSH product under test runs `tokei_driver.xsh`, so the image needs no
Python.

## Source census

Run `xsh dev/performance/cli/census.xsh -- --repo . --repo ../../../../laputa --json .work/tmp/census.json`
to inventory tracked XSH sources. Each repository uses its verification or
debug `xsht`, falling back to `xsht` on PATH. The ordered role rules are in
the table at the top of `census.xsh`.

The JSON contains `tool_version`, repository roots, HEADs and parsers, file
paths, roles and matching rules, parse statuses, SHA-256 digests, static imports
and their resolved census paths, textual dynamic loads, duplicate digest groups,
and summary counts. Unresolved static imports have a null resolved path.

## M1 profile fidelity

Run `xsh dev/performance/cli/m1.xsh -- --laputa-root ../laputa` to profile
Laputa's source fetch (`pm.xsh -- sources fetch --all`) over a warm source
cache with the verification `xsh` and `xsht`. Plain and profiled runs are
interleaved (`--repeats`, default 3). Before sampling, the adapter derives the
expected source and crate items from the catalog and cached lockfiles. Each
run must report every expected item cached, with no downloads or failures, and
its summary counts must match each phase. The command prints both medians, the top
sites by exclusive time and the opaque regions, and exits 1 when the profiled
workload stdout or progress lines in any repetition differ from its plain run, when the profile execution status differs from the process exit status, when no attribution sites are recorded, when a report is missing or malformed, when the profile
is incomplete or claims completeness after dropping data, or when no
parallel-worker region shows that the `par-map(jobs: 4)` stage ran in
parallel. JSON results retain the report for every repetition in order; the site summary printed on success describes the final repetition. A cold cache downloads missing sources first, so run it twice.

Core workload timings use ordinary processes and the shared status, output, timeout and working-directory oracle. Each sample runs in its prepared fixture directory. The filesystem snapshots are taken outside the timed window. The Stats shape comparison uses process CPU time regardless of the tools installed on the host.

## Abstraction costs

Run `xsh dev/performance/cli/abstraction.xsh -- --repeats 7` from the XSH
checkout. The runner uses `target/verification/xsh` and `xsht`; `--xsh` and
`--xsht` select other products. `--json PATH` writes the ranked rows. `--size`
selects the input size from 1 to 1,000,000, defaulting to the original 200,000.
The runner copies the original fixtures to scratch and substitutes the selected
size, preserving the imported helper beside them. Each ordinary and instrumented
run must exit successfully, produce no stderr, and match the independent exact
arithmetic output for that pair and size. The original-size outputs are frozen
in the tests. The runner alternates A/B order on successive repeats.

The table ranks the median of the paired B/A uninstrumented process CPU ratios,
and reports the paired wall ratios and their ranges. CPU includes the process
and any waited-for children. Each side also reports median and minimum–maximum
spread for ordinary CPU and wall time and instrumented preparation, execution,
and `run_inclusive` wall time. Runtime statistics include observer overhead
and serve only for attribution. They are not the speed measurement. A row is
explained only when a cause and its citation are supplied; otherwise it remains
unexplained. No cause is assumed from source shape alone.

The original eight pairs compare an inline expression with a pure helper, a local helper
with the same imported helper, a monomorphic identity with a generic identity,
a direct call with a typed callable, annotated bindings with inferred bindings,
a `for` loop with `map`/`where`/`reduce`, scalar arguments with a record built
for each call, and a builtin string method in a stage with a helper around that
method. `where` is XSH's filter stage. The stage fixture repeatedly trims the
same short string; it does not establish a cost for every builtin or workload.
The original input size was chosen for 0.2–1 second A variants on the
verification binary. See [Performance baseline](../../docs/TESTING.md#performance-baseline)
for this host's measured ranking and limitations.

The additional pairs cover a local binding and return, an integer branch,
Boolean and record results, nested and higher-order helpers, local and imported
generic functions with field and integer requirements, and sums on either side
of the scalar plan's size limit. Repeat `--case NAME` to select pairs.
`--window-lock PATH` serializes each pair with other campaign measurements.
Each JSON sample combines two executions of the same fixture. Plain `xsh`
supplies process CPU and wall time. A separate `xsht runtime-stats` invocation
supplies phase times, cumulative managed execution allocation counts and bytes,
and peak live managed bytes. With `--routes`, a third invocation runs
`xsht profile` once per formulation. It records total calls and observed
scalar-plan entries at each callable site. This option requires an `xsht`
that reports `scalar_plan_calls`.

Repeat `--context NAME` to run each selected pair inside a block under a live
operational context: `none` (an `if true` block, the control), `hook` (a
registered `USR1` hook that never fires), `deadline` (a `within 1h` block) or
`child` (an owned `sleep` child that has written a readiness file before the
block and is cancelled after it). Every context keeps the pair's exact output
oracle, and its setup and teardown stay inside the timed command.
`--instructions` adds a separate `perf stat -e instructions:u` run of plain
`xsh` to each sample. With both options the runner prints, for each pair and
side, the median user instructions in each context and the gap against `none`.

On 2026-11-24, a busy-host run ranked the execution ratios as follows. All
rows remain unexplained; the ratios alone do not identify a cause.

| Rank | Pair | B/A |
|---:|---|---:|
| 1 | inline expression / pure helper | 1.888 |
| 2 | scalar / record argument | 1.484 |
| 3 | stage builtin / helper | 1.454 |
| 4 | loop / pipeline | 1.407 |
| 5 | direct / typed callable | 1.137 |
| 6 | monomorphic / generic | 1.085 |
| 7 | local / imported helper | 1.035 |
| 8 | annotated / inferred bindings | 0.763 |

The stage helper took 0.8102 seconds of median instrumented execution versus
0.5571 seconds for the builtin on this fixture. This supports retaining the
[stream advice](../../docs/DESIGN.md#using-streams-well) for cheap per-item work, while leaving its generality and the
mechanism unproven. See the baseline for the sample ranges and host conditions.

## par-map overhead

These verification-profile experiments use synthetic workloads and five interleaved
pairs on a busy host. CPU and wall figures are busy host: paired ratios. Profile
counters are measured separately and instrumented worker timings overlap. Run
`xsh dev/performance/par_map.xsh -- --repeats 5` with `--xsh` and `--xsht`
if the verification binaries are elsewhere.

| Hypothesis | Experiment | Measured numbers | Verdict |
|---|---|---|---|
| Repeated worker setup | Five or 20 stages versus one, with equal item counts | Five stages: 20 versus 4 workers, CPU 1.26x (1.15–1.39). Twenty stages: 80 versus 4 workers, CPU 1.58x (1.54–1.62). Setup totals were 1.21 versus 0.88 ms at 20 stages. | Confirmed worker creation and paired cost for this fixture; XSH-192. |
| Captured-state copying | Capture 10,000 versus 100,000 integers | Setup medians 1.26 versus 35.95 ms, aggregate site allocations 0.67 versus 5.71 MB, 4 workers each. | Inconclusive: list construction affects allocation totals, parent slot cloning and per-worker allocation bytes are unobserved. |
| Input and result retention | Small versus large payloads | 32 results: 32,822 versus 65,590 estimated bytes for 1,024 versus 2,048 byte payloads. | Confirmed: retained result estimate scales with payload size. |
| Ordered-result buffering | `take(1)` versus full consumption | Both retain 65,590 estimated bytes for 32 results. | Confirmed: `take(1)` retains the full result buffer; eager semantics remain in SPEC 13.5 and D2. |
| Nested oversubscription | Nested 2×2 versus flat 4, and nested 4×4 versus flat 16 | Profile reports 6 versus 4 workers and 20 versus 16 workers created. Nested 4×4 CPU median 1.79x (1.50–1.90). | Inconclusive: creation counts do not measure simultaneous runnable workers. |

Retained bytes are structural estimates, not allocator traffic or RSS. The
runner exits successfully only after all comparisons produce verdicts.

## Prepared-cache closure rows

`closure_rows.xsh` measures a short command over a generated import closure
under each prepared-cache state. `closure_fixture.xsh` writes eight leaves,
sixteen intermediates importing two leaves each, sixteen commands importing two
intermediates each, a static entry that runs one command and prints one JSON
record, and a dynamic entry that loads 64 plugins with `module.load`. Each
plugin imports one command, so all of them share the static closure. The
dynamic entry prints one record per plugin and an aggregate. The oracle
evaluates the seeded arithmetic in Python; it never reads XSH output.

Each module has 24 helper functions, about 6 KB of source, so preparation is
about 98% of a cache-off run. Every sample must match the oracle exactly, with
status 0 and empty stderr.

Run, from the XSH checkout:

```sh
xsh dev/performance/closure_rows.xsh -- \
  --baseline PATH/xsh@REVISION [--candidate PATH/xsh@REVISION] \
  --profile verification --target x86_64-unknown-linux-musl \
  --repeats 6 --json closure.json
```

| Row | Policy at the launch | Setup outside timing | Required cache observation |
|---|---|---|---|
| `off` | `XSH_PREPARED_CACHE=off` | none | no cache directory; default location untouched |
| `miss` | new private absolute directory per sample | empty directory | a new prepared entry |
| `hit` | primed absolute directory per arm and variant | one priming run that stored an entry | every entry unchanged (name, inode, size, mtime) |
| `edited` | new absolute directory per sample | prime, then change one leaf's value and revision | a new entry, old entries kept; output follows the edit |
| `comment` | new absolute directory per sample | prime, then append a comment to the same leaf | a new entry; output unchanged |

Every launch sets `XDG_CACHE_HOME` to an empty private directory and drops
inherited `XSH_PREPARED_CACHE` and `XSH_MODULE_PATH`. A sample is rejected
when anything appears under that default location, or when the cache
directory before and after the run contradicts its row: a `hit` that stored,
a `miss` that found an entry, a run that stored nothing, a lost entry or a
leftover temporary file. Until the runtime reports its own cache result
(XSH-238), the directory is the only evidence. A miss whose store failed looks
like a hit on an unchanged directory; the `hit` row rules this out only by
requiring the primed entry. `effective_state` is where the runtime receipt
joins the directory observation; the receipt must agree with it.

With `--candidate`, each sample pair runs both executables back to back.
Their order alternates per row and round, and the run needs an even
`--repeats` so each executable goes first equally often. The JSON keeps every sample:
pair, order, arm, wall and CPU time, peak RSS, user instructions, the observed,
receipt and effective cache state, entry counts and cache bytes after the run,
the executable's SHA-256, revision, and host load averages. It also records
profile, target and `perf-gate-ready` before and after the run. Executables
are hashed before and after the window. CPU is the child's user and system
time. RSS is `ru_maxrss` of the single XSH process. User instructions come from a
kernel counter opened before the launch and enabled at `exec`. It counts the
child and its threads, matches `perf stat -e instructions:u`, and is `null`
when the kernel refuses it.

When the executable has no ELF build ID, a `miss` in a new directory also
hashes the whole executable once and stores the digest beside the entry; the
`edited` and `comment` rows reuse that digest from their priming run.

## Worker graph and pinned launch

`worker_dag.xsh` runs a generated 16-task graph: leaves `L0`–`L7`, pairs
`P0`–`P3` over two leaves each, quarters `Q0` and `Q1` over two pairs each,
final `F` over both quarters, and independent `I`. The XSH driver
`worker_dag/driver.xsh` schedules it with Laputa's `pm/execute.xsh` shape:
`process.wait_any` over at most `jobs` spawned workers, a task with a receipt
counted as current, and only a failed task's dependents blocked. Every executed
task is a fresh `xsh worker_dag/worker.xsh` that imports a generated closure of
34 modules (eight leaves, sixteen intermediates over two leaves, eight tops over
two intermediates, an entry and a version module; 1,675 lines, 34 KB). On the
verification build one worker costs about 247M instructions from source, 265M on
a miss that stores, and 136M on a hit.

```sh
xsh dev/performance/worker_dag.xsh -- --xsh PATH --perf --json .work/tmp/worker-dag.json
xsh dev/performance/worker_dag.xsh -- --xsh PATH --part controls
xsh dev/performance/pinned_launch.xsh -- --xsh PATH --repeats 5
```

Each row runs at jobs 1 and 4. Jobs 1 and 4 launch the same workers and must
produce the same bytes.

| Row | Cache at launch | Outputs before timing | Workers |
|---|---|---|---:|
| `source-preparation` | `off` | none | 16 |
| `empty-shared-cache` | private, empty | none | 16 |
| `prepared-hit` | primed by an untimed run | none | 16 |
| `application-hit` | primed | all current | 0 |
| `mixed-application` | primed | all except `L0`, `P0`, `Q0`, `F` | 4 |
| `edited-import` | primed with version A, then edited to B | none | 16 |

The runner passes the row's `XSH_PREPARED_CACHE` to the driver, and the driver
passes it to each worker in that worker's launch. Neither inherits it. Each launch
also gets a private `XDG_CACHE_HOME`, which must stay empty. The cache state of a
sample comes from the directory, compared before and after. An empty cache must
gain exactly the driver and worker images. A primed cache must keep every entry's
name, inode, size and mtime. An edit must keep all of these and add one image.
Partial entries fail the sample. The directory cannot tell a hit from a miss
that did not store. XSH-238's runtime receipt will fill the `runtime_receipt`
field of that evidence, and `cache_evidence` will require it to agree.

The Python oracle computes every output and receipt from the generator's
parameters. It also checks the exact set of launched and current tasks. No
worker may start before its inputs finish, both in the driver's
spawn and reap times and in the workers' own `time.boottime` intervals. At most
`jobs` workers may be live, judged from the driver's intervals, which contain
each process lifetime. At jobs 4, a 16-worker row must run at least two workers
at once, judged from the workers' intervals, which lie inside each process
lifetime. The mixed row is a chain, so it never overlaps. With `--perf`,
`perf stat` counts `instructions:u` over the whole process tree. Wall and CPU
time come from `wait4` on the measured tree. RSS is the largest single process
peak in that tree, perf included. It is not a sum.

The two controls are untimed. In the barrier control, a gate script holds the
first four workers before `exec`, so they miss the empty cache together.
`strace` must show at least two of them publishing the same image. An in-script
barrier then proves the four workers were live at once. A rerun must reuse the
single surviving entry unchanged. In the failed-leaf control, `L3` gets a
malformed input. `P1`, `Q0` and `F` must not run, `I` and the other tasks must
match the oracle, and the driver must exit 1 naming `L3`. No worker may outlive
the driver.

`pinned_launch.xsh` is the warm pinned-launcher sentinel. `pinned_launch/launch.sh`
follows usr's `bootstrap/xsh-run`: it checks a preseeded runtime's length with
`wc -c` and its SHA-256 with `sha256sum`, then `exec`s the runtime. The sentinel
times this beside direct execution of the same copy on `print "ok"`, with the
same primed prepared cache. It requires the cache to be unchanged and a wrong
digest to be refused. It records the untimed `execve` chain. Both commands come
from `/bin/sh`'s userland, so the cost depends on that userland.

Measured once on the verification build of `bcd270924` (2026-12-05, x86_64
musl, `instructions:u` over the process tree):

- Concurrent first runs each prepare and store the same entry. Nothing
  coordinates misses, so the first four workers at jobs 4 all start before any
  has published. With an empty cache, jobs 4 cost 2,803M instructions against
  2,409M at jobs 1 (+16%), and an edited import cost 2,786M against 2,392M. Three
  extra misses at 265M − 136M each predict +386M. The cost is paid once per key
  and is bounded by the job count. Results are correct and one valid entry
  remains. Rows with a primed cache or with the cache off differ by under 0.2%
  between jobs 1 and 4. A primed hit costs 2,260M against 4,099M with the cache
  off.
- On this host's BusyBox userland, the pinned launcher costs about 2,800 times
  direct execution. On the 55,019,400-byte verification `xsh`, the launcher
  took a median of 5,262M instructions and 1,352 ms, against 1.86M and 61 ms
  direct. A 29,027,768-byte `dist` `xsh` took 2,760M against 1.60M. BusyBox
  `wc -c < FILE` reads the whole file (1,474M instructions), and `sha256sum`
  takes 3,796M.

## Fingerprinting and confined hashing

`xsh dev/performance/cli/fingerprint.xsh -- --xsh PATH` measures the hashing
shapes of usr's ownership fingerprint and Laputa's confined per-file digests
(XSH-241). It generates its fixtures under `.work/tmp` and deletes them
afterwards: one 150 MiB file with a 16 MiB control, 2,400 files of 64 KiB,
a metadata tree with modes, nested and empty directories and internal,
dangling and outside links, and a standalone sparse file. `--shape` and
`--row` select cases, `--repeats` sets the rotating samples (default 3, after
one discarded warm-up round) and `--json PATH` writes them.

`fingerprint_oracle.xsh` is the independent streaming oracle. It uses `find`, `stat` and `readlink` to describe entries, streams headers and file bodies through `sha256sum`, and implements the canonical
encoding `D <label> <mode>\n`, `F <label> <mode> <size>\n<bytes>` and
`L <label> <mode> <target>\n`: pre-order, children sorted by raw name bytes,
`lstat`, mode `& 0o7777` in bare octal, and header only for a sparse claim.
Every run must exit 0, write no stderr and print the oracle's exact digest or
manifest. Before timing, the runner changes one mode, one file's content and
one link target in the metadata tree; each consumer row must follow the
oracle through all three.

Rows: `oracle-tree` and `oracle-manifest` run the oracle itself; `path-hash`
is `hash.sha256(path)` over the same files with no traversal; `spool` is
usr's spool-then-hash; `confined-read` is Laputa's `FsRoot.read_bytes` then
hash; `stream` and `confined-stream` do the same work through
`hash.digest_stream` and `FsRoot.read_chunks`. Instructions are user-mode
(`perf stat`); CPU and peak RSS come from `/usr/bin/time` around the XSH
process, so copy work done in the kernel shows in CPU but not in instructions.
Scratch written is the spool plus every header written to the header file;
scratch allocated is the blocks the scratch files hold afterwards.

The runner prints which XSH-241 conditions hold: a consumer row at 1.5 times
the `path-hash` instructions, peak RSS growing by more than 64 MiB from the
16 MiB to the 150 MiB file, or a spool as large as the logical input. On
many small files the instruction ratio is mostly per-entry traversal (stat,
children, readlink and output) that `path-hash` does not perform; it is not
a hashing cost.

Measured on 2026-12-05 on the busy shared host (load 50 to 110), verification
profile, `XSH_PREPARED_CACHE=off`, medians of three; base `bcd270924`:

| Shape | Row | Instructions | CPU s | Peak RSS KiB | Scratch written |
|---|---|---:|---:|---:|---:|
| single-16 | path-hash | 50,060,460 | 0.02 | 27,076 | 0 |
| single-16 | spool | 57,671,111 | 0.03 | 28,896 | 16,777,282 |
| single-16 | stream | 58,143,133 | 0.03 | 29,456 | 0 |
| single-16 | confined-read | 53,909,291 | 0.03 | 61,448 | 0 |
| single-16 | confined-stream | 54,263,326 | 0.02 | 29,188 | 0 |
| single-150 | path-hash | 410,370,383 | 0.18 | 27,008 | 0 |
| single-150 | spool | 417,980,970 | 0.30 | 29,272 | 157,286,468 |
| single-150 | stream | 425,363,428 | 0.20 | 29,072 | 0 |
| single-150 | confined-read | 414,056,891 | 0.38 | 336,004 | 0 |
| single-150 | confined-stream | 416,037,454 | 0.19 | 29,188 | 0 |
| many-2400 | path-hash | 466,256,326 | 0.24 | 31,172 | 0 |
| many-2400 | spool | 988,052,345 | 0.77 | 29,724 | 157,402,192 |
| many-2400 | stream | 907,536,685 | 0.48 | 29,968 | 0 |
| many-2400 | confined-read | 770,993,544 | 0.39 | 29,768 | 0 |
| many-2400 | confined-stream | 797,121,522 | 0.41 | 31,868 | 0 |

The Python oracle took 7.79 billion instructions for each 150 MiB shape; its
SHA-256 does not use the CPU's SHA extensions, so it is a correctness
reference, not a speed floor. Before the bounded interface, the spool wrote
scratch equal to the logical input and `confined-read` grew from 61 MiB to
336 MiB of peak RSS with file size. Through `hash.digest_stream` both stay
at about 29 MiB, write no scratch, and the spool's kernel copy disappears
from CPU (0.77 to 0.48 s on many files, 0.30 to 0.20 s on one large file).
