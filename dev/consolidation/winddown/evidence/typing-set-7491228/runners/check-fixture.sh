#!/usr/bin/env bash
set -Eeuo pipefail
readonly root=/home/josh/d/laputa-systems/xsh
readonly lane=$root/.work/wt/typing-set-proof
readonly product_dir=${1:?qualified product directory is required}
readonly fixture=${2:?XSH fixture path is required}
readonly scratch=${3:?scratch directory is required}
readonly image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
mkdir -p "$scratch/tmp"
docker run --rm --init --platform linux/amd64 --cpuset-cpus=14-15 --cpus=4 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:ro" \
  --volume "$product_dir:/products:ro" \
  --volume "$fixture:/input.xsh:ro" \
  --volume "$scratch:/scratch:rw" \
  --workdir /work \
  --env PATH=/products:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  --env TMPDIR=/scratch/tmp \
  --env LC_ALL=C --env TZ=UTC \
  "$image" -c 'set -euo pipefail
if /products/xsht check /input.xsh > /scratch/stdout.log 2> /scratch/stderr.log; then status=0; else status=$?; fi
printf "%s\n" "$status" > /scratch/exit-status.txt
' >"$scratch/docker.stdout" 2>"$scratch/docker.stderr"
