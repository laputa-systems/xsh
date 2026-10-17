#!/usr/bin/env bash
set -euo pipefail
TASK_ROOT=/home/josh/d/laputa-systems/xsh
TASK_TREE=$TASK_ROOT/.work/wt/typing-on-consolidation
TASK_SCRATCH=$TASK_TREE/.work/tmp/typing-integration
TASK_IMAGE=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
TASK_BINARY=$TASK_TREE/.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
TASK_SOURCE_PIN=ff5a21f81a55f4757e7deb9d17fe5a69625a4c06
TASK_SELECTORS=$TASK_SCRATCH/firstslice-288-selectors.txt
TASK_LOG=$TASK_SCRATCH/logs/firstslice-288-exact.stdout
TASK_RUN_LOG=$TASK_SCRATCH/logs/firstslice-288-tests.log
TASK_STDERR=$TASK_SCRATCH/logs/firstslice-288-exact.stderr
TASK_EXIT=$TASK_SCRATCH/logs/firstslice-288-exact.exit
mkdir -p "$TASK_SCRATCH/tmp" "$TASK_SCRATCH/logs"
awk '!seen[$0]++' "$TASK_TREE/dev/consolidation/winddown/evidence/typing-8475984a9/rust-selectors.txt" > "$TASK_SELECTORS"
TASK_COUNT=$(wc -l < "$TASK_SELECTORS")
TASK_HEAD=$(git -C "$TASK_TREE" rev-parse HEAD)
git -C "$TASK_TREE" diff --quiet "$TASK_SOURCE_PIN" HEAD -- . ':!dev/consolidation/evidence/typing-on-consolidation-ff5a21f81'
git -C "$TASK_TREE" diff --quiet HEAD -- . ':!dev/consolidation/evidence/typing-on-consolidation-ff5a21f81'
if [ "$TASK_COUNT" -ne 288 ]; then
  printf 'expected 288 selectors, found %s\n' "$TASK_COUNT" >&2
  exit 2
fi
set +e
docker run --rm --init --platform linux/amd64 --cpus=4 --memory=8g --memory-swap=8g --network=none \
  -v "$TASK_TREE:$TASK_TREE" \
  -v "$TASK_TREE/.work/target-typing-integration:$TASK_TREE/.work/target-typing-integration:ro" \
  -v "$TASK_SCRATCH:$TASK_SCRATCH" \
  -v "$TASK_ROOT/.git:$TASK_ROOT/.git:ro" \
  -w "$TASK_TREE" \
  -e TMPDIR="$TASK_SCRATCH/tmp" \
  -e LC_ALL=C -e TZ=UTC \
  "$TASK_IMAGE" /bin/bash -c '
    set -euo pipefail
    task_binary=$1
    task_selectors=$2
    task_log=$3
    : >"$task_log"
    task_count=0
    while IFS= read -r task_selector; do
      task_result=$("$task_binary" "$task_selector" --exact --quiet 2>&1) || {
        printf "selector failed: %s\n%s\n" "$task_selector" "$task_result" >&2
        exit 1
      }
      case "$task_result" in
        *"1 passed; 0 failed"*) ;;
        *)
        printf "selector did not run exactly one test: %s\n%s\n" "$task_selector" "$task_result" >&2
        exit 1
        ;;
      esac
      printf "%s\n" "$task_result" >>"$task_log"
      task_count=$((task_count + 1))
    done < "$task_selectors"
    printf "selected=%s\n" "$task_count"
  ' bash "$TASK_BINARY" "$TASK_SELECTORS" "$TASK_RUN_LOG" \
  >"$TASK_LOG" 2>"$TASK_STDERR"
TASK_STATUS=$?
printf '%s\n' "$TASK_STATUS" >"$TASK_EXIT"
printf 'source=%s selectors=%s exit=%s\n' "$TASK_HEAD" "$TASK_COUNT" "$TASK_STATUS"
exit "$TASK_STATUS"
