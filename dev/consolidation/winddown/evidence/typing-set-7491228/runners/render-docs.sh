#!/usr/bin/env bash
set -Eeuo pipefail
readonly root=/home/josh/d/laputa-systems/xsh
readonly lane=$root/.work/wt/typing-set-proof
readonly product_dir=${1:?qualified product directory is required}
readonly expected_source=${2:?qualified source commit is required}
readonly scratch=$root/.work/tmp/typing-set-proof/docs
readonly image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
[[ $(git -C "$lane" rev-parse HEAD) == "$expected_source" ]]
mkdir -p "$scratch/tmp"
docker run --rm --init --platform linux/amd64 --cpuset-cpus=12-15 --cpus=4 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:rw" \
  --volume "$product_dir:/products:ro" \
  --volume "$scratch:/scratch:rw" \
  --workdir /work \
  --env PATH=/products:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  --env XSH_MODULE_PATH=/work/dev \
  --env TMPDIR=/scratch/tmp \
  --env LC_ALL=C --env TZ=UTC \
  "$image" -c '/products/xsh dev/consolidation/winddown/evidence/typing-set-7491228/render-docs.xsh' \
  >"$scratch/docker.stdout" 2>"$scratch/docker.stderr"
