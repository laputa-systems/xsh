#!/usr/bin/env bash
set -Eeuo pipefail
root=/home/josh/d/laputa-systems/xsh
corpus_lane=$root/.work/wt/typing-next-corpus-1038
compiler_lane=$root/.work/wt/typing-imported-pure-admission
scratch=$corpus_lane/.work/tmp/typing-next-existing-inference
attempt=$scratch/native-1040-internal-issue-$(date -u +%Y%m%dT%H%M%SZ)-$$
original=$scratch/original
reduced=$scratch/views/candidate-1040-internal
products=$compiler_lane/.work/tmp/typing-imported-pure/products-0fe1469d1
native_lock=$root/.work/consolidation/infra/native-suite.lock
selector=tests/xsh/system-report.xsh::test_system_report_memory_reports_malformed_and_oversized_meminfo_fields
image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
mkdir -p "$attempt/state"
state=$attempt/state
printf '%s\n' "$attempt" >"$state/attempt.path"
cidfile=

corpus_guard() {
  [ "$(git -C "$corpus_lane" rev-parse HEAD)" = 875aba8323f2f20a9d23295553e14814a20286ee ]
  [ "$(git -C "$corpus_lane" rev-parse 'HEAD^{tree}')" = 8213a51ce4e5ebd85bb11ac1fe1d060f727dd83d ]
  [ -z "$(git -C "$corpus_lane" status --porcelain)" ]
  git -C "$corpus_lane" rev-parse HEAD 'HEAD^{tree}'
}
compiler_guard() {
  [ "$(git -C "$compiler_lane" rev-parse HEAD)" = a8c726c4cc280ee2bcaa46a7ed1b3ee7e920be90 ]
  [ "$(git -C "$compiler_lane" rev-parse 'HEAD^{tree}')" = 2317ccf9ba077bf6fcd64335cd8077af69db0413 ]
  [ -z "$(git -C "$compiler_lane" status --porcelain)" ]
  git -C "$compiler_lane" rev-parse HEAD 'HEAD^{tree}'
}
product_guard() {
  printf '%s  %s\n' \
    38b848c828591d6aa46a902d0404dfe42298e36cc2a6c6512eb2af9c1f460736 "$products/xsh" \
    23ca0dd9ccb8b9723f41d199ab41d4a242c90c96277ce83e13b002e67b23a2b2 "$products/xsht" \
    5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d "$products/xsh-test-helper" | sha256sum -c -
}
view_guard() {
  python3 "$corpus_lane/dev/consolidation/typing-corpus/view_digest.py" "$original" "$reduced"
}
lock_guard() {
  [ -f "$native_lock" ] && [ ! -L "$native_lock" ]
  [ "$(stat -c '%i' "$native_lock")" = 62012470 ]
  stat -c '%d:%i %a %n' "$native_lock"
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
  status=$?
  trap - EXIT INT TERM
  if [ -n "$cidfile" ] && [ -s "$cidfile" ]; then
    container_id=$(cat "$cidfile")
    if docker inspect "$container_id" >/dev/null 2>&1; then docker rm -f "$container_id" >>"$state/cleanup.log" 2>&1 || status=1; fi
    if prove_absence "$container_id" "$state/container.cleanup-inspect"; then printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"; else status=1; fi
  fi
  corpus_guard >"$state/corpus.after" || status=1
  compiler_guard >"$state/compiler.after" || status=1
  product_guard >"$state/products.after" 2>&1 || status=1
  view_guard >"$state/views.after" || status=1
  cmp "$state/views.before" "$state/views.after" || status=1
  lock_guard >"$state/lock.after" || status=1
  printf '%s\n' "$status" >"$state/exit.status"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

corpus_guard >"$state/corpus.before"
compiler_guard >"$state/compiler.before"
product_guard >"$state/products.before" 2>&1
view_guard >"$state/views.before"
printf 'original\t14287\te3429dcf2abe9524754a28458651443bc56523b50130268a1c1ff44c03e36899\ncandidate-1040-internal\t14287\tb67b498467a1dfe613573690288a8c514b9c03d0f895a4a3b20e4fd3b55968f9\n' | cmp - "$state/views.before"
lock_guard >"$state/lock.before"
exec 9<"$native_lock"
[ "$(stat -Lc '%i' /proc/$$/fd/9)" = 62012470 ]
flock -n -x 9

for view in original reduced; do
  if [ "$view" = original ]; then view_path=$original; else view_path=$reduced; fi
  logs=$attempt/$view
  mkdir -p "$logs/tmp"
  cidfile=$state/$view-$$.cid
  container_name=xsh-typing-1040-internal-$$-$view
  docker_status=0
  docker run --init --name "$container_name" --cidfile "$cidfile" --platform linux/amd64 --user "$(id -u):$(id -g)" --cpus=4 --cpuset-cpus=12-15 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
    --volume "$view_path:/views:ro" --volume "$products:/tools:ro" --volume "$logs:/scratch:rw" \
    --env XSH_MODULE_PATH=/views/xsh:/views/laputa --env TMPDIR=/scratch/tmp --env PATH=/tools:/usr/local/bin:/usr/bin:/bin --env LC_ALL=C --env TZ=UTC \
    "$image" -c 'set -uo pipefail
      : >/scratch/summary.tsv
      selector=tests/xsh/system-report.xsh::test_system_report_memory_reports_malformed_and_oversized_meminfo_fields
      cd /views/xsh
      if timeout 120 /tools/xsht test --exact "$selector" -j 1 >/scratch/1.stdout 2>/scratch/1.stderr; then status=0; else status=$?; fi
      accepted=0
      if [ "$status" = 0 ] && [ "$(grep -c "^running 1 tests$" /scratch/1.stdout)" = 1 ] && [ "$(grep -c "^test result:" /scratch/1.stdout)" = 1 ] && grep -Fxq "test result: ok. 1 passed; 0 failed; 0 skipped" /scratch/1.stdout; then accepted=1; fi
      printf "%s\t%s\txsh\t%s\n" "$status" "$accepted" "$selector" >>/scratch/summary.tsv
      cat /scratch/summary.tsv
      [ "$(cat /scratch/summary.tsv)" = "0$(printf "\t")1$(printf "\t")xsh$(printf "\t")$selector" ]' >"$logs/docker.stdout" 2>"$logs/docker.stderr" || docker_status=$?
  container_id=$(cat "$cidfile")
  docker inspect --format '{{.HostConfig.CpusetCpus}}|{{.HostConfig.NanoCpus}}|{{.HostConfig.Memory}}|{{.HostConfig.MemorySwap}}|{{.HostConfig.NetworkMode}}' "$container_id" >"$state/$view.container-config"
  grep -Fxq '12-15|4000000000|8589934592|8589934592|none' "$state/$view.container-config"
  if [ "$docker_status" != 0 ]; then printf '%s\n' "$docker_status" >"$state/$view.docker-status"; exit "$docker_status"; fi
  if docker rm "$container_id" >"$state/$view.container-remove.stdout" 2>"$state/$view.container-remove.stderr"; then :; else exit 1; fi
  prove_absence "$container_id" "$state/$view.container-after"
  printf 'absent %s\n' "$container_id" >>"$state/cleanup.log"
  cidfile=
  [ "$(cat "$logs/summary.tsv")" = "0$(printf "\t")1$(printf "\t")xsh$(printf "\t")$selector" ]
done
printf '2 passed; 0 failed; 0 skipped\n' >"$state/pair-summary.txt"
