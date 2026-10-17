#!/usr/bin/env bash
set -euo pipefail

readonly root=/home/josh/d/laputa-systems/xsh
readonly lane=$root/.work/wt/typing-on-consolidation
git -C "$lane" diff --quiet cd5202584e098c193ddbb4a5810ec89a39c78f2c HEAD -- . ":!dev/consolidation/evidence/typing-successor-cd5202584"
[ -z "$(git -C "$lane" status --porcelain -- . ":!dev/consolidation/evidence/typing-successor-cd5202584")" ]
readonly scratch=$lane/.work/tmp/typing-successor-final
readonly target_dir=$lane/.work/target-typing-integration
readonly image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
readonly linker=$lane/dev/musl-linker.sh

mkdir -p "$scratch/tmp" "$scratch/logs/debug-products"
docker run --rm --init \
  --platform linux/amd64 --cpuset-cpus=0-3 --cpus=4 --memory=8g --memory-swap=8g \
  --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:ro" \
  --volume "$target_dir:/target:rw" \
  --volume "$scratch:/scratch:rw" \
  --volume xsh-cargo-registry:/root/.cargo/registry \
  --volume xsh-consolidation-kache:/root/.cache/kache \
  --volume /home/josh/.cargo/bin/kache:/usr/local/bin/kache:ro \
  --volume /usr/local/bin/mold:/usr/local/bin/mold:ro \
  --volume /usr/lib/libjemalloc.so.2:/usr/lib/libjemalloc.so.2:ro \
  --volume "$linker:/usr/local/bin/xsh-mold-linker:ro" \
  --workdir /work \
  --env CARGO_HOME=/root/.cargo \
  --env CARGO_TARGET_DIR=/target \
  --env TARGET=x86_64-unknown-linux-musl \
  --env CARGO_BUILD_JOBS=4 \
  --env CARGO_NET_OFFLINE=true \
  --env RUSTC_WRAPPER=/usr/local/bin/kache \
  --env CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker \
  --env 'CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol' \
  --env LD_PRELOAD=/usr/lib/libjemalloc.so.2 \
  --env TMPDIR=/scratch/tmp \
  "$image" -c 'cargo build --locked --offline --profile verification --target "$TARGET" -p xsh --bin xsh -p xsht --bin xsht > /scratch/logs/debug-products/cargo.stdout.log 2> /scratch/logs/debug-products/cargo.stderr.log'
