##! A small function called inside a larger expression behaves as it does alone.

type Point = {x: Int, y: Int, tags: List[Str]}

pure point(n: Int) -> Point { Point(x: n, y: n + 1, tags: ["a", "b"]) }

pure double(n: Int) -> Int {
  let twice = n * 2
  return 0 when twice < 0
  twice
}

proc half(n: Int) [error] -> Result[Int, Error] {
  return Err(error.failure(f"{n} is odd")) when n % 2 == 1
  Ok(n / 2)
}

pure named(n: Int) -> Map[Int] { {[f"k{n}"]: n} }

proc noted(log: Path, text: Str) [fs, error] -> Result[Int, Error] {
  log.write(log.read_text()? + text)?
  Ok(text.byte_len())
}

test test_a_call_inside_an_expression_gives_its_value {
  var total = 0
  for n in range(5) {
    total += point(n).y
    total += double(n) + 1
    total += 10 - double(n)
    total += named(n).len()
    let words = point(n).tags.len() + n
    total += words
  }

  assert total == 15 + 25 + 30 + 5 + 20
  let label = f"{double(4)}"
  assert label == "8" and double(double(2)) == 8 and double(1) + double(2) == 6
}

test test_a_call_inside_a_condition_or_a_record {
  var taken = 0
  for n in range(6) {
    if double(n) > 4 { taken += 1 }
    let made = Point(x: double(n), y: n, tags: [])
    assert made.x == n * 2 and made.y == n
  }

  var left = 5
  while double(left) > 2 { left -= 1 }
  assert taken == 3 and left == 1
}

proc sum_of_halves(numbers: List[Int]) [error] -> Result[Int, Error] {
  var total = 0
  for n in numbers { total += half(n)? + 100 }
  Ok(total)
}

test test_a_failure_inside_an_expression_leaves_the_function {
  assert sum_of_halves([2, 4])? == 203
  match sum_of_halves([2, 3, 4]) {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "3 is odd"
  }

  var total = 1
  let result: Result[Unit] = try { total += 10 + half(5)? }
  assert result is Err(_) and total == 1
  assert (half(5) ?? -1) + (half(6) ?? -1) == 2
}

proc order(log: Path) [fs, error] -> Result[Int, Error] {
  var total = 0
  for n in range(2) {
    total += log.read_text()?.byte_len() * 100 + noted(log, "ab")?
  }

  Ok(total)
}

test test_operands_run_once_and_in_order { |ctx|
  let log = fp"{test.temp_dir(ctx, name: "order")?}/log"
  log.write("x")
  assert order(log)? == 100 + 2 + 300 + 2
  assert log.read_text()? == "xabab"
}

proc deep(n: Int) [error] -> Result[Int, Error] {
  return Ok(0) when n == 0
  let below = 1 + deep(n - 1)?
  Ok(below + double(n) - half(n * 4)?)
}

test test_calls_nest_through_callers_that_are_not_small {
  assert deep(50)? == 50
}

proc parsed(words: List[Str]) [error] -> Result[Int, Error] {
  var total = 0
  var seen = 0
  for word in words {
    seen = word.parse_int()?
    total += word.parse_int()? * 2 + [word.parse_int()?, seen].len()
    total += bytes.unpack_signed(bytes.pack_signed(seen, 2, "little")?, 0, 2, "little")?
  }

  Ok(total)
}

test test_a_question_mark_inside_an_expression {
  assert parsed(["1", "-2"])? == 4 - 2 - 1
  assert parsed(["1", "x", "2"]) is Err(_)
  assert parsed(["70000"]) is Err(_)
}
