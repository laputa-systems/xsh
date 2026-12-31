##! Exercises plain, direct checked and retained checked failures.

use traceback_outer as outer

let value = match args[0] {
  "hard_outer" => outer.hard_outer(9223372036854775807)[0],
  "checked_hard" => (outer.checked_hard(9223372036854775807)?)[0],
  "checked_direct" => (outer.checked_direct(-1)?)[0],
  "checked_store" => (outer.checked_store(-1)?)[0],
  else => (outer.checked_cleared(-1)?)[0],
}
print $value
