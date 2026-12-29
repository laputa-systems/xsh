# `x in [..]` over constants finds the item without building the list.

enum Color { Red, Green }

pure small(n: Int) -> Bool { n in [4, 14, 24] }

pure large(n: Int) -> Bool { n not in [4, 14, 24] }

pure known(name: Str) -> Bool { name in ["http", "https"] }

pure red(color: Color) -> Bool { color in [Red] }

pure bounded(n: Int, low: Int) -> Bool { n in [low, 14, 24] }

pure half(n: Int) -> Result[Int] {
  if n % 2 == 1 { fail f"{n} is odd" }
  n / 2
}

pure halved(n: Int) -> Result[Bool] { 1 in [1, half(n)?] }

test test_membership_of_constants {
  assert [n for n in range(30) if small(n)] == [4, 14, 24]
  assert [n for n in range(23, 26) if large(n)] == [23, 25]
  assert known("https") and ! known("ftp") and ! known("")
  assert red(Red) and ! red(Green)
}

test test_membership_with_a_computed_item {
  assert bounded(3, 3) and bounded(14, 3) and ! bounded(4, 3)
}

test test_an_item_after_the_match_still_runs {
  assert halved(4) == Ok(true)
  assert halved(3) is Err(_)
}

test test_membership_of_other_constants {
  let ratio = 0.5
  let flag = true
  assert ratio in [0.25, 0.5] and ratio not in [1.0]
  assert flag in [true] and flag not in [false]
  assert "b" in "abc" and "k" in {k: 1}
  assert 2 not in []
}
