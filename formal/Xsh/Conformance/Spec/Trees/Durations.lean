-- Generated from formal/tests/spec/durations.xsh by
-- `cargo test -p xsh --lib syntax::spec_trees::write_spec_trees -- --ignored --exact`; do not edit.
import Xsh.Conformance.Spec.Case

namespace Xsh.Conformance.Spec.Trees.Durations

open Xsh.Syntax
open Xsh.Conformance.Spec.Case

/-- The spelling of name `i` is `names[i]!`. -/
def names : Array String := #["Duration", "Int", "case_add", "case_add_overflow", "case_compound", "case_compound_underflow", "case_divide", "case_divide_to_zero", "case_equal", "case_greater", "case_greater_equal", "case_interval_overflow", "case_intervals", "case_intervals_exact", "case_largest", "case_less", "case_less_equal", "case_millis", "case_millis_negative", "case_negative_divisor", "case_negative_factor", "case_not_equal", "case_scale", "case_scale_left", "case_scale_overflow", "case_scale_zero", "case_seconds", "case_seconds_saturates", "case_sub", "case_sub_to_zero", "case_sub_underflow", "case_units", "case_zero_divisor", "case_zero_interval", "count", "largest", "left", "millis", "seconds", "time", "total", "units"]

set_option maxRecDepth 100000 in
/-- The top-level statements of the case file, in order. -/
def entries : List Entry := [
  ⟨"const units = [1ms, 1s, 1m, 1h]", .binding .const (.name (n 41)) none (.list [.literal (.duration "1ms"), .literal (.duration "1s"), .literal (.duration "1m"), .literal (.duration "1h")])⟩,
  ⟨"const largest = 18446744073709551615ms", .binding .const (.name (n 35)) none (.literal (.duration "18446744073709551615ms"))⟩,
  ⟨"let case_units = units", .binding .letBinding (.name (n 31)) none (.ident (n 41))⟩,
  ⟨"let case_largest = largest", .binding .letBinding (.name (n 14)) none (.ident (n 35))⟩,
  ⟨"let case_add = 250ms + 1s", .binding .letBinding (.name (n 2)) none (.binary .add (.literal (.duration "250ms")) (.literal (.duration "1s")))⟩,
  ⟨"let case_sub = 2s - 500ms", .binding .letBinding (.name (n 28)) none (.binary .sub (.literal (.duration "2s")) (.literal (.duration "500ms")))⟩,
  ⟨"let case_sub_to_zero = 1s - 1000ms", .binding .letBinding (.name (n 29)) none (.binary .sub (.literal (.duration "1s")) (.literal (.duration "1000ms")))⟩,
  ⟨"let case_scale = 250ms * 3", .binding .letBinding (.name (n 22)) none (.binary .mul (.literal (.duration "250ms")) (.literal (.integer "3")))⟩,
  ⟨"let case_scale_left = 3 * 250ms", .binding .letBinding (.name (n 23)) none (.binary .mul (.literal (.integer "3")) (.literal (.duration "250ms")))⟩,
  ⟨"let case_scale_zero = 18446744073709551615ms * 0", .binding .letBinding (.name (n 25)) none (.binary .mul (.literal (.duration "18446744073709551615ms")) (.literal (.integer "0")))⟩,
  ⟨"let case_divide = 5ms / 2", .binding .letBinding (.name (n 6)) none (.binary .div (.literal (.duration "5ms")) (.literal (.integer "2")))⟩,
  ⟨"let case_divide_to_zero = 1ms / 2", .binding .letBinding (.name (n 7)) none (.binary .div (.literal (.duration "1ms")) (.literal (.integer "2")))⟩,
  ⟨"let case_intervals = 7s / 2s", .binding .letBinding (.name (n 12)) none (.binary .div (.literal (.duration "7s")) (.literal (.duration "2s")))⟩,
  ⟨"let case_intervals_exact = 1h / 1m", .binding .letBinding (.name (n 13)) none (.binary .div (.literal (.duration "1h")) (.literal (.duration "1m")))⟩,
  ⟨"let case_less = 1s < 1001ms", .binding .letBinding (.name (n 15)) none (.binary .lt (.literal (.duration "1s")) (.literal (.duration "1001ms")))⟩,
  ⟨"let case_less_equal = 1m <= 60s", .binding .letBinding (.name (n 16)) none (.binary .le (.literal (.duration "1m")) (.literal (.duration "60s")))⟩,
  ⟨"let case_greater = 1h > 59m", .binding .letBinding (.name (n 9)) none (.binary .gt (.literal (.duration "1h")) (.literal (.duration "59m")))⟩,
  ⟨"let case_greater_equal = 1ms >= 2ms", .binding .letBinding (.name (n 10)) none (.binary .ge (.literal (.duration "1ms")) (.literal (.duration "2ms")))⟩,
  ⟨"let case_equal = 1m == 60000ms", .binding .letBinding (.name (n 8)) none (.binary .eq (.literal (.duration "1m")) (.literal (.duration "60000ms")))⟩,
  ⟨"let case_not_equal = 1s != 1000ms", .binding .letBinding (.name (n 21)) none (.binary .ne (.literal (.duration "1s")) (.literal (.duration "1000ms")))⟩,
  ⟨"let case_add_overflow = 18446744073709551615ms + 1ms", .binding .letBinding (.name (n 3)) none (.binary .add (.literal (.duration "18446744073709551615ms")) (.literal (.duration "1ms")))⟩,
  ⟨"let case_scale_overflow = 18446744073709551615ms * 2", .binding .letBinding (.name (n 24)) none (.binary .mul (.literal (.duration "18446744073709551615ms")) (.literal (.integer "2")))⟩,
  ⟨"let case_sub_underflow = 0ms - 1ms", .binding .letBinding (.name (n 30)) none (.binary .sub (.literal (.duration "0ms")) (.literal (.duration "1ms")))⟩,
  ⟨"let case_negative_factor = 1ms * -1", .binding .letBinding (.name (n 20)) none (.binary .mul (.literal (.duration "1ms")) (.unary .neg (.literal (.integer "1"))))⟩,
  ⟨"let case_zero_divisor = 1ms / 0", .binding .letBinding (.name (n 32)) none (.binary .div (.literal (.duration "1ms")) (.literal (.integer "0")))⟩,
  ⟨"let case_negative_divisor = 1ms / -1", .binding .letBinding (.name (n 19)) none (.binary .div (.literal (.duration "1ms")) (.unary .neg (.literal (.integer "1"))))⟩,
  ⟨"let case_zero_interval = 1ms / 0ms", .binding .letBinding (.name (n 33)) none (.binary .div (.literal (.duration "1ms")) (.literal (.duration "0ms")))⟩,
  ⟨"let case_interval_overflow = 18446744073709551615ms / 1ms", .binding .letBinding (.name (n 11)) none (.binary .div (.literal (.duration "18446744073709551615ms")) (.literal (.duration "1ms")))⟩,
  ⟨"let case_compound = {\n    var total = 1s\n    total += 500ms\n    total -= 250ms\n    total *= 2\n    total /= 5\n    total\n}", .binding .letBinding (.name (n 4)) none (.valueBlock [.binding .var (.name (n 40)) none (.literal (.duration "1s")), .assign (.name (n 40)) .add (.literal (.duration "500ms")), .assign (.name (n 40)) .sub (.literal (.duration "250ms")), .assign (.name (n 40)) .mul (.literal (.integer "2")), .assign (.name (n 40)) .div (.literal (.integer "5")), .tailName (n 40)])⟩,
  ⟨"let case_compound_underflow = {\n    var left = 1s\n    left -= 2s\n    left\n}", .binding .letBinding (.name (n 5)) none (.valueBlock [.binding .var (.name (n 36)) none (.literal (.duration "1s")), .assign (.name (n 36)) .sub (.literal (.duration "2s")), .tailName (n 36)])⟩,
  ⟨"pure millis(count: Int) -> Duration {\n    time.millis(count)\n}", .functionDef .pure (n 37) [.mk (n 34) (some (.named (n 1))) none false] none (some (.named (n 0))) [.expression (.call (.field (.ident (n 39)) (n 37)) [.positional (.ident (n 34))])] none false⟩,
  ⟨"pure seconds(count: Int) -> Duration {\n    time.seconds(count)\n}", .functionDef .pure (n 38) [.mk (n 34) (some (.named (n 1))) none false] none (some (.named (n 0))) [.expression (.call (.field (.ident (n 39)) (n 38)) [.positional (.ident (n 34))])] none false⟩,
  ⟨"let case_millis = millis(1500)", .binding .letBinding (.name (n 17)) none (.call (.ident (n 37)) [.positional (.literal (.integer "1500"))])⟩,
  ⟨"let case_millis_negative = millis(-5)", .binding .letBinding (.name (n 18)) none (.call (.ident (n 37)) [.positional (.unary .neg (.literal (.integer "5")))])⟩,
  ⟨"let case_seconds = seconds(2)", .binding .letBinding (.name (n 26)) none (.call (.ident (n 38)) [.positional (.literal (.integer "2"))])⟩,
  ⟨"let case_seconds_saturates = seconds(9223372036854775807)", .binding .letBinding (.name (n 27)) none (.call (.ident (n 38)) [.positional (.literal (.integer "9223372036854775807"))])⟩]

def file : CaseFile := ⟨"durations", names, entries⟩

end Xsh.Conformance.Spec.Trees.Durations
