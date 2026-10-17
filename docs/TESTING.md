# Testing

Choose the narrowest useful command first, then run the broader gate for the
area touched. This file owns the gate commands; architecture and invariants are
in `docs/ARCHITECTURE.md`.

`cargo dev gate --batch` also runs the source-bound consolidation ratchet.
Structural measures remain within their baseline while source totals are
advisory; its provenance and ownership are documented in the
[consolidation campaign](../dev/consolidation/CAMPAIGN.md).

## Native tests first

Use native XSH tests for language and command behavior. Use Rust tests for
host boundaries the native harness cannot reach, such as PTYs, privileges,
allocation accounting, and small-stack limits. When a Rust test needs XSH
source, invoke a disk-backed native test unless the Rust API must inspect or
construct the source.

| Suite | Location |
|---|---|
| native XSH | `tests/xsh`, `core/tests`, `dev/tests`, `showcase/tests` (the `test_roots` in `xsht-config.ini`) |
| root integration | `tests/integration.rs` aggregates `tests/grammar.rs`, `tests/sema.rs`, `tests/runtime/`, `tests/cli.rs`, and the other root suites |
| separate root targets | `tests/ambient_fs_policy.rs`, `tests/symbol_plateau.rs`, `tests/core_compat_boundaries.rs`, `tests/core_compat_extra.rs` (core applet descriptors, PTYs and child lifecycles), `tests/linux_priv.rs` (`linux-priv-tests` feature), `core_compat_extra_privileged` (same core applet source with privileged cases enabled) |
| tooling and syntax | `crates/xsht/tests/` (`integration`, `profile_parity`, syntax, grammar, examples, and formatter bridge tests) |
| interactive | `crates/xshi/src/interactive/` units and `crates/xshi/tests/` (`laputa-asterinas` feature) |
| fixtures | `tests/fixtures/{syntax,sema,runtime,fmt,frontend-indexed}` |

## Finding tests

Repository tests inherit the `module_path` roots in `xsht-config.ini`, including
`core` for `lib.*` imports in temporary child scripts. An ambient
`XSH_MODULE_PATH` override is unnecessary for the repository suite.

- `xsht test --list FILTER` lists matching native tests. `FILTER` is a path
  prefix (`tests/xsh/stdlib`) or a test-name substring (`map_iteration`);
  `--exact PATH::TEST_NAME` selects one test and requires a filter even with
  `--list`. `xsht test --list --exact PATH::TEST_NAME` succeeds with no output
  when unmatched; executing `xsht test --exact PATH::TEST_NAME` exits 2 and
  reports `xsht: no native tests matched exact filter: PATH::TEST_NAME`.
- Native test files are named for the feature (`tests/xsh/retry.xsh`) or the
  module (`tests/xsh/stdlib/json.xsh`); applet, automation, and showcase
  tests are named `test-` plus the program name in the sibling `tests/`
  directory (`core/tests/test-pstree.xsh`).
- `xsht grep` and ordinary text search over `tests/` find existing coverage for a
  symbol or diagnostic code. Rust test names are filterable substrings, for
  example `cargo test --profile verification --target "$TARGET" --test integration runtime::process::`.

## Gates

Run process and native suites with the optimized `verification` profile. It
uses no LTO and 64 codegen units to shorten rebuilds. Debug `--lib` tests retain
checks compiled only under debug assertions; release is reserved for final
verification and performance measurements. `xsht` runs its sibling `xsh`.
Set `TARGET` for direct commands, or use `cargo dev gate` to select
target-correct commands:

```sh
export TARGET=x86_64-unknown-linux-musl
cargo build --profile verification --target "$TARGET" -p xsh --bins -p xsht --bin xsht
target/$TARGET/verification/xsht test tests/xsh/retry.xsh            # one file
target/$TARGET/verification/xsht test --exact tests/xsh/retry.xsh::test_retry_repeats_until_attempt_succeeds
target/$TARGET/verification/xsht test                                 # full native suite
```

The root integration harness uses `xsh`, `xsht`, and `xshi` from the same
Cargo target and profile. The canonical `cargo dev gate` path builds these
products before running tests. For a manual focused root test, build them once
for the selected target and test profile, then run the filter:

```sh
cargo build --locked --profile verification --target "$TARGET" \
  --bins -p xsh -p xsht -p xshi
cargo test --locked --profile verification --target "$TARGET" \
  -p xsh --test integration runtime::modules::native_xsh_core_dns_clients \
  -- --exact --nocapture
```

