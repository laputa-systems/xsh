# SPEC 4.3 Durations. A `Duration` holds unsigned milliseconds. Each
# `case_*` binding is one rule; Lean computes its result and
# `tests/xsh/spec/durations.xsh` checks the runtime against it (see
# formal/README.md, "Spec cases").

# Literal units: `ms`, `s`, `m` and `h`.
const units = [1ms, 1s, 1m, 1h]
const largest = 18446744073709551615ms
let case_units = units
let case_largest = largest

# Sums and differences of Durations are Durations.
let case_add = 250ms + 1s
let case_sub = 2s - 500ms
let case_sub_to_zero = 1s - 1000ms

# A Duration scales by an `Int` on either side.
let case_scale = 250ms * 3
let case_scale_left = 3 * 250ms
let case_scale_zero = 18446744073709551615ms * 0

# Dividing by an `Int` truncates sub-millisecond remainders.
let case_divide = 5ms / 2
let case_divide_to_zero = 1ms / 2

# Dividing by a Duration is the `Int` count of whole intervals.
let case_intervals = 7s / 2s
let case_intervals_exact = 1h / 1m

# Durations compare by their milliseconds.
let case_less = 1s < 1001ms
let case_less_equal = 1m <= 60s
let case_greater = 1h > 59m
let case_greater_equal = 1ms >= 2ms
let case_equal = 1m == 60000ms
let case_not_equal = 1s != 1000ms

# Each operator fails at runtime where its result is out of range. (A
# `const` with such an initializer is `check.const` instead.)
let case_add_overflow = 18446744073709551615ms + 1ms
let case_scale_overflow = 18446744073709551615ms * 2
let case_sub_underflow = 0ms - 1ms
let case_negative_factor = 1ms * -1
let case_zero_divisor = 1ms / 0
let case_negative_divisor = 1ms / -1
let case_zero_interval = 1ms / 0ms
let case_interval_overflow = 18446744073709551615ms / 1ms

# Compound assignment follows the same rules.
let case_compound = {
    var total = 1s
    total += 500ms
    total -= 250ms
    total *= 2
    total /= 5
    total
}
let case_compound_underflow = {
    var left = 1s
    left -= 2s
    left
}

# `time.millis(n)` and `time.seconds(n)` convert computed counts, clamping a
# negative count to zero and saturating at the largest Duration.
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
