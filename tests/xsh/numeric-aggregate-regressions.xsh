test sum_and_reduce_by_report_overflow { |ctx|
  for values in ["9223372036854775807, 1", "-9223372036854775807 - 1, -1"] {
    for expression in [
      "values |> sum()",
      "values |> reduce-by(sum: true) { |item| {key: \"all\", value: item} }",
      "values |> reduce-by(sum: true) { |item| {key: \"all\", value: {total: item}} }",
    ] {
      let source = "let values = [" + values + "]\nlet _ = " + expression + "\n"
      test.expect(ctx, source, status: 3, stderr: ["integer-overflow: integer overflow"])?
    }
  }
}

test finite_extrema_compare_values { |ctx|
  test.expect(ctx, r"""
pure minimum(values) { values |> min() }
pure maximum(values) { values |> max() }
assert minimum([9.0, 1.0])? == 1.0
assert maximum([1.0, 9.0])? == 9.0
assert minimum([9s, 1s])? == 1s
assert maximum([1s, 9s])? == 9s
""", status: 0)?
}

test aggregate_controls_and_numeric_routes { |ctx|
  test.expect(ctx, r"""
pure minimum(values) { values |> min() }
pure maximum(values) { values |> max() }
stream items(first, second) { yield first; yield second }
assert [9.0, 1.0] |> min()? == 1.0
assert [1.0, 9.0] |> min()? == 1.0
assert [9.0, 1.0] |> max()? == 9.0
assert [1.0, 9.0] |> max()? == 9.0
assert minimum(items(9.0, 1.0))? == 1.0
assert maximum(items(1.0, 9.0))? == 9.0
assert [9s, 1s] |> min()? == 1s
assert [1s, 9s] |> min()? == 1s
assert [9s, 1s] |> max()? == 9s
assert [1s, 9s] |> max()? == 9s
assert minimum(items(9s, 1s))? == 1s
assert maximum(items(1s, 9s))? == 9s
let lo = [9.0, 1.0] |> reduce-by(min: true) { |item| {key: "all", value: item} }
let hi = [1.0, 9.0] |> reduce-by(max: true) { |item| {key: "all", value: item} }
assert lo["all"] == 1.0
assert hi["all"] == 9.0
let small_total = [1, 2, 3] |> sum()
assert small_total == 6
let summed = [1.5, 2.5] |> reduce-by(sum: true) { |item| {key: "all", value: item} }
assert summed["all"] == 4.0
""", status: 0)?
}

test live_and_fused_overflow { |ctx|
  for values in ["9223372036854775807, 1", "-9223372036854775807 - 1, -1"] {
    for expression in [
      "items(first, second) |> sum()",
      "items(first, second) |> reduce-by(sum: true) { |item| {key: \"all\", value: item} }",
      "items(first, second) |> reduce-by(sum: true) { |item| {key: \"all\", value: {total: item}} }",
      "[{amount: first}, {amount: second}] |> reduce-by(sum: true) { |row| {key: \"all\", value: {total: row.amount}} }",
      "[first, second] |> par-map(jobs: 2) { |item| [{bucket: \"all\", amount: item}] } |> flat-map { |rows| rows } |> reduce-by(sum: true) { |row| {key: row.bucket, value: {total: row.amount}} }",
    ] {
      let source = "stream items(a: Int, b: Int) { yield a; yield b }\nlet values = [" + values + "]\nlet first = values[0]\nlet second = values[1]\nlet _ = " + expression + "\n"
      test.expect(ctx, source, status: 3, stderr: ["integer-overflow: integer overflow"])?
    }
  }
}

test overflow_closes_a_live_source { |ctx|
  let source = "stream items() -> Stream[Int] {\n  defer { print \"closed\" }\n  yield 9223372036854775807\n  yield 1\n  print \"pulled\"\n  yield 2\n}\nlet _ = items() |> sum()\n"
  let outcome = test.expect(ctx, source, status: 3, stdout: ["closed"], stderr: ["integer-overflow: integer overflow"])?
  assert "pulled" not in outcome.stdout, outcome.stdout
}

test ordered_extrema_keep_first_ties_and_compare_records { |ctx|
  test.expect(ctx, r"""
pure minimum(values) { values |> min() }
stream items(a, b) { yield a; yield b }
let large: UInt = 9
let small: UInt = 1
assert [large, small] |> min()? == 1
assert [small, large] |> max()? == 9
let neg = -0.0
let pos = 0.0
assert 1.0 / ([neg, pos] |> max()?) == -1.0 / 0.0
assert 1.0 / minimum(items(pos, neg))? == 1.0 / 0.0
assert [{a: {v: 9.0}}, {a: {v: 1.0}}] |> min()? == {a: {v: 1.0}}
let reduced = [neg, pos] |> reduce-by(max: true) { |item| {key: "all", value: item} }
assert 1.0 / reduced["all"] == -1.0 / 0.0
assert [1.0 / 0.0, -1.0 / 0.0] |> min()? == -1.0 / 0.0
""", status: 0)?
}

