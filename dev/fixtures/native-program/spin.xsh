##! A called function in a second source, with an interruptible backedge.

## Runs a finite, interruptible loop.
export pure spin(limit: Int) -> Int {
  var value = 0
  while value < limit { value += 1 }
  value
}

## Raises the ordinary checked-integer overflow from this source.
export pure increment(value: Int) -> Int { value + 1 }

## Keeps the inner spin's logical native call site distinct from its driver.
export pure nested_spin(limit: Int) -> Int { spin(limit) }
