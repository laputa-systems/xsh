#!/usr/bin/env bash
set -euo pipefail
lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-on-consolidation
scratch=$lane/.work/tmp/typing-integration
harness=$lane/.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
docker run --rm --init --platform linux/amd64 --cpus=4 --memory=8g --memory-swap=8g \
  --network=none --entrypoint /harness --volume "$harness:/harness:ro" \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  runtime::eval::indexed::full::schema::tests:: --nocapture >"$scratch/schema.stdout" 2>"$scratch/schema.stderr"
