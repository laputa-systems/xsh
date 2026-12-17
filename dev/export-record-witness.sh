#!/bin/sh
set -eu
document=formal/Xsh/Conformance/Connected/RawRecordDocuments.lean
log=/tmp/connected-test.log
if "$1" test --locked --profile verification --target "$2" -p xsh --lib connected_record_labels_match_lean_document -- --nocapture > "$log" 2>&1; then
  echo "Expected to regenerate the record witness; the test passed without it."
  exit 1
fi
grep -F "the Lean documents must hold the exported bytes; the current export is" "$log"
test "$(grep -c '^def recordRawInstructionCodes : List Nat :=' "$log")" -eq 1
test "$(grep -c '^def recordRawFunctionCodes : List Nat :=' "$log")" -eq 0
sed -n '/^def recordRawInstructionCodes : List Nat :=$/,/\]$/p' "$log" > /tmp/new-record.lean
grep -q '\]$' /tmp/new-record.lean
sed '/^def recordRawInstructionCodes : List Nat :=$/,$d' "$document" > /tmp/replacement.lean
cat /tmp/new-record.lean >> /tmp/replacement.lean
printf '\n' >> /tmp/replacement.lean
sed -n '/^def recordRawFunctionCodes : List Nat :=$/,$p' "$document" >> /tmp/replacement.lean
cat /tmp/replacement.lean > "$document"
