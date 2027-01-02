# Set up development on Ubuntu

From a clone on Ubuntu 24.04, install the development tools and locked crates:

```sh
scripts/setup-dev
. "$HOME/.cargo/env"
```

Run the script as root, or as a user who can install packages with `sudo` or
`su`. For Docker access as a non-root user, start a new login session after the
script adds the user to the `docker` group. Start the Docker service if it is
not running. Docker group membership grants root-equivalent access.

The script installs these packages:

| Package | Consumer |
| --- | --- |
| build-essential | Rust native dependencies and build scripts |
| ca-certificates, curl | rustup and HTTPS downloads |
| docker.io | Linux verification image |
| git | Source checkout and verification |
| git-lfs | Large-file-enabled checkouts |
| musl-tools | Host C compiler for the product target's C boundary |
| pkg-config | Native dependency discovery |
| python3 | Development and test helpers |
| ripgrep (pinned `laputa-systems/rg` release, not apt) | Repository checks |
| sudo | Package administration |
| xz-utils | Unpacking the pinned ripgrep release |
| zip | Native archive tests |

The pinned toolchain is selected by `rust-toolchain.toml`. Rustup installs its
components and Cargo fetches the lockfile through the configured mirror.
Ubuntu 24.04 supplies Python 3.12. Performance helpers require Python 3.11 or
newer.

## Build and verify

The repository owns its verification through `cargo dev`; [Testing](TESTING.md)
describes the cases and profiles behind each command.

```sh
cargo dev build
cargo dev test linux
```

`cargo dev build` compiles `xsh` and `xsht` for the host target into
`target/debug`. `cargo dev test
linux` runs the Rust and native Linux suite, including the privileged tests,
inside the image pinned by `Dockerfile.test` and `dev/images.lock`; it needs a
working Docker daemon and downloads that image on first use.

