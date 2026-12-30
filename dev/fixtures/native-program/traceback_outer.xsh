##! Calls the inner failure fixture across a verified module boundary.

use traceback_inner as inner

# Keep each outer result boxed so the installed qualification must dispatch
# its native callable instead of completing through an integer scalar plan.

## Propagates an ordinary overflow through an additional plain callable.
export pure hard_outer(n: Int) -> List[Int] { [inner.hard_inner(n)] }

## Propagates an ordinary overflow through an additional checked callable.
export pure checked_hard(n: Int) -> Result[List[Int], Error] {
  let value = inner.result_hard(n)?
  [value]
}

## Gives a returned Result to the ordinary interpreter's traceback state.
export pure checked_store(n: Int) -> Result[List[Int], Error] {
  let result = inner.checked_inner(n)
  let value = result?
  [value]
}

## Propagates the checked failure directly, preserving its original location.
export pure checked_direct(n: Int) -> Result[List[Int], Error] {
  let value = inner.checked_inner(n)?
  [value]
}

pure no_op(n: Int) -> Int { n + 1 }

## Starts another call between storing and propagating the same checked error.
export pure checked_cleared(n: Int) -> Result[List[Int], Error] {
  let result = inner.checked_inner(n)
  let other = no_op(n)
  let value = result?
  [value + other]
}
