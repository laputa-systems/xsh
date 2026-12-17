# Comparative glue workloads

These are reduced, fixed workloads from Laputa at the commit in
`versions.lock.json`. They measure interpreter and glue costs; they are not
package builds or a claim about language optimality. Results have no pass/fail
performance threshold. Parity is checked before timing; reports record the measured commit and dirty state.

| Workload | Laputa source | Fixed observable contract |
| --- | --- | --- |
| startup | `pm.xsh` entry point | Fresh process loads a minimal script and prints `ready\n`. No import graph or package work. |
| spawn | `pm/proof.xsh` process orchestration | 128 sequential external `/usr/bin/printf` calls, printing `probe 0` through `probe 127`. No shell builtin substitutes for the child. |
| pipeline | `packages/libcap/PKGBUILD.xsh` capability name generator | Read 9,633,792 ASCII bytes, select the exact define pattern, lowercase names, preserve digit spelling, print 16,384 rows in source order. |
| directory | `pm/generation.xsh` overlay traversal | Include hidden and ignored entries, globally sort relative paths, classify file/dir/link, never follow links. Spaces, glob characters, dangling links, and a directory cycle are fixtures. |
| json | `pm/remote.xsh` replace/append/name sort | Parse 2,049 records, replace both occurrences of one name, append a new name, sort, emit compact JSON with fixed field order. |

The text pattern is
`^#define[ \t]+(CAP_[A-Z0-9_]+)[ \t]+([0-9]+)[ \t]*$` on ASCII LF lines.
JSON names are ASCII identifiers and versions are integers. Directory names
exclude tabs and newlines. These restrictions are shared input contracts,
not claims about general filename or JSON behavior. Fixtures and expected
stdout are generated deterministically by `dev/performance/consolidation-fixtures.xsh`; every file hash,
mode, directory, and link target is checked against its manifest.
The manifest itself must match its committed hash in `versions.lock.json`.

The seven pinned tools run the same contracts. The workload scripts in `python/` are the Python comparator and stay Python. An explicitly selected Bun executable adds an eighth comparator. Bash and dash share POSIX source.
Their text workload uses the image's GNU awk; their JSON workload explicitly
starts the shared Python implementation. POSIX directory enumeration and
sorting use image `find` and `sort`, with checked intermediate files removed
before exit. YSH and Elvish also use image `find`; YSH sorts JSON names with
image `sort`. Other parsing/transformation stays in each language. Helpers
are part of the timed command and their executable hashes are recorded.

The overlay starts from the published immutable `Dockerfile.test` image digest and adds the
other pinned tool versions. URLs, SHA-256 pins, and architecture choices live
in `sources.lock.json`. Benchmark metadata and base images remain in
`versions.lock.json`. The overlay does not mutate its base image.

Prepare inputs and the overlay under ignored `.work/`. Set `TMPDIR` there for
any temporary files:

```sh
mkdir -p .work/tmp .work/consolidation
export TMPDIR="$PWD/.work/tmp"
cargo dev build
target/debug/xsh dev/performance/consolidation-fixtures.xsh -- .work/consolidation/comparative-fixtures
target/debug/xsh dev/performance/consolidation-prepare.xsh -- .work/consolidation/comparative-overlay --build
```

Before creating `.work/`, make sure it is ignored through `.git/info/exclude`.

Coordinate the machine compiler queue before `--build`. Preparation builds
dash with `make -j2`, then Oils with its sequential optimized build; both
use the existing image compiler and libraries. BuildKit limits the overlay
build to four CPU-equivalents and 8 GiB, and the preparation receipt records
those limits. For an internal ARM run,
pass `--arch arm64 --base-image sha256:THE_ARM_DOCKERFILE_TEST_IMAGE_ID` and
use a separate overlay tag. For the pinned published image, preparation pulls it when absent. The result records the base reference, local base image ID, and overlay ID.

Check the host orchestration and all 35 observable cases:

```sh
target/debug/xsht test test-consolidation
target/debug/xsh dev/performance/consolidation-run.xsh -- --image xsh-comparative:consolidation \
  --xsh /absolute/release/xsh --fixtures .work/consolidation/comparative-fixtures \
  --output .work/consolidation/parity.json --scratch .work/consolidation/parity-scratch \
  --source-commit FULL_SOURCE_COMMIT
```

To include Bun, add `--bun /absolute/path/to/bun --bun-sha256 SHA256` to the
runner command. The runner checks the digest before launch and inside the
container, then records the Bun version and digest. Bun measurement requires
parity for all five workloads before any timed sample.
To select a smaller cohort, repeat `--tool`, such as `--tool xsh --tool bun`.
When Bun is supplied, the cohort must include XSH and Bun. Without `--tool`,
the runner retains all existing comparators.

The quiet Linux x86_64 run in commit `af6f69593` retains all 1,620 timing and 45 RSS observations for the initial Bun and XSH comparison. The December 4 directory rerun covers UTF-8 ordering across Unicode planes. The commit titled `test(perf): qualify the corrected bun directory comparator` contains the exact command and full sample file for that run.

The runner uses one unprivileged, read-only, network-disabled container.
Inputs are read-only; output and per-tool scratch are writable. It requires
exact stdout, empty stderr, status zero, no timeout, and unchanged scratch before
measuring. Failures stop the run and retain raw observations. Process-group
timeouts kill descendants and scratch is removed on exit. The runner pins one
allowed host CPU, disables swap, and limits memory to 4 GiB.

For measurement, require `perf-gate-ready` to exit 0, then add
`--measure`. Run `perf-gate-ready -1`
immediately afterward and discard results if it fails. A busy host defers the
timing gate. Parity always runs first. One warmup
per tool/workload precedes three rounds of 30 fresh process samples per tool,
or 60 for startup. Filesystem caches are warm. Tools rotate cyclically across forward and reversed sample pairs, with round offsets. Each workload runs
serially; other test/build lanes must be idle during measurement.

The runner's monotonic clock measures process creation through stdout and stderr capture.
Fixture preparation and report writes are outside the interval. Reports retain
raw samples and tool, script, helper, image, fixture, and source identities.
Summaries report pooled medians, median absolute deviation, and round medians.
Timed rows also record `cpu_ns` (child user plus system CPU, including waited
descendants) and `status_max_rss_bytes` (raw wait peak that can include the
Linux runner's high-water mark). Do not rank tools by the latter. Three
separate fresh-process runs per tool and workload record comparable peak
RSS. The image’s `/usr/bin/time` runs each workload as a child and reports its peak.
The reported peak is not aggregate process-tree RSS.
Keep complete reports with final measurements.

The separate XSH performance cohort uses 4,096- and 8,192-row shapes from the
same fixture generator. [`dev/performance/README.md`](../../dev/performance/README.md)
owns its measurement policy. Scaled fixtures do not replace the pinned inputs
to this seven-tool comparison.