The verification commands drive the `docker` CLI, so any engine serving the
Docker Engine API works. Development hosts run
[ctrs](https://github.com/laputa-systems/ctrs) instead of dockerd: start it as
its [OpenRC service](https://github.com/laputa-systems/ctrs/blob/main/docs/openrc.md)
and set `DOCKER_HOST=unix:///run/ctrs/docker.sock`. The full `cargo dev test
linux` suite passed on ctrs `96ffc26`, and the `lane/root-native` and
`lane/namespace-native` gates on ctrs `ee9fec6`, with the results Docker 29
gives. The `lane/cgroup-native` gate passed on ctrs `9394424`.

Use `cargo dev gate PATH...` for the narrowest check owned by changed paths.
`cargo dev gate --plan PATH...` lists the selected cases without building or
starting Docker. `cargo dev gate --full` is the full local integration gate for
pre-release verification: every declared Rust harness, the native corpus, the
documentation owner, the repository checks and the structural ratchets. It is
not part of the cold first-run proof.

`cargo dev check` is a non-mutating development gate. It builds the release
products and runs `cargo check` with warnings denied, `xsht check`, `xsht lint`, the core contracts, the
generated-documentation check, the deprecated-import contract and
`git diff --check`.

## Batch integration

Use `cargo dev pr-batch` to integrate several pull requests together by default.
The command reports included and skipped requests; pass `--push` to publish the
integration branch and dispatch its test and lint workflows. Run `cargo dev
pr-batch --help` for selection options.

If the batch fails, identify the failing pull request from the test name, drop
it, comment on that pull request, and rebuild the batch. When the batch is
green, merge its head into master with a merge commit and close the included
pull requests with a pointer to that commit.

## Codegen backend

The dev tooling compiles every Cargo step with
[Forge](https://github.com/laputa-systems/forge) instead of rustc's LLVM
backend: builds, tests, checks, benchmarks and the tools themselves, in CI and
locally. Coverage steps and the Release workflow stay on LLVM. `dist` steps
also stay on LLVM by default; explicit `XSH_CODEGEN=forge` selects them on a
Linux target, passing `--no-store --no-llvm-fallback` through the build.
Darwin stays on LLVM. `dev/codegen.xsh` makes the choice for each step:

| `XSH_CODEGEN` | Backend |
| --- | --- |
| unset | Forge for ordinary steps when `forge` is on `PATH` with its backend in `../lib` beside it, otherwise LLVM; `dist` stays LLVM |
| `forge` | Forge, and an error when it is missing; for `dist`, only Linux targets are accepted, and Darwin is an error |
| `llvm` | LLVM |

`XSH_FORGE` names a `forge` executable to use instead of the one on `PATH`.
A step runs as `forge <command>` with the same arguments, and `FORGE_BACKEND`
names the backend unless the environment already does.

CI installs the `forge` release pinned in `.github/tools.lock.json` with
[buildlib](https://github.com/laputa-systems/buildlib), keeps the Forge store
between runs with buildlib's `forge-restore` and `forge-save` actions (only master
runs save it and the Lean build; pull requests restore master's), and sets
the Forge options in `.github/forge.env`. That file sets
`FORGE_NO_LLVM_FALLBACK=1`, so a crate Forge cannot compile fails the build
instead of falling back to LLVM. To use the same release locally, install it
from the lock and put it first on `PATH`:

```sh
dirs=$(python -m buildlib tools install forge --lock .github/tools.lock.json)
PATH="$dirs:$PATH"
```

The release has archives for musl Linux and Apple silicon hosts. Its backend
loads only into the pinned toolchain's rustc for the same host, so a glibc
Linux host keeps LLVM: leave that `forge` off `PATH`, or set
`XSH_CODEGEN=llvm`.

The Docker test container is musl Linux, so it builds with Forge on any host
once the release for the container's target is installed. The dev tool looks
for it where buildlib installs the pinned release, mounts it read-only, and
uses it in place of kache; `XSH_DOCKER_FORGE` names another install
directory, the one that holds `bin/forge` and `lib/`. Install it with the
container's target, which on an Apple silicon Mac or an arm64 Linux host is:

```sh
python -m buildlib tools install forge --target aarch64-unknown-linux-musl --lock .github/tools.lock.json
```

Without it the container builds with LLVM, and `XSH_CODEGEN=forge` makes
that an error. A Docker `dist` run mounts Forge only for explicit
`XSH_CODEGEN=forge` on a Linux target, and builds its interpreter and distribution products with `--no-store --no-llvm-fallback`; default `dist`, Darwin and coverage mount none. The container keeps its
Forge store in `target/forge-store`. Run the dev tool as `cargo dev`, not under `forge run`:
a program `forge run` starts inherits its wrapper settings, and the Cargo steps
that stay on LLVM would pick them up.

### Forge status and open work

Measured on 2026-12-25 with `release-a6481734` (Forge 0.2.4.nightly20261109, the pinned
one) against plain Cargo: the same nightly, `-p xsh -p xsht` in the `dev` profile, target
`x86_64-unknown-linux-musl`, on a Ryzen 9 9950X with other work running. Medians of seven
interleaved rounds, except the cold build, which ran once:

| | LLVM wall | Forge wall | LLVM CPU | Forge CPU |
| --- | --- | --- | --- | --- |
| Cold build | 79.2 s | 55.8 s | 338 s | 417 s |
| Edit `src/runtime/process.rs` | 15.4 s | 16.1 s | 28.4 s | 69.7 s |
| Edit `src/runtime/eval/lower.rs` | 12.9 s | 15.3 s | 20.4 s | 52.8 s |
| Edit `crates/xsht/src/lint.rs` | 2.6 s | 2.7 s | 5.0 s | 8.5 s |

Forge wins a cold build. After an edit it takes as long as LLVM and uses 1.7 to 2.6 times
the CPU, and 0.2.4 is no faster than 0.2.3. CI builds cold or from the store, which is
where it helps.

- Rebuilds with Forge give byte-identical binaries.
- `dev/performance/core_bench.xsh` (15 workloads, 7 interleaved runs): geometric
  mean of Forge over LLVM run time is 0.98, inside this VM's noise. awk is 3 to
  6% slower with Forge at every size. Memory in use is 2 to 3 MB lower.
- The native suite fails the same tests under both backends on that VM (152
  need root, namespaces, network or missing tools), with one exception:
  `test_gnu_dd_bytes_log` runs `dd` under `ulimit -s 256`. It needed 368 KB of
  stack with Forge at first, 288 KB after the fork's stack slot sharing fix,
  and 240 KB after the rebase onto upstream Forge; LLVM needs 256 KB. The
  checker used that stack, and it now runs on its own thread under a low limit.
- Platforms: CI builds strictly with Forge on Linux arm64 musl. A strict
  `x86_64-unknown-linux-musl` build of `xsh` ran in an Alpine chroot. macOS
  arm64 is in the release but has not built XSH yet. There is no x86_64 macOS
  release and no glibc host release; a backend built against a glibc rustc
  works, so glibc support needs only more release archives in the fork.

Before `dist` and the Release workflow move to Forge: measure run time on quiet
native hardware (arm64 and x86_64), build and test XSH with
Forge on macOS arm64, and check that a Forge release build is reproducible
across hosts. Each toolchain move needs a fork release built for the new
nightly.

## macOS builds

A macOS build needs neither Xcode nor its command line tools. It needs Rust and, on `PATH`,
[Zig](https://ziglang.org/download/), which compiles the C sources. Programs link against `sdk/`, which
holds stubs of the system symbols that owned programs import. After a link fails on an undefined system
symbol, add the symbol in buildlib and write the stubs again with its `darwin-sdk` command.

`dev/darwin-ld` is the linker. It runs the mold release that `.github/tools.lock.json` pins when
buildlib's cache or `usr` has it, and otherwise the `lld` that ships with Rust. `dist`, install and
release test builds always take `lld`; so does any build with `XSH_DEV_LINKER=lld`. To install the
pinned mold without `usr`, run this in a checkout of buildlib 0.17.0 or newer:

```sh
sh setup/run tools install mold --lock "$XSH_CHECKOUT/.github/tools.lock.json"
```

Changing the linker does not relink a program that is already up to date. Mold's warnings are off,
because rustc hides the common ones only when Apple's `ld` gives them; its errors still stop the build.

These are wall times for linking the 219 MB debug `xsht` against the stubs, in rotation, 11 times each, on
an M1 Max at load 20 to 23 (2027-01-02, mold 3.1.0):

| Linker | Median | Slowest |
| --- | --- | --- |
| Rust's `lld` | 2.5 s | 3.2 s |
| Rust's `lld`, 4 threads | 3.0 s | 3.3 s |
| Apple's `ld` | 1.8 s | 4.1 s |
| mold, 4 threads | 1.2 s | 2.1 s |

Mold runs with four threads, the fastest choice on a moderately busy host and on an
overloaded one. These are wall times for linking the 208 MB debug `xsht` in rotation
at nice 19 on an M5 Max with 18 processors (2026-12-25, mold 3.1.0, Apple ld-27106.1):

| Linker | Median, slowest of 11 at load 10 to 17 | Median, slowest of 9 at load 44 to 48 |
| --- | --- | --- |
| Apple's `ld` | 0.68 s, 1.91 s | 8.3 s, 18.0 s |
| mold, 1 thread | 0.97 s, 2.25 s | 19.0 s, 25.3 s |
| mold, 2 threads | 0.54 s, 0.81 s | 6.5 s, 19.6 s |
| mold, 4 threads | 0.35 s, 0.67 s | 4.0 s, 14.2 s |
| mold, its default of one per processor | 0.37 s, 6.26 s | 8.2 s, 18.7 s |

## Cold capsule costs

A cold `ubuntu:24.04` x86-64 container with eight CPUs, an inner Docker daemon
on the `vfs` storage driver, and a fresh clone of this repository at the lane
commit measured the following. The host was shared and loaded, so these are
wall times on a busy host, not best-case figures.

| Step | Wall time |
| --- | --- |
| `scripts/setup-dev` as root | 44 s |
| `cargo dev build` | 117 s |
| pinned image pull, nested `vf` daemon | 314 s |

`cargo dev test linux` then builds the Rust and native suites inside the pinned
image. See [Testing](TESTING.md#linux) for what it runs.

The host builds the Linux musl product target, so the host needs that target's
standard library and a C toolchain for it; `scripts/setup-dev` installs both.
On an x86-64 host the build also links through the toolchain's `rust-lld`,
which the pinned toolchain supplies and `scripts/setup-dev` puts on `PATH`.

Verification runs Docker containers. Where the host is itself a container,
start a daemon inside it and run the capsule privileged. A nested host that
cannot use the overlay storage driver fails to extract an image layer with
`failed to convert whiteout file ...: operation not permitted`; start the inner
daemon with `dockerd --storage-driver=vfs` instead. On a cgroup v2 host the
outer container must also delegate its cgroup controllers before anything else
runs in it, or the memory-limited containers verification starts fail with
`cannot enter cgroupv2 "/sys/fs/cgroup/docker" with domain controllers`. Start
it the way the official `docker:dind` image does:

```sh
docker run -d --privileged --cgroupns private ubuntu:24.04 sh -c '
  mkdir -p /sys/fs/cgroup/init
  xargs -rn1 < /sys/fs/cgroup/cgroup.procs > /sys/fs/cgroup/init/cgroup.procs || :
  sed -e "s/ / +/g" -e "s/^/+/" < /sys/fs/cgroup/cgroup.controllers > /sys/fs/cgroup/cgroup.subtree_control
  exec sleep infinity'
```

These are nested-Docker details only; a normal host uses its default storage
driver and cgroup layout.

## Niceforge

The [Niceforge workflows](../.niceforge/workflows/) run beside the authoritative GitHub checks. They use the pinned
Linux arm64 musl test image in a VM guest configured with 8 CPUs and 12 GiB of memory. Lint invokes the same
inside-image Forge build, `xsht check`, `xsht lint`, and docs check as GitHub.

Test runs `build-lib` and the unsharded Rust plan. Four guest-specific `XSH_CI_SKIP` filters apply to Cargo tests of
the `xsh` package; GitHub does not set them. Niceforge does not run `build-xsh` or its source receipt, the native
`xsht` shards, or the Lean formal and lexer/grammar checks. The sealed checkout has no `.git`, and some native tests
require interfaces the guest does not expose.

Release builds and smoke-tests only `aarch64-unknown-linux-musl` with LLVM and Crabc, then packages, validates, and
uploads artifacts. It does not run GitHub’s release test-runner or qualify x86-64 and Darwin. GitHub remains the
full test and release authority.

[PR #971](https://github.com/laputa-systems/xsh/pull/971) reports green lint, test, and package runs on a local
Niceforge instance at `ad49a07`, and ten assets published under that instance’s branch rule. Warm M1 Max job
times, with one job running at a time, were 7.2 minutes for lint, 17.1 for the Rust-only test, and 26.3 for the
ARM64 package. These pilot measurements are neither matched GitHub comparisons nor p90 qualification.

## Optional tools

Lean is required for `formal/` only. Install the version in
`formal/lean-toolchain` using the
[Lean installation guide](https://lean-lang.org/install/). See [formal/README.md](../formal/README.md)
for the project commands. The pinned test image provides
rust-lld. For optional x86-64 container acceleration, install a musl-compatible
[mold release](https://github.com/joshuarli/mold/releases) at `/usr/local/bin/mold`
and follow the [kache installation instructions](https://github.com/joshuarli/kache#install)
to install its binaries in `~/.cargo/bin`. Both must be present for the
container adapter to use them. When the container has Forge, it links with
mold and does not use kache. Benchmarks, release packaging, cross builds, and macOS
verification have additional requirements in [Testing](TESTING.md) and
[Release engineering](RELENG.md).

### Checked browser experiment

Build the optional example and run its Node differential against the indexed evaluator
from the repository root.

```sh
cargo build --locked --release --features checked-browser --example checked-browser
cargo test --locked --profile verification --features checked-browser --lib checked_browser -- --include-ignored
cargo test --locked --profile verification --features checked-browser --example checked-browser
target/release/examples/checked-browser --module experiments/checked-browser/visible.xsh visible.mjs
```

Use a fresh destination. The example checks the whole input before publishing.
With `--module`, import the pure functions by their XSH names. Without it,
the Fleet experiment gets one Boolean arrow expression. Callers supply strings
and arrays of strings in declaration order. The module differential also exercises
string results, conditional labels and URL prefix tests. For a conditional
result, write `return if status == "on" { "Disable" } else { "Enable" }`.
The compiler handles a single expression. A bare leading `if` lowers to
a statement. Browser APIs and input validation stay in the host.
