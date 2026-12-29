# Provenance

The donor is [oven-sh/bun `src/malloc` at
`3dd184c415dd4582ab634d3aee39b917ca967b08`](https://github.com/oven-sh/bun/tree/3dd184c415dd4582ab634d3aee39b917ca967b08/src/malloc),
which includes [PR #50355](https://github.com/oven-sh/bun/pull/50355).
[Bun's notice](https://github.com/oven-sh/bun/blob/3dd184c415dd4582ab634d3aee39b917ca967b08/LICENSE.md)
places Bun and the mimalloc-derived portions of `src/malloc` under MIT.
See [LICENSE](LICENSE) for the notices.

Extraction changes:

- Standalone Cargo metadata and Rust `GlobalAlloc` entry point, with no Bun
  crate dependencies. The donor's tests and allocator-specific compiler cfgs
  are retained.
- No C header, C symbol exports, malloc/operator-new interposition, or Bun-only
  fast-path, JavaScriptCore and garbage-collector shims. The remaining
  mimalloc-shaped functions are Rust-only so the donor tests can exercise
  the allocator beneath `GlobalAlloc`.
- The existing `os/` boundary owns platform calls and TLS. macOS uses
  compiler-managed thread-local storage instead of libpthread's private
  numbered TLS slot. Thread-exit cleanup remains on the donor's pthread key.
- The donor's Windows backend and Android- and FreeBSD-only code are not
  retained, in keeping with XSH's [platform policy](../../docs/ARCHITECTURE.md#platform-policy).
  Linux and macOS allocation semantics and allocator metadata layout are unchanged.

This is an application allocator, not a libc implementation. It uses pthread
and other OS/libc facilities and has not been qualified for interposition.
