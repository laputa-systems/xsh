#!/usr/bin/env bash
set -Eeuo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-on-consolidation
scratch=$lane/.work/tmp/typing-successor-final
pin=cd5202584e098c193ddbb4a5810ec89a39c78f2c
binary=$lane/.work/target-typing-integration/x86_64-unknown-linux-musl/debug/build/xsh/692c8c084af82ba2/out/xsh-692c8c084af82ba2
git -C "$lane" diff --quiet "$pin" HEAD -- . ":!dev/consolidation/evidence/typing-successor-cd5202584"
[ -z "$(git -C "$lane" status --porcelain -- . ":!dev/consolidation/evidence/typing-successor-cd5202584")" ]
docker run --rm --init --platform linux/amd64 --cpus=4 --memory=8g --memory-swap=8g --network=none   -v "$lane:/work:ro" -v "$lane/.work/tmp:/work/.work/tmp:rw" -v "$lane:$lane" -v "$lane/.work/target-typing-integration:$lane/.work/target-typing-integration:ro"   -v "$root/.git:$root/.git:ro" -w "$lane" -e TMPDIR="$scratch/tmp" -e LC_ALL=C -e TZ=UTC   sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c /bin/bash -c '
set -Eeuo pipefail
binary=$1
"$binary" --test-threads=4 --nocapture
' bash "$binary" >"$scratch/logs/full-lib.stdout" 2>"$scratch/logs/full-lib.stderr"
