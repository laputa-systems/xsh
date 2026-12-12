# Generated from formal/tests/spec/durations.xsh by `lake --dir=.work --file=formal/lakefile.toml exe spec-cases`; do not edit.
# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.

const units = [1ms, 1s, 1m, 1h]
const largest = 18446744073709551615ms
let case_units = units
let case_largest = largest
let case_add = 250ms + 1s
let case_sub = 2s - 500ms
let case_sub_to_zero = 1s - 1000ms
let case_scale = 250ms * 3
let case_scale_left = 3 * 250ms
let case_scale_zero = 18446744073709551615ms * 0
let case_divide = 5ms / 2
let case_divide_to_zero = 1ms / 2
let case_intervals = 7s / 2s
let case_intervals_exact = 1h / 1m
let case_less = 1s < 1001ms
let case_less_equal = 1m <= 60s
let case_greater = 1h > 59m
let case_greater_equal = 1ms >= 2ms
let case_equal = 1m == 60000ms
let case_not_equal = 1s != 1000ms
let case_compound = {
    var total = 1s
    total += 500ms
    total -= 250ms
    total *= 2
    total /= 5
    total
}
pure millis(count: Int) -> Duration {
    time.millis(count)
}
pure seconds(count: Int) -> Duration {
    time.seconds(count)
}
let case_millis = millis(1500)
let case_millis_negative = millis(-5)
let case_seconds = seconds(2)
let case_seconds_saturates = seconds(9223372036854775807)

test test_case_units {
  assert case_units == [1ms, 1000ms, 60000ms, 3600000ms]
}

test test_case_largest {
  assert case_largest == 18446744073709551615ms
}

test test_case_add {
  assert case_add == 1250ms
}

test test_case_sub {
  assert case_sub == 1500ms
}

test test_case_sub_to_zero {
  assert case_sub_to_zero == 0ms
}

test test_case_scale {
  assert case_scale == 750ms
}

test test_case_scale_left {
  assert case_scale_left == 750ms
}

test test_case_scale_zero {
  assert case_scale_zero == 0ms
}

test test_case_divide {
  assert case_divide == 2ms
}

test test_case_divide_to_zero {
  assert case_divide_to_zero == 0ms
}

test test_case_intervals {
  assert case_intervals == 3
}

test test_case_intervals_exact {
  assert case_intervals_exact == 60
}

test test_case_less {
  assert case_less == true
}

test test_case_less_equal {
  assert case_less_equal == true
}

test test_case_greater {
  assert case_greater == true
}

test test_case_greater_equal {
  assert case_greater_equal == false
}

test test_case_equal {
  assert case_equal == true
}

test test_case_not_equal {
  assert case_not_equal == false
}

test test_case_add_overflow { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_add_overflow = 18446744073709551615ms + 1ms\n")?
  assert ! output.success, output.stderr
  assert "err: duration-overflow:" in output.stderr, output.stderr
}

test test_case_scale_overflow { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_scale_overflow = 18446744073709551615ms * 2\n")?
  assert ! output.success, output.stderr
  assert "err: duration-overflow:" in output.stderr, output.stderr
}

test test_case_sub_underflow { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_sub_underflow = 0ms - 1ms\n")?
  assert ! output.success, output.stderr
  assert "err: duration-underflow:" in output.stderr, output.stderr
}

test test_case_negative_factor { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_negative_factor = 1ms * -1\n")?
  assert ! output.success, output.stderr
  assert "err: duration-negative-factor:" in output.stderr, output.stderr
}

test test_case_zero_divisor { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_zero_divisor = 1ms / 0\n")?
  assert ! output.success, output.stderr
  assert "err: division-by-zero:" in output.stderr, output.stderr
}

test test_case_negative_divisor { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_negative_divisor = 1ms / -1\n")?
  assert ! output.success, output.stderr
  assert "err: division-by-zero:" in output.stderr, output.stderr
}

test test_case_zero_interval { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_zero_interval = 1ms / 0ms\n")?
  assert ! output.success, output.stderr
  assert "err: division-by-zero:" in output.stderr, output.stderr
}

test test_case_interval_overflow { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_interval_overflow = 18446744073709551615ms / 1ms\n")?
  assert ! output.success, output.stderr
  assert "err: integer-overflow:" in output.stderr, output.stderr
}

test test_case_compound {
  assert case_compound == 500ms
}

test test_case_compound_underflow { |ctx|
  let output = test.run_script(ctx, "const units = [1ms, 1s, 1m, 1h]\nconst largest = 18446744073709551615ms\nlet case_units = units\nlet case_largest = largest\nlet case_add = 250ms + 1s\nlet case_sub = 2s - 500ms\nlet case_sub_to_zero = 1s - 1000ms\nlet case_scale = 250ms * 3\nlet case_scale_left = 3 * 250ms\nlet case_scale_zero = 18446744073709551615ms * 0\nlet case_divide = 5ms / 2\nlet case_divide_to_zero = 1ms / 2\nlet case_intervals = 7s / 2s\nlet case_intervals_exact = 1h / 1m\nlet case_less = 1s < 1001ms\nlet case_less_equal = 1m <= 60s\nlet case_greater = 1h > 59m\nlet case_greater_equal = 1ms >= 2ms\nlet case_equal = 1m == 60000ms\nlet case_not_equal = 1s != 1000ms\nlet case_compound = {\n    var total = 1s\n    total += 500ms\n    total -= 250ms\n    total *= 2\n    total /= 5\n    total\n}\nlet case_compound_underflow = {\n    var left = 1s\n    left -= 2s\n    left\n}\n")?
  assert ! output.success, output.stderr
  assert "err: duration-underflow:" in output.stderr, output.stderr
}

test test_case_millis {
  assert case_millis == 1500ms
}

test test_case_millis_negative {
  assert case_millis_negative == 0ms
}

test test_case_seconds {
  assert case_seconds == 2000ms
}

test test_case_seconds_saturates {
  assert case_seconds_saturates == 18446744073709551615ms
}
