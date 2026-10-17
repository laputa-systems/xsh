#!/usr/bin/env bash
set -euo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-successor-0deeb9c7
[ "$(git -C "$lane" rev-parse HEAD)" = d6a70a2374f01dfad1017c3ba54306e0fb121956 ]
[ -z "$(git -C "$lane" status --porcelain)" ]
scratch=$lane/.work/tmp/qualification
mkdir -p "$scratch"
(cd "$lane" && sha256sum -c "$lane/.work/tmp/qualification/qualified-products.sha256")
cp "$lane/dev/consolidation/evidence/typing-successor-cd5202584/render-docs.source.txt" "$scratch/render-docs.xsh"
products=$lane/.work/target-qualification/x86_64-unknown-linux-musl/verification
docker run --rm --init \
  --platform linux/amd64 --user 1000:1000 --cpus=2 --memory=2g --memory-swap=2g --network=none \
  --entrypoint /bin/bash --volume "$lane:/work:rw" --volume "$lane:$lane:ro" --volume "$root/.git:$root/.git:ro" --volume "$scratch:/scratch:rw" \
  --volume "$products:/target:ro" --workdir /work --env XSH_MODULE_PATH=/work/dev \
  --env TMPDIR=/scratch --env PATH=/target:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  -c '/target/xsh /scratch/render-docs.xsh' >"$scratch/docs.stdout" 2>"$scratch/docs.stderr"
(cd "$lane" && sha256sum -c "$lane/.work/tmp/qualification/qualified-products.sha256")
