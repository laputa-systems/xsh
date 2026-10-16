##! Exports a generic identity function and a marker for import ordering.

## Returns its input without changing its inferred type.
export pure public_identity(value) {
  value
}

## Provides a stable value alongside the generic export.
export let marker = 17
