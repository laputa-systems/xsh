# Bun baseline product for December 2026

Use the `x86_64-unknown-linux-musl` Bun product below for the December 2026
XSH performance comparisons. Its release asset, build inputs, executable hash,
architecture, and Linux linkage are pinned here.

## Product identity

| Item | Identity |
|---|---|
| Bun | `1.4.6-dev.eb788fcf` |
| Upstream source | [`eb788fcfeac80f6e701a25086672237775e02fe3`](https://github.com/oven-sh/bun/commit/eb788fcfeac80f6e701a25086672237775e02fe3) |
| Build repository | [`a7a40e19efcfec692ea6f23f14633d55c84e92a2`](https://github.com/laputa-systems/bun-build/commit/a7a40e19efcfec692ea6f23f14633d55c84e92a2) |
| Candidate identity | `aa83484e35bb1be06e28111a461a4bd72a51a125ce20144bb669b2a520db8967` |
| Target | `x86_64-unknown-linux-musl` |
| Source archive SHA-256 | `906a0494e2f2610497cde8dff387a0613fffad61655a0f3fe55221dacc9825a2` |
| Build patch SHA-256 | `c34a9bb1fe0d63c7147b6ea3dcda399f877ae4af86261142733171ca98604fb5` |
| Release archive SHA-256 | `a5671e4cd438faecd141367c147c04d32ad02cff20a65ba2a5c0481ceec08ef8` |
| Executable SHA-256 | `206054ba2c4e6ff11261279748d45753454dabcd2bc56d3878c530d4b39557b0` |

The release is the prerelease [`release-a7a40e19efcfec692ea6f23f14633d55c84e92a2`](https://github.com/laputa-systems/bun-build/releases/tag/release-a7a40e19efcfec692ea6f23f14633d55c84e92a2).
GitHub reports the x86_64 musl archive digest and size as the same values as
the local manifest: SHA-256 `a5671e4c…` and 53,570,908 bytes. The manifest
digest is `ccc64dda81e22263c61079d005278eddd6053ae0374a70d556d40da05b41f099`.
The release tag points directly to the build repository commit above.

The build record reports executable size 163,421,432 bytes and the executable
hash above. The checked release extraction and the benchmark product have that
same hash.

## Upstream changes in the source history

The pinned Bun commit descends from merge `9952656fd8e569086e1d2c086aad88a2c435480d`
for [#49603](https://github.com/oven-sh/bun/pull/49603) and merge
`e01728573dece7859b8c2bc7bc16bfe3140eb843` for
[#49035](https://github.com/oven-sh/bun/pull/49035). GitHub compares each merge
commit with the pinned source and reports no commits behind. The source is
nine commits past #49603 and 152 commits past #49035.

PR #49603 adds single-threaded DEFLATE, Brotli, and zstd encoders and decoders.
Its `node:zlib` whole-buffer operations make one native call, and it removes the
second inflater. The PR states that compressed bytes can change while remaining
valid and deterministic. Its measurements and output-size claims belong to
that PR and are not measurements of this product.

PR #49035 replaces `google/brotli` with Bun's safe Rust encoder and decoder.
The new encoder and decoder crate forbids unsafe code. Checked wrappers keep
the Highway kernels at the boundary. The PR reports the x86_64 encoder matches
the v1.2.1 output, while a few arm64 outputs can differ.

## Build and platform details

The `controlled-ninja.patch` patch provides a pinned Ninja override and
compiler-wrapper controls. For Linux musl it selects a static link with
`-static`, links musl's `c`, `pthread`, and `dl` interfaces, and avoids Bun
replacing musl's signal functions. The checked tree's source key is derived
from the source archive digest and normalized patch digest.

`file` identifies the executable as ELF 64-bit x86-64. `readelf` reports an
`EXEC` executable with no interpreter and no dynamic section. Its GNU stack is
read-write and non-executable. The build manifest identifies the target as
`x86_64-unknown-linux-musl`; the build patch selects the fully static musl
profile.

The static Linux build supports Bun's built-in modules. Loading shared
libraries with `bun:ffi` or native Node add-ons is unsupported for this product.
The local qualification record passes its expected unsupported results for
both interfaces.

## Reproduce the identity checks

From the XSH checkout, inspect the immutable release tag and asset digests:

```sh
gh api repos/laputa-systems/bun-build/git/ref/tags/release-a7a40e19efcfec692ea6f23f14633d55c84e92a2 --jq '.object.sha'
gh release view release-a7a40e19efcfec692ea6f23f14633d55c84e92a2 --repo laputa-systems/bun-build --json tagName,isDraft,isPrerelease,publishedAt,assets,url
gh api repos/oven-sh/bun/compare/9952656fd8e569086e1d2c086aad88a2c435480d...eb788fcfeac80f6e701a25086672237775e02fe3 --jq '{status,ahead_by,behind_by}'
gh api repos/oven-sh/bun/compare/e01728573dece7859b8c2bc7bc16bfe3140eb843...eb788fcfeac80f6e701a25086672237775e02fe3 --jq '{status,ahead_by,behind_by}'
gh run view 47252678163 --repo laputa-systems/bun-build --json status,conclusion,url
gh run view 47249748430 --repo laputa-systems/bun-build --json status,conclusion,url
```

Compare the local archive and manifest against the GitHub asset digests:

```sh
sha256sum ../bun-build/dist/x86_64-unknown-linux-musl/bun-1.4.6-dev.eb788fcf-x86_64-unknown-linux-musl.tar.xz
sha256sum ../bun-build/dist/x86_64-unknown-linux-musl/bun-1.4.6-dev.eb788fcf-x86_64-unknown-linux-musl.manifest.json
```

Extract only the executable from the archive, then inspect its type, hash, and
ELF headers:

```sh
mkdir -p .work/tmp/perf-dec03-measure/bun-product
tar -xJf ../bun-build/dist/x86_64-unknown-linux-musl/bun-1.4.6-dev.eb788fcf-x86_64-unknown-linux-musl.tar.xz -C .work/tmp/perf-dec03-measure/bun-product --strip-components=2 bun/bin/bun
sha256sum .work/tmp/perf-dec03-measure/bun-product/bun
file .work/tmp/perf-dec03-measure/bun-product/bun
readelf -h -l -d -W .work/tmp/perf-dec03-measure/bun-product/bun
```

The build repository's local verification record reports successful version,
revision, JavaScript, TypeScript, imports, bundling, test, compilation,
installation, package-script, HTTP, TLS, crypto, DNS, worker, subprocess,
filesystem, SQLite, and Intl checks. The frozen-lockfile check expects and gets
exit status 1. The static Linux product reports dynamic loading as unsupported
for N-API and FFI, as expected. The two GitHub release workflow runs for the
build commit are cancelled. Use the local qualification results and published
asset digests as evidence, not those workflow runs.
