##! Defines the inner named locations for native failure parity.

## Raises an ordinary overflow at an inner plain function.
export pure hard_inner(n: Int) -> Int { n + 1 }

## Raises an ordinary overflow in a function returning a checked result.
export pure result_hard(n: Int) -> Result[Int, Error] { Ok(n + 1) }

pure error_if_negative(n: Int) -> Result[Int, Error] {
  guard n >= 0 else { fail "negative" }
  n + 1
}

## Propagates a checked failure from its own question, not its caller's question.
export pure checked_inner(n: Int) -> Result[Int, Error] {
  let changed = error_if_negative(n)?
  changed + 1
}
