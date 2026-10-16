#!/usr/bin/env bash
set -euo pipefail
root=/home/josh/d/laputa-systems/xsh
lane=$root/.work/wt/typing-dev-module-parity
scratch=$lane/.work/tmp/typing-dev-module-parity
old=$root/.work/target-typing-composition/x86_64-unknown-linux-musl/debug
reference=$root/.work/wt/resume-process-order/.work/target-process-order-verification/x86_64-unknown-linux-musl/verification
mkdir -p "$scratch"
flock "$root/.work/consolidation/infra/native-suite.lock" docker run --rm --init \
  --platform linux/amd64 --cpus=2 --memory=2g --memory-swap=2g --network=none \
  --entrypoint /bin/bash --volume "$lane:/work:ro" --volume "$scratch:/scratch:rw" \
  --volume "$old:/old:ro" --volume "$reference:/reference:ro" --workdir /work \
  --env TMPDIR=/scratch \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  -c 'set -eu
for parser in old reference; do
  if PATH="/$parser:$PATH" "/$parser/xsht" test --exact tests/xsh/rank1-inference.xsh::rank1_concrete_module_error_branches_retain_callable_signatures >"/scratch/$parser.stdout" 2>"/scratch/$parser.stderr"; then status=0; else status=$?; fi
  printf "%s exit=%s\n" "$parser" "$status"
  if [ "$parser" = old ]; then test "$status" = 1; else test "$status" = 0; fi
done'
