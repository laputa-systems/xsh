# Fleet tool adoption: Forge, kache, Crabc

Use this recipe to qualify Forge code generation, Kache and Linux Crabc in a
Rust repository. The examples use Buildlib v0.17.0. XSH's Test workflow
currently pins v0.16.1, whose setup action already defaults to XSH.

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

Set `BUILDLIB` to the absolute path of the [Buildlib v0.17.0 checkout](https://github.com/laputa-systems/buildlib/tree/e8fc4e6f1d9f1e1f34ced0924faf5b3fbd363660).
Run its XSH installer from the consumer root to lock the Forge release.

```sh
sh "$BUILDLIB/setup/run" tools lock forge --tag release-a64817340a324123b77c432f0c6c04350fe098a2 --lock .github/tools.lock.json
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
- Forge currently owns the compiler wrapper for its builds. Never stack two
  `RUSTC_WRAPPER` implementations.
- Every Rust qualification through Forge sets `FORGE_NO_LLVM_FALLBACK=1`. A
  fallback-capable run does not qualify Forge. The Buildlib-pinned tool install,
  environment and container own the compiler inputs; do not assemble a second
  local toolchain path around them.
- The Forge restore/save cache is a temporary, scoped exception to shared
  caching. Keep it until FKC delivers Kache shared caching that identifies Forge,
  codegen, IR and LTO inputs. Do not share or reuse a cache across configurations
  whose identities differ.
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

On Linux musl, use the plugin from the same verified payload. On macOS the
library suffix is `.dylib`.

```sh
forge_bin=$(sh "$BUILDLIB/setup/run" tools install forge --lock .github/tools.lock.json)
export PATH="$forge_bin:$PATH"
export FORGE_NO_LLVM_FALLBACK=1
forge setup --backend "$forge_bin/../lib/librustc_codegen_forge.so"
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
sh "$BUILDLIB/setup/run" tools lock kache --tag release-d7e00e2c13a2da2c6fefe840e493fe32b8521071 --lock .github/tools.lock.json
sh "$BUILDLIB/setup/run" tools lock kache-engine --tag release-d7e00e2c13a2da2c6fefe840e493fe32b8521071 --lock .github/tools.lock.json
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

Crabc is a small `no_std` Unix runtime (libc, CRT, compiler helpers). XSH pins
Linux AArch64 and x86-64 products from the same Crabc release; these are the
only eligible targets. Other Linux targets use stock musl, and macOS uses its
native ABI. The pins in `dev/crabc.lock` are the shipped production pins, not
the older revisions used in the matched qualification run:

| Linux target | Production release | Archive SHA-256 | Matched qualification revision |
| --- | --- | --- | --- |
| `aarch64-unknown-linux-musl` | [`release-d783a643`](https://github.com/joshuarli/crabc/releases/tag/release-d783a6435c41f0878d7556039c93f2fdb12867ba) | `aef7b689f518e24c73b246cdae021e434a1f53cd00d7ac73241c1f2bab0b5ed1` | `727c97e7d` |
| `x86_64-unknown-linux-musl` | [`release-d783a643`](https://github.com/joshuarli/crabc/releases/tag/release-d783a6435c41f0878d7556039c93f2fdb12867ba) | `2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888` | `727c97e7d` |

The matched native run qualified both architectures with Crabc `727c97e7d`,
Forge `4aafc513` and strict no-fallback codegen. The shipped Linux release
uses Crabc `d783a6435c41f0878d7556039c93f2fdb12867ba` but builds Rust with
LLVM; its Crabc final link uses `dev/crabc-linker.sh`, while the matched run
used Crabc's `owned_rust_link.py` and bundled mold. See the [release comparison](RELENG.md#c-library)
for the full differences. Do not describe the shipped Rust release as Forge
qualified. CI and test builds are separate and use strict Forge where configured.

What adopting Crabc requires in a repository that wants it:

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

Require a Crabc pin, target-specific compiler and linker setup, static-link
trace verification, and the consumer's own runtime gate before adoption. Route
runtime defects to Crabc and codegen defects to Forge; fix shared producer
defects there instead of adding consumer workarounds. Keep the release and
consumer gates distinct. See XSH's [RELENG](RELENG.md#c-library) and the
[joint guest and runtime gates](roadmap.md#crabc-linked-xsh-on-asterinas).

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
