#!/bin/bash
set -euo pipefail
target=$1
forge=$2
product="target/$target/release"
"$product/xsht" api summary --format jsonl > tests/fixtures/modules/standard-api-surface.jsonl
emit() {
  printf 'FIXTURE-BEGIN %s\n' "$1"
  gzip -n -c "$1" | base64 -w 100
  printf 'FIXTURE-END %s\n' "$1"
}
emit tests/fixtures/modules/standard-api-surface.jsonl
"$forge" test --locked --release --target "$target" -p xsh --lib write_lean_raw_ir_modules -- --ignored
emit formal/Xsh/IR/Raw/Exported.lean
emit formal/Xsh/IR/Raw/ExportedFeatures.lean
"$forge" test --locked --release --target "$target" -p xsht --test integration migrated_import_lints_preserve_cli_diagnostics_and_joint_fix
