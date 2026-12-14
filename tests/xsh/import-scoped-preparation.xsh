##! An `xsh` run prepares the imported functions its root statements can reach. Every way of
##! reaching one must still run it.

const SHARED = """##! Shared helpers.

## Doubles.
export pure double(value: Int) -> Int { value * 2 }

## Negates.
export pure negate(value: Int) -> Int { 0 - value }

## The value a load-time binding computed.
export let seeded = seed()

pure seed() -> Int { 40 }

## Reached only from the library.
export pure increment(value: Int) -> Int { value + 1 }

## Reached by no one.
export pure unused() -> Str { "unused" }
"""

const LIBRARY = """##! A library over the shared helpers.
use shared

pure hidden(value: Int) -> Int { shared.increment(value) }

## Calls through a private helper and a transitive import.
export pure bump(value: Int) -> Int { hidden(value) }

## Calls an imported function from a stage block.
export pure doubled(values: List[Int]) -> List[Int] {
  values |> map { |value| shared.double(value) } |> collect()
}

## Reached by no one.
export pure idle() -> Str { "idle" }
"""

const ENTRY = """use library
use shared

proc main() {
  let callback = shared.negate
  print (library.bump(1))
  print (library.doubled([1, 2])[1])
  print (callback(3))
  print (shared.seeded + 2)
}
"""

test imported_functions_reached_indirectly_still_run { |ctx|
  let root = test.temp_dir(ctx, name: "scoped-imports")?
  fp"{root}/shared.xsh".write(SHARED)
  fp"{root}/library.xsh".write(LIBRARY)
  let result = test.expect(ctx, ENTRY, status: 0, env: {XSH_MODULE_PATH: root})?
  assert result.stdout == "2\n4\n-3\n42\n"
  assert result.stderr == ""
}
