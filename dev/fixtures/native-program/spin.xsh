##! A called function in a second source, with an interruptible backedge.

## Runs a finite, interruptible loop.
export pure spin(limit: Int) -> Int {
  var value = 0
  while value < limit { value += 1 }
  value
}

## Raises the ordinary checked-integer overflow from this source.
export pure increment(value: Int) -> Int { value + 1 }

## An ordinary extra callable frame around the spin loop.
export pure spin_outer(limit: Int) -> Int { spin(limit) }

## Raises the checked overflow from a loop-bodied native-admissible function.
export pure increment_native(value: Int) -> Int {
  var result = value
  var offset = 0
  while offset < 1 {
    result += 1
    offset += 1
  }
  result
}
