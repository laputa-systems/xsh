pure scale(value: Int) -> Int { value * 3 }

stream scalar_stage_values() [] -> Stream[Int] {
  var next = 0
  while next < 1000 {
    yield next
    next += 1
  }
}

test test_integer_callbacks_match_the_loop_across_many_items {
  var expected = 0
  for i in range(2000) {
    let value = i * 2 + 1
    if value % 3 != 0 { expected += value }
  }
  let piped = range(2000)
    |> map { |i| i * 2 + 1 }
    |> where { |value| value % 3 != 0 }
    |> reduce(0) { |total, value| total + value }
  assert piped == expected

  let kept = range(2000)
    |> map { |i| i - 1000 }
    |> where { |value| value >= 0 - 3 }
    |> where { |value| value < 4 }
    |> collect()
  assert kept == [-3, -2, -1, 0, 1, 2, 3]

  let guarded = range(2000)
    |> map { |i| i - 1000 }
    |> where { |value| (value >= 0 - 3 and value <= 3) or value == 900 }
    |> collect()
  assert guarded == [-3, -2, -1, 0, 1, 2, 3, 900]

  let rows = range(700) |> map { |i| i * i } |> where { |v| v % 7 == 0 } |> collect()
  assert rows.len() == 100
  assert rows[99] == 693 * 693
}

test test_integer_callbacks_follow_live_streams_and_early_exit {
  let streamed = scalar_stage_values()
    |> map { |i| i + 1 }
    |> where { |i| i % 250 == 0 }
    |> collect()
  assert streamed == [250, 500, 750, 1000]

  let limited = range(100000) |> map { |i| i * 2 } |> take(5)
  assert limited == [0, 2, 4, 6, 8]

  let total = scalar_stage_values()
    |> map { |i| i * 2 }
    |> where { |i| i < 20 }
    |> reduce(100) { |acc, i| acc - i }
  assert total == 10
}

test test_callbacks_outside_the_integer_form_keep_their_routes {
  let offset = 5
  let captured = range(600) |> map { |i| i + offset } |> where { |i| i % 100 == 0 } |> collect()
  assert captured == [100, 200, 300, 400, 500, 600]

  let words = ["a", "b", "c"] |> map { |s| s + "!" } |> collect()
  assert words == ["a!", "b!", "c!"]

  let mixed = range(600) |> map { |i| i * 2 } |> map { |i| scale(i) } |> where { |i| i > 3500 } |> collect()
  assert mixed.len() == 16
  assert mixed[0] == 3504
  assert mixed[15] == 3594
}

test test_integer_callback_failures_keep_their_diagnostics { |ctx|
  let map_overflow = test.run_script(
    ctx,
    "let rows = range(1000) |> map { |i| 9223372036854775500 + i } |> collect()\nprint $rows.len()\n",
  )?
  assert ! map_overflow.success, map_overflow.stdout
  assert "integer-overflow" in map_overflow.stderr

  let map_division = test.run_script(
    ctx,
    "let rows = range(1000) |> map { |i| 100 / (600 - i) } |> collect()\nprint $rows.len()\n",
  )?
  assert ! map_division.success, map_division.stdout
  assert "division-by-zero" in map_division.stderr

  let where_overflow = test.run_script(
    ctx,
    "let rows = range(1000) |> where { |i| 9223372036854775000 + i * 2 > 0 } |> collect()\nprint $rows.len()\n",
  )?
  assert ! where_overflow.success, where_overflow.stdout
  assert "integer-overflow" in where_overflow.stderr

  let where_value = test.run_script(
    ctx,
    "let rows = range(1000) |> where { |i| i + 1 } |> collect()\nprint $rows.len()\n",
  )?
  assert ! where_value.success, where_value.stdout

  let reduce_overflow = test.run_script(
    ctx,
    "let total = range(1000) |> reduce(9223372036854775000) { |acc, i| acc + i }\nprint $total\n",
  )?
  assert ! reduce_overflow.success, reduce_overflow.stdout
  assert "integer-overflow" in reduce_overflow.stderr

  let reduce_total = test.run_script(
    ctx,
    "let total = range(1000) |> reduce(0) { |acc, i| acc + i * 2 }\nprint $total\n",
  )?
  assert reduce_total.success, reduce_total.stderr
  assert reduce_total.stdout == "999000\n", reduce_total.stdout
}

test test_counting_and_windowing_stages_follow_integer_callbacks {
  let window = range(1000) |> map { |i| i + 1 } |> drop(500) |> take(3)
  assert window == [501, 502, 503]

  let numbered = range(300) |> map { |i| i * i } |> where { |i| i > 80000 } |> enumerate |> collect()
  assert numbered.len() == 17
  assert numbered[0] == {index: 0, value: 80089}
  assert numbered[16] == {index: 16, value: 89401}

  let kept = range(1000) |> map { |i| i * 3 } |> where { |i| i % 2 == 0 } |> count
  assert kept == 500

  let first = range(1000) |> map { |i| i * 3 } |> where { |i| i > 1000 } |> first()?
  assert first == 1002

  let total = range(1000) |> map { |i| i * 3 } |> where { |i| i < 30 } |> sum
  assert total == 135
}
