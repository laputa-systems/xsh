FROM oci.17166969.xyz/owned-tools@sha256:be78618c72ffc8bba93ab4cab1ed965372d6a58050f749af1258f486513c2021 AS tools

FROM oci.17166969.xyz/fleet/alpine@sha256:2d75a80170d9754876d0afe00242df944d95f78d69098c39b1651fcb5aa789c4

# The owned musl clang links build scripts and Charon. musl-dev supplies the C
# runtime files, and libgcc the unwinder the musl-host rustc_driver loads.
# Proc-macros and charon-driver link it by its unversioned name.
COPY --from=tools /opt/laputa /opt/laputa
RUN apk add --no-cache curl libgcc musl-dev \
 && ln -s /usr/lib/libgcc_s.so.1 /usr/lib/libgcc_s.so

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo \
    PATH=/opt/charon/bin:/opt/cargo/bin:/opt/laputa/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    CC=clang AR=llvm-ar \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=clang

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
  | sh -s -- -y --no-modify-path --profile minimal \
      --default-host x86_64-unknown-linux-musl \
      --default-toolchain nightly-2026-09-17 \
      --component rustc-dev,llvm-tools,rust-src \
 && rustc -Vv

# The Aeneas release bundles a glibc Charon linked against the glibc
# rustc_driver, so Charon is built here from the commit that release bundles.
# rustc_driver ships only as a dylib, so charon-driver links dynamically.
RUN CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS='-C target-feature=-crt-static' \
    cargo install --locked --root /opt/charon \
      --git https://github.com/AeneasVerif/charon \
      --rev 454586e9b770231e66d2062993e632dfc06463e2 charon \
 && rm -rf /opt/cargo/git /opt/cargo/registry \
 && chmod -R a+rX /opt/rustup /opt/cargo /opt/charon
