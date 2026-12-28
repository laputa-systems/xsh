# Fleet tool adoption: Forge, kache, Crabc

This page is the reference recipe for moving another laputa-systems Rust repository
onto Forge codegen, kache, and (where it is realistic) Crabc. XSH is the
reference implementation; the files named here are the ones to copy from.

## 1. Pin the toolchain

Forge releases name the rustc nightly they are built for (`0.2.4.nightly20261109`
needs `nightly-2026-11-09`). A repository's `rust-toolchain.toml` must pin that
nightly:

```toml
[toolchain]
channel = "nightly-2026-11-09"
components = ["rust-src", "llvm-tools"]
```

## 2. Forge (CI)

Lock the Forge release into `.github/tools.lock.json` (the lock needs Python and
the buildlib module; see buildlib's README):

```sh
python -m buildlib tools lock forge --tag release-a64817340a324123b77c432f0c6c04350fe098a2 --lock .github/tools.lock.json
```

Put every `FORGE_*` build setting in `.github/forge.env` — at least
`FORGE_NO_LLVM_FALLBACK=1` so an unadmitted construct fails instead of falling back
to LLVM. `forge-restore` exports that file and folds it into the store cache key
together with `Cargo.lock`, `rust-toolchain.toml` and `.github/tools.lock.json`.
Do not put `FORGE_STORE`, `FORGE_HOME` or `FORGE_BACKEND` in it: the action sets
those and rejects them in the file.

```yaml
      - uses: laputa-systems/buildlib/setup@v0.17.0
        with:
          tools: forge
          lock: .github/tools.lock.json
      - id: forge
        uses: laputa-systems/buildlib/forge-restore@v0.17.0
        with:
          target: aarch64-unknown-linux-musl   # the job's compilation target, or native
      - run: forge test --locked
      - uses: laputa-systems/buildlib/forge-save@v0.17.0
        if: github.ref == 'refs/heads/master'
        with:
          key: ${{ steps.forge.outputs.key }}
          cache-hit: ${{ steps.forge.outputs.cache-hit }}
```

Rules that matter:

- Run `forge <cargo subcommand>` (`build`, `run`, `test`, `bench`, `check`, `doc`,
  `rustc`) instead of `cargo`. A Forge step is the same argv with `forge` in place
  of `cargo`.
- A job uses Forge or kache, not both. Forge replaces `RUSTC_WRAPPER` caches for the
  builds it runs.
- Only `master` saves caches (a PR save counts against the repository's 10 GB cache
  budget and evicts master's); PR runs restore master's.
- For a container build, pass `container: 'true'` on `forge-save` (and restore with
  `container: 'true'` on `forge-restore`); see buildlib's README and
  `.github/workflows/ci.yml` lines around `forge-restore`/`forge-save`.
- **Host platform:** the released Forge Linux plugin requires a musl host
  (`aarch64-unknown-linux-musl` / `x86_64-unknown-linux-musl`). On a glibc runner
  such as ubuntu-26.04, `forge test`/`forge build` with
  `FORGE_NO_LLVM_FALLBACK=1` fails with `plugin requires a
  aarch64-unknown-linux-musl host`; only the metadata-only `forge check` works
  there. So on glibc Linux CI either run `forge` only for `check`, or run Forge
  codegen inside a musl container (XSH does the latter: its Linux jobs build in
  the pinned `xsh/test` musl image, see `dev/ci_container.xsh`), and leave cargo
  test jobs on kache. Forge codegen works directly on macOS hosts (aarch64 and
  x86_64) and on musl hosts.

## 3. Forge (local host)

```sh
python -m buildlib tools install forge --lock .github/tools.lock.json   # prints the bin dir
forge setup --backend "$(dirname "$(dirname "$(command -v forge)")")/lib/librustc_codegen_forge.dylib"   # .so on Linux
forge doctor
```

`forge setup` installs the plugin under `~/.forge/backend/<nightly>/` and records
which nightly it belongs to. `forge doctor` then checks the plugin, toolchain,
linker (`ld-prime`), native C/C++ cache and store. Put the `forge` bin directory
first on `PATH` (or name the executable with `XSH_FORGE` in XSH's tooling): the
backend beside it in `../lib` is what Forge loads, and without `forge` on `PATH`
XSH's `cargo dev` steps select LLVM. Running `forge build` locally prints that it
replaces `build.rustc-wrapper` (kache) for that build; local runs then populate
`~/.forge/store` and `~/.forge/native-cache`.

## 4. kache

Local: kache lives at `~/.cargo/bin/kache` and `~/.cargo/config.toml` selects it
globally, with the wrapper known to cc-rs:

```toml
[build]
rustc-wrapper = ".cargo/bin/kache"

[env]
CC_KNOWN_WRAPPER_CUSTOM = "kache"
HOST_CC = "clang"
HOST_CXX = "clang++"
```

CI (for jobs that stay on cargo, i.e. do not run Forge): lock both assets from one
kache release, select them in `setup`, and wrap the build:

```sh
python -m buildlib tools lock kache --tag release-d7e00e2c13a2da2c6fefe840e493fe32b8521071 --lock .github/tools.lock.json
python -m buildlib tools lock kache-engine --tag release-d7e00e2c13a2da2c6fefe840e493fe32b8521071 --lock .github/tools.lock.json
```

```yaml
      - uses: laputa-systems/buildlib/setup@v0.17.0
        with:
          tools: kache
          lock: .github/tools.lock.json
      - id: kache
        uses: laputa-systems/buildlib/kache-restore@v0.17.0
        with:
          target: native
      - run: cargo test --locked
      - uses: laputa-systems/buildlib/kache-save@v0.17.0
        with:
          key: ${{ steps.kache.outputs.key }}
          cache-hit: ${{ steps.kache.outputs.cache-hit }}
```

Container jobs mount `KACHE_CACHE_DIR`, set `RUSTC_WRAPPER=kache`, install the locked
kache binaries inside the container, stop the daemon with `kache daemon stop`, and
pass `container: 'true'` on `kache-save`. Rawzip's `test.yml` is a working kache
CI example.

## 5. Crabc

Crabc is a small `no_std` Unix runtime (libc, CRT, compiler helpers). Its support
today is **Linux AArch64 only**; **Linux x86-64 is in development and not yet
supported**, and nothing else is a target. XSH is the only consumer: XSH's Linux
release products link Crabc, while tests, CI, `cargo dev install` and every other
build stay on stock musl (`XSH_LIBC=musl` is the stock-musl fallback).

What adopting Crabc requires in a repository that wants it (realistic on Linux
AArch64 static PIE builds today):

- `dev/crabc.lock`: one pinned archive per Linux target (URL, size, SHA-256, Crabc
  commit). Installing it extracts to `$XDG_CACHE_HOME/laputa-tools/crabc/<sha256>`;
  `XSH_CRABC` names an already-extracted product instead.
- A linker wrapper (`dev/crabc-linker.sh` in XSH): static PIE through `mold`, giving
  mold Crabc's `rcrt1.o`, `crti.o`, `libc.a`, `crabc-builtins`, `crtn.o` and unwinder
  in place of Rust's self-contained musl objects, writing a link trace (`--trace`)
  that a verification step checks.
- A C compiler wrapper (`dev/crabc-cc.sh` in XSH): `clang` with `--target=$TARGET`,
  `-nostdinc -isystem $XSH_CRABC/sysroot/usr/include`, plus `TARGET` and `XSH_CRABC`
  in the build environment.
- Build flags `--cfg=rustix_use_libc`, `-C link-self-contained=no` (and
  `-static-pie` on AArch64), and the environment from `dev/libc.xsh`
  (`crabc_environment`).
- The release workflow sets `XSH_LIBC=crabc`; verification requires one link trace
  per product, naming only Cargo outputs and Crabc files and containing Crabc's CRT
  objects and `libc.a`, with no `PT_INTERP` or `DT_NEEDED`.

For every other repository — and for x86-64 Linux anywhere — stay on stock musl
(or the platform libc). Do not wire Crabc until its x86-64 target is supported and
the repository has the selection, linker/compiler wrappers and trace verification
above. See XSH's [RELENG](RELENG.md#c-library) for the qualified configuration.

## Reference files in XSH

| File | Role |
| --- | --- |
| `rust-toolchain.toml` | pins `nightly-2026-11-09` |
| `.github/tools.lock.json` | locks `forge`, `kache`, `kache-engine` and other tools |
| `.github/forge.env` | `FORGE_NO_LLVM_FALLBACK=1` |
| `.github/workflows/ci.yml` | `setup` with `tools: cpython forge`, `forge-restore`/`forge-save` |
| `dev/codegen.xsh` | chooses Forge or LLVM for `cargo dev` steps; `XSH_CODEGEN`, `XSH_FORGE` |
| `dev/libc.xsh` | Crabc vs musl selection and the Crabc environment |
| `dev/crabc.lock` | pinned Crabc archive per Linux target |
| `dev/crabc-linker.sh`, `dev/crabc-cc.sh` | links and compiles C against Crabc |