Process tests accept only verification and release binaries. Every Rust test target that spawns `xsh`,
`xsht`, `xshi`, `xsh-fuzz`, or `xsh-test-helper` resolves it through
`test_bin!` (`tests/test_binary.rs`), which fails with the verification command
when Cargo built the test, and so the binary, in an unsupported profile. Run those
targets with `cargo test --profile verification --target "$TARGET"`; Cargo builds their binaries in
`target/$TARGET/verification`. Unit tests (`--lib`) spawn nothing and run in debug, which
also compiles the checks that exist only under debug assertions; the root
package's unit-test target currently also crashes LLVM (unbounded
`ScalarEvolution` recursion) when built with `--release`, so name the root
integration targets with `--test` instead of a bare `cargo test --profile verification --target "$TARGET"`. Use
debug builds for compile checks.

Build only the package and binary needed: the root `xsh` package owns `xsh` and
`xsh-test-helper`; `crates/xshi` and `crates/xsht` own `xshi` and `xsht`.
For example, build `xsht` with
`cargo build --profile verification --target "$TARGET" -p xsht --bin xsht`, not
the whole workspace. The `dist` profile is reserved for release packaging, not
agent verification.

On a musl host (Alpine) `rustc` allocates through musl's allocator and a
thin-LTO build spends most of its time in the kernel. `cargo dev` therefore
preloads jemalloc into its build steps there: when `rustc -vV` reports a
`-musl` host and `/usr/lib/libjemalloc.so.2` exists, each step that only
compiles runs with it in `LD_PRELOAD`, and each `cargo test` step first
builds its executables with `--no-run` under the preload (stage `NAME-build`)
and then runs them without it, so no test or spawned binary inherits the
library. `XSH_DEV_BUILD_PRELOAD` names another library, and set to the empty
string disables the preload; a missing library means none and is not an
error. Steps that run what they build (`cargo run`, `cargo bench`) are never
preloaded, and neither is a `cargo` you type yourself: prefix a manual build
with `LD_PRELOAD=/usr/lib/libjemalloc.so.2`, and never a test run. The policy
is `dev/cargo_steps.xsh`.

| Change | Narrow | Broader |
|---|---|---|
| parser, CST, formatter | `cargo test --profile verification --target "$TARGET" -p xsht --test integration syntax::NAME` | `cargo test --profile verification --target "$TARGET" -p xsht --test integration syntax::`; `cargo test --profile verification --target "$TARGET" --test integration grammar::`; `tests/xsh/formatter.xsh` |
| grammar (`src/syntax/grammar.rs`) | `cargo test --profile verification --target "$TARGET" -p xsh-fuzz --test soundness generated_programs_are_grammar_sentences` | `cargo test --profile verification --target "$TARGET" -p xsh-fuzz --test soundness generated_programs_are_grammar_sentences`; `make docs-check` |
| checker | `target/$TARGET/verification/xsht test tests/xsh/checker-NAME.xsh` (accepted and rejected programs by topic: `commands`, `modules`, `records`, `results`, `signal-hooks`, `streams`) or the feature's own `tests/xsh/NAME.xsh`; `cargo test --profile verification --target "$TARGET" --test integration sema::NAME` for checker facts with no command-line surface (full-versus-compact fact comparisons, expression types, interactive mode, fix hints) | `target/$TARGET/verification/xsht test tests/xsh`; `cargo test --profile verification --target "$TARGET" --test integration sema::` |
| sugar forms, `xsht desugar` | `cargo test -p xsht --lib sugar_expansion_tests`; `cargo test -p xsht --lib desugar_tests` | `cargo test --profile verification --target "$TARGET" -p xsht --test integration desugar::` (desugars every native test file that holds sugar, in a copy of the workspace, and requires the same check diagnostics and test results) |
| AST expression or indexed-schema row | `cargo check --target "$TARGET" -p xsh --lib --all-features`; after adding the XSH arms, run `cargo check --target "$TARGET" -p xsht --lib --all-features`; finish with `cargo check --target "$TARGET" -p xsh -p xsht --lib --all-features` (use `Dockerfile.test` for Linux) | focused native behavior and verifier tests; runtime gate |
| lowering, verifier | `cargo test -p xsh --lib runtime::eval::indexed::full::tests::NAME` | `cargo test -p xsh --lib runtime::eval` |
| checked annotation and binding facts | `cargo test -p xsh --lib corpus_annotations_agree_with_binding_facts` (checks the corpus and embedded stdlib for annotation/binding type mismatches and storage-kind disagreements) | `tests/xsh/lowering-coverage.xsh`; full native suite |
| route witness (`src/runtime/eval/route_witness.rs`) | `cargo dev gate src/runtime/eval/route_witness.rs` selects the twelve route-witness and two inherited-environment `xsh` unit tests, three `xsht` integration tests matching `route_witness`, and the exact native environment test | shared runtime source paths use the runtime gate below |
| runtime | native module, then `cargo test --profile verification --target "$TARGET" --test integration runtime::NAME` | `cargo test --profile verification --target "$TARGET" --test integration runtime:: -- --skip runtime::coverage::` |
| frames, stack depth | `cargo test --profile verification --target "$TARGET" --test integration runtime::stack_depth` | runtime gate |
| lint, tooling | `target/$TARGET/verification/xsht test tests/xsh/tooling-NAME.xsh` (the `check`, `fmt`, `lint`, and `test` command lines, the lint migration fixes, and help); `cargo test --profile verification --target "$TARGET" -p xsht --test integration lint::NAME` | `cargo test --profile verification --target "$TARGET" -p xsht -- --skip lint_performance::repository_lint_is_clean_within_wall_budget` |
| examples | `cargo build --profile verification --target "$TARGET" -p xsh --bin xsh`; `cargo test --profile verification --target "$TARGET" -p xsht --test integration examples::` | `cargo test --profile verification --target "$TARGET" -p xsht --test integration -- --skip lint_performance::repository_lint_is_clean_within_wall_budget` |
| API, registry, docs | `target/$TARGET/verification/xsht test tests/xsh/api-tool.xsh`; `cargo test --profile verification --target "$TARGET" -p xsht --test integration api::` | API gate below |
| standard modules | `target/$TARGET/verification/xsht test tests/xsh/stdlib/NAME.xsh` | `target/$TARGET/verification/xsht test tests/xsh/stdlib` |
| retained frontend memory | `cargo test -p xsh --lib frontend_stats::tests` | `target/$TARGET/verification/xsht frontend-stats --json tests/fixtures/frontend-indexed` |

