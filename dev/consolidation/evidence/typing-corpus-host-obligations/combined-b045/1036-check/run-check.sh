#!/usr/bin/env bash
set -Eeuo pipefail
lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-corpus-b235
source_lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-constant-proofs
products=/home/josh/d/laputa-systems/xsh/.work/wt/typing-constant-proofs/.work/tmp/typing-constant-proofs/products-b045485b8
original=$lane/.work/tmp/corpus/original
reduced=$lane/.work/tmp/corpus/combined-b045-supported/candidate
attempt=$lane/.work/tmp/corpus/combined-b045-supported-check-$(date -u +%Y%m%dT%H%M%SZ)-$$
mkdir "$attempt"
mkdir "$attempt/state"
state=$attempt/state
cidfile=
baseline_guard() {
  python3 - <<'PYBASE'
from pathlib import Path
import hashlib
baseline = Path('/home/josh/d/laputa-systems/xsh/.work/wt/typing-corpus-b235/.work/tmp/corpus/combined-b045-check-20261017T101126Z-13032')
files = ['original/laputa.status', 'original/laputa.stderr', 'original/laputa.stdout', 'original/xsh.status', 'original/xsh.stderr', 'original/xsh.stdout', 'state/products.after', 'state/products.before', 'state/source.after', 'state/source.before', 'state/views.after', 'state/views.before']
h=hashlib.sha256()
for name in files: h.update(name.encode()+b'\0'+(baseline/name).read_bytes())
assert h.hexdigest()=='31ae1fa079365e6eb48e50224378696e32e3117c12b9fcc9c5e67abb00972adc'
for domain,count in [('xsh',10),('laputa',1)]:
 assert (baseline/f'original/{domain}.status').read_text()=='0\n'
 text=(baseline/f'original/{domain}.stderr').read_text()
 assert f'xsht check: {count} file' in text and 'lower ' in text
print('REUSED original eleven-root baseline',baseline,h.hexdigest())
PYBASE
}
source_guard() {
  [ "$(git -C "$lane" rev-parse HEAD)" = ec258b52b382e2942cd5ed39d99512f540d417bf ]
  [ "$(git -C "$lane" rev-parse 'HEAD^{tree}')" = 1181262141098f6742138aa75048575a19b09bf3 ]
  [ -z "$(git -C "$lane" status --porcelain)" ]
  [ "$(git -C "$source_lane" rev-parse HEAD)" = ca656e99c82bf4014ee997917022f08bf4ac95e6 ]
  [ "$(git -C "$source_lane" rev-parse 'HEAD^{tree}')" = e975bd5a6edcedb5a445f247f8c157835e03fcc3 ]
  [ -z "$(git -C "$source_lane" status --porcelain)" ]
  git -C "$source_lane" rev-parse HEAD 'HEAD^{tree}'
}
product_guard() {
  printf '%s  %s\n' 5ee74bd0e28601b9e93ef0ca09687e6ae20b526d01817088455fb937128bc6d6 "$products/xsh" 8d250f134735d7c5e3895ddbb48b97be0acc62f82a3be2e2483268971a21d2f5 "$products/xsht" 5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d "$products/xsh-test-helper" | sha256sum -c -
}
view_guard() {
  python3 "$lane/dev/consolidation/typing-corpus/view_digest.py" "$original" "$reduced"
}
prove_absence() {
  inspected_id=$1
  receipt=$2
  if docker inspect "$inspected_id" >"$receipt.stdout" 2>"$receipt.stderr"; then
    printf '0\n' >"$receipt.status"
    return 1
  else
    inspect_status=$?
    printf '%s\n' "$inspect_status" >"$receipt.status"
    [ "$inspect_status" = 1 ] && [ "$(wc -l <"$receipt.stderr")" = 1 ] && { grep -Fxq "Error: No such object: $inspected_id" "$receipt.stderr" || grep -Fxq "error: no such object: $inspected_id" "$receipt.stderr"; }
  fi
}
cleanup() {
  result=$?
  trap - EXIT INT TERM
  if [ -n "$cidfile" ] && [ -f "$cidfile" ]; then
    container_id=$(cat "$cidfile")
    if ! prove_absence "$container_id" "$state/inspect-cleanup-before"; then
      [ "$(cat "$state/inspect-cleanup-before.status")" = 0 ] || result=1
      docker rm -f "$container_id" >>"$state/cleanup.log" 2>&1 || result=1
    fi
    if prove_absence "$container_id" "$state/inspect-cleanup-after"; then printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"; else result=1; fi
  fi
  baseline_guard >"$state/baseline.after" || result=1
  source_guard >"$state/source.after" || result=1
  product_guard >"$state/products.after" || result=1
  view_guard >"$state/views.after" || result=1
  cmp "$state/views.before" "$state/views.after" || result=1
  printf '%s\n' "$result" >"$state/exit.status"
  printf 'attempt %s exit %s\n' "$attempt" "$result"
  exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
baseline_guard >"$state/baseline.before"
source_guard >"$state/source.before"
product_guard >"$state/products.before"
view_guard >"$state/views.before"
printf 'original\t14287\te3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899\ncandidate\t14287\tde282646a029c64ed55fc42f8c5cd284649c822b889503ea63df92d27d91ea25\n' | cmp - "$state/views.before"
result=0
for label in reduced; do
  if [ "$label" = original ]; then view=$original; else view=$reduced; fi
  logs=$attempt/$label
  mkdir -p "$logs/tmp"
  cidfile=$state/$label.cid
  docker run --rm --init --name "xsh-typing-combined-check-$$-$label" --cidfile "$cidfile" --platform linux/amd64 --user 1000:1000 --cpus=4 --cpuset-cpus=28-31 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
    --volume "$view:/views:ro" --volume "$products:/tools:ro" --volume "$logs:/scratch:rw" \
    --env TMPDIR=/scratch/tmp --env PATH=/tools:/usr/bin:/bin --env LC_ALL=C --env TZ=UTC --workdir /views/xsh \
    sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c -c 'set +e
    timeout 180 xsht check core/wc.xsh core/cut.xsh core/tr.xsh core/date.xsh core/lib/date_parse.xsh core/system-report.xsh dev/gates.xsh dev/internal.xsh dev/docker.xsh dev/main.xsh >/scratch/xsh.stdout 2>/scratch/xsh.stderr
    echo $? >/scratch/xsh.status
    cd /views/laputa
    timeout 180 xsht check pm/plan_json.xsh >/scratch/laputa.stdout 2>/scratch/laputa.stderr
    echo $? >/scratch/laputa.status
    [ "$(cat /scratch/xsh.status)" = 0 ] && [ "$(cat /scratch/laputa.status)" = 0 ]' >"$logs/docker.stdout" 2>"$logs/docker.stderr" || result=1
  container_id=$(cat "$cidfile")
  prove_absence "$container_id" "$state/inspect-$label-after" || result=1
  printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"
  [ "$(cat "$logs/xsh.status")" = 0 ] || result=1
  [ "$(cat "$logs/laputa.status")" = 0 ] || result=1
  grep -Eq '^xsht check: 10 files .*lower ' "$logs/xsh.stderr" || result=1
  grep -Eq '^xsht check: 1 file .*lower ' "$logs/laputa.stderr" || result=1
done
exit "$result"
