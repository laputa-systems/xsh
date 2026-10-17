#!/usr/bin/env bash
set -Eeuo pipefail
mkdir -p /scratch/logs/ordinary-cli
for stem in replace-annotated replace-reduced split-annotated split-reduced byte-bytes byte-str; do
  /products/xsht check "/scratch/cli-inputs/$stem.xsh" > "/scratch/logs/ordinary-cli/$stem.check.stdout" 2> "/scratch/logs/ordinary-cli/$stem.check.stderr"
  /products/xsh "/scratch/cli-inputs/$stem.run.xsh" > "/scratch/logs/ordinary-cli/$stem.run.stdout" 2> "/scratch/logs/ordinary-cli/$stem.run.stderr"
  printf '%s check=0 run=0
' "$stem"
done
for case in byte-ambiguous:check.result-fallback wrong-argument:check.type-mismatch pure-effect:check.pure-effect fixed-return:check.type-mismatch dynamic-any:check.dynamic-boundary; do
  stem=${case%%:*}
  code=${case#*:}
  set +e
  /products/xsht check "/scratch/cli-inputs/$stem.xsh" > "/scratch/logs/ordinary-cli/$stem.check.stdout" 2> "/scratch/logs/ordinary-cli/$stem.check.stderr"
  status=$?
  set -e
  [[ "$status" -eq 2 ]]
  diagnostic=$(<"/scratch/logs/ordinary-cli/$stem.check.stderr")
  [[ "$diagnostic" == *"[$code]"* ]]
  printf '%s check=%s code=%s
' "$stem" "$status" "$code"
done