`cargo dev gate PATH...` selects the gate families owned by the changed paths,
deduplicates them, and runs focused native modules plus the corresponding hard
checks. With no paths it uses tracked and untracked Git changes. Unmapped paths
fail before verification starts. `cargo dev gate --batch` runs the complete
process, debug, tooling, fixed-seed soundness, one full native suite, repository
checks, and docs checks. Linux also runs the privileged test plan. Neither
command invokes source-tree formatters or autofixers. The batch native suite
uses `xsht test --jobs 4` to bound concurrent test cases; individual tests keep
their own child-process behavior.

The serial batch ratchet runs `dev/consolidation/metrics.xsh check-current`.
It checks zero lowering type resolvers and the 46-stage schema's evidence in
`src/runtime/eval/indexed/full.rs` using the same freshly measured report as
the baseline ratchet. Native scanner tests retain small source fixtures and
policy rejection cases. They do not repeat whole-repository Rust scans in
parallel test cases. Generic `check` retains the interim baseline policy.

Public Linux gate commands enter `Dockerfile.test`; hidden internal gate
operations run the same plan inside the container without another Docker call.
Changed fixtures select their compiler owner rather than running as native test
modules. Embedded catalog changes also run the debug catalog preparation test.
An unset `DIST_PROFILE` selects verification for tests; an explicit value must
be `verification` or `release`, independently of the packaging default.

API gate: `cargo test --profile verification --target "$TARGET" --test integration libxsh_api`,
`cargo test -p xsh-registry`, `cargo test -p xsh --lib modules::signature`,
`cargo test --profile verification --target "$TARGET" -p xsht --test integration api::`,
`target/$TARGET/verification/xsht test tests/xsh/api-tool.xsh`, and
`target/$TARGET/verification/xsht check docs/snippets/api`.

Repository gates (owner-run unless the task asks for them):

The command repository gate is
`target/$TARGET/release/xsht test -j 1 dev/tests/test-repository-contracts.xsh`.
It checks exact explained upstream exclusions, frozen native origin coverage,
no new or grown discard bucket in `core/*.xsh`, no direct `/proc` or `/sys`
path literals in top-level applets, and the retained command inventory's live
implementation and native test fields against its pinned upstream denominator.
The metadata assertions live under `dev/checks/` and `core/tests/origins/`;
they require Python 3 but no upstream checkout or suite runner results.

