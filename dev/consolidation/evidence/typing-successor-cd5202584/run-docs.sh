#!/usr/bin/env bash
set -euo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-on-consolidation
git -C "$lane" diff --quiet cd5202584e098c193ddbb4a5810ec89a39c78f2c HEAD -- . ":!dev/consolidation/evidence/typing-successor-cd5202584"
[ -z "$(git -C "$lane" status --porcelain -- . ":!dev/consolidation/evidence/typing-successor-cd5202584")" ]
scratch=$lane/.work/tmp/typing-successor-final
mkdir -p "$scratch"
(cd "$lane" && sha256sum --check "$lane/dev/consolidation/evidence/typing-successor-cd5202584/products-before.sha256")
cp "$lane/dev/consolidation/evidence/typing-successor-cd5202584/render-docs.source.txt" "$scratch/render-docs.xsh"
products=$lane/.work/target-typing-integration/x86_64-unknown-linux-musl/verification
flock "$root/.work/consolidation/infra/native-suite.lock" docker run --rm --init \
  --platform linux/amd64 --user 1000:1000 --cpus=2 --memory=2g --memory-swap=2g --network=none \
  --entrypoint /bin/bash --volume "$lane:/work:rw" --volume "$lane:$lane:ro" --volume "$root/.git:$root/.git:ro" --volume "$scratch:/scratch:rw" \
  --volume "$products:/target:ro" --workdir /work --env XSH_MODULE_PATH=/work/dev \
  --env TMPDIR=/scratch --env PATH=/target:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  -c '/target/xsh /scratch/render-docs.xsh' >"$scratch/docs.stdout" 2>"$scratch/docs.stderr"
(cd "$lane" && sha256sum --check "$lane/dev/consolidation/evidence/typing-successor-cd5202584/products-before.sha256")
