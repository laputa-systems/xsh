#!/usr/bin/env bash
set -Eeuo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-successor-0deeb9c7
scratch=$lane/.work/tmp/qualification
target=$lane/.work/target-qualification
pin=d6a70a2374f01dfad1017c3ba54306e0fb121956
[ "$(git -C "$lane" rev-parse HEAD)" = d6a70a2374f01dfad1017c3ba54306e0fb121956 ]
[ -z "$(git -C "$lane" status --porcelain)" ]
xsh_harness=$(jaq -r 'select(.reason == "compiler-artifact" and .profile.test and .target.name == "xsh" and .target.kind == ["lib"]) | .executable // empty' "$scratch/logs/compile-iteration/cargo.stdout.jsonl" | tail -1)
xsht_harness=$(jaq -r 'select(.reason == "compiler-artifact" and .profile.test and .target.name == "xsht" and .target.kind == ["lib"]) | .executable // empty' "$scratch/logs/compile-iteration/cargo.stdout.jsonl" | tail -1)
[ -n "$xsh_harness" ] && [ -n "$xsht_harness" ]
printf "xsh=%s\nxsht=%s\n" "$xsh_harness" "$xsht_harness" >"$scratch/harnesses.txt"
docker run --rm --init --platform linux/amd64 --user 1000:1000 --cpus=4 --memory=8g --memory-swap=8g --network=none  --volume "$lane:/work:ro" --volume "$lane:$lane:ro" --volume "$root/.git:$root/.git:ro"  --volume "$lane/.work/tmp:/work/.work/tmp:rw" --volume "$target:/target:ro" --volume "$scratch:/scratch:rw"  --workdir /work --env TMPDIR=/scratch/tmp --env LC_ALL=C --env TZ=UTC  --entrypoint /bin/bash sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c -c '
set -Eeuo pipefail
"$1" --list > /scratch/xsh-harness-list.txt
"$2" --list > /scratch/xsht-harness-list.txt
"$1" --test-threads=4 --nocapture > /scratch/logs/xsh-lib.stdout 2> /scratch/logs/xsh-lib.stderr
"$2" xsht::cli::files::tests:: --test-threads=4 --nocapture > /scratch/logs/xsht-discovery.stdout 2> /scratch/logs/xsht-discovery.stderr
' bash "$xsh_harness" "$xsht_harness"
rg '^test result:' "$scratch/logs/xsh-lib.stdout" "$scratch/logs/xsht-discovery.stdout"