test nan_extrema_fail_and_close_live_sources { |ctx|
  for expression in [
    "[nan] |> min()",
    "[{value: nan}] |> max()",
    "items(nan) |> min()",
    "items(nan) |> reduce-by(min: true) { |item| {key: \"all\", value: item} }",
    "[nan] |> reduce-by(min: true) { |item| {key: \"all\", value: item} }",
  ] {
    let source = "stream items(value: Float) { defer { print \"closed\" }; yield value; print \"pulled\"; yield 1.0 }\nlet nan = 0.0 / 0.0\nlet _ = " + expression + "\n"
    let outcome = test.expect(ctx, source, status: 3, stderr: ["unordered-extrema: min/max cannot order NaN"])?
    assert "pulled" not in outcome.stdout
    if expression.starts_with("items(nan)") { assert "closed" in outcome.stdout }
  }
}

test nan_extrema_close_nested_producers_in_delegation_order { |ctx|
  let declarations = r"""
var trace: List[Int] = []
stream child() -> Stream[Float] {
  defer { trace += [2] }
  let zero = 0.0
  yield zero / zero
  trace += [8]
  yield zero
}
stream parent() -> Stream[Float] {
  defer { trace += [7] }
  yield @child()
  trace += [8]
}
defer { print (json.encode(trace)?) }
"""
  for row in [
    {ending: "min()", trace: "[2,7]"},
    {ending: "reduce-by(min: true) { |item| trace += [1]; {key: \"all\", value: item} }", trace: "[1,2,7]"},
  ] {
    let outcome = test.expect(ctx, declarations + f"\nlet _ = parent() |> {row.ending}\n", status: 3,
      stderr: ["unordered-extrema: min/max cannot order NaN"])?
    assert outcome.stdout.trim() == row.trace, outcome.stdout
  }
}

test extrema_reject_unordered_items { |ctx|
  for expression in [
    "[[1], [2]] |> min()",
    "[{value: [1]}] |> max()",
    "[[1]] |> reduce-by(min: true) { |item| {key: \"all\", value: item} }",
  ] {
    test.expect(ctx, "let _ = " + expression + "\n", status: 2)?
  }
}

test fused_keyed_extrema_order_whole_records { |ctx|
  test.expect(ctx, r"""
let rows = [{bucket: "all", amount: 9.0}, {bucket: "all", amount: 1.0}]
let result = rows |> par-map(jobs: 2) { |row| [row] } |> flat-map { |items| items } |> reduce-by(min: true) { |row| {key: row.bucket, value: {total: row.amount}} }
assert result["all"] == {total: 1.0}
let zeros = [-0.0, 0.0]
let tied = zeros |> par-map(jobs: 2) { |item| [item] } |> flat-map { |items| items } |> reduce-by(max: true) { |item| {key: "all", value: item} }
assert 1.0 / tied["all"] == -1.0 / 0.0
""", status: 0)?
}

test dynamic_keyed_modes_validate_only_selected_extrema { |ctx|
  test.expect(ctx, r"""
pure reduce(values, sum: Bool, min: Bool) {
  values |> reduce-by(sum: sum, min: min) { |value| {key: "all", value: value} }
}
assert reduce([2, 3], true, false)["all"] == 5
assert reduce([2, 3], false, true)["all"] == 2
""", status: 0)?
  test.expect(ctx, r"""
pure reduce(values, min: Bool) {
  values |> reduce-by(min: min) { |value| {key: "all", value: value} }
}
let _ = reduce([0.0 / 0.0], true)
""", status: 3, stderr: ["unordered-extrema: min/max cannot order NaN"])?
  test.expect(ctx, r"""
pure reduce(values, min: Bool) {
  values |> reduce-by(min: min) { |value| {key: "all", value: value} }
}
let _ = reduce([[1]], true)
""", status: 3, stderr: ["unordered-extrema: min/max cannot order List"])?
}

test dynamic_extrema_reject_mixed_scalar_kinds { |ctx|
  for values in ["[item(true), item(false)]", "[{value: item(true)}, {value: item(false)}]"] {
    let source = "pure item(flag: Bool) -> Union[Int, Str] { if flag { 1 } else { \"a\" } }\npure reduce(values, enabled: Bool) { values |> reduce-by(min: enabled) { |item| {key: \"all\", value: item} } }\nlet _ = reduce(" + values + ", true)\n"
    test.expect(ctx, source, status: 3, stderr: ["unordered-extrema: min/max cannot compare Int and Str"])?
  }
}
