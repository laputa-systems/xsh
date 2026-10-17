#!/usr/bin/env bash
set -Eeuo pipefail
lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-corpus-b235
native_lock=/home/josh/d/laputa-systems/xsh/.work/consolidation/infra/native-suite.lock
products=/home/josh/d/laputa-systems/xsh/.work/wt/typing-constant-proofs/.work/tmp/typing-constant-proofs/products-b045485b8
source_lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-constant-proofs
scratch=$lane/.work/tmp/corpus/combined-b045-supported
harness=$scratch/harness
original=$lane/.work/tmp/corpus/original
reduced=$scratch/candidate
selectors=$scratch/native-witnesses.tsv
image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
corpus_guard() {
  [ "$(git -C "$lane" rev-parse HEAD)" = 09f036927a7b2962e10c0148d8749b231f9fa053 ]
  [ "$(git -C "$lane" rev-parse 'HEAD^{tree}')" = 308289eb11f3488fc7f24afc1c7bb035569058d1 ]
  [ -z "$(git -C "$lane" status --porcelain)" ]
  git -C "$lane" rev-parse HEAD 'HEAD^{tree}'
  printf '%s  %s\n' db810ed897aad9a1ae531c51d583e84b0e59629e59a7a6dbe678f8563ce53aa6 "$selectors" 0212c5bb08d7faa5948fdeb6f26cc1329440bf4532d3473d896ab0be6b8a0154 "$lane/dev/consolidation/typing-corpus/view_digest.py" 5e68ee72f23ee02b9b6c80fa1ddbfc3cebb0edd43df788d4a759e1ec1b995e48 "$harness/test-collection-reduction.xsh" 5b3fc46a9e1cdf86778d4258c99115b094b59d8a4f011cc999447c3954e34c36 "$harness/xsht-config.ini" 07aca0d2e074c8ba00245f7b4162170b301a04558152d84e30ab9596fb6f43b7 "$scratch/native-coverage.tsv" 48b420ab173be0be1228e3943919bd51224de582da9c67342141f9b6221de263 "$harness/test-network-unsupported.xsh" | sha256sum -c -
}
lock_guard() {
  [ -f "$native_lock" ] && [ ! -L "$native_lock" ]
  [ "$(stat -c '%i' "$native_lock")" = 62012470 ]
  stat -c '%d:%i %a' "$native_lock"
}
source_guard() {
  [ "$(git -C "$source_lane" rev-parse HEAD)" = ca656e99c82bf4014ee997917022f08bf4ac95e6 ]
  [ "$(git -C "$source_lane" rev-parse 'HEAD^{tree}')" = e975bd5a6edcedb5a445f247f8c157835e03fcc3 ]
  [ -z "$(git -C "$source_lane" status --porcelain)" ]
  git -C "$source_lane" rev-parse HEAD 'HEAD^{tree}'
}
check_products() {
  printf '%s  %s\n' 5ee74bd0e28601b9e93ef0ca09687e6ae20b526d01817088455fb937128bc6d6 "$products/xsh" 8d250f134735d7c5e3895ddbb48b97be0acc62f82a3be2e2483268971a21d2f5 "$products/xsht" 5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d "$products/xsh-test-helper" | sha256sum -c -
}
digest_views() {
  python3 "$lane/dev/consolidation/typing-corpus/view_digest.py" "$original" "$reduced"
}
attempt=$scratch/native-combined-$(date -u +%Y%m%dT%H%M%SZ)-$$
mkdir "$attempt"
state=$attempt/state
mkdir "$state"
cidfile=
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
  status=$?
  trap - EXIT INT TERM
  if [ -n "$cidfile" ] && [ -f "$cidfile" ]; then
    container_id=$(cat "$cidfile")
    if ! prove_absence "$container_id" "$state/inspect-cleanup-before"; then
      [ "$(cat "$state/inspect-cleanup-before.status")" = 0 ] || status=1
      docker rm -f "$container_id" >>"$state/cleanup.log" 2>&1 || status=1
    fi
    if prove_absence "$container_id" "$state/inspect-cleanup-after"; then printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"; else status=1; fi
  fi
  corpus_guard >"$state/corpus.after" || status=1
  lock_guard >"$state/lock.after" || status=1
  digest_views >"$state/views.after" || status=1
  cmp "$state/views.before" "$state/views.after" || status=1
  source_guard >"$state/source.after" || status=1
  check_products >"$state/products.after" || status=1
  printf '%s\n' "$status" >"$state/exit.status"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
corpus_guard >"$state/corpus.before"
lock_guard >"$state/lock.before"
source_guard >"$state/source.before"
check_products >"$state/products.before"
digest_views >"$state/views.before"
printf 'original\t14287\te3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899\ncandidate\t14287\tde282646a029c64ed55fc42f8c5cd284649c822b889503ea63df92d27d91ea25\n' | cmp - "$state/views.before"
exec 9<"$native_lock"
[ "$(stat -Lc '%i' /proc/$$/fd/9)" = 62012470 ]
flock -n -x 9
for view in original reduced; do
  if [ "$view" = original ]; then view_path=$original; else view_path=$reduced; fi
  logs=$attempt/$view
  mkdir -p "$logs/tmp"
  cidfile=$state/$view-$$.cid
  container_name=xsh-typing-collection-corpus-$$-$view
  docker run --rm --init --name "$container_name" --cidfile "$cidfile" --platform linux/amd64 --user 1000:1000 --cpus=4 --cpuset-cpus=28-31 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
    --volume "$view_path:/views:ro" --volume "$products:/tools:ro" --volume "$logs:/scratch:rw" --volume "$selectors:/selectors.tsv:ro" --volume "$harness:/harness:ro" \
    --env XSH_MODULE_PATH=/views/xsh:/views/laputa --env TMPDIR=/scratch/tmp --env PATH=/tools:/usr/local/bin:/usr/bin:/bin --env LC_ALL=C --env TZ=UTC \
    "$image" -c 'set -euo pipefail
    : >/scratch/summary.tsv
    index=0
    while IFS="$(printf "\t")" read -r project selector; do
      index=$((index + 1))
      case "$selector" in /harness/*) cd /harness ;; *) cd "/views/$project" ;; esac
      if timeout 120 /tools/xsht test --exact "$selector" -j 1 >"/scratch/$index.stdout" 2>"/scratch/$index.stderr"; then status=0; else status=$?; fi
      accepted=0
      if [ "$status" = 0 ] && [ "$(grep -c "^running 1 tests$" "/scratch/$index.stdout")" = 1 ] && [ "$(grep -c "^test result:" "/scratch/$index.stdout")" = 1 ] && grep -Fxq "test result: ok. 1 passed; 0 failed; 0 skipped" "/scratch/$index.stdout"; then accepted=1; fi
      printf "%s\t%s\t%s\t%s\n" "$status" "$accepted" "$project" "$selector" >>/scratch/summary.tsv
    done </selectors.tsv
    cat /scratch/summary.tsv
    [ "$index" = 28 ]
    [ "$(grep -c "^0$(printf "\t")1$(printf "\t")" /scratch/summary.tsv)" = 28 ]' >"$logs/docker.stdout" 2>"$logs/docker.stderr"
  container_id=$(cat "$cidfile")
  prove_absence "$container_id" "$state/inspect-$view-after"
  printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"
done
printf '56 passed; 0 failed; 0 skipped\n' >"$state/summary.txt"
