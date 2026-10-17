#!/usr/bin/env bash
set -Eeuo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-on-consolidation
scratch=$lane/.work/tmp/typing-successor
pin=47d2cd750be2d710b6a98bc51f8ce7c6f2ef9376
binary=$lane/.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
git -C "$lane" diff --quiet "$pin" HEAD -- . ":!dev/consolidation/evidence/typing-successor-47d2cd750"
[ -z "$(git -C "$lane" status --porcelain -- . ":!dev/consolidation/evidence/typing-successor-47d2cd750")" ]
docker run --rm --init --platform linux/amd64 --cpus=4 --memory=8g --memory-swap=8g --network=none   -v "$lane:/work:ro" -v "$lane/.work/tmp:/work/.work/tmp:rw" -v "$lane:$lane" -v "$lane/.work/target-typing-integration:$lane/.work/target-typing-integration:ro"   -v "$root/.git:$root/.git:ro" -w "$lane" -e TMPDIR="$scratch/tmp" -e LC_ALL=C -e TZ=UTC   sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c /bin/bash -c '
set -Eeuo pipefail
binary=$1
scratch=$2
"$binary" --list >"$scratch/harness-list.txt"
if [ "${3:-}" = list ]; then exit 0; fi
count=0
: >"$scratch/logs/combined-rust.log"
while IFS= read -r selector; do
 result=$("$binary" "$selector" --exact --nocapture 2>&1) || {
  printf "selector failed: %s\n%s\n" "$selector" "$result" >>"$scratch/logs/combined-rust.log"
  exit 1
 }
 case "$result" in *"1 passed; 0 failed; 0 ignored"*) ;; *) printf "invalid selection: %s\n%s\n" "$selector" "$result" >&2; exit 2;; esac
 printf "%s\n" "$result" >>"$scratch/logs/combined-rust.log"
 count=$((count+1))
done <"$scratch/combined-selectors.txt"
printf "selected=%s passed=%s failed=0 ignored=0\n" "$count" "$count"
' bash "$binary" "$scratch" "${1:-}" >"$scratch/logs/rust.stdout" 2>"$scratch/logs/rust.stderr"
