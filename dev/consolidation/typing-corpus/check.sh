#!/usr/bin/env bash
set -Eeuo pipefail
lane=$(git rev-parse --show-toplevel)
view=$1
logs=$2
products=/home/josh/d/laputa-systems/xsh/.work/wt/typing-host-anchor-b235/.work/target-typing-host-anchor-b235/x86_64-unknown-linux-musl/verification
image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
case "$view:$logs" in "$lane/.work/"*:"$lane/.work/"*) ;; *) exit 2 ;; esac
mkdir -p "$logs/tmp"
printf '%s  %s\n' 96fef96bb1443ffec2d621bb14c2d693e930ad1511d92aa6d8fa00a55e0304ef "$products/xsh" 687ef44beda59d9395ccaacc35b63c247bc906629602e796f9fd24351ef44cb6 "$products/xsht" | sha256sum -c -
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