The native core-command origins are retained in `core/tests/origins/freeze.json`.
`python3 core/tests/origins/check_origins.py --strict` verifies each frozen ID
has one native test or an explained boundary exception, without upstream
checkouts or reference tools. Optional fixture regeneration and compression
reference comparisons use `dev/reference/oracle.sh`; ordinary native tests read
the committed fixture bytes. Release packaging reads `core/aliases.json`, which
also supplies alias names to native command tests.

Automatic root syntax gates skip only
`syntax::formatter_is_idempotent_on_laputa_corpus`; automatic xsht integration
gates skip the Laputa formatting case, two example-corpus cases, and the
repository lint budget case. The remaining repository formatting, layout, and
desugar tests stay in the integration run. The repository budget case runs
separately in `make check` after its release test binary is built. Host
`perf-gate-ready` checks bracket that test run.

| Command | Runs |
|---|---|
| `cargo dev check` | release product build, `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, release `xsht check`, `xsht fmt --check`, and `xsht lint`, the command repository contracts, `check-docs` (with release binaries), `git diff --check` |
| `make check` (`cargo dev check lint`) | release `xsht lint` on the repository with no non-note findings within a 15 s budget (`crates/xsht/tests/lint_performance.rs`), the command repository contracts, then `check-docs` with release binaries. It builds the exact Rust budget test first and brackets the test run with host readiness checks. |
| `make test` (`cargo dev test`) | filtered root process targets, debug `--lib`, `xsht` integration, fixed-seed soundness, then one full native suite |
| `cargo dev test xsh` | build products for the selected test profile (verification by default), then one full native suite |
| `make fuzz` | `xsh-fuzz all` for 120 s on release (`FUZZ_DURATION` overrides); not part of `make check` |
| `make docs` (`cargo dev docs`) | build release `xsh` and `xsht`, then regenerate every file rendered from `docs/templates/`, and `docs/user-tour.html` |
| `make docs-check` (`cargo dev docs check`) | the same render into memory, failing with the list of stale files; then `xsht check` on each snippet in `docs/snippets/spec` and `docs/snippets/tour`, and `xsht test` in `docs/snippets/tour/project` |

Generated docs: `docs/SPEC.md`, `docs/user-tour.md`, and `docs/reference/*.md`
are rendered by `dev/docs.xsh` from `docs/templates/`; edit the template or the
snippet in `docs/snippets/spec/` or `docs/snippets/tour/`, run `make docs`, and
commit both. A snippet that is a fragment wraps the shown lines in
`# begin example` / `# end example` inside a program that checks; an example
that must fail lives in `docs/snippets/spec/rejected/` with a `# error: CODE`
comment on each failing line. A template that shows
`{{.spec.NAME.output}}` or `{{.tour.NAME.output}}` makes `make docs` run that
snippet; other output blocks are literal template text. The repository's
`xsht check`, `xsht lint`, and `xsht fmt --check` cover the snippets outside
`rejected/` (excluded in `xsht-config.ini`). A region drops the blank lines at
its edges, so a blank line the formatter puts before `# end example` never
shows.
`dev/tests/test-docs.xsh` covers the generator.

`docs/user-tour.html` is the tour as one self-contained page. It is not a
template: `dev/tour_html.xsh` renders it from the rendered `docs/user-tour.md`
(`make docs` writes it and `make docs-check` fails when it is stale), coloring
XSH code with `xsht highlight`. The renderer accepts only the Markdown subset
the tour uses and fails on anything else, so a new construct in the tour needs
renderer support in the same change. `dev/tests/test-tour-html.xsh` covers it.

`cargo test --profile verification --target "$TARGET" -p xsht --test integration lint_format_invariance::`
checks that lint diagnostics are identical before and after formatting on the
repository corpus, layout perturbations of it, and the Laputa monorepo `../laputa` (or
`XSH_LAPUTA_CORPUS`) when present; it formats only temporary copies. The
repository baseline is linted once per run and shared, each baseline lint
overlaps the rewritten copy's, and perturbation spreads files over a bounded
thread pool; the largest file (`dev/system_report_check.xsh`) sets its floor
of about 16 s.

## Building from source

On Apple Silicon macOS, build `xsh` and `xsht` from source with:

```sh
cargo build --release --target aarch64-apple-darwin -p xsh --bins -p xsht --bin xsht
export PATH="$PWD/target/aarch64-apple-darwin/release:$PATH"
```

On x86-64 Linux, build the release products in the pinned `Dockerfile.test`
image with the host-native musl target:

```sh
cargo dev dist --docker always
export PATH="$PWD/target/x86_64-unknown-linux-musl/dist:$PATH"
```

The command builds `xsh`, `xsht`, and `xshi` under
`target/x86_64-unknown-linux-musl/dist/`. For verification, run
`cargo dev test linux` in the same pinned image; a build outside it is not
evidence of Linux support.

## Release product smoke

`tools/copied-product-smoke.py` checks copied `xsh`, `xshi`, and `xsht`
distribution binaries against the `core` archive without a source checkout.
This is a release-packaging smoke and uses the `dist` profile reserved for that
workflow. `cargo dev dist` writes the products under `target/$TARGET/dist`.
Run the release script with that `xsh` to create `dist/core-TAG.tar.xz` and its
checksum sidecar; it refuses to run while another `.xz` file is in `dist/`.
The smoke verifies the archive contents and copied commands in an isolated
temporary bundle. Linux runs the bundle in `xsh-test`; use the matching
`linux/amd64` platform for the supported x86-64 Linux product target.

On Apple Silicon macOS:

```sh
mkdir -p .work/tmp
export TMPDIR="$PWD/.work/tmp"
export TARGET=aarch64-apple-darwin
export DIST_PROFILE=dist
cargo dev dist --target "$TARGET"
target/$TARGET/dist/xsh dev/main.xsh release core --tag local-smoke
python3 tools/copied-product-smoke.py \
  --bin-dir "target/$TARGET/dist" \
  --core-archive dist/core-local-smoke.tar.xz \
  --out .work/tmp/copied-products-macos.json
```

On x86-64 Linux, build in `Dockerfile.test` and run the copied products in the
same image:

```sh
mkdir -p .work/tmp
export TMPDIR="$PWD/.work/tmp"
export TARGET=x86_64-unknown-linux-musl
export DIST_PROFILE=dist
cargo dev dist --target "$TARGET" --docker always
target/$TARGET/dist/xsh dev/main.xsh release core --tag local-smoke
python3 tools/copied-product-smoke.py \
  --bin-dir "target/$TARGET/dist" \
  --core-archive dist/core-local-smoke.tar.xz \
  --linux --linux-platform linux/amd64 \
  --out .work/tmp/copied-products-linux.json
```

## Grammar proofs

`grammar::` (in `tests/grammar.rs`) holds the productions of
`src/syntax/grammar.rs` and the parser to the same language, in both
directions, on every run:

- **Generation.** Sentences generated from the productions at fixed seeds and
  depths, plus a few per rule that take the shortest way to that rule, must
  parse with no diagnostics. A candidate that misses a lookahead or lexes into
  different tokens is not a sentence and is filtered by the recognizer; at
  least 80% of candidates must be sentences, and every rule must appear in
  one.
- **Recognition.** An Earley recognizer over the same productions must accept
  the token stream of every repository `.xsh` file that parses without
  diagnostics, and
  `xsh-fuzz --test soundness generated_programs_are_grammar_sentences` checks
  every fuzz-generated program at the soundness seed set.

`grammar_tokens` prepares the token stream as the parser reads it (comments
dropped, continuation lines joined), and sources the parser rejects must be
rejected too. The whole module runs in about a second. When a
generated sentence fails to parse, either the production is wrong or the
parser has a bug; `xsht grammar` prints the productions.

## Soundness fuzzing

Well-typed programs must not go wrong. `cargo test --profile verification --target "$TARGET" -p xsh-fuzz
--test soundness` checks this at a fixed seed set. Generated programs must check, run
without a runtime or internal error, and print exactly what the reference
evaluator (`xsh_fuzz::eval`) predicts. Registry probes the checker accepts must
run without internal errors, and mutants of generated and corpus programs must
get ordinary diagnostics with valid spans. A failure prints a minimized
program.

`make fuzz` explores fresh seeds, starting each campaign from the clock's
nanoseconds so consecutive campaigns do not replay overlapping seed ranges.
Generated programs run under
`proc fuzz_main() []`, so the checker proves them free of host effects, and
each runs in a child with a cleared environment, a temp directory, a timeout,
and an output cap. Memory is bounded: at most `--jobs` workers (default half
the CPUs, at most 4) each handle 500 seeds and exit. A worker above 384 MiB or
a program above 256 MiB of sampled physical footprint is killed and reported
(macOS enforces no data rlimit). Failures are written to
`target/fuzz/<sha256>/failures/<seed>.xsh` by `make fuzz`, where `<sha256>`
hashes the tested `xsh-fuzz` executable (including its linked XSH frontend,
runtime, and tooling). Repeated runs of the same binary share reproducers;
changed binaries get separate directories, preserving earlier evidence.
Direct `xsh-fuzz` campaigns default to `target/fuzz/failures` and accept
`--out DIR`; `xsh-fuzz reduce FILE` minimizes a frontend failure.

## Linux

All Linux building and testing runs in the image defined by `Dockerfile.test`
(`xsh-test`), with the flags in `dev/targets.xsh::docker_test_env`. Run
`cargo dev test linux` (privileged, `make test-linux`) or
`cargo dev test linux --ci`. CI (`.github/workflows/`) uses the same image.
The internal AArch64 Linux target is retained for coverage and is not a
supported product target; XSH's ARM64 product scope is macOS only.
A build outside that image is not evidence about Linux behavior. The driver
passes `--init` so orphaned stopped jobs are reaped. For native tests inside
the image, use `target/$TARGET/verification/xsht`; use the release profile for
final verification. The image includes Python 3 for repository metadata checks,
util-linux `setpriv` and a `compat` account with UID/GID 1000 for unprivileged
runs, and ACL, capability, and crypto headers for platform boundary tests.

The privileged driver keeps Rust host-boundary tests as root. Before the native
suite, it switches to the supplied `HOST_UID` and `HOST_GID` and clears supplementary
groups. The UID must be positive and the GID nonnegative. The native runner uses
a writable home under `.work/tmp` and sets `TMPDIR` there. An already unprivileged
caller keeps its identity and environment. Root internal invocations require
both identity variables and `setpriv`; failures propagate.

The ordinary core applet host-boundary targets run with
`cargo test --profile verification --target "$TARGET" --test core_compat_boundaries --test core_compat_extra -- --skip split::`.
The `linux-priv-tests` feature enables credential, device, and private mount
namespace cases in the pinned Linux image; these require root and fail when a
required capability is absent. Their scratch tmpfs must use `nodev` so a
block-device copy regression cannot open a host device. For GNU 9.12 comparison,
stage the qualified reference tools and set `XSH_CORE_COMPAT_REFERENCE_DIR`
to their directory. The tests use the same descriptor and fixture setup.
`Dockerfile.test` does not install GNU reference tools. Bound the container to
1 GiB for the large virtual `dd` buffer case; its empty input must not commit
the virtual allocation to physical memory.

The `core_compat_extra_privileged` target includes the same aggregator source
and requires `linux-priv-tests`, so a focused run can compile the gated cases
without changing the ordinary target. For the recursive block-device copy
cases, build with:

```sh
cargo test --locked --profile verification --target "$TARGET" -p xsh \
  --features linux-priv-tests --test core_compat_extra_privileged --no-run
```

Then run the target with filter
`cp::privileged::test_cp_recursive_block_device_` in the pinned image as root,
with no network, a 1 GiB memory limit, and a `nodev` `/tmp` tmpfs.
The `cargo dev gate --batch` privileged command skips this filter; the
isolated nodev context is its sole final-gate owner.

`core/tests/test-traceroute.xsh` checks the exact `EPERM` result for IPv4
source-route `IP_OPTIONS` as UID 1000 in a network-isolated container, and
still runs gateway argument validation. Run the positive loopback selectors
`core/tests/test-traceroute.xsh::test_traceroute_icmp_echo_reaches_loopback` and
`core/tests/test-traceroute.xsh::test_traceroute_gateway_adds_a_source_route`
in a separate root context with `CAP_NET_RAW` and loopback-only networking.
The `tests.native` phase in `cargo dev gate --batch` drops root to `HOST_UID`
and `HOST_GID`, so it cannot qualify those cases. Setting source-routing IP
options requires `CAP_NET_RAW`.

Successful `date --set` tests require a disposable QEMU guest: Linux time
namespaces isolate monotonic and boot clocks, but not the realtime clock. Run
the ignored `date_clock::` cases only with a software-emulated machine such as
`-machine q35,accel=tcg -rtc base=2020-01-01T00:00:00,clock=vm`, with no
network or host device passthrough. Supply a fresh 256-bit lowercase
`xsh_disposable_nonce` boot argument and have the guest init process expose the
same value as `XSH_DISPOSABLE_QEMU_NONCE`. Before starting `date`, the tests
require the matching nonce, QEMU's DMI identity, its emulated CMOS RTC, and
guest root; they must never run in a container sharing the host clock. Run the
same filter with the qualified GNU 9.12 tools staged inside the guest and
`XSH_CORE_COMPAT_REFERENCE_DIR` set to their directory.
The retained btrfs reflink case is ignored in ordinary gates. Run it with
`--ignored` only in the same disposable guest, with guest-kernel BTRFS and
`btrfs-progs`; it checks the same nonce, QEMU identity, CMOS RTC, and root
before mounting its private filesystem image.

The two infinite `/dev/zero` split cases use a separate pinned container with
CPU quota `--cpus=0.01` and a 1 GiB memory limit. They require that quota, wait
for the owned applet to open the device, observe it running without output
chunks, then kill and reap it explicitly. Their child address space is capped
at 768 MiB. Run them with the `split::` filter; ordinary host-boundary tests
skip these two cases. `cargo dev test linux` and `cargo dev test linux --ci`
run the ordinary suite first, then run `core_compat_extra` with `split::` in
the separately constrained container.

## Interactive parity

The current interactive gates require `-p xshi --features laputa-asterinas`:
use `--lib` for units and optimized `--test cli --test stdlib_preparation`
for CLI and repeated-input preparation. Builds without the feature compile
the disabled stub. Linux runs use the pinned image.

The files in `tests/fixtures/interactive-parity/<os>/` are historical PTY
transcripts recorded from `ish`. Their replay driver is absent, so they are
reference evidence rather than executable tests. The available gates do not
establish end-to-end terminal parity.

## What not to run

- Formatters and autofixers: `cargo fmt`, `cargo clippy --fix`,
  `cargo dev lint --fix` (`make lint`), `xsht fmt`, `xsht lint --fix`. They
  rewrite unrelated files; formatting is the owner's responsibility. Check-only
  forms are fine.
- Unfiltered `cargo test --profile verification --target "$TARGET"` in agent work: `runtime::coverage` runs
  the whole native suite (`xsh_native_tests`). Use the filtered runtime gate.
  XSHT example tests launch both product binaries; build `xsh` and `xsht` in
  the same profile first. Native tooling tests (`tests/xsh/tooling-*.xsh`) run
  `xsht fmt` and `xsht lint --fix` only on files in their own temp directories.
- Debug `cargo test` of a target that spawns binaries: each such test fails
  with the `cargo test --profile verification --target "$TARGET"` instruction instead of running.
- The `dist` profile, bare `cargo build --release`, and more than one full
  native suite at a time. Never leave test processes running. Put ad-hoc `xsh`
  probes under a wall-clock limit and stop their child processes before the
  lane finishes.

## Flakes and skips

A flaky test is a bug: find the race or the unstable assertion rather than
retrying. Assert on rendered fragments (`exited with status 127`), never bare
numbers, because nested-run stderr embeds PIDs and timestamps. Native skips use
`test.skip(reason)` and must be conditional on platform, installed tools,
privilege, or fixture availability. Rust tests that return early for a missing
capability count as passed, so report whether a privileged case actually ran
(`--nocapture` shows the reason).
A hung native test fails as `TIMEOUT` after `xsht test --timeout` (default
120 s); a test that legitimately runs longer calls `test.timeout(ctx, limit)`.

## Coverage

`cargo dev coverage [--backend native|docker]` (`make cov`) is the source of
truth for combined Rust LLVM and XSH API coverage; automatic execution uses the pinned Docker image. The native backend is for
callers already inside that image. Coverage runs the same process, debug,
tooling, fixed-seed soundness, privilege, and native oracles as the complete
gate, with the selected target and profile. Compiler preload stays confined to
build steps; test processes never inherit it. Executable discovery includes
the target profile's nested Cargo output directories. For XSH source coverage, run `xsht test --cov`;
add `--api` for API hits and `--cov-json FILE` for the machine-readable report.
Instrumented fuzz workers forward only an explicit `LLVM_PROFILE_FILE` from
the caller environment. Their file-size soft limit remains zero during script
evaluation, deferred cleanup and output; immediately before the compiler profile
flush they restore the inherited limit. Without that destination, both file-size
limits remain zero. Host regressions verify environment isolation, a nonempty
profile and rejected script file growth. Limit setup/restoration errors are fatal.

The line denominator counts parsed executable statements in every configured
file, including files no test loads; `proc entries` reports only whether each
callable was entered. Exclude source families with `[coverage] exclude`.
Prefer tests that prove workflows and host contracts over branch-only tests;
dangerous platform operations without an isolation harness may stay uncovered.

## Benchmarking

Benchmarks use release code generation; run them serially with paired
settings, and treat single-run latency changes as inconclusive.

- `cargo dev bench` runs the rustybench `xshi` suite
  (`crates/xshi/benches/bench.rs`, `benchmark` feature); `--fast` is an
  allocation signal, not a latency measurement. Baselines are machine-local
  and ignored.
- `cargo dev bench --syscalls` and
  `xsht trace --syscalls --trace-top-syscalls 10 SCRIPT` detect unexpected
  subprocesses or kernel work.
- `bench/stdlib-port/run.py` and `bench/stdlib-port/tooling.py` measure
  end-to-end `xsh` and `xsht` latency; `bench/stdlib-port/README.md` records
  dispositions.
- For paired `xsht` measurements, `tooling.py` runs `api summary`,
  `check core/ls.xsh`, and `lint core/ls.xsh` against matching `release`-profile
  `xsh`/`xsht` builds; `xsht` uses its checkout's sibling `xsh`, and both
  `xsht` paths must be absolute. Set `REFERENCE_ROOT` to the other checkout and
  use the same `TARGET` for both builds:

  ```sh
  mkdir -p .work/tmp
  : "${TARGET:?set the target used by both release builds}"
  : "${REFERENCE_ROOT:?set the absolute reference checkout path}"
  python3 bench/stdlib-port/tooling.py \
    --reference "$REFERENCE_ROOT/target/$TARGET/release/xsht" \
    --candidate "$PWD/target/$TARGET/release/xsht" \
    --rounds 3 --samples 30 --out .work/tmp/tooling.json
  ```

  For its Linux container route, set `TARGET=aarch64-unknown-linux-musl` and
  build both checkouts inside `Dockerfile.test`; pass
  `--linux --candidate-xsh "$PWD/target/aarch64-unknown-linux-musl/release/xsh"`.
  The helper runs `linux/arm64`; this is an internal benchmark target, not
  Linux product support.
- `xsht runtime-stats --json REPORT SCRIPT` reports construction, controller,
  and `par-map` worker allocation; pair memory claims with a host RSS check.
  It and `xsht frontend-stats` are not listed in `xsht --help`.
- `xsht frontend-stats` reports `function_body_check_entries` per file. This is
  the number of function bodies entered by that file's final checker instance;
  effect probes and historical module-cache checks are separate work. Its
  semantic retained-byte total sums stage-specific retained estimates, not one
  simultaneously live object graph.

### Profile btop

`dev/perf/btop-profile.xsh` measures twenty preloaded model/render/diff
samples with 1,000 processes at 120 by 40. It reports latency without asserting
a performance target. Run it from the repository root with the Linux test
image. Use a release `xsh` binary built from the source revision you are
profiling. Set `XSH_BIN` to its absolute path.
The command checks host readiness before the profile and checks again
afterward, even if the profile times out or fails:

```sh
set -e
repo=$(pwd -P)
: "${XSH_BIN:?set XSH_BIN to the matching release xsh binary}"
test -x "$XSH_BIN"
profile_status=0
post_status=0
mkdir -p .work/tmp
perf-gate-ready
timeout 120s docker run \
  --rm --init --platform linux/amd64 --network none \
  --cpus=1 --memory=4g --memory-swap=4g \
  --tmpfs /tmp:rw,nodev,exec,mode=1777 \
  -v "$repo:/work" \
  -v "$XSH_BIN:/main-xsh:ro" \
  -w /work \
  -e TMPDIR=/work/.work/tmp \
  -e TARGET=x86_64-unknown-linux-musl \
  xsh-test@sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  /main-xsh dev/perf/btop-profile.xsh || profile_status=$?
perf-gate-ready -1 || post_status=$?
test "$profile_status" -eq 0
test "$post_status" -eq 0
```

`perf-gate-ready` must exit successfully before you run the profile. The
`XSH_BIN` must target `x86_64-unknown-linux-musl` and match the source revision
you are profiling. The image digest pins the `Dockerfile.test` environment for
`linux/amd64`.
