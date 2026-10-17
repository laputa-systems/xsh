#!/usr/bin/env bash
set -Eeuo pipefail
lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-corpus-b235
native_lock=/home/josh/d/laputa-systems/xsh/.work/consolidation/infra/native-suite.lock
products=/home/josh/d/laputa-systems/xsh/.work/target-typing-module-captures/x86_64-unknown-linux-musl/verification
source_lane=/home/josh/d/laputa-systems/xsh/.work/wt/typing-module-captures
scratch=$lane/.work/tmp/corpus/collection-1023-plan
harness=$scratch/harness
original=$lane/.work/tmp/corpus/original
reduced=$scratch/candidate
selectors=$scratch/native-witnesses.tsv
image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
corpus_guard() {
  [ "$(git -C "$lane" rev-parse HEAD)" = fb3eef4a4163ba334905ddd8ae8c9b687f0d3aaa ]
  [ "$(git -C "$lane" rev-parse 'HEAD^{tree}')" = daecee5a15344231472691fa5ce1f2d1e0612ec7 ]
  [ -z "$(git -C "$lane" status --porcelain)" ]
  git -C "$lane" rev-parse HEAD 'HEAD^{tree}'
  printf '%s  %s\n' 0e45a6c34ef8336018c793379735a80043f616f2ca50800bec2657e85e0760de "$selectors" 0212c5bb08d7faa5948fdeb6f26cc1329440bf4532d3473d896ab0be6b8a0154 "$lane/dev/consolidation/typing-corpus/view_digest.py" 5e68ee72f23ee02b9b6c80fa1ddbfc3cebb0edd43df788d4a759e1ec1b995e48 "$harness/test-collection-reduction.xsh" 5b3fc46a9e1cdf86778d4258c99115b094b59d8a4f011cc999447c3954e34c36 "$harness/xsht-config.ini" 767e8aafcb995c2f8302162e7866d769bc91708e4e3e5dd4c86342b5b4db5108 "$scratch/native-coverage.tsv" | sha256sum -c -
}
lock_guard() {
  [ -f "$native_lock" ] && [ ! -L "$native_lock" ]
  [ "$(stat -c '%i' "$native_lock")" = 62012470 ]
  stat -c '%d:%i %a' "$native_lock"
}
source_guard() {
  [ "$(git -C "$source_lane" rev-parse HEAD)" = a4dfb63433d6421113398eb75ff99427002c1058 ]
  [ "$(git -C "$source_lane" rev-parse 'HEAD^{tree}')" = 9e9408fa2e69af16af1334373d5bfbbb2368faac ]
  [ -z "$(git -C "$source_lane" status --porcelain)" ]
  git -C "$source_lane" rev-parse HEAD 'HEAD^{tree}'
}
check_products() {
  printf '%s  %s\n' dace3a2402a1854fa9a5699ed818e05a68a637fef13eef657c943b6465829696 "$products/xsh" f064e7d09d9e62e8abeb24d5afce2c280c96d746015850a7b200281558c9c0c5 "$products/xsht" 5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d "$products/xsh-test-helper" | sha256sum -c -
}
digest_views() {
  python3 "$lane/dev/consolidation/typing-corpus/view_digest.py" "$original" "$reduced"
}
attempt=$scratch/native-module-$(date -u +%Y%m%dT%H%M%SZ)-$$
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
printf 'original\t14287\te3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899\ncandidate\t14287\tea2d5b45565deaad981b00e32b5b9b1c1b860d752c438d7280bf04bfd6c45d2f\n' | cmp - "$state/views.before"
exec 9<"$native_lock"
[ "$(stat -Lc '%i' /proc/$$/fd/9)" = 62012470 ]
flock -n -x 9
for view in original reduced; do
  if [ "$view" = original ]; then view_path=$original; else view_path=$reduced; fi
  logs=$attempt/$view
  mkdir -p "$logs/tmp"
  cidfile=$state/$view-$$.cid
  container_name=xsh-typing-collection-corpus-$$-$view
  docker run --rm --init --name "$container_name" --cidfile "$cidfile" --platform linux/amd64 --user 1000:1000 --cpus=4 --cpuset-cpus=12,13 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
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
    [ "$index" = 24 ]
    [ "$(grep -c "^0$(printf "\t")1$(printf "\t")" /scratch/summary.tsv)" = 24 ]' >"$logs/docker.stdout" 2>"$logs/docker.stderr"
  container_id=$(cat "$cidfile")
  prove_absence "$container_id" "$state/inspect-$view-after"
  printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"
done
printf '48 passed; 0 failed; 0 skipped\n' >"$state/summary.txt"
