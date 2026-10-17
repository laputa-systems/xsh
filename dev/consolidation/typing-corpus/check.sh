#!/usr/bin/env bash
set -Eeuo pipefail
lane=$(git rev-parse --show-toplevel)
view=$1
logs=$2
products=/home/josh/d/laputa-systems/xsh/.work/wt/typing-successor-0deeb9c7/.work/target-qualification/x86_64-unknown-linux-musl/verification
image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
case "$view:$logs" in "$lane/.work/"*:"$lane/.work/"*) ;; *) exit 2 ;; esac
mkdir -p "$logs/tmp"
printf '%s  %s\n' f19e7d500ec480f17312e3d242a40f76e74e11365e7a86e4ff848f21a32f7b78 "$products/xsh" a333f3452d76b92b0c88a8eee2ff3e8411ca20af8dd3aaf30a4b8562cd98a213 "$products/xsht" | sha256sum -c -
docker run --rm --init --platform linux/amd64 --user 1000:1000 --cpus=4 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$view:/views:ro" --volume "$products:/tools:ro" --volume "$logs:/scratch:rw" \
  --env TMPDIR=/scratch/tmp --env PATH=/tools:/usr/bin:/bin --env LC_ALL=C --env TZ=UTC --workdir /views/xsh \
  "$image" -c 'set +e
  timeout 180 xsht check core/wc.xsh core/cut.xsh core/tr.xsh core/date.xsh core/lib/date_parse.xsh core/system-report.xsh dev/gates.xsh dev/internal.xsh dev/docker.xsh dev/main.xsh >/scratch/xsh.stdout 2>/scratch/xsh.stderr
  echo $? >/scratch/xsh.status
  cd /views/laputa
  timeout 180 xsht check pm/plan_json.xsh >/scratch/laputa.stdout 2>/scratch/laputa.stderr
  echo $? >/scratch/laputa.status
  cat /scratch/xsh.status /scratch/laputa.status'
