#!/usr/bin/env bash
set -euo pipefail
base=runtime::eval::indexed::full::formal_bridge::raw_full
cargo test --locked -p xsh --lib "${base}::image_round_trip::write_lean_raw_ir_modules" -- --ignored --exact
snapshot=$(mktemp)
trap 'rm -f "$snapshot"' EXIT
if cargo test --locked -p xsh --lib "${base}::connected_record_labels_match_lean_document" -- --exact >"$snapshot" 2>&1; then
  cat "$snapshot"
else
  python3 .github/scripts/env-clear-generate.py "$snapshot"
fi
cargo test --locked -p xsh --lib "${base}::connected_record_labels_match_lean_document" -- --exact
cargo test --locked -p xsh --lib "${base}::image_round_trip::lean_raw_ir_modules_are_generated_from_the_rust_schema_and_export" -- --exact
git diff --check
python3 .github/scripts/env-clear-generate.py
