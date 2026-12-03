##! Numeric field projection used by the helper comparison.

## Reads the integer value and offset from the supplied record.
export pure step(row) -> Int { row.value.bit_or(0) * 2 + row.offset.bit_or(0) }
