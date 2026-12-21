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
| ripgrep | Repository checks |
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
gives.

Use `cargo dev gate PATH...` for the narrowest check owned by changed paths.
`cargo dev gate --plan PATH...` lists the selected cases without building or
starting Docker. `cargo dev gate --full` is the full local integration gate for
pre-release verification: every declared Rust harness, the native corpus, the
documentation owner, the repository checks and the structural ratchets. It is
not part of the cold first-run proof.

`cargo dev check` is a non-mutating development gate. It builds the release
products and runs clippy, `xsht check`, `xsht lint`, the core contracts, the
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
backend: builds, tests, clippy, benchmarks and the tools themselves, in CI and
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

Measured on 2026-12-12 with the fork's release `release-aaf861b4` (Forge
0.2.0.nightly20261109) against plain Cargo, same toolchain, profile
`verification`, target `x86_64-unknown-linux-musl`, on a shared 4-core cloud VM:

| | LLVM | Forge, no fallback |
| --- | --- | --- |
| Cold build wall time | 6:32 | 3:11 |
| Cold build CPU time | 1,187 s | 501 s |
| Cold build peak memory | 5.18 GB | 6.69 GB |
| `xsh` size | 56.67 MB | 42.79 MB |
| `xsht` size | 67.39 MB | 49.75 MB |

- Rebuilds with Forge give byte-identical binaries.
- `dev/performance/core_bench` (15 workloads, 7 interleaved runs): geometric
  mean of Forge over LLVM run time is 0.98, inside this VM's noise. awk is 3 to
  6% slower with Forge at every size. Memory in use is 2 to 3 MB lower.
- The native suite fails the same tests under both backends on that VM (152
  need root, namespaces, network or missing tools), with one exception:
  `test_gnu_dd_bytes_log` runs `dd` under `ulimit -s 256`. It needed 368 KB of
  stack with Forge at first, 288 KB after the fork's stack slot sharing fix,
  and 240 KB after the rebase onto upstream Forge; LLVM needs 256 KB.
- Platforms: CI builds strictly with Forge on Linux arm64 musl. A strict
  `x86_64-unknown-linux-musl` build of `xsh` ran in an Alpine chroot. macOS
  arm64 is in the release but has not built XSH yet. There is no x86_64 macOS
  release and no glibc host release; a backend built against a glibc rustc
  works, so glibc support needs only more release archives in the fork.

Before `dist` and the Release workflow move to Forge: measure run time and the
dd stack on quiet native hardware (arm64 and x86_64), build and test XSH with
Forge on macOS arm64, and check that a Forge release build is reproducible
across hosts. Each toolchain move needs a fork release built for the new
nightly.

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

[`.niceforge/workflows/lint.yml`](../.niceforge/workflows/lint.yml) runs the static gates on a Niceforge runner, a
linux/arm64 Debian VM, beside the unchanged GitHub workflows: `xsht check` and `xsht lint` on release builds of
`xsh` and `xsht`. It has not run on a sealed commit of this repository (see below), so it is not a required check.

- `.niceforge/toolchain` installs the toolchain named by `rust-toolchain.toml` through `rustup-init` pinned by
  digest, and kache from the release pinned in the script, also by digest. `.niceforge/gate lint` builds and
  runs the gates, then removes `target` so the step checkpoint stays small. The VM has 8 GiB of memory
  (`.niceforge/runner.Smolfile`); the release build of `xsh` was killed for lack of memory at 4 GiB.
- The toolchain and the kache store are two caches of tar.gz parts of at most 60 MiB, keyed by
  `rust-toolchain.toml` with `.github/tools.lock.json`, and by `Cargo.lock` with `rust-toolchain.toml`.
- The host target is glibc and the backend is LLVM. The Forge backend is not used.

Measured on a clone of `16dc0dd` on an Apple Silicon host (4 CPUs, 8 GiB in the VM). GitHub's `lint` job takes about
8 minutes with a warm Forge store.

| Run | Wall | Toolchain | Build | `xsht check` | `xsht lint` |
| --- | --- | --- | --- | --- | --- |
| Cold, no cache | 28 min | 34 s | 668 s | 24 s | 15 s |
| Warm, both caches restored | 15 min | 60 s | 44 s | 39 s | 13 s |

Most of the wall time is checkpoint capture and publication, 0.5 to 2.5 GB per step.

Not run natively, with the reason:

- `docs check`: it failed with `StageError.MissingTool` for `target/release/xsh` from `dev/cargo_steps.xsh`
  after the build, and the cause was not found.
- Tests (`Dockerfile.test`, sharded): they need a privileged Docker daemon and an Alpine musl image. The guest has no
  Docker or Podman.
- Forge codegen: the backend loads only into a musl-host `rustc`, and the guest is glibc.
- Lean formal: the inventory check needs `fetch-depth: 0`, and the sealed checkout has no history.
- Release packaging: it needs Docker and a fat-LTO build that takes over an hour on GitHub.
- amd64: the runner is linux/arm64.

This repository cannot be sealed. A Niceforge source holds at most 4096 files, 64 MiB in total and 16 MiB per file,
and with no symlinks. The tree has 12207 tracked files and 108 MB, so the controller refuses the push
(`too_many_files`) and no workflow here is dispatched. The measurements above ran the same scripts in a small sealed
repository that cloned this one at a pinned commit.

## Optional tools

Lean 4.35.0 is required for `formal/` only. Install Lean using the
[Lean installation guide](https://lean-lang.org/install/) and use the pinned
version in `formal/lean-toolchain`. See [formal/README.md](../formal/README.md)
for the project commands. The pinned test image provides
rust-lld. For optional x86-64 container acceleration, install a musl-compatible
[mold release](https://github.com/rui314/mold/releases) at `/usr/local/bin/mold`
and follow the [kache installation instructions](https://github.com/joshuarli/kache#install)
to install its binaries in `~/.cargo/bin`. Both must be present for the
container adapter to use them. When the container has Forge, it links with
mold and does not use kache. Benchmarks, release packaging, cross builds, and macOS
verification have additional requirements in [Testing](TESTING.md) and
[Release engineering](RELENG.md).
