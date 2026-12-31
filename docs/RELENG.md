# Release engineering

This document owns XSH's optimized build profiles, the shipped product
configuration, and the record of product sizes. [Testing](TESTING.md) owns which
profile each test and gate uses.

## Profiles

For Linux allocator qualification only, build `xsh` without default features
and select `net ssh tools crabc-idle` against the private bitmap Crabc
sysroot. This uses the system allocator and requires `__crabc_malloc_idle`
at link time. Each thread sweeps its own pages. The parent does so while
waiting for the worker, and the worker during long `time.sleep` calls.
The shipping `allocator-bun` feature takes precedence and uses its own
idle hook. To compare with the same build without `crabc-idle`, run
`dev/performance/fixtures/allocator-idle.xsh` with each binary. It reports
Linux RSS after four bursts and again two seconds later, then the total
number of strings processed (128000).

| Profile | Use | Settings |
|---|---|---|
| `dev` | unit tests and local iteration | no debug info |
| `release` | performance measurements | `opt-level = 2`, thin LTO |
| `verification` | process tests, native suites, gate products | inherits `release`, `opt-level = 2`, no LTO, 64 codegen units |
| `dist` | shipped products | inherits `release`, fat LTO, one codegen unit, stripped |

`cargo dev dist` builds `dist` products under `target/$TARGET/dist`. It also
rebuilds the standard library (`build_std_flags` in `dev/targets.xsh`: its [small
algorithms](roadmap.md#reduce-shipping-code-size), with all else at O2) with
`-Cpanic=immediate-abort` and `-Zlocation-detail=none`, selects the target CPU in
`dev/targets.xsh`: `x86-64-v3` for x86_64 and Armv8-A with the crypto extension for
aarch64. The shipped `xsh` requests `xsh/net xsh/ssh xsh/tools xsh/allocator-bun` and is
also the interactive shell when it is started as `xshi`;
`xsht` is built separately with `xsht/native-tests,xsht/allocator-bun`, so no
shipped product other than `xsht` enables the native-test module, host fakes,
or fixture environment overrides. A third, separate Cargo command builds the
unshipped `xsh-test-helper` beside them for the native suite; it is not packaged
as a release product. Linux products link statically against Crabc, or
against stock musl with `XSH_LIBC=musl` ([C library](#c-library)). The musl link uses the
host's mold on x86_64 Linux hosts, and `rust-lld` (the image default) elsewhere.
Every Linux product link passes `--build-id=sha1` (`build_id_link_argument` in
`dev/targets.xsh`), so each product carries a content-derived
`NT_GNU_BUILD_ID` note that names its build to the prepared-program cache, and
`dev/verify.xsh` rejects a Linux product without one. Neither linker emits the
note by default, nor does the pinned clang driver; lld rejects `sha256`.

Two more settings only make Linux products smaller. `--icf=safe` keeps one copy of the
functions whose code is identical, except those whose address the compiler marked as significant.
The Rust and C code is compiled without unwind tables: a panic aborts, and the allocator's
backtrace follows frame pointers. Together they took the released x86-64 `xsh` from 32,871,400 to
30,999,536 bytes on 2026-12-26, and neither changes the code of a function that stays.

Shipped products are compiled by rustc's LLVM backend by default. Development,
test and CI builds use Forge instead ([Codegen backend](DEVELOPMENT.md#codegen-backend));
`dev/codegen.xsh` keeps every `dist` step on LLVM unless `XSH_CODEGEN=forge` is
explicitly set on a Linux target, and the Release workflow sets
`XSH_CODEGEN=llvm` as well.

Darwin products link through the system C compiler driver without ICF: Apple's
`ld` has no ICF option, and the pinned `rust-lld` cannot read the macOS 27 SDK
TAPI files. Darwin `dist` products are therefore larger than an ICF-capable link
would produce. Revisit ICF when the pinned LLVM reads the installed SDK.

### Source revision and build info

`xsh --version` prints `xsh 0.0.1 (REVISION)` when the build was given
`XSH_SOURCE_REVISION`, the 40 lowercase hex digits of the commit, and
`(REVISION-dirty)` when it was also given `XSH_SOURCE_DIRTY=1`. A build given
neither prints `xsh 0.0.1`, and a malformed revision fails the compile. The
value reaches the binary only through Cargo's environment (`option_env!`), so
no build script reads git and an ordinary `cargo dev build` does not rebuild
when a commit is made. Cargo rebuilds the `xsh` library, and so every product,
when either variable changes.

`xsh --build-info` and `xsht --build-info` print the same version line followed
by the C library the build links. A distribution build linked against the
pinned Crabc sysroot prints `PROGRAM VERSION (REVISION) crabc COMMIT sysroot
SHA256`, where `COMMIT` is the pinned Crabc commit and `SHA256` is the digest of
its sysroot archive; a build that links the target's stock musl prints `libc
stock-musl`, and one that links the host's C library prints `libc system`. The
Crabc pair reaches the binary as `XSH_CRABC_COMMIT` (40 lowercase hex digits)
and `XSH_CRABC_SYSROOT_SHA256` (64 lowercase hex digits), both or neither,
with the same compile-time validation as `XSH_SOURCE_REVISION`. `cargo dev dist`
takes the identity from `dev/crabc.lock` when it links the pinned product;
inside a build container the outer build passes the same variables in. A
product named by `XSH_CRABC` that is not the pin records no identity.

The release workflow sets `XSH_SOURCE_REVISION` to the tested commit for the
package job, the same hex as the `release-SHA` tag, so a release asset's
`--version` names the revision in its tag. `cargo dev dist` passes both source
identity variables to the container it builds in and reads no other source
identity. For one
revision, target and toolchain the added bytes are the same, so builds stay
byte-identical; two revisions differ in those bytes, and so in the build ID.

### Crabc sysroot receipts

`cargo dev release receipts` writes `crabc-sysroot-receipts.json` beside the
release artifacts, which the Release workflow publishes with the archives. The
document is schema 1 with one entry per Linux release target, in target order:
the pinned Crabc release, commit, archive URL, size and SHA-256 from
`dev/crabc.lock`; the `libc.a` member count and every member's name, size and
SHA-256 from the extracted pinned sysroot; the XSH source revision the release
tag names; and the SHA-256 of each delivered `xsh` and `xsht`, which is the
digest of the per-product asset and of the archive member of the same name.
Each delivered binary must carry the revision, Crabc commit and sysroot digest
as embedded marker text, so the receipt fails when a product was built without
them. The receipt has no timestamps and its member and target order is fixed,
so the same inputs produce the same bytes.

## Historical P0 product sizes

The scoped-verification P0 built these products on `fcdae517e` in the pinned
Linux image for x86_64. Both profiles used O3. Current profiles use O2, so these
sizes do not establish an O2 baseline. The O2 `dist` comparison appears below.

| Product | Verification bytes | Release bytes (thin LTO) |
|---|---|---|
| `xsh` | 48,039,856 | 45,461,864 |
| `xsht` | 57,345,872 | 60,585,776 |
| `xshi` | 587,320 | 566,240 |

## Optimization level

Products build at `opt-level = 2`. O3 made the shipped binaries about 5% larger
for no speedup we could measure, and `verification` follows `release` so tests
exercise the shipped code generation. Reconsider O3 only for a measured hot path
where its gain exceeds the size cost, and prefer fixing that path first.

Measurement on `fcdae517e`, x86_64 musl, built in the pinned image as
`cargo dev dist` does:

| Product, stripped `dist` | O3 bytes | O2 bytes | Change |
|---|---|---|---|
| `xsh` | 27,342,344 | 25,945,608 | -5.1% |
| `xsht` | 39,288,200 | 37,090,696 | -5.6% |
| `xshi` | 44,016 | 43,952 | -0.1% |

Ten interleaved pairs of the `dist` binaries, CPU time, O2 over O3:

| Workload | Median ratio | Range |
|---|---|---|
| `xsht check core` (928 files) | 1.026 | 0.950 to 1.043 |
| `sort` over 300,000 lines | 1.041 | 0.977 to 1.272 |
| `wc` over 300,000 lines | 0.984 | 0.887 to 1.011 |
| `xsh --startup`, 200 runs | 1.013 | 0.965 to 1.433 |

Every median falls inside its own pair spread. The host was loaded by other
work during the pairs, so these bound the cost rather than measure it exactly.

## Where the size goes

Refreshed in part on 2026-12-26: 28.3 MB of code in 24,899 functions. The totals that a size change
would aim at are `BTreeMap` at 2.14 MB over 972 types, about 2.2 KB for each; the checker at 4.15 MB;
the verifier at 2.66 MB; Graviola at 1.58 MB; iterators at 0.88 MB; SQLite at 0.78 MB; drop glue at 0.64 MB;
and sorting at 0.15 MB, down from 2.25 MB before the small algorithms.

The owners below are from the earlier map, when `xsh` held 23.1 MB of code, 1.2 MB of read-only data
and 1.1 MB of unwind tables:

| Owner | Code |
|---|---|
| `xsh` | 12.0 MB |
| `core` and `alloc` generics instantiated for XSH types | 4.6 MB |
| Graviola | 1.2 MB |
| `rustls` and `rustls_graviola` | 0.6 MB |
| Deser codecs | about 0.6 MB |
| `xsh_registry` | 0.3 MB |
| regex | about 0.3 MB |

Inside `xsh`, the largest owners are the indexed executor and verifier
(3.0 MB), the checker (1.7 MB), the evaluator (1.1 MB), lowered execution
(0.8 MB), lowering (0.7 MB) and the constraint solver (0.7 MB). The largest
single functions are Graviola's P-384 and P-256 routines (110 to 258 KB) and the
executor's `ExplicitFrames::continue_value` (143 KB).

Fat LTO and one codegen unit roughly halve the generic instantiations compared
with `release` (9.4 MB there), so measure size on `dist` products. To reproduce
the attribution, build `dist` with `CARGO_PROFILE_DIST_STRIP=false`, then sum
`nm -S --size-sort -C` text symbols by their leading path segment.

## Size investigation, 2026-10-29

The 12 MB of `xsh` code is mostly single-copy: `cargo llvm-lines` over the `xsh`
library (8.57 million IR lines) finds only 4.5% reclaimable duplication in
`xsh`-owned functions. The duplication sits in standard-library generics
instantiated over `xsh` types, about 4.3 MB of final code: `BTreeMap` and
`BTreeSet` across about 301 key and value types (2.7 MB), 239 stable-sort
instantiations (1.5 MB), and iterator adapters (1.4 MB), overlapping. The
verifier, which every built program runs, is about 2.0 MB.
`tools/llvm-lines-repeat-offenders.xsh` reproduces the duplication figures.

Measured `dist` variants of `xsh` against the O2 baseline (25,944,584 bytes
stripped). CPU ratios are interleaved host pairs with readiness checks; their
ranges are wide, so they bound the cost:

| Variant | Stripped bytes | Size | CPU cost |
|---|---|---|---|
| `xsh` package at `opt-level = "s"` | 21,179,656 | -18.4% | sort 1.15, wc 1.14, startup 1.05 |
| `-C llvm-args=-inline-threshold=100` | 23,581,192 | -9.1% | sort 1.07, others within spread |
| `-Zshare-generics=yes` | 26,021,000 | +0.3% | not measured |
| thin LTO, one codegen unit | 26,695,368 | +2.9% | not measured |
| `-Zmerge-functions=aliases`, LLVM merge-functions | 25,944,584 | none | not measured |

Decisions of 2026-10-29: build options stay as they are, so neither knob is
taken. The verifier stays in the shipped `xsh`: indexed execution relies on
verified programs, so removing it would trade 2 MB for an unchecked execution
path. Unmeasured source candidates, estimated from symbol counts: routing
name-keyed sorts through one helper (0.5 to 0.8 MB), consolidating cold-path
`BTreeMap` types (0.8 to 1.5 MB), and table-driven host-call errors (0.2 to
0.4 MB).

## Allocator

Linux shipping `xsh` and `xsht` select `xsh-allocator` explicitly in
`dev/targets.xsh`. Their default Cargo builds select it too. A no-default
build that does not specify `allocator-bun` keeps the system allocator,
including Laputa's Linux seed `xsh`. Other platforms use the system allocator
regardless of feature selection. The shell is the `xsh` program under the name
`xshi`, so it uses the same allocator.
The jemalloc package in `Dockerfile.test` is preloaded into compiler
steps only; no shipping product links it.

If the Linux cutover regresses guest boot, correctness or bounded allocation,
revert the Linux allocator cutover rather than relying on Cargo feature
unification or substituting the unqualified platform allocator.

## C toolchain

`Dockerfile.test` installs the prebuilt musl LLVM 23.1.5 from
`laputa-systems/llvm-prebuilt-musl` release `llvm-musl-23.1.5-dc0d9b9`. The
Linux musl products are linked by its `clang-23` driving mold, so they take
that bundle's static musl 1.2.6 `libc.a`, built by the bundle's clang, and
LLVM's `libunwind.a`, rather than the GCC-built musl and unwinder in Rust's
self-contained sysroot. Rust's crt objects are still used. Against the same
source in the previous image this added 28,888 bytes to `xsh`, 29,016 to
`xsht`, and 3,240 to the `xshi` stub, all `.text` from clang's codegen of
musl (`vfprintf`, the regex engine, the crypt functions); the `xshi` stub's
7.2% was accepted on 2026-11-07 as fixed libc cost in a 45 KB binary.

## C library

Linux `dist` products link [Crabc](https://github.com/joshuarli/crabc)'s sealed
static product. `XSH_LIBC=musl` builds the stock musl products instead, and
they stay the fallback. Every other build links musl: tests, CI, `cargo dev install`,
the Release workflow's split-test build and its native-test child runtime. The
Linux `test-runner` step runs the full native suite on the shipped `dist`
products, so it exercises Crabc on
the default release and stock musl when `XSH_LIBC=musl` built them. `dev/libc.xsh` owns
the selection.

`dev/crabc.lock` pins one archive per Linux target: its release URL, size,
SHA-256 and the Crabc commit. The release workflow in Crabc builds the
archives reproducibly, so a later release with unchanged runtime sources has
the same digests. A dist build installs the pinned archive into
`$XDG_CACHE_HOME/laputa-tools/crabc/SHA256` on first use and mounts it
read-only into the dist container. `XSH_CRABC` names an extracted archive
directory to link instead, such as a local Crabc build. To take a new Crabc
release, replace both lines with its URLs, sizes and digests.

`dev/crabc-linker.sh` links each product as a static PIE with mold. It gives
mold Crabc's `rcrt1.o`, `crti.o`, `libc.a`, `libcrabc-builtins.a`, `crtn.o`
and unwinder in place of Rust's self-contained musl objects and
`compiler_builtins`, in the order Crabc's own linker uses. It writes mold's
`--trace` output beside the linker output. `dev/crabc-cc.sh` compiles the C
dependencies (SQLite, zstd and the others) with the image's clang against
Crabc's headers. The Crabc build adds `--cfg=rustix_use_libc`, so Rustix calls
Crabc instead of making raw system calls, and `-C link-self-contained=no`.
AArch64 also passes `-static-pie`. Build scripts and proc macros still link
with the image's linker, because the host and target triples are the same.

After the build, `dev/verify.xsh` requires one trace per product. The trace
belongs to a linker output byte-identical to the product, names only Cargo
outputs and Crabc files, and includes Crabc's CRT objects and `libc.a`. The
check prints each product's SHA-256 and its count of `libc.a` members, so the
build log is the link receipt. Every Linux product, on either C library, also
fails verification with a program interpreter or a `DT_NEEDED` entry.

### Qualified and shipped configurations

Crabc's [matched promotion run 50409147603](https://github.com/joshuarli/crabc/actions/runs/50409147603)
([evidence](https://github.com/joshuarli/crabc/blob/main/docs/evidence/xsh-promotion-2941d0c8.md))
ran the full Rust and native suites on Crabc and stock musl on native x86-64
and AArch64. It found 17,780 identical outcomes per architecture, no failure,
and no skip outside the owner's classified skip classes. The shipped build
differs from that run as follows.

| Setting | Qualified | Shipped | Covered by the matched run |
|---|---|---|---|
| Crabc | `727c97e7d` | [Static archives pinned for each Linux target](../dev/crabc.lock) | no. [Native producer checks](https://github.com/joshuarli/crabc/actions/runs/52543127311) cover the new sysroots separately. |
| Codegen | Forge `4aafc513`, no LLVM fallback | rustc's LLVM backend, as the musl release | no |
| Link | Crabc's `owned_rust_link.py` with the Crabc image's mold | `dev/crabc-linker.sh` with mold from `PATH` (the image's mold 3.0.0 in the workflow; local Docker builds mount the host's mold): the same inputs, order and flags | inputs yes; linker build no |
| C dependencies | the Crabc image's GCC with Crabc headers | the XSH image's clang 23 with Crabc headers | no |
| XSH features | one build with `native-tests` in `xsh` and `xsht` | shipped `xsh` and `xshi` without `native-tests`, `xsht` built alone | `xsht` yes; `xsh` without test seams no |
| Rustix backend, panic, location detail, `build-std`, allocator, Rust nightly | libc backend, `immediate-abort`, none, `std`, `xsh-allocator`, 2026-11-09 | the same | yes |
| Target CPU | `x86-64-v3`; `neoverse-n2` without SVE | `x86-64-v3`; Armv8-A with crypto, as the musl release | x86-64 yes; aarch64 no |

The joint guest gate is incomplete: run 50409147603 could not provision the
x86-64 reflink guest, and the ARM reflink case ran outside a guest. The owner
switched the default on 2026-12-19 with that gate open.

## Post-cutover Linux x86-64 size baseline

[Hosted build and evidence](https://github.com/laputa-systems/xsh/actions/runs/49474669573/job/152303223813)
at source `7a6d9268412c77d3ceb25e9bec2159b893b20d30`: stock musl,
Bun allocator, stripped `dist` (O2, fat LTO, one CGU, x86-64-v3), Nov 9
rustc `5b7b37ae`, mold 3.0.0 `967cac2e`, using the locked test image.
No PT_INTERP/DT_NEEDED, DWARF, or static symbol table in either product.

| Unpacked bytes | File | .text | Executable sections | Read-only data | Unwind |
| --- | ---: | ---: | ---: | ---: | ---: |
| xsh | 31,722,880 | 27,848,946 | 27,848,952 | 1,770,731 | 1,690,064 |
| xsht | 46,276,864 | 41,424,562 | 41,424,568 | 2,269,098 | 1,980,184 |

ELF SHA-256:

- `xsh`: `2decebfb65cc4fcdf110bf8050a82c7b6a29a87a5911efc4b88505a0522b8d4c`
- `xsht`: `f924eea23c0f9b8e8a7b4586b6665334eb968bd1fa55e775f2443fd860fab7dd`

Eight existing native witnesses passed for binary stdin/views, process
cleanup, and prepared-cache reuse/error behavior. This is a size baseline,
not a release, a speed measurement, or full redesign qualification. Compared
with the December 13 prerelease, these files are 329,648 and 622,000 bytes
larger respectively; the source and mold revision changed, so that is not
an allocator delta.

The separate symbol-bearing build changed `.text` bytes and size (+2,624
for `xsh`, +2,944 for `xsht`) and read-only data size; do not use it to
attribute the stripped binaries. The [production final-link map](https://github.com/laputa-systems/xsh/actions/runs/49493479706)
matched both baseline `.text` SHA-256 hashes and sizes. Nonoverlapping input
ranges plus gaps account for all 27,848,946 and 41,424,562 bytes.

| .text bytes by retained code label | xsh | xsht |
| --- | ---: | ---: |
| `xsh` | 13,565,975 | 19,635,482 |
| Rust `core` + `alloc` | 5,336,705 | 7,895,942 |
| `xsht` | 0 | 2,671,886 |
| SQLite C archive | 1,447,765 | 1,447,765 |
| `graviola` | 1,386,436 | 1,386,775 |
| `xsh_registry` | 361,753 | 1,181,099 |
| zstd C archive | 476,839 | 476,839 |
| Remaining named ranges | 4,874,965 | 6,172,007 |
| Unlabelled ranges and gaps | 398,508 | 556,767 |

Group by the surviving demangled crate prefix (native archive where known).
Fat LTO can move dependency code into callers and instantiate Rust generics
for first-party use; folded/aliased code is counted once, not charged to each
caller. Labels are not estimates of removable bytes. Start with duplicated
cold runtime paths and generic specializations in one measured experiment;
preserve behavior and the optimized profile, and validate speed separately.

## Size record

SQLite adds `rusqlite` 0.43.0 with the `bundled` and `hooks` features and
default features disabled. Its bundled engine is SQLite 3.54.1. Both builds
below used the pinned Linux test image and `cargo dev dist --docker never`
for stripped x86_64 musl `dist` products. The baseline is `6ab55223c`.

| Product | Baseline bytes | SQLite bytes | Change |
|---|---:|---:|---:|
| `xsh` | 27,023,152 | 28,820,816 | +1,797,664 |
| `xsht` | 39,356,784 | 41,178,320 | +1,821,536 |
| `xshi` | 44,240 | 44,240 | 0 |

| Date | Source | Product | Stripped `dist` bytes |
|---|---|---|---|
| 2026-10-29 | `e0f3028ce` | `xsh` | 25,945,608 |
| 2026-10-29 | `e0f3028ce` | `xsht` | 37,090,696 |
| 2026-10-29 | `e0f3028ce` | `xshi` | 43,952 |
| 2026-10-30 | `de0ed2606` | `xsh` | 23,704,272 |
| 2026-10-30 | `de0ed2606` | `xsht` | 32,515,056 |
| 2026-11-07 | `73ade365f` | `xsh` | 26,618,120 |
| 2026-11-07 | `73ade365f` | `xsht` | 38,358,728 |
| 2026-11-07 | `73ade365f` | `xshi` | 48,112 |
| 2026-12-17 | `a82cf23f5` | `xsh` | 31,864,536 |
| 2026-12-17 | `a82cf23f5` | `xsht` | 46,462,808 |
| 2026-12-17 | `a82cf23f5` | `xshi` | 46,272 |
| 2026-12-24 | `4a325019f` | `xsh` | 33,492,504 |
| 2026-12-24 | `4a325019f` | `xsht` | 48,789,144 |
| 2026-12-24 | `4a325019f` | `xshi` | 34,793,112 |
| 2026-12-24 | `9b4da8716` | `xsh` | 34,940,320 |
| 2026-12-24 | `9b4da8716` | `xsht` | 48,878,496 |
| 2026-12-24 | `9b4da8716` | `xshi` | link to `xsh` |

The rows from 2026-12-17 to `4a325019f` are the published x86_64 Linux release
assets. `xshi` was a stub until `5ccfb8e02` (2026-12-20) put the real shell in
every product, and each release then carried the runtime a second time.
`9b4da8716` put the shell in `xsh` and made `xshi` a link to it. Its rows are a
`cargo dev dist --docker never` build with the pinned Crabc. The same build of
its base, `76126d335`, has an `xsh` of 33,532,704 bytes and an `xshi` of
34,833,056, so the shell adds 1,407,616 bytes to `xsh` and an installation of
both names is 33,425,440 bytes smaller.

When a product of a release is more than 1 MB larger than its last row, add rows
for that release and name the change that caused it.

On 2026-11-16 the pinned x86_64 Linux image built source
`12827bb0be864a42747ec82f60560fda1b8578cd` with the `release` profile,
`xsh/net xsh/tools xsht/native-tests` (the then-unified invocation), and
static musl. GNU `strip --strip-all`
produced these sizes. These are release-profile sizes, not `dist` sizes.

| Product | Stripped `release` bytes |
|---|---:|
| `xsh` | 37,262,856 |
| `xsht` | 47,003,080 |
| `xshi` | 403,400 |

The existing 5% size gate compares like profiles and targets. Its
`dist` reference is the last row of each product above.
[Testing](TESTING.md#performance-baseline) records the CPU measurements.


## Publish a release

A release is the prerelease `release-<sha>`: per-product binaries and
`.tar.xz` archives for `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-musl` and `aarch64-apple-darwin`, plus the core archive
and `SHA256SUMS`. Release only a commit on master, or one that master will
contain, whose Test and Lint runs passed.

### With the workflow

Darwin releases from `laputa-systems/xsh` on `master` use the
`smol-macos-arm64-xcode27` runner. Forks and other refs use `xcode-27`.
The build and test logs include CPU time and peak resident memory.
The Darwin checkout has no Git LFS objects. If that changes, provision
Git LFS on the guest before enabling LFS checkout.

`.github/workflows/release.yml` starts when Test finishes on a push to master and
waits up to 90 minutes for that commit's Lint. Publication requires the latest
exact-commit push run of both workflows to pass. A commit that already has its release is skipped. So is a commit whose
changes since the newest published release touch only paths that
`dev/ci-changed-paths.txt` skips (tickets, the roadmap and dated records): its
shipped bytes cannot differ, and the run reports a `Release skipped` notice
naming that release. The comparison is with the newest release rather than the
parent, because the workflow drops superseded waiting runs. A dispatch, no prior
release, a release that is not an ancestor, a failed lookup and any other path
publish. The prerelease
publishes as soon as the Linux assets are built, using `cargo dev release
validate|archive --targets` for the Linux triples. The Darwin assets, their archive and the full `SHA256SUMS` are
added when the macOS build finishes, after a check that the Linux
archive checksums are unchanged. That build is `.github/workflows/release-darwin.yml`,
which the release starts. While it waits for a Mac, later Linux releases go on,
and of the Darwin builds behind it only the newest is kept. Dispatch it with a
commit in `sha` to add the assets to an older release. Dispatch `release.yml` to release a master
commit by hand; dispatch requires every other workflow on the commit to be
green.

### What the release tests

On Linux, `cargo dev dist` builds the shipped `xsh` and `xsht` once, links
`xshi` to `xsh`, and also builds the unshipped `xsh-test-helper` for the suite. `cargo dev release
test-runner linux` then runs the full native `xsht test` suite against those
exact files under `target/$TARGET/dist`, without rebuilding any shipped
product. Before running it verifies the `.work/ci-plan/native-products.json`
receipt written by `cargo dev dist` (commit, tree, target, profile, native test
inventory and each product's SHA-256), so a missing product or a product whose
digest changed since the build fails the release. `xsht` is the one shipped
product built with `xsht/native-tests,xsht/allocator-bun`; `xsh`
stays without native-test seams. The few child scripts that need the `test`
module, `TestContext`, test fakes or fixture environment overrides run a
verification `xsh` built from source by the split build; the suite itself and
every other child run the shipped files. The native suite therefore exercises
the shipped LLVM build, fat LTO, `immediate-abort`, `build-std`, target CPU
(`x86-64-v3` or Armv8-A with crypto) and the selected C library (Crabc or
stock musl).

The Linux release keeps only the Rust test the native suite and CI do not
cover: the `core_compat_extra` `split::` cases, which run under the
resource-limited container. They are built in verification once in a separate
non-privileged container, before the native suite, into the target directory
that the split container mounts, so their quota starts only for test execution.
That build also supplies the verification `xsh` for the native suite's
native-test children. The rest of the verification Rust suite and its product
rebuild were dropped because the
release preflight requires the latest exact-commit push run of Test and Lint to
pass (`dev/release_ci.xsh`), and Test's `Test on Ubuntu (rust)` and `Test on
Ubuntu (native)` gates require the Rust shards and native suite to have passed
on that commit or on a pull-request run of the same tree (`dev/ci_reuse.xsh`).
CI also covers the privileged Rust and native tests. The CI test builds use
Forge and stock musl with no target-CPU flags, so only the release native suite
covers the shipped LLVM products, C library and target CPU.

Darwin has no CI test lane at the same commit, so its release test-runner still
builds and runs the verification Rust and native suite from source, keeping
that unique macOS coverage. The dist profile and receipt support the prebuilt
native path in code, but the Darwin release runner's prebuilt proof is pending.

### Without the workflow

XSH is the fleet's integration point, so a release should not wait on a busy
queue. When the workflow cannot start or finish promptly, any maintainer may
build and publish the same release from their own hosts. Run the workflow's
steps for each target, on a commit whose push runs of Test and Lint both passed,
because the Linux release does not repeat the Rust tests those runs cover. Use the
workflow's environment: `XSH_CODEGEN=llvm`,
`XSH_LIBC=crabc`, `CARGO_INCREMENTAL=0`, `XSH_SOURCE_REVISION=<sha>`, and
`RELEASE_TAG=release-<sha>` for packaging.

```sh
cargo dev dist --target TRIPLE --docker always --ci    # Darwin: --docker never
cargo dev release test-runner linux --target TRIPLE    # Darwin: test-runner darwin
cargo dev release smoke --target TRIPLE
RELEASE_TAG=release-<sha> cargo dev release package --target TRIPLE
```

Darwin also sets `CFLAGS_aarch64_apple_darwin=-mcpu=apple-m1` and
`CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS='-C target-cpu=apple-m1'`. Gather
every target's `dist/` into one checkout of the commit, then run:

```sh
cargo dev release validate
cargo dev release core
cargo dev release archive
cargo dev release receipts
(cd dist && sha256sum -c SHA256SUMS)
gh api repos/laputa-systems/xsh/git/refs -f ref=refs/tags/release-<sha> -f sha=<sha>
gh release create release-<sha> dist/* --prerelease --verify-tag --title release-<sha> --notes '<provenance>'
```

Write in the notes where each target was built and tested, and name any test
that failed on a host for a host reason. Compare each uploaded asset's size and
`sha256` digest with the local file.

The notes of the first release with [#1679](https://github.com/laputa-systems/xsh/pull/1679) also say this: "HTTP requests now use
the proxy that `HTTPS_PROXY`, `http_proxy`, `ALL_PROXY` and `NO_PROXY` name. A
program that already runs with these variables set starts using the proxy. To
keep a host direct, list it in `NO_PROXY`."

Build each target on a host of its architecture. Only macOS hosts may run arm64
emulation; Linux hosts never register binfmt or qemu. On an x86-64 Linux host,
leave the outer target `RUSTFLAGS` unset; the Docker dist sets its own. Hosts that differ from the hosted runners produce known
failures:

- **arm64 Linux built under Docker Desktop on macOS.** Running the Linux
  binaries on the macOS host can't work, so run `smoke` and `package` inside
  the pinned test image: `target/aarch64-unknown-linux-musl/debug/xsh
  dev/main.xsh -- release smoke|package ...`. The bind mount rejects raw byte
  file names, sparse holes and supplementary groups, so six `fs_transfer`
  tests fail there. The arm64 Linux CI job on the same commit stands in for
  them.
- **macOS.** The host needs a `readelf` on PATH; rustup's `llvm-tools`
  `llvm-readobj`, linked as `readelf`, works. Raise the open-file limit with
  `ulimit -n 10240` in a POSIX shell, because `fcntl(F_DUPFD, 300)` fails at
  the default 256. Endpoint scanners can change atime, which fails the `cp`,
  `install` and `stat` timestamp tests.
- **Shared build caches.** A rustc wrapper such as kache can stall when its
  daemon is overloaded. Set `CARGO_BUILD_RUSTC_WRAPPER=` for release builds
  on such hosts.

### The portable release

A standard x86-64 Linux product needs an x86-64-v3 processor. Some releases also have a
prerelease `portable-<sha>`, which holds `xsh` and `xsht` of `release-<sha>` built for every
x86-64 processor, down to a Core 2, and their checksums. It is built by hand from a clean
checkout of the released commit on an x86-64 Linux host with Docker and `qemu-system-x86_64`:

```sh
cargo dev release portable --tag release-<sha>
cargo dev release publish-portable --tag release-<sha>
```

The first command builds with `XSH_PORTABLE=1` under `target/portable`, runs the release smoke
checks, boots both binaries alone in an emulated Core 2 (`dev/portable_guest.xsh`, which also runs
an `xsht test` there; `XSH_GUEST_KERNEL` names a kernel other than the first `/boot/vmlinuz*`) and
writes the four assets to `target/portable/assets`. `XSH_PORTABLE` changes only the processor flags of Rust, the rebuilt
standard library and C, and the Cargo target directory. Run the native suite on the result with
`XSH_PORTABLE=1 cargo dev release test-runner linux`. The second command publishes the assets, and
refuses when `release-<sha>` is missing, the checkout is another commit or has changes, or the
`portable-<sha>` tag exists.

HTTP requests, SSH, HMAC and Ed25519 use Graviola, which needs AES, PCLMULQDQ, ADX, BMI and AVX2.
On an older processor they fail with an error that names what is missing. A plain `http://` request
fails too, because every client loads its TLS settings first.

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
For local troubleshooting, `XSH_TEST_IMAGE` selects an already loaded image;
`XSH_TEST_IMAGE_BUILD=1` explicitly builds a local image.

## G0 release candidate

G0 is complete. The candidate is the single immutable XSH commit `b268b5007`,
tagged `xsh-g0-rc1`, with its xsh, xsht, xshi, and core script products.

The G0 freeze admitted only these changes:

- correctness, data-loss, and resource-ownership repairs;
- fixes that Laputa's G0 consumers need;
- test and documentation corrections;
- verification repairs without which a result cannot be trusted.

New APIs, codecs, language changes, speculative optimization, and verification
features waited for a later milestone. An inference failure belonged to G0 only
when it breaks a documented language guarantee or a Laputa program.

XSH-53 and XSH-54 (supervised DHCPv4 and syslog) add APIs on `master` under the
owner's campaign authorization. They are outside the frozen G0 candidate.

A result counts only for the executable and source it ran. Any later executable
change reruns the affected qualification. A later commit whose diff touches only
planning records carries its qualification results forward.

### Scope exclusions

- Performance and resource gates do not block G0. The owner waived the quiet-host requirement on 2026-10-28, and
  no G0 claim depends on a timing.
- The graphical profile is outside G0, so Laputa's Muon build blocker does not
  gate it.
- macOS, Linux aarch64, and Asterinas are outside the G0 claim.

### Recorded result

All four completion criteria hold for `b268b5007`.

1. **Native failures.** Every failing selector in the last full native run has a
   recorded cause, a focused reproducer, and a repair or an out-of-scope reason.
2. **Combined run.** A privileged run on `8d7330542`, whose products and tests
   are identical to the candidate's, passed 14,588 tests with 151 skips and one
   incomplete. The incomplete gate test saw commits land on the checkout during
   the run and passes on a quiet tree. Of the skips, 72 are the
   private-namespace lane's tests, which pass 72 of 72 on the same products. The
   other 79 need root, external network or TLS fixtures, or tools absent from
   the image.
3. **Laputa suites.** Laputa's check, test, PM, xinit, and system suites pass
   with the candidate's products, with recipes that rebuild rather than reuse
   cached artifacts.
4. **Laputa qualification.** An earlier `make verify` with the candidate's
   seed found no XSH defect and eight Laputa defects, fixed through Laputa
   `9485988`. One uninterrupted run at Laputa `7d550bc` then passed every step.

Identities of the passing run:

- **Seed:** XSH `b268b5007`, clean, `release, lto=false`, x86_64-musl. Product
  sha256 prefixes: `xsh` `abb9e5cffd31e9ec`, `xsht` `4e964e4271999830`, `xshi`
  `f6355b0fca563977`.
- **Kernel:** artifact `3c602079f1ed…`, rebuilt from clean.
- **Profile:** `qemu-dwl-foot` generation `d37ec0bbb131…`.
