# Testing

Use `cargo dev gate PATH...` for the narrowest check owned by changed paths.
Run `cargo dev gate --full` for the full local integration gate and
`cargo dev test linux` for Linux verification in `Dockerfile.test`. Gate
selection lives in `dev/gates.xsh`; profile and platform rules live in
`dev/test_workflows.xsh` and `dev/targets.xsh`.

Cargo resolves crates.io packages, including h12tiny, through the mycrates archive
and the owned async runtime through the native mycrates registry, as configured
in `.cargo/config.toml` and the workspace patches.
The archive contains pinned versions, so publish newly locked dependencies to
the archive before relying on an updated `Cargo.lock`.

## Performance baseline

Core text comparisons depend on the native tool implementation as well as the
input size. Keep the native and Python comparator results beside XSH results
when comparing these workloads; no single comparator represents every host.

The portfolio measures fresh-source preparation. Every harness under
`dev/performance/` runs XSH with `XSH_PREPARED_CACHE=off`, from
`dev/performance/fresh_source.xsh`, just as Python comparators run with
`PYTHONDONTWRITEBYTECODE=1`. Measure prepared-program cache hits, misses, and
edited dependencies as separate rows, never mixed into fresh-source medians.

The profile portfolio compares ordinary and instrumented execution per case.
Profile overhead varies with the workload, and contention can make individual
pairs inconclusive. Use the same locale and product configuration for runs being
compared. A complete
report can have no user-call attribution when
execution stays at top level, as with PM help and the spawn workload. Treat
absent attribution separately from an incomplete or invalid profile report.
Count a profile case only after its report and observable effects pass validation.
Profile calibration is included in the instrumented execution cost.

### Native shipping comparison, 2026-12-04

The six-product window compared the fixed XSH release, source-only
configuration, previous integrated build, prepared build, unrepaired joined
call entry build, and final candidate across 17 workloads. All 92 ordered catalog names matched.
World and stack-world both produced the frozen Laputa plan byte for byte.
World used one PM entry for all builds. Stack-world used each build's paired
PM entry with the same frozen package repository.

The final candidate `f6f7eb167` ran catalog in 348.906 ms, world in
841.244 ms, and stack-world in 688.163 ms. Their median paired speedups
from the fixed release were 1.169×, 1.203×, and 1.461×.

The archived reports retain the pre-rewrite XSH commit IDs. Their fixed
baseline `b3f867c5d` and candidate `a005e65f5` correspond to `bc6a40dacc`
and `f6f7eb167b` in the current history. Their source trees are unchanged.
The archived replay checks the original IDs and cannot use the rewritten
history directly. On the host that performed the rewrite, the sibling bare
repository `../xsh-before-author-rewrite.git` retains the original objects.
To replay there, create the historical harness checkout below and use it as
`xsh_root` in the archived `REPLAY.md`. A fresh clone needs access to that
backup to run the unchanged replay; rendering the archived report does not.

```sh
printf '\n.work/\n' >> ../xsh-before-author-rewrite.git/info/exclude
git --git-dir=../xsh-before-author-rewrite.git worktree add --detach \
  "$PWD/.work/wt/shipping-replay-history" 9cbb5c862e3201434d41f804906d3182944f833c
```

The report gives wall and CPU medians and ranges from 101 timed repetitions
for startup and help and seven for the other workloads. It includes the first
observation separately and gives the median peak RSS across three separate
processes per workload and product. One separate instrumented execution
records managed allocation counts and bytes per workload and product.
Host-wide readiness passed at both ends, with execution pinned to CPU 12 and
its SMT sibling CPU 28 held out of cooperative leases.

Restore the raw samples, product and fixture fingerprints, command, gate
receipts, and rendered report from the evidence commit. The last two commands
regenerate the report for comparison. The restored `REPLAY.md` describes
a cold reconstruction of the worktrees, binaries, and fixtures.

```sh
rev=$(git log -1 --format=%H --fixed-strings \
    --grep='docs(perf): record the six-product native shipping window' -- docs/TESTING.md)
test -n "$rev" || exit 1
evidence=$(mktemp -d)
git show -s --format=%B "$rev" \
    | awk '/^XSH-SHIPPING-SIX-PRODUCT-BEGIN$/{copy=1;next}
           /^XSH-SHIPPING-SIX-PRODUCT-END$/{copy=0}
           copy' \
    | base64 -d > "$evidence/six-product-shipping.tar.gz"
(
    cd "$evidence" || exit 1
    printf '%s  %s\n' 6b5c8f97b22e271f8faa1173da6640e812629f074068e140665900ca1c21bb55 six-product-shipping.tar.gz | sha256sum -c - \
        && tar -xzf six-product-shipping.tar.gz \
        && python3 -B render.py --archived-inputs rendered/verified-inputs.json \
            --window window --coordinator coordinator --out regenerated \
        && diff -r rendered regenerated
)
```


### Post-stabilization shipping baseline, 2026-12-04

The measured candidate is the Linux x86_64 distribution built from `ae9c0c31f4c6bb02a31f8cc1cf58c8aaac578176` in the pinned test image `sha256:d35fa30cfb2e842b7ec4de078166f789fc99ac69924ddd7ef7c94b99106fa3a5`. Product SHA-256 values are `bf3cca4b4e92b5df5a3dd7198859d304f6bb73c2ca8469bccaecee5179ba26d9` for `xsh` (27.7 MiB), `8c33953507a6837fc91bfd2cbd60ba1b3926d02e3200be448bcf0f3e79cf65eb` for `xshi` (46.6 KiB), and `d2da89840ab6c85d24c578a833bdb36765e62333b44e263b6a27fe40f92251cc` for `xsht` (39.9 MiB). The `xshi` help text is the expected disabled distribution stub.

The frozen Laputa repository stayed at `caabb6706ebb6b4e6646dcb9de126de28f4865ca`. Startup/help used 101 timed repetitions after one warmup; catalog and world used seven after one warmup, with rotating order and exact stdout/status/working-directory oracles. The world run regenerated the 91,410-byte plan with SHA-256 `18d64ffef25edbc8019bb5e2dff013d788fe33422aa39e43470d98964aeb732b`. Execution was pinned to CPU 12 with sibling CPU 28 excluded from cooperative leases; host readiness passed before and after (`perf-gate-ready` then `perf-gate-ready -1`). Medians below are milliseconds, with ranges in parentheses.

| workload | fixed `bc6a40dacc` | previous `f6f7eb167` | stabilized `ae9c0c31f` |
|---|---:|---:|---:|
| startup | 0.806 (0.743–1.003) | 0.758 (0.708–0.964) | 0.771 (0.715–0.981) |
| PM help | 128.499 (126.092–145.539) | 2.834 (2.381–3.583) | 2.851 (2.493–3.555) |
| catalog | 411.556 (405.408–417.923) | 353.436 (348.558–356.440) | 356.334 (349.914–359.854) |
| world plan | 1141.924 (1107.519–1375.833) | 946.621 (899.931–3049.506) | 959.481 (917.987–4514.209) |

The stabilized product is within measurement spread of its immediate predecessor: median paired ratios of predecessor over candidate were 0.984× for startup, 0.979× for help, 0.993× for catalog, and 0.989× for world. Against the fixed campaign reference, corresponding candidate ratios were 1.047×, 47.669×, 1.154×, and 1.206×. The fixed reference predates selected-command preparation, which accounts for the large help ratio; these are baseline measurements, not a new optimization claim.

Candidate median peak RSS was 15.9 MiB for startup, 20.4 MiB for help, 99.9 MiB for catalog, and 121.3 MiB for world. One instrumented candidate execution attributed preparation/execution wall time as 0.7/0.1 ms for startup, 2.4/0.1 ms for help, 32.0/329.3 ms for catalog, and 141.6/792.1 ms for world. Execution allocation traffic was 6.4 KiB, 9.5 KiB, 484.8 MiB, and 708.1 MiB respectively.

Raw per-repetition samples, product/input identities, readiness receipts, runtime-stat reports, the measurement harness, and warm-rebuild evidence are in the commit-message archive of `docs(perf): retain the post-stabilization evidence`. Restore them with the same `git show` extraction pattern documented above; the archive SHA-256 is `3cd7764a1e2bed81ffc955ed33dd516a0c056840504bd8d5a6777380a1a1d58c`.

## Frozen baseline 2026-12-03 (integrated closeout)

XSH revision `74bedc79e95720d59a89af7f93aed35d95ab07ca`
(`settle/integrated-closeout`: `settle/schema` + `settle/observe` plus the
retained-schema callback fix; tree clean) on AMD Ryzen 9 9950X, 32 cores,
x86_64 Linux. `perf-gate-ready` passed before and after every timed window;
no window was discarded. Core and startup rows use the `dist` profile (fat
LTO, static musl) built in the pinned test image; harness rows use the
`release` musl products the bench harness builds in the same image. Every
run matched its exact oracle.

This is the closeout measurement record, not a measurement of the final
repaired master: closeout repair commits followed `74bedc79e`. Reuse its
commands, inputs and oracles, but establish current-master numbers before
comparing performance candidates.

| Family | Workload ID | Runner command | Median [range] | Oracle |
|---|---|---|---|---|
| text and filesystem processing | core-wc-small | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-wc-SMALL` ×7 | 0.0200 [0.0173, 0.0207] s | pass, every run |
| text and filesystem processing | core-wc-medium | same, medium | 0.0204 [0.0183, 0.0211] s | pass, every run |
| text and filesystem processing | core-wc-large | same, large | 0.0232 [0.0194, 0.0247] s | pass, every run |
| text and filesystem processing | core-sort-small | same, small | 0.0677 [0.0637, 0.0707] s | pass, every run |
| text and filesystem processing | core-sort-medium | same, medium | 0.0959 [0.0929, 0.0994] s | pass, every run |
| text and filesystem processing | core-sort-large | same, large | 0.3082 [0.3058, 0.3231] s | pass, every run |
| text and filesystem processing | core-awk-small | same, small | 0.2912 [0.2718, 0.2991] s | pass, every run |
| text and filesystem processing | core-awk-medium | same, medium | 1.0700 [1.0033, 1.1501] s | pass, every run |
| text and filesystem processing | core-awk-large | same, large | 7.0922 [6.9072, 7.3805] s | pass, every run |
| text and filesystem processing | core-traversal-small | same, small | 0.0038 [0.0034, 0.0045] s | pass, every run |
| text and filesystem processing | core-traversal-medium | same, medium | 0.0056 [0.0051, 0.0059] s | pass, every run |
| text and filesystem processing | core-traversal-large | same, large | 0.0227 [0.0222, 0.0236] s | pass, every run |
| structured data | core-json-small | same, small | 0.0048 [0.0042, 0.0049] s | pass, every run |
| structured data | core-json-medium | same, medium | 0.0105 [0.0101, 0.0113] s | pass, every run |
| structured data | core-json-large | same, large | 0.0632 [0.0610, 0.0648] s | pass, every run |
| preparation and checking | tooling-check | `cargo dev bench --workload tooling-check` (21 samples) | 0.0285 [0.0276, 0.0333] s per corpus | pass, within budget |
| text and filesystem processing | consolidation-directory | `cargo dev bench --workload consolidation-directory` (90 samples) | 11.807 ms (MAD 0.223) | pass, 7 parity checks |
| structured data | consolidation-json | `cargo dev bench --workload consolidation-json` (90 samples) | 9.401 ms (MAD 0.147) | pass, 7 parity checks |
| startup | trivial script, per process | 15 batches of 50 | 0.8 ms | pass |
| preparation and checking | `xsht check core` | 5 runs, CPU time | 122.1 [116.1, 126.7] s | pass |

The following rows have no measurement on this revision:

- Comparative full, which needs the 7-interpreter image.
- Laputa registry rows, which need the Laputa seed rebuilt from this revision.
- Abstraction pairs, which were not re-run on this revision.
- Memory views, which need profiler runs against this revision.
- Self-profiling overhead, which has no accepted measurement on this revision.

The B1 matrix below records XSH revision
`706a9c4bf968e72bb26835a668619c261f8d85e7` on 2026-11-24, except where the
Revision column names `2ad1567d` (`2ad1567db74726c5df18d05e6eb6089c2c088163`,
an earlier busy-host run). A dash means no timing or host observation was
collected. Ranges are minimum–maximum wall times. The measured products are the
`dist` profile (fat LTO, static musl) built in the pinned test image
`sha256:fed05abfa97c947798fd88621278a2ecd9c7334a840ac638a2c7719b461bb0c6`.
`perf-gate-ready` passed before every timed window. One other QEMU guest used
about one core throughout; "quiet host" means readiness passed before and after
the window.

The core rows ran seven interleaved rounds over all fifteen cases after one
warmup each, and every run matched its exact oracle. Their `cycles:u` ranges
stay within 4% of the median. The `core-wc-small` wall range includes one 0.168
s outlier. The comparative rows report the pooled XSH median and median
absolute deviation over 90 samples on one CPU in the pinned overlay, with all
seven parity checks passing. The other interpreters' medians are in each run's
`result.json`. `tooling-check` runs six files, including three core tests,
although the matrix describes three. Its 21 measured rounds follow five
warmups. The frontend diagnostic selects two of the matrix's 52 generated
workloads and has no timing distribution. The Laputa registry rows (B1b) ran on
2026-11-24 at Laputa revision `f9b1245f52ba043219b8a06d331edc0561152d18` during
the openorange cutover, so every timing is a busy-host observation. The
scenario workloads run the Laputa seed's `xsh`, built from XSH
`c8b46f548651e2456dda50fc13901427598ab3e9`, inside the pinned package-tools
image; `make-graph` runs the verification `xsht` at `bd8448290`. Scenario
ranges cover five measured rounds, every round passed its oracle, and every
scenario median is within its 2026-11-20 anchor tolerance. The native Kbuild
and pyramid tests used Laputa revision
`300a59cd635f0570972d353f401380f7fc9ab08e` and exercise correctness, not a
performance distribution.

`tooling-check`'s 2026-11-20 anchor is 0.0407 s on this host, so the bench
reports a regression. The cause is not the checker's work: five interleaved
`perf stat` rounds of verification-profile `xsht check` over the six files,
each binary on its own revision's tree, counted 208.5M instructions at the
anchor `ccd5f05c` and 209.1M at `706a9c4b`. Their `cycles:u` ranges overlap
(150.6M–156.3M and 148.2M–155.7M). The anchor stays unchanged until the wall
gap has an explanation.

| Family | Workload ID | Runner command | Revision | Median [range] | Oracle | Host | Status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| preparation and checking | frontend-inference | `XSH_MODULE_PATH=$PWD/dev xsh dev/performance/frontend_scenario.xsh -- --xsh XSH --xsht XSHT --scratch SCRATCH` | 2ad1567d | — | pass, two selected workloads | busy host | inconclusive: 52-case timing not available |
| preparation and checking | tooling-check | `cargo dev bench --workload tooling-check` | 706a9c4b | 0.0699 [0.0588, 0.0814] s per six-file corpus | pass | quiet before; busy after (2.85 cores) | baseline; the anchor flags a wall-time regression that source does not explain (below) |
| text and filesystem processing | core-wc-{small,medium,large} | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-wc-SIZE` | 706a9c4b | small 0.0533 [0.0518, 0.1680] s; medium 0.2302 [0.2216, 0.2344] s; large 2.9821 [2.9266, 3.0915] s | pass, every run | quiet host | baseline |
| text and filesystem processing | core-sort-{small,medium,large} | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-sort-SIZE` | 706a9c4b | small 0.2715 [0.2664, 0.2864] s; medium 1.1492 [1.1266, 1.2342] s; large 8.5448 [8.5055, 8.7754] s | pass, every run | quiet host | baseline |
| text and filesystem processing | core-awk-{small,medium,large} | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-awk-SIZE` | 706a9c4b | small 0.4791 [0.4686, 0.5229] s; medium 1.1628 [1.1513, 1.2195] s; large 6.8082 [6.6792, 6.9884] s | pass, every run | quiet host | baseline |
| text and filesystem processing | core-traversal-{small,medium,large} | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-traversal-SIZE` | 706a9c4b | small 0.0161 [0.0152, 0.0210] s; medium 0.0186 [0.0163, 0.0196] s; large 0.0338 [0.0321, 0.0361] s | pass, every run | quiet host | baseline |
| text and filesystem processing | consolidation-directory | `cargo dev bench --workload consolidation-directory` | 706a9c4b | 9.305 ms (MAD 0.329) | pass, 7 parity checks | quiet host | baseline |
| structured data | core-json-{small,medium,large} | `xsh dev/performance/cli/core_bench.xsh -- --xsh XSH --case core-json-SIZE` | 706a9c4b | small 0.0164 [0.0146, 0.0184] s; medium 0.0226 [0.0208, 0.0252] s; large 0.0729 [0.0693, 0.0761] s | pass, every run | quiet host | baseline |
| structured data | consolidation-json | `cargo dev bench --workload consolidation-json` | 706a9c4b | 7.522 ms (MAD 0.173) | pass, 7 parity checks | quiet host | baseline |
| build orchestration | warm-rebuild | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=warm-rebuild` | seed c8b46f54 | 1.51 [0.65, 2.43] s | pass, 5 rounds | busy host (21–32 cores) | inconclusive: host busy |
| build orchestration | make-graph (registry) | Laputa `make bench XSH_ROOT=XSH TIER=change WORKLOADS=make-graph` | bd844829 | 2.02 s, one run | pass | busy host | inconclusive: host busy, one sample |
| parallel work | kbuild-parallel-archive-analysis | `cargo dev gate --case laputa/kbuild/graph-cache --laputa-root LAPUTA` | 2ad1567d | — | pass | busy host | inconclusive: correctness runner does not measure timing |
| parallel work | make-graph (native) | `xsht test --jobs 1 --exact-id packages/linux/tests/pyramid.xsh::test_pyramid_kernel_graph_small --exact-id packages/linux/tests/pyramid.xsh::test_pyramid_kernel_graph_medium` | 2ad1567d | — | pass | busy host | inconclusive: no repeated timing samples |
| long-running services | xinit-service-start | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=xinit-service-start` | seed c8b46f54 | 0.288 [0.218, 0.655] s | pass, 5 rounds | quiet before; busy after (32 cores) | inconclusive: host busy |
| deployment boundaries | world-plan | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=world-plan` | seed c8b46f54 | 4.22 [4.16, 4.71] s | pass, 5 rounds | quiet before; busy after (13 cores) | inconclusive: host busy |
| deployment boundaries | mirror-publish | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=mirror-publish` | seed c8b46f54 | 0.616 [0.575, 0.660] s | pass, 5 rounds | quiet host | inconclusive: spread exceeds the anchor tolerance |
| deployment boundaries | root-compose | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=root-compose` | seed c8b46f54 | 1.97 [1.79, 2.26] s | pass, 5 rounds | busy before (7–8.5 cores); quiet after | inconclusive: host busy |
| deployment boundaries | profile-ready | Laputa `make bench XSH_ROOT=XSH TIER=scenario WORKLOADS=profile-ready` | seed c8b46f54 | 26.39 [23.69, 33.41] s | pass, 5 rounds | quiet before; busy after (2.8 cores) | inconclusive: host busy |

