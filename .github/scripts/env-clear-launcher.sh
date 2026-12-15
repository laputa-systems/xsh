#!/usr/bin/env bash
set -euo pipefail
runner=dev/bootstrap/xsh-run
target=aarch64-unknown-linux-musl
lock=dev/bootstrap/xsh-runtime.lock
entry=dev/performance/consolidation-exec.xsh
environment=$(IMAGE_ONLY=discard LANG=discard sh "$runner" "$target" "$lock" "$entry" -- /usr/bin/env | LC_ALL=C sort)
expected=$(printf '%s\n' LANG=C LC_ALL=C NO_COLOR=1 PATH=/opt/comparators/bin:/usr/local/bin:/usr/bin:/bin PYTHONDONTWRITEBYTECODE=1 TZ=UTC)
test "$environment" = "$expected"
output=$(mktemp)
trap 'rm -f "$output"' EXIT
sh "$runner" "$target" "$lock" "$entry" -- /bin/sh -c 'printf "%s" "$$"; exit 23' >"$output" &
pid=$!
status=0
wait "$pid" || status=$?
test "$status" -eq 23
test "$(cat "$output")" -eq "$pid"
printf 'actual launcher matched exact environment and PID/exit status: %s/%s\n' "$pid" "$status"
