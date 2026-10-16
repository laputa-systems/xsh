#!/usr/bin/env bash
set -euo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-dev-module-parity
scratch=$lane/.work/tmp/typing-dev-module-parity
mkdir -p "$scratch"
cp "$lane/dev/consolidation/winddown/evidence/typing-dev-module-parity-5fade8ca1/render-docs.xsh" "$scratch/render-docs.xsh"
products=$lane/.work/target-typing-dev-module-parity/x86_64-unknown-linux-musl/debug
flock "$root/.work/consolidation/infra/native-suite.lock" docker run --rm --init \
  --platform linux/amd64 --cpus=2 --memory=2g --memory-swap=2g --network=none \
  --entrypoint /bin/bash --volume "$lane:/work:rw" --volume "$scratch:/scratch:rw" \
  --volume "$products:/target:ro" --workdir /work --env XSH_MODULE_PATH=/work/dev \
  --env TMPDIR=/scratch --env PATH=/target:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  -c '/target/xsh /scratch/render-docs.xsh' >"$scratch/docs.stdout" 2>"$scratch/docs.stderr"