`SIZE` is `small`, `medium`, or `large`. `XSH`, `XSHT`, `SCRATCH`, and
`LAPUTA` are absolute paths to the relevant products or directories. The
native pyramid command ran inside the pinned test image with Laputa mounted
read-only and a writable scratch directory.

On 2026-11-24, the [abstraction suite](../dev/performance/README.md#abstraction-costs)
ran seven interleaved pairs on an AMD Ryzen 9 9950X x86_64 host with 32 logical
CPUs, using this checkout's host verification binaries at base `e6228e79f`.
This is a **busy-host indication**: a separate QEMU process was active.
The table ranks B/A ratios of median instrumented execution wall time. Ranges
are minimum and maximum over seven samples in seconds. Runtime statistics add
observer overhead. The preparation ratios are especially sensitive to noise.
No row has a cited cause, so every row remains unexplained.

| Rank | Pair A → B | A execution median [range] s | B execution median [range] s | Execution B/A | Preparation B/A |
|---:|---|---:|---:|---:|---:|
| 1 | inline → helper | 0.2776 [0.2722, 0.2832] | 0.5241 [0.5138, 0.5595] | 1.888 | 1.162 |
| 2 | scalar → record | 0.5584 [0.5491, 0.5925] | 0.8287 [0.8221, 0.8723] | 1.484 | 1.149 |
| 3 | stage builtin → helper | 0.5571 [0.5312, 0.5838] | 0.8102 [0.7990, 0.8537] | 1.454 | 1.223 |
| 4 | loop → pipeline | 0.3723 [0.3659, 0.3788] | 0.5240 [0.5141, 0.5508] | 1.407 | 1.045 |
| 5 | direct → typed callable | 0.5288 [0.5203, 0.5585] | 0.6013 [0.5872, 0.6128] | 1.137 | 1.095 |
| 6 | monomorphic → generic | 0.4122 [0.4056, 0.4296] | 0.4473 [0.4396, 0.4740] | 1.085 | 1.000 |
| 7 | local → imported | 0.5225 [0.5137, 0.5417] | 0.5409 [0.5208, 0.5838] | 1.035 | 0.971 |
| 8 | annotated → inferred | 0.3427 [0.3347, 0.3585] | 0.2616 [0.2571, 0.2679] | 0.763 | 1.063 |

In the stage pair, uninstrumented process wall medians were 0.5392 s for the
builtin and 0.8017 s for the helper. The result supports keeping the
[stream advice](DESIGN.md#using-streams-well) for this cheap string operation; it does not establish the cause or
cover other stages and operations.

On 2026-11-16 the owner approved the recommendation to count the passing
canonical replay as the correctness gate and replace the timed consolidation
stages with ordinary readiness-checked interleaved measurements. XSH-19 then
retired the pinned consolidation tools. No everyday gate reads campaign
receipts, baselines or source pins: the [structural ratchets](#structural-ratchets)
and the [util-linux runtime products](../dev/util-linux/README.md#parity) use
current inputs, and the campaign records are in Git history.

The canonical replay at `e68b9d7e8e0a044632535daf3922ee2ff7a549a2` passed
with 15,503 passed, 0 failed and 174 skipped. The diff from that commit to the
measured base `be22386e71a77d309b36d579b9f2a491a3b64220` changes tests and
documentation only, with no `src/` or `core/` changes.

On the 32-core x86_64 host, the pinned Linux image built the base source with
`release` O2, thin LTO and static musl. Each timing window passed
`perf-gate-ready` before and `perf-gate-ready -1` afterward. `/usr/bin/time`
measured user plus system CPU. The script interleaved startup batches and core
checks. Ranges are the smallest and largest samples.

| Workload | Samples | Median CPU | Range |
|---|---:|---:|---:|
| Trivial script `print 1`, per process | 15 batches of 50 | 1.0 ms | 0.8–1.0 ms |
| `xsht check core` | 5 | 396.45 s | 361.77–427.43 s |

The startup batch includes the shell loop. CPU values are rounded to 0.01 s per
batch by `/usr/bin/time`. Startup runs a one-line `print 1` script file.

The comparative suite passed all 35 parity cases and collected 3,780 samples
in the pinned overlay. It reports wall time, including child processes, on one
allowed CPU with warm filesystem caches. Each cell is pooled median (median
absolute deviation), in milliseconds. Startup has 180 samples per interpreter;
other workloads have 90. This is a workload record, not a language ranking.

| Interpreter | Startup | Spawn | Pipeline | Directory | JSON |
|---|---:|---:|---:|---:|---:|
| `xsh` | 1.215 (0.026) | 17.314 (0.162) | 329.968 (3.407) | 10.708 (0.148) | 8.847 (0.044) |
| `bash` | 0.582 (0.015) | 20.195 (0.253) | 18.894 (0.381) | 18.295 (0.612) | 14.902 (0.226) |
| `dash` | 0.250 (0.005) | 12.368 (0.177) | 18.405 (0.127) | 13.079 (0.277) | 14.361 (0.086) |
| `python` | 6.122 (0.037) | 29.829 (0.170) | 53.534 (0.519) | 21.405 (0.127) | 14.488 (0.263) |
| `ysh` | 0.677 (0.010) | 19.314 (0.200) | 1017.329 (4.557) | 12.038 (0.381) | 12.299 (0.109) |
| `elvish` | 1.312 (0.028) | 15.155 (0.156) | 1676.025 (5.252) | 45.317 (0.476) | 54.631 (0.482) |
| `nushell` | 4.891 (0.061) | 40.528 (0.231) | 622.554 (4.135) | 55.324 (0.211) | 16.472 (0.087) |

See [comparative workloads](../bench/consolidation/README.md) for fixtures,
image preparation and the runner. The outer readiness checks
bracketed the entire parity and timing run.

To repeat the CPU measurements, build release binaries with the same feature
set and target, then run the following from the repository root. Save each
accepted line; discard a window when either readiness command fails. The loop
alternates startup batches with five core checks.

```sh
export XSH_RELEASE="$PWD/.work/tmp/performance-target/x86_64-unknown-linux-musl/release"
printf 'print 1\n' > .work/tmp/trivial.xsh
for n in $(seq 0 14); do
  perf-gate-ready || continue
  /usr/bin/time -f 'startup %U %S' sh -c 'i=0; while [ "$i" -lt 50 ]; do "$1" "$2" >/dev/null || exit; i=$((i+1)); done' sh "$XSH_RELEASE/xsh" "$PWD/.work/tmp/trivial.xsh"
  status=$?; perf-gate-ready -1; ready=$?
  if [ "$status" -ne 0 ] || [ "$ready" -ne 0 ]; then echo 'discard startup sample'; fi
  if [ $((n % 3)) -eq 0 ]; then
    perf-gate-ready || continue
    /usr/bin/time -f 'check %U %S' "$XSH_RELEASE/xsht" check core
    status=$?; perf-gate-ready -1; ready=$?
    if [ "$status" -ne 0 ] || [ "$ready" -ne 0 ]; then echo 'discard check sample'; fi
  fi
done
```

For later comparisons, interleave the baseline and candidate, use the same
profile, target and workloads, and compare medians. A later change fails only
when its regression exceeds the recorded spread. Repeat rejected windows until
there are at least 15 startup batches and five core checks. Binary sizes are in
[Release engineering](RELENG.md#size-record).

Util-linux `resources --check` passed on `ad9bb05a4` against a release
baseline prepared from the base commit. Existing commands stayed within
1.4 MiB of the baseline product's peak RSS. New cohort commands peaked at
33–100 MiB against 11–16 MiB for the C reference under the same fixtures;
these are reported, not limited. The resource check was removed after it
passed; see [util-linux acceptance](../dev/util-linux/README.md#acceptance).

## Historical P0 loop measurements

On `3d5817974`, the scoped-verification P0 measured verification products in
its pinned Linux image on a 32-core x86_64 host. These products used O3; current
verification products use O2. Establish an O2 baseline before comparing current
work. The short-loop batches include shell spawn cost. Peak RSS is the largest
process RSS, not a cgroup peak. Gate times include container startup and product
freshness checks; their CPU and memory were not measured.

| Loop | Samples | Wall median (p90) | CPU median | Peak RSS |
|---|---|---|---|---|
| `xsh --startup` | 20 batches of 50 | 0.8 ms (0.8) | 0.8 ms | 15 MB |
| `xsht test --exact` one native test | 20 batches of 10 | 28 ms (29) | 127 ms | 75 MB |
| `xsht check` one file | 20 batches of 20 | 10 ms (10) | 9.5 ms | 43 MB |
| `xsht check core`, 928 files | 5 | 11.2 s (11.5) | 271 s | 2.8 GB |
| `cargo dev gate --case check-docs`, warm | 3, interleaved | 56.6 s (59.8) | unavailable | unavailable |
| `cargo dev gate --case test-sema`, warm | 3, interleaved | 99.7 s (108.4) | unavailable | unavailable |

Each batch held the shared gate lock and passed `perf-gate-ready` before and
`perf-gate-ready -1` afterward. `xsht check core` used about 24 cores. See
[Release engineering](RELENG.md#historical-p0-product-sizes) for product sizes.

## Native tests first

Use native XSH tests for language and command behavior. Use Rust tests for host
boundaries the native harness cannot express, such as PTYs, privileges, and
small-stack behavior. A Rust test that needs XSH behavior should invoke a
disk-backed native test unless the Rust API must inspect or construct source.

| Suite | Location |
|---|---|
| Native XSH | `test_roots` in `xsht-config.ini`: `tests`, `core/tests`, `dev/tests`, `formal/tests/scripts`, `showcase/tests`, and `bench/codemode/harness_xsh/tests` |
| Root Rust tests | `tests/`, including the `integration` aggregate and separate host-boundary targets |
| Tooling and syntax | `crates/xsht/tests/` |
| Interactive | `crates/xshi/src/interactive/` and `crates/xshi/tests/` |
| Fixtures | `tests/fixtures/` |

## Writing native tests

A native test file is an XSH file under a test root. Its tests are
`test NAME [effects] { |ctx| ... }` declarations next to the `use`, `const`,
`let` and declaration lines a module may hold. Each test body returns
`Result[Unit]`: it fails when it propagates an `Err`, including a failed
`assert`, and `ctx` carries its name, file and temporary root.

`docs/snippets/api/native-tests.xsh` is a small test file, and
`xsht api --details full language:core.native-tests` shows it.

The rules live in code, and `xsht api` prints them:

- `xsht api language:core.native-tests`: what a test file may contain and how
  a test declaration checks.
- `xsht api --details full module:test`: how each test runs (fresh evaluator, captured
  output, temporary root, pass, fail and skip), and the `test` module:
  assertions, temporary paths, mocks for `dns` and `net`, `test.timeout`,
  `test.expect` and the `test.run_*` runners.
- `xsht api api:test.linux_fake` and `xsht api api:test.unix_fake`: the
  `linux` and `unix` fakes, with the storage and netlink fixture formats and
  the replay files.
- `xsht api record:TestContext`: the fields of `ctx`.

A child that needs the `test` module, `TestContext`, test fakes, or fixture
environment overrides must run the `xsh` named by `XSH_TEST_XSH_BIN` when the
dist lane sets it, because the shipped `ctx.xsh_bin` has no native-test seams;
every other child runs `ctx.xsh_bin`, which is also the fallback when the
variable is unset.

`crates/xsh-registry/tests/standard_module_contracts.rs` fails when one of
those contracts loses a rule, and the declaration syntax is the
`test_declaration` production of
`formal/Xsh/Syntax/Grammar/Productions.lean`, which only
`top_level_declaration` reaches.

## Finding tests

`xsht test --list FILTER` lists tests matching a path prefix or test-name
substring. Use `--exact PATH::TEST_NAME` to select one native test. Listing or
running an unmatched exact selector exits 2, and so does running a FILTER that
selects nothing. Repeat `--exact-id ID` to freeze a
set across modules and add `--events-jsonl PATH` for the schema-1 result stream;
`xsht help test` specifies both.

Use `xsht grep` or text search to find native coverage for a symbol. Rust test
names are Cargo filter strings. For example:

```sh
cargo test --profile verification --target "$TARGET" --test integration \
  runtime::modules::native_xsh_core_dns_clients -- --exact --nocapture
```

On Linux, `dev/cargo_test_runner.sh` uses libtest `--list` to check a focused
test filter. It exits 125 if no test matches or the runner cannot verify the
selection. Unfiltered runs, metadata requests, and benchmarks pass directly to
libtest.

## Gates

`cargo dev gate PATH...` selects Change verification from the component catalogue.
Use `--tier edit` for an Edit request, and repeat `--case ID` for explicit cases.
Use `--plan` to inspect cases, ownership reasons and required products without
building products or starting Docker. Add `--json` for schema 1 inspection output.
`selection_complete` describes ownership and closure resolution, not execution.
Saved plans carry no execution authority and cannot be passed back for execution.
Unknown paths produce incomplete scope and exit 2. They never select a broad fallback.

Every file under `formal/` has the Formal owner. The gate image has no Lean
toolchain, so its cases are the raw-export test, the grammar-export test
(`test-formal-grammar-export`: the Rust grammar data matches the Lean grammar,
the token module matches the lexer, and the lookahead digest matches the Rust
lookahead code), the runtime-codes test (`test-formal-runtime-codes`:
`formal/Xsh/Runtime/Codes.lean` matches the Rust error and trace code
tables), the connected conformance tests that read
the Lean documents (`test-formal-connected`) and the inventory check. The Lean
build runs outside the gate, in the Test workflow's `formal` job. It installs
the release that `formal/lean-toolchain` names, pinned by size and checksum in
`formal/lean-sources.lock.json`, builds every module under `formal/` with `formal/scripts/audit-axioms.sh`,
runs the axiom audit and its self-test, and then runs the inventory check
(`formal/scripts/check-inventory.xsh`, through the pinned XSH bootstrap) on the
full history, because the check requires the frozen source
commit in `formal/coverage.json` to be in the history of `HEAD`. A change to
`formal/lean-toolchain` must update that lock. Files under
`.github/workflows/`, `.github/forge.env` and `.github/tools.lock.json` select
`dev/tests/test-check-workflows.xsh`, which decodes each workflow and checks that
every `cargo dev` command, Makefile target, script and unittest module it names
exists (`xsh dev/check_workflows.xsh` runs the same check).

Every workspace library and test harness that lists tests has a Change case, and
`dev/tests/test-gates.xsh` checks the manifests against the catalogue. A Cargo
case names one package and one harness, so each harness is its own case. The
Compile area owns the remainder of the root library and integration harnesses:
`test-core-unit` and `test-core-integration` skip only the prefixes that a
focused area case runs. Some harnesses cannot be Change cases. The gate's Cargo
adapter needs libtest's JSON listing and a nonempty selection, so the
`harness = false` benchmark (`xshi`'s `bench`, which needs the `benchmark`
feature) and the libraries with no tests have none. The
codec conformance suites live with the `laputa-deser` crates. Three more
stay with manual lanes: the root-only `core_compat_extra` modules and `linux_priv`
are `#[ignore]`d outside the privileged `cargo dev test linux` container, which
runs them with `--ignored` from the ordinary build, and `profile_parity` compares
builds that exist only on aarch64 Linux and macOS. The `oxish-client` connect, exec,
stream and agent harnesses and the native `tests/xsh/ssh-` tests need disposable
OpenSSH servers: run them through `crates/oxish-client/fixture/ssh-fixture.sh exec
COMMAND` (Docker, loopback only). The scripted-peer harnesses (`authentication`,
`descriptors`, `hostile`, `policy`, `protocol`, `review_probes`, `wipe`,
`private_key_wipe`) need no server and no OpenSSH binary and are Change cases; every Rust test run (`test_workflows.ssh_offline_harnesses`) runs them too. The
`known_hosts` harness compares host matching with OpenSSH's `ssh-keygen -F`, which the
gate image lacks; run it with `cargo test -p oxish-client --test known_hosts` on a host
with OpenSSH or through the fixture script. `xsh-archive`'s `interop`
harness needs the GNU tar and bsdtar oracle image built by
`dev/reference/oracle.sh`.
`split::` runs in its resource-limited container, and the `runtime::coverage`
test and the external-corpus tests that the XSHT runs skip by name are manual.
`test-root-unit` is Linux-only because xsh-root's unit tests cover `openat2`;
the macOS lane uses the security and mutation harnesses.
Start `cargo dev test macos --ci` from a session that does not ignore SIGINT
or SIGTERM (not under `nohup … &`): XSH keeps an inherited ignored signal, so
the signal-cancellation tests then cannot cancel and leak their fixtures.

A gate run has a fixed runtime budget per tier, so it needs a quiet host: at a load
average of 90 one run finished 17 of 52 cases before the budget expired.
Before handing off a runtime change, run the whole library suite rather than
name filters, and `xsht lint`; filtered runs let failures reach master.

### Native macOS qualification

Run the native corpus on a macOS arm64 host with `cargo dev test xsh`, and the
Rust lanes with `cargo dev test macos --ci`. Keep `TMPDIR` outside the
checkout: `xsht` ignores files under `.work/`, so a temporary root inside the
repository makes fixture files invisible to the lint and test tools. Keep it
off a Spotlight-indexed directory and free of symlinks, for example
`$(cd "$(getconf DARWIN_USER_TEMP_DIR)" && pwd -P)/xsh-tmp`: indexing reads new
files and resets their access time, which breaks the `touch` and `test -N`
atime checks, and a symlinked root such as `/var` breaks the `realpath`-style
path checks. A detached run must restore default SIGINT, SIGTERM, SIGQUIT and
SIGHUP before starting the suite, for the reason given above, and a launcher written in
Python must also restore SIGPIPE and SIGXFSZ, which Python ignores: XSH passes
an inherited ignored SIGPIPE on to every child, so writers then fail with
EPIPE instead of dying by SIGPIPE.

A test whose fixture needs a facility macOS lacks skips with the facility's
name, through `core/tests/support/requires.xsh` or the
`system.uname()?.sysname != "Linux"` idiom. Linux runs every such test.

The `darwin.hv` guest smoke boots only where Hypervisor.framework runs on the
host: a host without it returns `Unsupported` from `darwin.hv_vm_create` and
the smoke skips there. The virtualized m1-max CI runner's Hypervisor.framework
availability varies between runner instances: one instance returned
`HV_UNSUPPORTED` (the fail-closed test accepts `Denied` or `Unsupported`), and
another had Hypervisor.framework present; the guest smoke never boots on that
runner.

SQLite's native gate passed all 20 cases with zero skips on macOS arm64 at
`78c02dd01`. Run it with
`cargo dev gate --case native-tests/xsh/stdlib/sqlite.xsh`. The
[settings example](../examples/sqlite-settings.xsh) exercises commit and
rollback against a database opened by the bundled engine.

The latest complete run (2026-12-22, macOS 27.2.1 arm64, `04a817cfc`) passed
every Rust lane and 16,588 native tests, with 1,410 skipped and none failed.

The complete run on m1-max of 2026-11-19 (`9b52f44ee`) ran 15,805
tests: 14,479 passed, 1,320 skipped with named limitations, and 6 failed. The
host was shared, with a load average above 20 throughout. The tty, sparse-copy,
numfmt and sort cases were fixed or pass when rerun alone; rerun alone, the dhcp-client renewal
and gates selection cases pass, since they timed out only under that load. The
earlier run (`c8d6250a3`) had 105 failures. Their causes, and the fixes that
removed them, were:

- Darwin FIFOs live on socket buffers. `poll` and `kqueue` miss EOF after the
  last writer closes, and a writer whose readers closed still polls writable.
  `unix.poll_fd` and `unix.poll_fds` confirm both with `select`, `FIONREAD` and
  a zero-length write (`src/modules/unix/poll.rs`).
- Darwin keeps a signal that every thread blocks pending on the main thread,
  so `xsh` evaluates scripts on the main thread there. It links that thread
  with a 16 MiB stack.
- `kill` on a process group that holds only a zombie returns `EPERM`, so
  `timeout` sends `SIGCONT` first on Darwin. Child exit waits use kqueue
  `EVFILT_PROC`.
- Darwin's libc regex lacks the GNU BRE extensions musl provides. Every build
  compiles the vendored musl regex (`third_party/musl-regex`).
- Without `/proc`, `unix.fd_info` and `unix.set_fd_flags` report and set
  descriptor status flags and identity.
- Darwin termios has its own control characters, speeds and disabled value
  (`0xff`).
- `F_PUNCHHOLE` makes sparse copies. APFS keeps a file's final partial block
  as data.
- A directory without search permission is listed from an independent open,
  because `openat(fd, ".")` needs search permission.
- APFS folds case and rejects names that are not UTF-8, and `PATH_MAX` is
  1024. Tests name outputs and size deep trees accordingly.

A focused case that passes stores a record under the checkout's `.work/gate/`,
bound to the source digest and the product digests and modes the run used. The
record is disposable local evidence and is never committed. A case starts by
discarding its previous record, so a failed or interrupted run leaves it not run.
`cargo dev gate [PATH...] [--case ID] --status` lists the selected cases and
reports each as current, stale or not run. Stale names the first mismatch: a
changed source, another target or profile, a changed or missing product, or an unreadable record. Status
only observes source and products; it starts no Docker, Cargo or tests.
Scenario and Laputa cases store their record when the external run passes. A Laputa record also
binds the Laputa root and source digest and, for reuse-count, `xshi`; `--status` with `--laputa-root`
observes the checkout again and reports a changed root or digest as stale. The CLI rejects a status
request for a Laputa case without `--laputa-root`. A `--full` run stores a
source-bound record only after every step passes; until then status reports
`Full: not run`, and a source edit afterwards reports it stale.

Only the sole `cargo dev gate --full` request enters comprehensive verification.
The former `--batch` flag and `internal gate-batch` operation are removed.
`internal gate-full` validates the live Full catalogue, dependencies, aliases and
product closure inside the container before product preparation.
Aliases and prerequisites are resolved before commands start. A focused closure
containing a manual case, a missing ID or a cycle fails with exit 2.
Native-file IDs emitted by path plans replay with `--case ID`. Planning rejects
duplicate IDs, missing files and native files that resolve outside the owned root.
The catalogue uses `RuntimeSeconds` for bounded cases and `ManualOwner` for
manual cases that retain the existing owner lifecycle.
Scenario cases require explicit `--case ID` selection. Path ownership cannot
select a Scenario through a prerequisite.
The explicit `laputa/pm.make/plan` scenario requires `--laputa-root` with an
absolute canonical Git root. It selects two exact PM planning tests in a
network-disabled Linux container limited to two CPUs, 4 GiB and 300 seconds.
The container mounts Laputa, its linked-worktree Git metadata, and prepared XSH
and XSHT products read-only, with fresh owned scratch as its only writable bind
mount. The host observes both repositories and product bytes and modes before
and after execution, and reconciles XSHT events against the selected IDs. These
observations are not atomic snapshots. The container uses the shared native
lease and retains its cleanup quarantine until container removal is verified.
The `laputa/kbuild/discovery` scenario uses the same boundary for one synthetic
Kbuild discovery test. Select only one Laputa scenario per request.
The `laputa/kbuild/graph-cache` scenario checks synthetic graph equivalence,
cache invalidation, EFI stub task graphs and relocation rejection, plan output,
worker configuration binding, and archive planning snapshots.
The `laputa/kbuild/make-semantics` scenario checks Make assignment, nested
function expansion, and compile-flag regressions.
The `laputa/pm.execute/reuse-count` scenario checks builds and reuse in an
isolated temporary store. It also prepares and binds XSHI for the executor.
The `laputa/pm.root/compose` scenario checks isolated root inventories, file
modes, links, canonical ownership, and collision rejection.
The `laputa/pm.plan/inventory` scenario checks synthetic package graph order,
reuse, dependency kinds, and executor provenance.
The `laputa/world/host-plan` scenario checks isolated host-plan selection and
mirror environment handling; it does not build a world.
Historical PM diagnostics used an older XSH seed. They do not qualify the
current seed, the full world inventory, artifact reuse, or a bootable root.
The historical real-kernel plan lacked an independent inventory oracle. The
synthetic Kbuild scenarios do not qualify the real-kernel scenario.

The explicit `performance/json-n/correctness` scenario runs alone. It generates
its fixture in owned scratch and checks the output and side effects in a fresh,
network-disabled Linux container. It binds the selected source and prepared XSH
product before and after execution. Its resource output is diagnostic only:
unavailable counters are reported as such, and the case does not measure or
qualify performance.

The initial focused cases include `showcase/tokei/correctness` and
`core/lsmem/correctness`. The first selects its native behavior module. The second selects the
lsmem module without its 16 GiB layout test, which needs about 20 CPU-seconds and does not fit the
Edit budget; a Change request adds that test as `core/lsmem/heavy-inventory`.
At Edit tier, `src/sema/check/local_inference.rs` selects the exact
`compiler/local-inference/correctness` tests; Change also retains its broader
checker coverage. `src/sema/schemes.rs` similarly selects the exact
`compiler/imported-inference/correctness` tests at Edit tier. Edits to
`src/sema/inference_work.rs` select the exact
`compiler/inference-work/correctness` Rust test.
A Change request for `core/lsmem.xsh` also selects `core/lsmem/heavy-inventory` and
`core/lsmem/consumers`, an
`--exact-id` set of the tests in other modules that run the applet. The
unprivileged gate lane skips the two namespace-dependent lsmem consumers, which need a
private namespace context only a Rust test provides; an exact set cannot include a test
that will skip.
An Edit request for `core/cat.xsh` selects bounded byte-stream tests. Change
selects the cat behavior module and its exact external consumers.
Edit rejects Change-only cases before preparing products. Edit runtime is limited
to 30 seconds and Change runtime to 300 seconds across selected automatic cases.
Each automatic command also has its declared case limit. Explicit Scenario cases use their
declared per-case limit and do not increase any automatic case's budget.

Corpus-wide checks are Scenario cases, not part of the component Change contract.
`native-core/tests` runs the whole core suite, about 9,800 native tests, within 3600
seconds. `test-lint-format-corpus` formats and lints the repository corpus within 1800
seconds. Change selects `test-tooling` without it, and a Change request for a shared core
path reports that no Change case owns it and lists `native-core/tests` as an available scenario. A Change request
for `core/NAME.xsh` selects the `core/tests/test-NAME.xsh` module when it exists.

The hosted Linux CI runs the layout perturbation test as four units,
`test-xsht-lint-format-1of4` to `4of4`. `XSH_LINT_SLICE=INDEX/COUNT` makes
`lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus`
perturb one slice of the corpus (files ranked by size and dealt out in snake order,
so a new file lands in exactly one slice) and lint the whole tree against the baseline;
unset, it covers the whole corpus. `XSH_LINT_SLICE_RECORD` names the file that receives
the corpus and the files the slice covered, and `dev/ci_shards.xsh -- verify` fails
unless the slices together cover every corpus file once.
The runner admits at most eight tests of one file at a time, so a module that needs more
than 2,400 CPU-seconds cannot finish in 300 seconds. `core/tests/test-awk.xsh` (3,300
CPU-seconds, 429 s wall on a host at load 14 to 27) and the single sort-buffer test in
`core/tests/test-gnu-sort.xsh` (366 s) are therefore 1800 s Scenario cases; Change for
`core/awk.xsh` selects its Edit case and lists the module as an available scenario.

Native cases run as the host user inside the gate container, with a private home and
temporary directory under `.work/tmp`, as the Full native run does. That scratch holds an empty
`xsht-config.ini`, so tools a test runs on its fixtures do not read the repository's lint exclusions. The container itself
keeps Docker's default seccomp profile and capabilities. Required skips still make a case
incomplete, so a native test the unprivileged lane cannot run is not selected there.
`dev/gate_lane.xsh` declares those tests by exact ID. Three groups can run in a container
and have an explicit Scenario case each; each must be selected alone.
`lane/root-native` runs the `root_tests` group as root in the default container, with
Docker's default confinement and no network. `lane/namespace-native` runs the `namespace_tests` group as the
host user in a container whose only change is the seccomp profile
`dev/gate-namespaces.seccomp.json`. That file is Docker's default profile (moby
`profiles/seccomp/default.json`) plus one rule that allows `clone`, `clone3`, `unshare`,
`setns`, `mount`, `umount`, `umount2`, `pivot_root`, `sethostname`, `setdomainname` and the new
mount API (`fsopen`, `fsconfig`, `fsmount`, `fspick`, `open_tree`, `move_mount`, `mount_setattr`)
without `CAP_SYS_ADMIN`; the kernel still checks capabilities in the target user namespace. The
container gets no added capability and no device, and `/proc` stays masked and its system
paths stay read-only. `lane/cgroup-native` runs the `cgroup_tests` group as the host user
in a container whose only change is a writable private cgroup tree. Before the tests start, the
lane moves its processes to a leaf, enables the `cpu` and `memory` controllers and gives the
tree to that user; host cgroups outside the container's own stay unreachable. Three tests need an unmasked `/proc` (a `procfs` mount inside the new
namespace, or credential transitions that depend on one), so they are declared outside every
lane. The private `lsipc` and `lslocks` cases run through
`dev/util-linux/check.xsh parity`, which sets up their IPC, mount and PID namespaces.
A native file whose every test is declared outside the unprivileged lane is a reported gap
that names these scenarios, not a case. A single native file with only some tests outside the
lane is incomplete, exit 2, whether it is requested by path or by `--case native-FILE`: planning
reports the counts as unresolved scope and lists the scenarios that cover its root, namespace and
cgroup tests. A suite case that spans many files, such as `native-tests/xsh/stdlib`, runs the tests inside
the lane and exits 0 with `Selected scope: passed, reduced (N tests outside the lane; see
lane/root-native, lane/namespace-native, lane/cgroup-native)` as its last verdict line. Its report says
`Coverage: reduced`, not complete, and its evidence shows as reduced in `--status`, never as
current. The remaining groups name a platform, an external
fixture that only a Rust test provides, supplementary groups, a host resource, an unmasked
`/proc`, or a test whose subject is the skip outcome; no gate lane runs them. A new native test
that skips in the gate lane needs an entry in one of those groups, and
`dev/tests/test-gates.xsh` checks that every entry names a test that exists.

`test_workload_trace_agrees_with_kernel_events` compares the syscall census with the kernel's own
trace events, so it needs root and a writable `/sys/kernel/tracing`, which no gate container has.
Run it as root with `strace` on `PATH`, on a disposable machine or guest:
`xsht test core/tests/test-workload-trace.xsh`. It records in a private trace instance and removes it.

The gate containers give reproducible environments and keep a test's effects away from the
host session. They are not a security boundary against hostile test code. Test code already runs
as a docker-capable user and can write the checkout and `.git/hooks`. In `lane/root-native` the
container's root is host uid 0, because the daemon does not use user-namespace remapping, so a
test that escapes the container is root on the host. The seccomp profile, the dropped network and
the host-user wrapper reduce accidents; they do not contain an adversary. The native wrapper does
not add `no_new_privs`, because declared tests assert that the flag starts clear
(`test_set_no_new_privs_is_visible_and_inherited` and the `nnp=false` checks in `test-setpriv.xsh`).

Compilation runs outside the runtime budget and is reported as a separate stage.
Before Linux gate execution, Docker resolves the configured test image to an
immutable image ID. An unavailable image or a digest that resolves to a
different ID leaves the scope incomplete; the container uses the resolved ID.
Cargo prepares each needed test harness once with `--no-run`. Selected tests then
run through that executable directly, without another Cargo invocation.
Deadline expiry consumes owned process cleanup and exits 2. Required child failures
exit 1 while retaining the raw status. Gate cancellation consumes cleanup and exits
130. No timeout or failure can request Full verification.

For native filters, the gate lists matching test IDs as JSON and runs that exact
set from a bounded JSON file, preserving newlines and avoiding argument limits.
Discovery counts against the case budget. An empty selection, a required skip,
or an invalid selection exits 2; a failing test exits 1.
An execution plan with no cases also exits 2, including a change whose only
available check is a manually requested scenario. Plan inspection remains available.

The Linux gate builds and runs its container launcher with the selected test
profile. After focused product preparation, the gate records digests and modes of selected
XSH, XSHT, and XSHI products. It checks them before and after successful leaf
commands and between native discovery and execution. A changed or unavailable
product makes the scope incomplete. Prepared Cargo test harnesses are also
inspected before and after execution and when reused. Execution inspections run
in owned children within the case and shared runtime limits; the host selection
inspection has a separate tier limit. The focused gate also compares staged Git
entries, persistent index flags, and tracked and untracked source contents,
including checked-out Git submodules, from host selection through preparation
and successful leaf execution. Git's cached index stat data does not affect this
comparison. Source inspection disregards the
configured Git excludes file so host and container see the same inputs;
repository ignore files and Git's per-repository exclude file still apply. A
changed source returns incomplete. A symlink to an existing regular file outside
the observed source set, or a directory containing an unobserved entry, also
returns incomplete. Links to special files are unsupported. The observation
includes each resolved symlink target, plus linked directory names and modes.
These checks are observations, not an atomic
snapshot: edits reverted between observations,
ignored and external inputs, harness preparation, and Full are not yet bound.
Native cases reconcile XSHT events against the selected IDs and child status.
Result and Cargo discovery event files must be regular, unlinked files no larger
than 16 MiB. Cargo diagnostic input must also be a regular, unlinked file; its
output reads at most 2 MiB. Invalid event files leave a successful child incomplete.
Missing or contradictory results make a successful child incomplete; a child
failure retains its failed status even if reconciliation is unavailable. A
failed case also retains failure precedence when the selected-ID file, cleanup,
or event writing fails;
the raw status and available cleanup diagnostics remain visible.
Prepared Cargo test harnesses list their selected tests and reconcile libtest
events. Required ignored tests and missing or contradictory results are incomplete.
Changes to the result reconciler, source observer, focused adapters, resource
observer or native leases select their Python contract tests directly.
Changes to the comparative runner select its harness and core workload tests.
At Edit tier, changes to `uniq`, `sort`, `find`, `xargs`, or `awk` select
focused record, ordering, traversal, process, or program behavior tests.
Their Change tier retains the broader core test selection.
Changes to the JSON runtime facade select structured-data behavior tests at
Edit tier and the existing API and standard-library checks at Change tier.
Changes to effect-inference checking select capability-contract tests at Edit
tier and retain the checker gate at Change tier.
Frontend statistics changes select a retained-column test at Edit tier and
retain the frontend memory checks at Change tier.
The explicit `performance/frontend-edit/correctness` scenario checks annotated
and reduced forms of two generated workloads, including runtime output, frontend
evidence, and phase-report consistency. It does not qualify disposal execution,
scaling, or performance.
The explicit `compiler/frontend-disposal/schemes` and
`compiler/frontend-disposal/compact-entry` scenarios run exact Rust controls for
execution after frontend state is dropped.
Constraint-solver production changes select a reference-oracle test at Edit
tier and retain the checker gate at Change tier.
Changes to inference workload generators and measurement tooling select their
Python contract tests.
Frozen-witness tooling changes select its Python contract tests, and annotation-erasure
tooling changes select `verification/erase-sites`. Other inference
corpus paths report unresolved until their external inputs and verification
owners are declared.
The explicit `performance/core-wc-{small,medium,large}/correctness` scenarios
check binary inputs of 64 KiB, 1 MiB, and 16 MiB against exact line-count
outputs. They do not measure performance.
The explicit `performance/core-{sort,traversal,awk}-{small,medium,large}/correctness`
scenarios check ordering, filesystem entries, and record aggregation against
exact outputs. They do not measure performance.
The explicit `performance/core-json-{small,medium,large}/correctness` scenarios
decode typed records and check their order, values, labels, and aggregate.
The small trace scenario also reconciles syscall and helper counts.
The explicit `performance/core-{wc,sort,awk,traversal}-small/trace` scenarios
also reconcile syscall summaries and completed helpers through XSHT tracing.
Their syscall counts include the traced XSHT process; they are not production
timing results.
The `core-wc-medium` and `core-traversal-{medium,large}` trace scenarios
use the same oracles at larger input sizes.
The `performance/core-spawn-{small,medium,large}/trace` scenarios check two,
eight, and 32 successful spawn-and-wait lifecycles and deferred no-op cancellation.
The `performance/core-pipeline-{small,medium,large}/correctness` scenarios
check two, eight, and 32 pipeline outputs and their completed helpers through
XSHT's syscall trace. An observed child failure retains status 1 if process
cleanup is unresolved. A completed child with a nonzero exit is a failure; an
unfinished timeout is incomplete and controller cancellation returns 130.
They do not measure performance.
Focused execution requires Python 3.11 or newer for source inspection and result
reconciliation.

Workload result reconciliation, atomic source binding, per-case product profiles
and explicit workload inputs remain open campaign work. Full derives its dependency
and product closure from the retained batch owners. It validates the complete
closure before Docker, product preparation or child execution. Dispatch controls
use bounded substitute commands and do not perform actual Full verification.
Automatic Git path collection preserves newline characters and includes staged,
unstaged, and untracked paths independently. It ignores inherited `GIT_*`
overrides and replacement refs, and rejects indexes with `assume-unchanged` or
`skip-worktree` entries, which can hide edits. Explicit cases remain available.
A discovered non-UTF-8
path makes discovery incomplete with status 2. These
checks do not qualify P0 or campaign acceptance.

Process tests and native suites use the optimized `verification` profile by
default. It disables LTO and uses 64 codegen units. Release tests are for final
verification and performance measurements; `dist` is for packaging. Unit tests
that spawn no binaries may use debug builds. Build only the packages needed.

The Linux signal-storm test (`runtime::signal_storm` in the `integration`
target) derives each run from a fixed seed: a scenario over process scopes,
pipelines, `defer`/`errdefer`, live streams, a PTY redirection, a signal
hook, or a loop of spawns and pipelines that signals interrupt mid-setup;
SIGINT/SIGTERM injection (optionally escalated by a second signal); and
an early-closed stdout. Seeds replay the plan, not the OS scheduling. The
oracle checks bounded exit, no live process carrying the run's environment tag,
one-time ordered cleanup, pipeline output, and an untouched bystander process.
It treats death by an uncaught signal before the script is ready as
non-cooperative. A companion case SIGKILLs the runner after its children start
and requires that no cleanup ran and that the owned process groups are still
running, as the SPEC states. Terminal-mode restoration is covered separately, on Linux
and macOS, by the interactive storm in `crates/xshi/tests/cli.rs`
(`terminal_storm::`): it starts the real `xshi` on a PTY that is the child's
controlling terminal, waits for the shell's raw mode, and delivers a seeded
SIGINT (escalated to SIGTERM, because the shell ignores SIGINT at the prompt),
SIGTERM, or SIGHUP. After a bounded exit it
compares the PTY's termios flags and VMIN/VTIME with the pre-start values, and
it requires no live stragglers and an untouched bystander. Linux identifies
stragglers by the run's environment tag; macOS identifies non-zombie processes
by their inherited, unique working directory.
A companion case starts the shell with SIGHUP ignored and requires it to survive
a SIGHUP in raw mode.
That test needs `cargo test -p xsh --test xshi_cli`. A SIGHUP
raised by closing the master is not observable this way, because the slave then
answers `tcgetattr` with `EIO`, so the seeded SIGHUP is delivered directly.
SIGKILL of the runner cannot restore a terminal and stays out of scope. `tests/xsh/process-failure-ownership.xsh` holds the
focused failed-spawn, early-exit, partial I/O, descriptor-inheritance and
recycled-pid cases. They run on Linux and macOS: the inventories read
`/proc` on Linux and `/dev/fd` and `pgrep -P` on macOS. The recycled-pid case
needs Linux `ns_last_pid` in unprivileged user and pid namespaces and skips
without them.

Rust files such as `tests/grammar.rs` are modules of the `integration` target,
not standalone Cargo test targets. For a pure grammar check, select
`-p xsh --test integration grammar::bare_minus_command_arguments_preserve_source_adjacency -- --exact`
with the default debug profile. XSHT uses the same aggregate target under
`-p xsht`. Confirm target and module names before composing a filtered command.
After editing grammar productions, run the grammar module tests, including both
generator depths, before starting full qualification. Fixed seeds select from the
current production graph, so a local grammar edit can expose another parser case.

Cargo process tests resolve `xsh`, `xsht`, `xsh-fuzz`, and
`xsh-test-helper` through `test_bin!`, which rejects unsupported profiles.
Build products from the same target and profile before running filtered tests.
The canonical gate builds the required products for you.

The ordinary XSHT integration target includes the example lint corpus once.
The corpus test removes the lint timing summary before comparing diagnostics.

On a musl build host, `cargo dev` may preload jemalloc into compiler-only
steps. A `cargo test` step builds test executables with the preload, then runs
them without it so child processes do not inherit the library. Manual builds
do not use this wrapper. See `dev/cargo_steps.xsh` for the policy.

Changed fixtures select their compiler owner rather than running as native
test modules. `cargo dev gate PATH...` applies that mapping. The Full gate runs
one full native suite at a time and includes repository and documentation
checks.

### Structural ratchets

`dev/source_metrics.xsh` measures structural metrics of the production roots
`src` and `crates/xsht/src`: blanket `dead_code` scopes, instruction, pattern and
stage schema variants, manual payload and optional raw reads, wide arena
wildcards, and the type-mapping, type-predicate, lowering-resolver and nested
machine-factory definitions. `dev/ratchets.json` records the current value of
each. The Full gate's `batch-ratchets` step runs the check:

```sh
xsh dev/ratchets.xsh check --root "$PWD" --report .work/gate/ratchets.json
```

The check fails when a metric rises above its recorded value, when a metric
falls below it, when the metric inventory differs from the baseline, or when
the source breaks the stage-schema contract: exactly 46 generated stage variants
in `src/runtime/eval/indexed/full.rs` and no lowering type resolver. Source line
totals are reported and never enforced. `--report` keeps the measured report
with the evidence location of every counted occurrence.

A change that lowers a metric records the lower value in the same change:

```sh
xsh dev/ratchets.xsh update --root "$PWD"
```

`update` rewrites the baseline with the measured values and refuses a rise.
Raising a value means editing `dev/ratchets.json` by hand and explaining the rise
in review. Changes to the scanner, the command, the baseline or their native
tests select `dev/tests/test-source-metrics.xsh` and `dev/tests/test-ratchets.xsh`.
The scanner records both `directory` and `path_directory` for each module, so
external `#[path]` owners resolve children by Rust's physical-directory rules.
Missing, ambiguous and conflicting owner-sensitive module targets fail the scan.

## Building and release smoke

Build products with `cargo dev build`. Linux tests use the pinned
`Dockerfile.test` image and target settings; a host build is not Linux
verification. `dev/targets.xsh` defines both x86-64 and AArch64 Linux product
targets. The util-linux acceptance adapter currently qualifies its campaign in
the pinned x86-64 image; that scope does not narrow the product target matrix.
The [util-linux README](../dev/util-linux/README.md) lists its checks and parity rules.

`cargo dev dist` creates packaging products under `target/$TARGET/dist`.
`tools/copied_product_smoke.xsh` checks copied distribution binaries against a
core archive from `cargo dev release core`. Run it from the repository root and
use its `--help` for archive and output paths. It also runs a
command with `xshi`, which it copies as a file of its own. Keep test runs in
`verification` or `release`, not the `dist` profile.

The release workflow starts each hosted test lane with
`cargo dev release test-runner linux|darwin --target TRIPLE`. Linux lifts
`kernel.apparmor_restrict_unprivileged_userns` when the kernel has it. Darwin
links Homebrew's `gtimeout` as `timeout` in a scratch directory under
`.work/tmp` (installing coreutils first when needed) and sets `TMPDIR` to the
resolved `.work/tmp`. Both then run `cargo dev test ... --ci`. After the
per-product assets are validated, `cargo dev release archive` builds
`dist/xsh-TAG-TRIPLE.tar.xz` for each release target and writes
`dist/SHA256SUMS`, which `sha256sum -c` accepts. Archive entries are `xsh`
and `xsht` with mode 0755 and `xshi`, a link to `xsh`, all with owner 0 and
modification time 0, so the same inputs give the same bytes. `cargo dev release
receipts` writes `dist/crabc-sysroot-receipts.json`, the pinned Crabc archive
and `libc.a` member digests for each Linux target together with the delivered
binaries' digests. `dev/tests/test-release.xsh` covers these commands.

## Remove a Docker-backed worktree

Before removing a Docker-backed worktree, check every directory as the user
who will remove it. Git needs write and search permission on each directory.
A failed removal can leave the worktree unregistered, so run this check first.

```sh
repo=/absolute/path/to/main/checkout
worktree=/absolute/path/to/linked/worktree
if python3 - "$worktree" <<'PY'
import os
import sys

unwritable = []

def record_error(error):
    unwritable.append(error.filename or sys.argv[1])

for directory, _, _ in os.walk(sys.argv[1], followlinks=False, onerror=record_error):
    if not os.access(directory, os.W_OK | os.X_OK):
        unwritable.append(directory)

if unwritable:
    print("\n".join(unwritable), file=sys.stderr)
    raise SystemExit(1)
PY
then
  git -C "$repo" worktree remove "$worktree"
else
  exit 1
fi
```

Run the check as the user who will remove the worktree. If it prints a path,
repair its ownership or permissions and rerun the check before removal.

## Grammar proofs

The grammar is defined in Lean, in
[`formal/Xsh/Syntax/Grammar/Productions.lean`](../formal/Xsh/Syntax/Grammar/Productions.lean).
`src/syntax/grammar/productions.rs` and `src/syntax/grammar/operators.rs` are
generated from it; do not edit them. To change the grammar, edit
`Productions.lean`, then build it and write the Rust files:

```sh
cargo dev grammar
```

`cargo dev grammar --check` writes nothing and fails when the Rust files are
stale. The command creates `.work/`, takes `lake` and `lean` from `PATH` or
from `~/.elan/bin`, and selects the toolchain in `formal/lean-toolchain`; in
a fresh worktree the first run builds the grammar's Lean modules in about 30
seconds. It runs these two steps, which the other `lake` commands on this page
follow (they need `.work/` to exist and `lake` on `PATH`):

```sh
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build Xsh.Syntax.Grammar.Productions
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/ExportGrammar.lean
```

The two generated files are marked `merge=binary` in `.gitattributes`: a merge
that changes them on both sides keeps the current side's file, without conflict
markers, and reports a conflict. Finish the merge of `Productions.lean`, run
`cargo dev grammar` and stage both files.

`ExportGrammar.lean --check` exits 1 when the Rust files are stale. The Cargo
test `syntax::grammar::lean::tests::rust_grammar_is_generated_from_the_lean_definition`
renders the Rust grammar data back to Lean and fails when it differs from
`Productions.lean`, so CI catches a stale Rust file without a Lean toolchain.
`Lookahead.lean` defines the lookaheads, and the Rust functions in
`src/syntax/grammar.rs` implement them by hand. `Lexer.lean` defines the lexer
and the token stream the grammar reads, and `src/syntax/lexer.rs`,
`src/syntax/literal.rs` and `grammar_tokens` implement them by hand.
`Literal.lean` defines what a quoted literal stands for, and
`src/syntax/literal.rs` and `src/syntax/parser/literals.rs` implement it by
hand. `NumberLiteral.lean` defines what a number, duration or size literal
stands for and how an f-string part's width spec is read, and
`src/syntax/node.rs`, `src/syntax/parser/literals.rs` and the literal arms of
`src/sema/check/expr.rs` implement it by hand. `DocBlocks.lean` defines the
documentation blocks, and `src/syntax/arena.rs` and `src/sema/check.rs`
implement them by hand. `formal/Xsh/Syntax/Diagnostic/Render.lean` defines the
lines, columns and source excerpts of diagnostics, and `src/diagnostic.rs` and
`src/source.rs` implement them by hand.
`Tokens.lean` is generated from the lexer's token kinds, and other
`syntax::grammar::lean::` tests fail when it is stale or when the Rust
lookahead, lexer, literal, number, documentation-block or renderer code has
changed. After a change to the token kinds, regenerate the token module; after
any other change, change `Lookahead.lean`, `Lexer.lean`, `Literal.lean`,
`NumberLiteral.lean`, `DocBlocks.lean` or `Render.lean` to match, record the new digest the test
prints and rerun the matching corpus below:

```sh
cargo test -p xsh --lib syntax::grammar::lean::tests::write_lean_token_module -- --ignored --exact
```

The runtime's error and trace codes are generated the same way:
`formal/Xsh/Runtime/Codes.lean` comes from the code enums in `src/trace.rs`
and the error vocabulary in `crates/xsh-registry/src/errors.rs`, and
`trace::lean::tests::lean_runtime_codes_are_generated_from_the_rust_tables`
fails when it is stale. After a change to those tables, regenerate it and
build `Xsh.Runtime.CodeFacts`, whose facts (complete code lists, distinct
spellings, a built-in source for every facet) must still hold:

```sh
cargo test -p xsh --lib trace::lean::tests::write_lean_runtime_codes -- --ignored --exact
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build Xsh.Runtime.CodeFacts
```

The parser stays hand-written Rust and reads its operator, keyword, stage and
run-form tables from `src/syntax/grammar.rs`. `tests/grammar.rs` checks that the
parser accepts the language the grammar generates, that repository programs
accepted by the parser are also in that grammar, and that the grammar spells
every word of the parser's tables. The fixed-seed soundness target checks
generated programs against the reference evaluator:

```sh
cargo test --profile verification --target "$TARGET" -p xsh-fuzz \
  --test soundness generated_programs_are_grammar_sentences
```

Use `cargo dev gate formal/Xsh/Syntax/Grammar/Productions.lean src/syntax/grammar.rs`
for the grammar owners.

The Lean recognizer is proved sound against the derivation relation in
`Language.lean`. To check it against the parser, write the corpus (every top-level
part of the repository's parsed sources, generated sentences and the sources the
parser rejects, each with the parser's verdict and what the Rust lookaheads
answer at every position) and check it with the compiled checker:

```sh
cargo test -p xsh --test integration grammar::write_lean_grammar_corpus -- --ignored --exact
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build grammar-corpus
.work/formal-build/bin/grammar-corpus .work/grammar-corpus.jsonl
```

It prints the number of parts, how many verdicts agree, how many positions it
checked the lookaheads at and how many parts have a lookahead where Lean and
Rust differ, and exits 1 when either differs. It takes about 2 minutes for
34,607 parts and 3.6 million lookahead positions.

The lexer corpus checks the Rust lexer against `Lexer.lean`. It holds every
`.xsh` file of the repository, four mutated windows of each, every pair of
the lexer's representative token spellings written together, hand-written
edge cases and interpolations nested around the nesting limit, each with the
Rust lexer's tokens and spans, line continuations, diagnostic codes and
spans, whether an interpolation scan was refused, and the grammar's token
stream, the value and diagnostics the Rust parser reads from each quoted
literal in it, the value it gives each number token, what follows the
expression of each f-string part (nothing, or a width spec), and the parser's
top-level statements with the documentation that Rust attaches to them and
the diagnostics of checking it:

```sh
cargo test -p xsh --lib syntax::grammar::lean::tests::write_lean_lexer_corpus -- --ignored --exact
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build lexer-corpus
.work/formal-build/bin/lexer-corpus .work/lexer-corpus.jsonl
```

It prints the number of sources, how many agree and differ and how many were
refused at the nesting limit, with counts of the literals, numbers, width
specs and statements it compared, and exits 1 when any differs. A float whose
exponent has more than six digits is skipped, because its exact value is too
large to compute. Writing the corpus takes about a minute and checking it
about 50 seconds for 37,457 sources, 283,372 literals, 107,619 numbers, 457
width specs and 97,883 statements; the file is about 240 MB.

The names-and-paths corpus checks keyword and contextual spellings in name
positions, module shadowing and resolved imports, and operand path spans and
replacement notes. The Rust test writes Lean assertions from small programs.

```sh
cargo test -p xsh --lib lean_names_and_paths_name_the_current_rust_rules
cargo test -p xsh --lib write_names_and_paths_corpus -- --ignored
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build Xsh.Syntax.Grammar.NamesAndPaths Xsh.Syntax.Grammar.Recognizer Xsh.Syntax.Grammar.Productions
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean .work/NamesAndPathsCorpus.lean
```

The diagnostic corpus checks the Rust renderer against `Render.lean`. It holds
every `.xsh` file of the repository, four mutated windows of each and
hand-written sources with long, wide, multibyte and tab-indented lines, each
with its lexer, parser and documentation diagnostics. The repository files
also carry labels drawn from every token and line, and the hand-written
sources labels at every offset. For each diagnostic it records what the Rust
renderer prints without color and the line and column of each label's ends,
and for each source whether the colored rendering shows the same text:

```sh
cargo test -p xsh --lib syntax::grammar::lean::tests::write_lean_diagnostic_corpus -- --ignored --exact
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build diagnostic-corpus
.work/formal-build/bin/diagnostic-corpus .work/diagnostic-corpus.jsonl
```

It prints the number of sources, diagnostics and labels and how many sources
agree and differ, and exits 1 when any differs. Writing the corpus takes about
2 minutes and checking it about 20 seconds for 12,692 sources, 124,490
diagnostics and 1,157,964 labels; the file is about 225 MB.

CI runs both checks on every change the path filter below does not skip: the Linux build jobs write
the two corpora, and the `lean-corpora` job builds the two checkers and runs
them. The smaller Lean-generated corpora behind the `production_matches_lean_*`
tests are committed under `formal/corpora` and checked by the formal job (see
the [formal README](../formal/README.md), Build and check).

Both Lean jobs record a pass in the Actions cache under the hash of what they
read: the formal job's Lean checks under `formal/`, the effect table, the
generated spec tests, the tool lock and `ci.yml`; `lean-corpora` under the two
corpora, `formal/` and `ci.yml`. A run whose hash has a recorded pass skips
those checks and says so; the formal job still checks the coverage inventory.
A pull request sees the passes recorded on master and in its own earlier runs.
A push to master whose tree a passing pull request run of the same workflow
already tested, with that run's head the pushed commit or one of its parents,
runs neither Test nor Lint again: `dev/ci_reuse.xsh` finds the run from the
`test-tree-TREE` or `lint-tree-TREE` artifact it uploaded, and the gates name it.

A change whose paths no build, test or Lean check reads skips the Test
workflow's build, test shards and Lean jobs. `dev/ci_changes.xsh` maps the
changed paths to job groups with the one table `dev/ci-changed-paths.txt`: the
first rule that matches a path decides it, a path no rule names runs every
group, and the table names only tickets, the roadmap and dated records
(RFCs, reviews, measurements, design studies) as skippable. Those are prose that
only the prose guard reads, and the Lint workflow, which is never filtered, runs
that guard. Many other documents are inputs (`docs/SPEC.md`, the doc snippets and
templates, the tour), so they run everything, and so do workflows, the table
and the scripts. A pull request is diffed against the base its merge commit
joined. A push to master is diffed against the tip it replaced only when that tip
is its parent and the Test run of that tip passed; otherwise, and for a tag, a
dispatch or a failed lookup, every job runs, so a filtered push cannot turn a red
master green. The `test-gate` checks (`Test on Ubuntu (rust)` and
`Test on Ubuntu (native)`) always report: `dev/ci_changes.xsh -- aggregate` passes
a skipped job only when the filter asked for the skip, and fails a failed,
cancelled or unexpectedly skipped one. A pull request run the filter skipped
uploads no `test-tree-TREE` artifact, so a later push never reuses it.

The Release workflow reads the same table with `dev/ci_changes.xsh -- release`: it
diffs the commit against the newest published release, and when no changed path
maps to a group it skips the build and the publication with a `Release skipped`
notice. The workflow's [release publication](RELENG.md#with-the-workflow) lists
the cases that publish anyway. Prove a change to the table or to either use
with `xsht test dev/tests/test-ci-changes.xsh`.

## Host trace corpus

The host trace corpus checks what the runtime does at its boundary with the
host against the Lean definitions of SPEC sections 10 to 14
(`formal/Xsh/Host/`). Each case is a script in
`formal/corpus/host/cases/SET/` whose first line states its section and model,
as in `# host-trace {"section": "12.3", "model": {"ending": "script", "status": 7}}`.
`formal/corpus/host/record.xsh` runs each case in an empty directory, records
its exit status, stdout, stderr, diagnostic codes and the host events of
`xsht trace --raw --trace-format jsonl`, and writes one line per case to
`formal/corpus/host/SET.jsonl`. The case's directory reads as `<case>` and the
`xsh` executable as `xsh`. The corpus is recorded on Linux, so its signal
numbers are Linux's:

```sh
xsh formal/corpus/host/record.xsh --xsh target/verification/xsh --xsht target/verification/xsht
lake --dir="$PWD/.work" --file="$PWD/formal/lakefile.toml" build host-trace-corpus
.work/formal-build/bin/host-trace-corpus formal/corpus/host/*.jsonl
```

The checker decodes each line and runs the checker of the case's section from
`formal/scripts/HostTrace/`. It prints the number of cases and every case that
differs, and exits 1 when any differs; the formal CI job runs it. The native
test `tests/xsh/host-trace-corpus.xsh` runs `record.xsh --check` and fails
when a recorded file is stale. To add a section, add its cases, a checker in
`scripts/HostTrace/` and its line in the `checkers` list of
`scripts/HostTraceCorpus.lean`, then record again.

## Soundness fuzzing

`cargo test --profile verification --target "$TARGET" -p xsh-fuzz --test
soundness` runs the fixed seed set. `make fuzz` explores fresh seeds and saves
reproducers under `target/fuzz/`. A failure prints a minimized program.

A seed picks its corpus file by index, so adding or removing a small `.xsh` file
can move a seed onto another file and expose a defect that is older than the change.

The fixed-seed run is the Scenario case `test-soundness`. No path selects it
automatically. `cargo dev gate --plan PATH...` lists it as an available scenario
for checker, lowering, runtime and syntax changes, and
`cargo dev gate --case test-soundness` runs it. Run it for each integration batch
that changes the checker, lowering or runtime: the Change tier alone let such a
failure reach master.

## Route differential

`dev/route_differential.xsh` generates loop programs from a seed and compares the
default execution route with `XSH_INTERNAL_TEST_FORCE_FRAMES=1`. The programs
mix rows the statement driver runs in place, statements it hands to frames
(`print`, `defer`, `eprint`) and assigned procedure calls (`Call` rows that are
pure, effectful or failing). Stdout, stderr and exit status must match; with
`--coverage` the `xsht test --cov-json` reports of the proc programs must match
too.

```sh
target/verification/xsh dev/route_differential.xsh --xsh target/verification/xsh \
  --xsht target/verification/xsht --seed 0 --count 8 --coverage --keep .work/tmp/route-diff
```

Program `N` is fixed by its seed `N` and cycles through four kinds (mixed or
frames-heavy, in a proc or at top level), so a count of 4 or more covers each.
The default seed 0 and count 8 take under a minute. A failing run prints each
differing seed with a diff and writes its program to `--keep`. The native test
`test_generated_loop_programs_agree_between_the_default_route_and_forced_frames_under_coverage`
in `dev/tests/test-route-differential.xsh` runs seeds 0 to 7 with coverage and
`cargo dev gate dev/route_differential.xsh` selects that file; the rest of the
file covers the generator and the runner with fake binaries. A generated
program that does not check is a failure on its own, because both routes would
otherwise agree on the same check error.

## Linux

Run Linux work in the pinned `xsh-test` image with the target flags in
`dev/targets.xsh`. `cargo dev test linux` runs the Linux suite;
`cargo dev test linux --ci` selects the CI route. Rust host-boundary tests
may require root or Linux capabilities. A missing required capability fails
the focused run. The privileged core tests use a `nodev` scratch filesystem for
block-device safety.

The `cargo dev test linux` containers use the Linux musl target for the
selected architecture: x86-64 selects `x86_64-unknown-linux-musl`, and AArch64
selects `aarch64-unknown-linux-musl`, including on macOS. Their Cargo target
root is `target/linux-test` by default. When `CARGO_TARGET_DIR` is set, they
use its `linux-test` subdirectory, separate from host build products. The
`xsh-cargo-registry` volume remains shared.
Linux verification from a linked worktree mounts the shared Git directory
read-only so repository checks can resolve the worktree's Git metadata.

Each worktree gets its own Cargo target directory by default. Keep that
separation when overriding `CARGO_TARGET_DIR` for Linux qualification.
Every checkout mounts at `/work` inside the container. When two checkouts
also share a target directory, Cargo can consider the first checkout's
binary fresh for the second if the second source has an older timestamp.
A successful build can then run the wrong binary.

The ignored Rust `date --set` cases and the ignored BTRFS reflink test change
host-like kernel state.
The isolated QEMU guest has no network or host devices. x86 uses a 2020 CMOS
clock and ARM uses accelerated virt with PL031. A fresh 256-bit nonce links boot
arguments and environment. The tests also check QEMU identity and guest root.
Stage GNU parity tools inside that guest. The native `date --set` cases
expect the refusal an unprivileged runner gets. The uutils harness launcher
removes `CAP_SYS_TIME` before each applet starts, so these cases run safely
as root on any Linux host.

The traceroute source-route cases require `CAP_NET_RAW` and loopback-only
networking. The two infinite `/dev/zero` split cases run in a separate
container with a 0.01 CPU quota and a 1 GiB memory limit. The preceding Linux
stage builds the selected optimized XSH product. The limited container invokes
that product directly. Its driver waits for the child to open the device, then
kills and reaps it. The ordinary gate runs this bounded case separately.

### Block-device dd regression

After preparing the verification products, run the two block-device cases in a
separate privileged container. The fixture creates a 4 KiB loop device and
refuses to replace an existing `/dev/sda1`. It checks failed and valid skips for
stdin and named inputs, with and without conversion. Cleanup removes its node,
detaches its loop device and deletes its image, including after a test failure.
No physical disk is used.

```sh
mkdir -p .work/tmp/dd-block
docker run --rm --init --privileged --network none --cpus=2 --memory=2g \
  -v "$PWD:/work:ro" -v "$PWD/target/linux-test:/work/target:ro" \
  -v "$PWD/.work/tmp/dd-block:/scratch" -w /work -e TMPDIR=/scratch xsh-test \
  /bin/bash dev/campaign/dd-block-fixture.sh \
  target/x86_64-unknown-linux-musl/verification/xsht \
  target/x86_64-unknown-linux-musl/verification/xsh
```

## Archive and compression

The XSH-57 implementation was tested on Linux through `018abadc7` and a later
list-budget follow-up. The `test-archive-*` and `test-root-mutation` cases
covered malformed and truncated inputs, limits, path confinement, publication,
cancellation, non-UTF-8 paths and streaming. Native coverage is in
`tests/xsh/stdlib/archive.xsh`. The interoperability fixtures read BusyBox tar,
Python tar and zip, Info-ZIP and cpio archives; BusyBox tar, Python tar and
cpio read archives made by XSH. These historical results do not qualify later
source.

On macOS arm64 (m1-max, 2026-11-20) the `xsh-archive` extract, rooted,
publication and interrupted suites, `xsh-root`'s security and mutation suites
and `runtime::root_install` pass natively. That run found that a FIFO extracted
with exact modes lost its group and other write bits to the umask, and the
mode is now applied after creation as on Linux. Tree transfer (`xsh-root`'s
`transfer` module and its journal) needs Linux and fails with `Unsupported`
elsewhere. On Linux,
root extraction applies non-zero uid and gid and creates character and block
devices and FIFOs with their archived modes, including set-id bits; the device
numbers, kinds, ownership and modes match GNU tar and bsdtar. Unprivileged
extraction ignores ownership by default and reports refused ownership changes.
CPIO hard-link sets are unsupported. Old GNU and pax 1.0 sparse TAR members
extract with their holes expanded; other `GNU.sparse.*` pax versions are
refused, and XSH never extracts a sparse member as its compacted bytes.

For the root reference fixture, create an empty writable directory and run
`dev/reference/archive-root.sh DIRECTORY`. Run the `rooted` Rust tests as root
in the pinned Linux image with `XSH_ARCHIVE_ROOT_FIXTURE` set to the mounted
fixture directory. Run the unprivileged test as a non-root user as well. The
fixture contains device nodes; do not open them.

`crates/xsh-archive/tests/interop.rs` runs GNU tar 1.35 and bsdtar 3.8 (the
`tar` and `libarchive-tools` packages of the `xsh-oracle` image, started through
`dev/reference/oracle.sh` with no network) in both directions. The reference
tools write ustar, GNU, old GNU, pax and v7 archives (bsdtar: ustar, pax, GNU
and v7) with hard links, symbolic links, a FIFO, set-id and private modes,
non-UTF-8 and non-ASCII names, and names and link targets over 100 bytes; XSH
must report mode, mtime, uid, gid, link target and kind exactly, and its
extracted tree must match the source tree. XSH writes plain, gzip, bzip2, xz,
zstd and lzma tars that both tools extract to the same tree (same files, modes,
links, contents) and list with owner 0/0 and mtime 0. XSH archives hard-linked
files as independent regular files. bsdtar drops the set-id bit when it extracts
as an unprivileged user, so the extracted-tree comparison normalizes that bit and
the listings check it. The tests skip with a stderr line when the image is
absent or lacks the two tools; a stale `xsh-oracle` image needs deleting so
`oracle.sh` rebuilds it with them. Run them with
`cargo test -p xsh-archive --test interop` (`XSH_ORACLE_IMAGE` selects another
image name). On x86_64 Linux: 3 passed, 0 skipped.

Publication is atomic and not durable. `publication.rs` observes the
destination from a second thread while `create` and `extract` run: a created
archive or an extracted tree is visible only complete, and only staging names
beginning `.xsh-archive-` appear beside it. Neither operation calls `fsync`;
a caller that needs the result to survive a crash calls `fs.fsync` on the
output and on its parent directory. Merging into an existing directory can
publish some entries before a conflict.

The XZ reader passes the workspace limit to the decoder (`liblzma` memlimit),
which checks it for the first block, every later block and every concatenated
member, including filter state; integrity checks the decoder cannot verify are
rejected. The `files.rs` cases cover later members, later blocks, filter chains
with trailing data and an unknown check, and a source I/O error is not reported
as a limit.

## Syslog receiver

`core/tests/test-syslog-*.xsh` cover `syslogd` and its libraries. The parser,
renderer and limiter files are pure native tests. `test-syslog-service.xsh`
starts the real service the way a supervisor does (a readiness descriptor, one
append-only log for stdout and stderr, signals to stop it) with the socket under
a test directory, so it needs no namespace. Its senders are XSH, including
`core/tests/support/syslog_sender.xsh` for floods, numbered or piped
datagrams, and datagrams that carry descriptors.
`test-syslog-libc.xsh` builds `core/tests/support/syslog_client.c` with
the image's `clang-23` (`CC` overrides) and runs it against the service inside
new user and mount namespaces whose `/dev` is a private tmpfs, because
`syslog(3)` hard-codes `/dev/log` and the host already has one. The test
creates no device nodes: it bind-mounts `null`, `zero`, `full`, `random`,
`urandom` and `tty` into the tmpfs first. A kernel that refuses unprivileged
user namespaces skips those cases with a named reason, as in the unprivileged
`gate` container; the privileged lane runs them all. The case that runs clients
as three uids (1001 to 1003) needs real root and skips otherwise. Run the full
set the privileged way, with `PRODUCTS` the directory of the built `xsht` and `xsh`:

```sh
docker run --rm --privileged -v "$PWD":/work -w /work xsh-test sh -c \
  'for f in core/tests/test-syslog-*.xsh; do PRODUCTS/xsht test "$f"; done'
```

Result on x86_64 (this work): kmsg 7, kmsg-device 1 (needs a readable
`/dev/kmsg`), libc 7, limit 14, parse 14, render 13, service 23, 79 passed,
0 skipped. On the unprivileged host (`unshare -Urm` works) the libc file passes 6
and skips the uid case, and the kmsg-device file skips.

Facts the tests established about the platform:

- musl `syslog(3)` opens a blocking `SOCK_DGRAM` socket (`strace` shows
  `socket(AF_UNIX, SOCK_DGRAM|SOCK_CLOEXEC)`), and glibc 2.41 does too. A
  stalled receiver therefore blocks every logging program instead of losing
  messages; `test_a_stalled_receiver_blocks_a_musl_client_which_then_loses_nothing`
  holds the service with `SIGSTOP` and shows the client blocked and then
  delivering all 150 messages. `syslogd` drains its socket before it ever waits
  on output for that reason, and drops a record when stdout is not writable
  instead of waiting.
- The queue of an `AF_UNIX` datagram socket holds `net.unix.max_dgram_qlen`
  datagrams, 10 on the test host, and `SO_RCVBUF` does not raise it. A
  nonblocking sender that outruns the receiver sees `EAGAIN` and the receiver
  sees nothing, so kernel loss is reported as `kernel_loss=unobservable`, never
  as a count.
- `SCM_RIGHTS` carries at most 253 descriptors per message. With 4096 bytes of
  control buffer all of them are received and closed; under `RLIMIT_NOFILE`
  exhaustion the kernel installs the ones that fit and sets `MSG_CTRUNC`, and
  the descriptor count of the service is identical before and after 10 000
  messages carrying descriptors.
- Output to a pipe: every line is under 4096 bytes (`PIPE_BUF`), the service
  writes and flushes one line at a time and checks `POLLOUT` before each, so a
  full pipe drops and counts records rather than blocking, and `SIGTERM` still
  stops the service.

### Kernel messages

`syslogd --kmsg /dev/kmsg` also reads kernel records. The reader opens the device
nonblocking and seeks to its end, so only messages logged after the start are
read (the ring buffer is not replayed). `EPIPE` means the reader fell behind the
ring: it is reported as `event=kmsg-overrun` and the next read continues at the
oldest record held, so the `kseq` numbers jump visibly. The record parser, the
overrun and empty-queue classification and the one-record-per-read drain are
native tests over a datagram socket, which also returns one whole record per
read. The tests never write to `/dev/kmsg`. One manual probe against the real
device, in a privileged container, appended two lines to the host ring buffer
(`printf '<5>syslogd kmsg probe one\n' > /dev/kmsg`, then a second) and showed
them as `source=kmsg` records with the kernel's own `kseq` and `ktime_us`,
alongside two unrelated kernel lines that arrived meanwhile.

### glibc client (one-off, not a gate case)

The image has no glibc userland, so a real glibc client runs in a disposable
container that shares only the socket. With the service running on the host or
in `xsh-test` at `$G/dev/log` (directory `0755`):

```sh
docker run --rm -v "$G/dev/log":/dev/log \
  -v "$PWD/core/tests/support/syslog_client.c":/client.c:ro debian:stable-slim sh -c \
  'apt-get update -qq && apt-get install -y -qq gcc libc6-dev &&
   gcc -O1 -o /tmp/c /client.c && /tmp/c basic && /tmp/c multiline &&
   /tmp/c count 50 && /tmp/c long'
```

Result with Debian glibc 2.41 on the x86_64 host: all 54 records arrived
(`facility=daemon severity=warning tag="cclient"`), the `long` message arrived
uncut by glibc and was cut by the service at 2048 bytes (`cut=3951`), and the
kernel pid in each record (6665) differed from the container's own pid in
`tag_pid` (513), which is the kernel credential crossing a pid namespace.

### Measurements

Verification build, one core of a loaded 32-core host (load 20 to 70), x86_64 musl:

| Measure | Result |
|---|---|
| Idle for 61 s | 0 voluntary context switches on either thread, 0 CPU ticks |
| Idle syscalls under `strace -f -c` | 3 `ppoll` calls in the whole run (startup) |
| `time.sleep(10s)` for comparison | 990 `clock_nanosleep` calls |
| Sustained intake | 3000 records accepted in about 3 s wall, 2.18 s CPU: about 0.73 ms CPU per record (parse, limit, render, write, flush) |
| Peak resident set | 38 MB (`VmHWM`) at idle and after the 3000 records |
| Open descriptors | 8 at idle and after the 3000 records; the flood test (4500 blocking sends and a 3000-datagram nonblocking burst) asserts fewer than 20 |
| Stop | `SIGTERM` during a flood: exit 0, socket removed, final counters printed within seconds |

Time-based figures are not gates and were taken on a busy host; the perf-gate
rule was not applied to them.
## DHCP client

The DHCP client tests run a pure suite on any host (`test-dhcp-wire`,
`-arp`, `-machine`, `-net`, `-store`, `-dns`, `-frame`, `-client`) and four
namespace suites. `test-dhcp-route-identity`, `test-dhcp-world` and
`test-dhcp-integration` create user, mount and network namespaces joined by a
veth pair and never touch the host's links, resolvers or clocks; they are
declared in the namespace group of `dev/gate_lane.xsh` and run by
`lane/namespace-native`, and a kernel that refuses the namespaces skips them
with the reason. `test-dhcp-reference` compares the client's wire library with
dnsmasq and a tcpdump capture of the same exchange, including dnsmasq's own
encoding of option 121. dnsmasq drops group privileges, which a user namespace
forbids, so that suite needs real root, has no gate lane, and runs in the Linux
test image (`Dockerfile.test` carries `dnsmasq` and `tcpdump`):

```sh
docker run --rm --privileged -v "$PWD":/work -w /work xsh-test \
  PRODUCTS/xsht test test-dhcp-
```

It skips where dnsmasq or real root is absent. The in-process fake world
(`core/tests/support/dhcp_fake.xsh`) is a test-only `ClientIo`; production
networking cannot be redirected to it.

Idle cost of a bound client (`test_a_bound_client_idles_without_polling_or_growth`,
lease 3600 s, 20 s window, verification build, x86_64): 0 CPU ticks, 0
voluntary and 0 involuntary context switches, 12 descriptors before and after,
2 threads, resident set about 58.6 MB and flat. After a silent server returned,
the first DISCOVER reached it 5.5 s after it started (the client was backing
off) and the ACK followed the REQUEST by 13 ms. The test bounds CPU, wakeups,
descriptors and memory generously and records nothing else.

### DHCP virtual machine qualification

`xinit/tests/fixtures/dhcp_vm_host.xsh` in the Laputa checkout boots a
disposable QEMU guest (KVM, 512 MiB, 2 CPUs) from an initramfs holding a
static musl `xsh` and the matching `core/` tree, with Laputa's Linux 7.2.9
installer kernel, and drives it over QMP. The guest side is
`dhcp_boot_guest.xsh` (init), `dhcp_clock_guest.xsh` (a bound 60 s lease
against the scripted server in a private network namespace, sampling the
monotonic, boot, wall and CMOS clocks every 100 ms) and `dhcp_network_guest.xsh`
(a virtio-net device behind QEMU's user-mode DHCP server). Run from the Laputa
root with `XSH_ROOT` holding `bin/xsh` and `core/`:

```sh
export XSH_MODULE_PATH=XSH_ROOT/core
HOST="xsh xinit/tests/fixtures/dhcp_vm_host.xsh XSH_ROOT KERNEL SCRATCH"
$HOST pause 45                        # QMP stop, 45 s, cont
$HOST pause 45 -cpu host,-kvmclock    # the same without the paravirtual clock
$HOST wall                            # guest wall clock steps +1 d, -2 d, +1 d
$HOST nic                             # carrier flap and device re-enumeration
```

Results, QEMU 11.1.2, KVM, one run each, host load average 24 to 40 on 32 CPUs
(perf gate deferred: host busy; the clock steps below are structural and do
not depend on load, the latencies carry at least the 20 ms polling interval):

| Run | Host stop to cont | Largest step between 100 ms samples: monotonic / boot / wall / RTC | Client |
|---|---|---|---|
| pause 20 s | 20.007 s | 104 / 103 / 104 ms / 20 s | renews at 30 s guest time as before; bound |
| pause 45 s | 45.007 s | 102 / 103 / 102 ms / 45 s | the same; bound |
| pause 80 s | 80.008 s | 103 / 103 / 103 ms / 81 s | the same, though the lease is only 60 s; bound |
| pause 45 s, `-cpu host,-kvmclock` | 45.007 s | 45061 / 45062 / 45061 ms / 46 s | resumes at the lease's expiry, withdraws it, discovers and binds again |
| wall steps | none | 105 / 105 / 172799899 ms / 1 s | T1 renewal 30.019 s after the REQUEST; never left bound |

What this shows, and what it does not:

- With QEMU's default paravirtual clock, a host `stop`/`cont` is invisible to
  the guest's `CLOCK_MONOTONIC`, `CLOCK_BOOTTIME` and `CLOCK_REALTIME`: none
  advanced by more than the sampling period. Only the CMOS clock, read with
  `linux.hwclock`, saw the pause, at one-second resolution. `CLOCK_BOOTTIME`
  counts time the guest kernel was suspended; it does not count time the
  hypervisor withheld the CPU while hiding it from the guest clock, so it
  cannot detect this pause. A lease that expired on a server outside the guest
  during such a pause is therefore noticed only when the next renewal or
  rebinding exchange fails or is refused.
- Without the paravirtual clock the guest keeps time from the TSC and all three
  clocks jump by the pause. `CLOCK_BOOTTIME` and `CLOCK_MONOTONIC` jumped alike
  (45062 and 45061 ms), so the boot clock the client uses for lease age
  treats such a jump as elapsed time, which is the right reading of a
  suspend, and cannot tell it from a pause. The client acted on it: an
  expired lease is withdrawn before any event is handled, and discovery began.
- Which of these a deployment gets depends on its hypervisor and clock
  configuration. The figures are for one QEMU, one kernel and one CPU model;
  nothing here shows that every backend excludes or includes a pause, and the
  client assumes neither.
- Wall-clock steps of one day forward and two days back moved no deadline: the
  largest monotonic and boot steps stayed at the sampling period and the T1
  renewal came at 30.019 s on the boot clock.

Network cases, one run (`nic`), guest boot clock, 20 ms polling:

| Event | Guest ms |
|---|---|
| link present, carrier up | 3133 |
| bound by the user-mode DHCP server (includes three ARP probes) | 10254 |
| carrier lost (QMP `set_link`) / client reports `no_link` | 12272 / 12293 |
| carrier back / `init_reboot` / bound | 15297 / 15318 / 15339 |
| device removed from the PCI bus (interface gone) | 17413 |
| device re-enumerated as a new interface (index 2 to 4) / bound | 18951 / 19017 |

The kernel has no PCI hotplug driver, so QMP `device_del` cannot reach the
guest; the guest removes and rescans the virtio-net device itself, which
destroys and recreates the interface and changes its index. Not covered here:
the scanner as PID 1, `logger`, log rotation and glibc clients belong to the
syslog and `xinit` work, and aarch64 guests are not claimed.

## Interactive parity

Use `-p xshi --lib` for the shell's units, `-p xshi --test stdlib_preparation` for
repeated-input preparation, and `-p xsh --test xshi_cli` for its command line.
The process tests start `xsh` through a link named `xshi`.
Linux runs use the pinned image.
History storage unit tests in `crates/xshi/src/interactive/history/tests.rs`
cover lock contention, failed writes and retries, reset, and torn log tails.
They do not establish crash or power-loss durability.

`cargo test -p xsh --test xshi_parity` drives the real
program through a kernel PTY and compares each scenario with
`tests/fixtures/interactive-parity/<os>/`; ordinary runs need no `ish` install.
Set `XSHI_PARITY_ISH_BIN` to an `ish` binary to replay the same scripts against
`ish` and fail on drift, and add `XSHI_PARITY_RECORD=1` to rewrite the goldens
from that binary. Recording and drift runs require a six-character short host
name; run them in a `--hostname sentry` container or under
`unshare --user --map-root-user --uts` with `hostname sentry`. Set
`XSHI_PARITY_FULL=1` to print the full transcript instead of the failure window.
The driver is `crates/xshi/tests/parity.rs`; scenarios are in
`crates/xshi/tests/parity/`.
`tests/fixtures/interactive-parity/<os>/known-gaps.txt` lists the scenarios where
`xshi` does not yet match `ish`; a listed scenario must still differ, so the
entry is removed in the change that closes the gap.

## What not to run

- Do not run formatters or autofixers in verification. Check-only forms are
  safe. The repository does not accept formatter-generated churn from tests.
- Avoid unfiltered `cargo test --profile verification --target "$TARGET"`.
  The root `runtime::coverage` test runs the full native suite.
- Do not run process tests in debug. They require verification or release
  products. Debug assertions run in the focused debug unit gates of
  `cargo dev gate`; the full contract runs library unit tests in its test
  profile.
- Do not run multiple full native suites at once. Bound ad-hoc probes and stop
  their child processes before the worktree is handed off.

## Flakes and skips

A flaky test is a bug. Fix its race or unstable assertion instead of retrying
it. Assert on rendered error text, not bare status numbers, because nested
process output can include PIDs and timestamps. Native skips must name the
missing platform, tool, privilege, or fixture condition. Rust tests that return
early for a missing capability count as passed, so use `--nocapture` to confirm
whether a privileged case ran.

The default native timeout is 120 seconds. Use `xsht test --timeout DURATION`
for a different limit; `0` or `none` disables it. Tests that need a longer
limit must request one with `test.timeout`.

## Coverage

`cargo dev coverage [--backend native|docker]` runs the combined Rust LLVM and
XSH API coverage workflow. Use the Docker backend outside the pinned test
image. `xsht test --cov` reports source coverage; add `--api` for API hits or
`--cov-json FILE` for JSON output. Coverage counts parsed executable
statements in every configured source file, including files no test loads.
`[coverage] exclude` removes files from that denominator.

## Benchmarking

Run benchmarks serially. A single timing is inconclusive. The registry is
available through `cargo dev bench --list`. `--tier edit` runs harness checks;
`--tier change` includes short comparative startup and standard-library cases;
`--tier scenario` adds longer diagnostics. Costs in the registry are estimates.
The `full` tier is manual-only and requires `--full`; no selector is an error.
Use `--workload NAME` repeatedly, `--area AREA`, or `--skip NAME` to narrow a
selection. Names and areas are separate namespaces; unknown or empty selections
fail. `--check` checks selected prerequisites without running workloads and
`--dry-run` prints commands without creating a run directory. For example:

```sh
cargo dev bench --list
cargo dev bench --check --tier change
cargo dev bench --dry-run --tier change
cargo dev bench --tier edit
cargo dev bench --workload consolidation-startup
```

Change measurements require the pinned `xsh-test` and comparative images, a
release musl product and generated comparative fixtures. Build the release
product in `Dockerfile.test` with the Linux target flags above and place it at
`target/bench-linux/x86_64-unknown-linux-musl/release/xsh`; alternatively set
`XSH_BENCH_BINARY` to its absolute path. Prepare fixtures as described in
[comparative workloads](../bench/consolidation/README.md). Each run writes a
dated `.work/bench/` directory, workload logs and a summary with selection,
status, host readiness and exclusions. Check `perf-gate-ready` before and
immediately after measurements; a busy host makes timing inconclusive. The
short standard-library run uses the same product on both sides and establishes
harness operation, not a regression verdict. Existing `--fast` allocation and
`--syscalls` diagnostic aliases remain available.

For the core text workloads, `xsh dev/performance/cli/core_bench.xsh -- --comparators --xsh XSH --repeats 5 --json RESULTS` compares XSH, native commands and standard-library Python. `--source-root ROOT` selects the XSH script checkout. `--window-lock PATH` serializes measured child executions.

For profile overhead, `xsh dev/performance/profile_bench.xsh -- --xsh XSH --xsht XSHT --repeats 5 --json RESULTS` runs the frozen registry and core cases. Add `--laputa ROOT` for the PM cases. Use a clean Laputa worktree so effect checks do not scan unrelated build outputs. `--list` lists cases, and repeat `--case NAME` to select them. Reports contain the first pair, measured pairs, medians, ranges and attribution status. Both commands validate output and working-directory effects for every run. Comparator reports record executable paths, Python version and locale. A native command whose output differs from the frozen oracle fails the run.

Instruction counts from the verification build are not shipping results: link-time
optimization already removes part of what an inlining change saves (one measured
2.55% there and 0.63% on the shipping build). Measure every frozen row, not a
selection: a 13-row subset hid a 2.3% JSON regression. Compare allocator peaks
rather than peak RSS for retention probes, since RSS moves with the binary's
page-cache state.

### Benchmark coverage and limitations

| Outcome | Workload and oracle | Metric and attribution |
| --- | --- | --- |
| Startup | comparative `startup`, exact stdout, status and unchanged effects | fresh-process wall time; `xsht runtime-stats` for XSH phases |
| Script throughput | standard-library frozen scripts, reference/candidate output and effect parity | paired wall samples; phase statistics and CPU profiles |
| Process spawn and pipelines | comparative `spawn` and `pipeline`, fixed output and effects | wall time including helpers; `xsht trace --syscalls` for helper activity |
| Tree memory | `tree-memory`, 16 pipeline outputs and zero status | median cgroup v2 `memory.peak` of five fresh containers after a discarded warm-up, including the workload tree and Python driver |
| Check and lint | `tooling-check` and `tooling-lint`, six fixed `core/lib` and `core/tests` files, zero findings | median of 21 serial corpus wall times after five discarded passes, and files per second |
| Artifact size | `artifact-size`, all three nonempty ELF release products | total unstripped bytes, with individual product sizes |

The new workloads use the image pinned in `dev/images.lock`. They record the source commit and dirty state, binary SHA-256
identities, readiness checks, oracle and metric in `.work/bench/`. A result is
within budget or a regression only when both readiness checks succeed and an
anchor exists for the same host; otherwise it is inconclusive. Capture anchors on a quiet host
with clean source and the release products built as above:

```sh
cargo dev bench --workload tree-memory --workload tooling-check --workload tooling-lint --workload artifact-size --write-anchors
```

This writes `dev/performance/anchors.json` with each value, a tolerance of
three times the samples' relative median absolute deviation (at least 5%),
commit, host and date. A fresh container is charged for the file pages it
faults first, so the warm-up keeps the binary and image pages out of the
measured memory peaks. The timings use warm filesystem caches and a fixed subset,
not the full repository. The memory peak includes the driver and container
charges, and is not an allocation profile. Artifact sizes are unstripped
release products and must be compared with like builds; the records in
[release engineering](RELENG.md#size-record) use stripped products.

The comparative workloads use synthetic fixtures and warm filesystem caches;
parity precedes each timed sample. Their process CPU and peak RSS are charged to
the waited leader, not a simultaneous process-tree peak. The standard-library
runner interleaves its sides. Its delta is the median of paired round-median
differences; spread is the sum of the reference and candidate round MADs. The
existing budget is unchanged. A delta more than one spread above the budget
is a regression, and a delta at least one spread below it passes. Anything
between, or fewer than five rounds, is inconclusive. Here k = 1 and N = 5:
one combined MAD avoids claiming differences within the observed variation,
and five rounds give a minimally useful robust spread estimate. This is a
heuristic, not a confidence interval. Host contention can still invalidate a
result. `passed` and `performance_passed` are null for inconclusive results;
`failed` lists regressions or parity failures, and `inconclusive` lists unresolved
workloads. Non-observation runs exit 2 when inconclusive without failures. Runtime statistics exclude descendants and add observer
overhead. Use profiling and syscall tracing separately from timing. Instrumented
results cannot be compared directly to uninstrumented timings. Retained
historical reports identify their own inputs and do not establish a current
baseline. Prepare the image and fixtures before checking; the runner checks
observable parity but cannot independently establish that a provided binary
was built from the named source.

### Profiling

Build `xsh` and `xsht` with the verification profile's optimization settings,
DWARF line tables and Rust frame pointers. The build has its own target
directory, so its Rust flags cannot invalidate verification or release
artifacts. On Linux x86_64, run:

```sh
cargo dev profile
PROFILING_BIN="$PWD/.work/tmp/profiling-target/x86_64-unknown-linux-musl/profiling"
perf record --call-graph fp -o .work/tmp/xsht-perf.data -- "$PROFILING_BIN/xsht" check core/lib/awk.xsh
perf report --stdio -i .work/tmp/xsht-perf.data
```

The profile command also accepts the other supported Linux target through
`cargo dev profile --target aarch64-unknown-linux-musl`; use that target's
triple in `PROFILING_BIN` when running on a matching host. To render an SVG
flamegraph from the recorded call chains:

```sh
perf script -i .work/tmp/xsht-perf.data > .work/tmp/xsht-perf.script
xsh showcase/perf-collapse.xsh -- .work/tmp/xsht-perf.script > .work/tmp/xsht-perf.folded
xsh showcase/flamegraph.xsh -- .work/tmp/xsht-perf.folded > .work/tmp/xsht-perf.svg
```

For attribution, run each tool separately on the same representative workload,
never together with a measured sample. Replace `SCRIPT` with the workload and
use the profiling binary above:

```sh
perf record -g --inherit -o .work/tmp/tree-perf.data -- "$PROFILING_BIN/xsh" SCRIPT
valgrind --tool=massif --trace-children=yes --massif-out-file=.work/tmp/massif.%p "$PROFILING_BIN/xsh" SCRIPT
strace -f -c "$PROFILING_BIN/xsh" SCRIPT
```

`perf` samples CPU across inherited child processes and adds sampling overhead;
inspect with `perf report -i .work/tmp/tree-perf.data`. Massif attributes heap
allocations per process, including traced children, and adds substantial
instrumentation overhead; inspect each file with `ms_print`. It is not a
simultaneous tree-wide memory peak. `strace` counts syscalls across the tree and
adds syscall tracing overhead. None of these instrumented runs is a timing
sample.

### Profile btop

`dev/perf/btop-profile.xsh` is an in-process Linux workload. Run it with the
release `xsh` built from the revision under test, and require `perf-gate-ready`
to pass before and after the run; the script does not check readiness itself.
It fails when a run's p95 frame time exceeds 250 ms or the 1k-to-2k
process-join median ratio exceeds 3.0.

On 2026-11-14, release `8f47aa773` in pinned Linux image `3564b3d70fac`
passed five runs of twenty preloaded 1,000-process frames at 120 by 40, seed
424242. Per-run p95 ranged from 117.17 to 126.18 ms (median 123.75 ms);
the profile now enforces 250 ms. Every pre- and post-readiness check passed.
The measured region covers model, render and diff, with collection and fixture
setup outside it. Whole-profile peak RSS was 182,596–183,788 KiB per process;
the 1k-to-2k process-join median ratios were 1.97–2.01. Evidence is under
`.work/tmp/resume-btop/`. These are absolute qualification results, not a
comparison with the earlier unqualified measurements.

Only this Linux x86_64 release profile is qualified. Linux ARM64 is not
qualified, and live battery readings are tested only with fixtures.

### Read process CPU and memory figures

`btop_process_report.subtree` agrees with
[ptop](https://github.com/trentas/ptop) v1.19.0 when both sample one frozen process tree: resident
bytes are equal, and CPU time differs by at most one 10 ms clock tick for each process, plus the
jitter in ptop's half-second samples. The figures differ in these ways:

- A CPU percentage divides by the change in `/proc/stat` over all CPUs, as btop does; ptop divides by
  elapsed time. In a virtual machine whose host takes CPU time, `/proc/stat` advances faster than the
  clock and the XSH percentage is lower. `cpu_percent` is a share of all CPUs, `cpu_percent_per_core`
  is on ptop's scale, and both are rounded to a tenth.
- A subtree total covers the processes alive at the second sample. A process that ended in the interval
  adds nothing, and one that started in it makes the CPU total `unavailable`. To charge every
  descendant, measure the command with `core/workload.xsh`, which reads its cgroup.
- `ptop --cgroup` counts scheduler time for a whole tree but misses the first time slice of each new
  thread, so a tree of short commands can read low. In a virtual machine it also counts time the host
  took. It has no memory reading for a tree.

## Generated docs

`make docs` regenerates `docs/SPEC.md`, `docs/user-tour.md`,
`docs/getting-started.md`, `docs/agent-context.md`, and the
[Rust](rust-porting-guide.md), [shell](shell-porting-guide.md), [Python](python-porting-guide.md) and
[TypeScript](typescript-porting-guide.md) porting guides, with the
[Python cases](python-porting-cases.md), from `docs/templates/`,
the snippets under `docs/snippets/` (`tour`, `spec`, and `guide`), and the
diagnostic and API sources. There is no generated reference: `xsht api`,
`xsht help` and `xsht lint --list` answer from the code, and the grammar is
`formal/Xsh/Syntax/Grammar/Productions.lean`. Edit the inputs, then run `make docs`. `make docs-check`
renders into memory and checks the XSH snippets and tour project. Do not edit
generated output directly.

`docs/user-tour.html` is rendered from `docs/user-tour.md` by
`dev/tour_html.xsh`; its renderer accepts only the Markdown constructs used by
the tour. Update the renderer in the same change when the tour needs a new
construct.

### Test timing records

Every `cargo dev test linux` run records its timings under
`.work/test-records/latest`: libtest output with per-test `--report-time`
durations for each Cargo test binary in `cargo/`, and the native suite's
`--events-jsonl` stream in `native-events.jsonl`. A new full run replaces the
directory. Rank the latest run with:

```sh
cargo dev test-health            # print rankings
cargo dev test-health --record   # also write bench/test-suite-health-YYYY-MM-DD.json
```

`dev/performance/cli/rank.xsh` ranks any recorded native event stream or Cargo
timing file directly, for example a bounded native run:

```sh
xsht test --jobs 8 --events-jsonl .work/tmp/native.jsonl core/tests/test-uu-sort-
xsh dev/performance/cli/rank.xsh -- .work/tmp/native.jsonl
```

The native run start records its worker count, and each case start records a
zero-based worker and nanoseconds since the run started. File time is the sum
of case durations; file span runs from its first case start to its last case
end. Worker idle includes setup, scheduling and teardown outside case
durations. The tail lists the last case starts and the last case to finish,
which is the suite's critical path. Unstarted cases have no schedule and are
omitted. Cargo binaries record through `dev/cargo_test_runner.sh` when
`XSH_CARGO_TIMINGS_DIR` names a writable directory: the harness output stays
readable and also goes to one file per binary, with `<N.NNNs>` after each test.
Ignored tests have no duration. Gate Cargo runs request the same timings in
their scratch event streams.

### Suite health

The suite is part of the product: its wall time decides how often the full
contract runs, and a test that costs far more than the defect it can catch
crowds out tests that would catch more. Keep it measured and audited.

**Records.** After a full contract run that is meant to stand as evidence, run
`cargo dev test-health --record` and commit the dated
`bench/test-suite-health-*.json` with the change it measures. Its label is the
commit the full run measured, which the run records beside its timings; each record keeps the native wall time, case-time sum, worker
idle, the slowest files and cases, the tail, and each Cargo binary's slowest
tests. Compare against the previous record before claiming a speedup or
accepting a regression, and note the host load: rankings stay useful under
load, absolute times do not.

**Current record.** `bench/test-suite-health-2026-11-17.json` measured
`c3789a0a0` on the 32-thread x86_64 host with warm build caches. The full
contract passed in 1,374 s, against 3,158 s for the serial contract at
`00ae86faa` with a cold build. The `xsht` integration stage fell from 1,875 s to
354 s, mostly from deleting the desugared-corpus test and bounding the
lint-format corpus work; the privileged stage from 183 s to 3 s by running its
root-only tests from the ordinary build; the native suite ran 15,480 passed and
174 skipped in 831 s of wall time with 12,616 s of case time (17,137 s before
the audit). Its 16 workers were 94 to 96% busy, so the suite is now bound by
total work rather than by its tail; its single longest case is
`test_gnu_sort_sort_buffer_size_log` at 341 s (XSH-97), and per-process
checking of large applet scripts dominates the remaining case time; a
cross-process program cache was measured and declined; see the
[design decision](DESIGN.md#persistence-boundaries).
Library unit tests in the verification profile took about as long to compile
as the debug build they replaced, so that change removed a second dependency
build but no wall time.

**Cost rules.** These make a test a suspect, to be judged, not deleted:

- a native case of 30 s or more, or a native file whose case time exceeds 2% of
  the suite's case-time sum;
- a Rust test that libtest reports running for over 60 s, or a Cargo binary
  whose case time exceeds 10% of the full contract's wall time;
- any test in the ordinary contract that re-runs the native corpus, re-checks
  or reformats the whole repository, or copies the workspace; such checks
  belong in a Scenario gate case unless their unique coverage is named;
- a test that waits out a real timeout or sleep instead of a short limit or an
  injected clock, or that spawns one process per row where one invocation would
  cover the rows.

A new test that crosses a rule names, in its commit, the defect it catches that
no cheaper test catches.

**Audit procedure.** Rank the latest record. For each suspect in the top of the
case-time and tail rankings, read the test, its fixtures and the code under
test, and decide:

1. What it asserts and which plausible defect it detects.
2. Whether a cheaper test at the same boundary already detects it; name it.
3. Where the time goes: real work in the code under test, per-process startup
   and checking, oversized inputs, repetitions, or waiting.
4. A disposition: **Retain**; **Fix** execution drag without changing what is
   checked (batch invocations, smaller inputs that still cross the boundary
   being tested, short limits, in-process calls); **Consolidate** duplicated
   coverage into the outermost test that pins it; or **Delete** only with a
   named cheaper test covering the same contract. Missing evidence means not
   ready to delete; a slow test is not deletable for being slow.
5. Cost that comes from slow product code is a product finding: file it in
   `work/tickets/` instead of shrinking the test around it.

Reducing a recorded upstream conformance log to a sample, or moving a check out
of the ordinary contract, changes what the suite proves and needs the owner's
decision.

**When to audit.** When a full contract run regresses by more than 10% against
the last record, when a new file enters the top ten by case time, and at each
roadmap milestone.

## Linux test image lock

`dev/images.lock` contains the published image reference and the SHA-256 of
its `Dockerfile.test`, on separate lines. The all-zero digest is a placeholder
until the image is published. Consumers reject a stale Dockerfile hash.

To rebuild and repin, select a multi-platform Docker buildx builder and run
`cargo dev image build`. This produces `.work/test-image.oci`. The publisher
publishes that layout, replaces the placeholder with the published index digest,
and updates the second line with `sha256sum Dockerfile.test`. Do not repin
the Dockerfile hash to an image built from different contents. The image digest
fixes the installed Alpine packages. A rebuild can resolve newer package revisions.
A rootless executor on the VFS storage driver ran out of space unpacking this
image. Use a host that already has the image rather than retry the pull or replace
the pin.
For local troubleshooting, `XSH_TEST_IMAGE` selects an already loaded image;
`XSH_TEST_IMAGE_BUILD=1` explicitly builds a local image.
