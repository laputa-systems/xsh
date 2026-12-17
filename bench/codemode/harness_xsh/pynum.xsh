##! CPython's numeric results the report prints: statistics.mean over exact rationals, sum() of
##! floats with Neumaier compensation, and format specs .Nf and ,.Nf.

const SIGNIFICAND_LIMIT = 9007199254740992
const HALF_LIMIT = 4503599627370496

## A non-negative dyadic rational: numerator * 2**exponent.
export type Dyadic = {numerator: Int, exponent: Int}

## A finite non-negative float as numerator * 2**exponent with an odd numerator, or 0 * 2**0.
export pure dyadic(value: Float) -> Result[Dyadic, Error] {
  guard value >= 0.0 else {
    fail f"dyadic needs a non-negative finite value, got {value}"
  }
  return Ok(Dyadic(numerator: 0, exponent: 0)) when value == 0.0
  var scaled = value
  var exponent = 0
  while scaled.floor()?.float() != scaled {
    scaled = scaled * 2.0
    exponent -= 1
  }
  while scaled >= 9007199254740992.0 {
    scaled = scaled * 0.5
    exponent += 1
  }
  var numerator = scaled.floor()?
  while numerator % 2 == 0 {
    numerator = numerator / 2
    exponent += 1
  }
  Ok(Dyadic(numerator:, exponent:))
}

## 2**exponent as a Float, exact for normal results.
export pure power_of_two(exponent: Int) -> Float {
  var value = 1.0
  var left = exponent
  while left > 0 {
    value = value * 2.0
    left -= 1
  }
  while left < 0 {
    value = value * 0.5
    left += 1
  }
  value
}

## numerator / denominator correctly rounded to the nearest Float, ties to even.
export pure ratio(numerator: Int, denominator: Int) -> Result[Float, Error] {
  guard numerator >= 0 and denominator > 0 else {
    fail f"ratio needs a non-negative numerator and a positive denominator, got {numerator}/{denominator}"
  }
  # Both integers are exactly representable in binary64. One hardware division then rounds the
  # exact ratio once, just like the longer path below. A wider operand could double-round.
  if numerator <= SIGNIFICAND_LIMIT and denominator <= SIGNIFICAND_LIMIT {
    return Ok(numerator.float() / denominator.float())
  }
  var quotient = numerator / denominator
  var remainder = numerator % denominator
  if quotient >= SIGNIFICAND_LIMIT {
    var unit = 1
    var dropped = 0
    while quotient / unit >= SIGNIFICAND_LIMIT {
      unit = unit * 2
      dropped += 1
    }
    var kept = quotient / unit
    let rest = quotient % unit
    let half = unit / 2
    if rest > half or (rest == half and (remainder > 0 or kept % 2 == 1)) {
      kept += 1
    }
    return Ok(kept.float() * power_of_two(dropped))
  }
  var exponent = 0
  while quotient < HALF_LIMIT and (quotient > 0 or remainder > 0) {
    remainder = remainder * 2
    quotient = quotient * 2
    if remainder >= denominator {
      quotient += 1
      remainder -= denominator
    }
    exponent -= 1
  }
  if quotient >= HALF_LIMIT {
    remainder = remainder * 2
    let round_bit = remainder >= denominator
    if round_bit {
      remainder -= denominator
    }
    if round_bit and (remainder > 0 or quotient % 2 == 1) {
      quotient += 1
    }
  }
  Ok(quotient.float() * power_of_two(exponent))
}

## Non-negative values as integer numerators over one shared power of two.
export type Scaled = {numerators: List[Int], exponent: Int}

## Puts non-negative floats on the binary scale of the finest one, keeping each one exact.
export pure common_scale(values: List[Float]) -> Result[Scaled, Error] {
  let parts = [dyadic(value)? for value in values]
  let nonzero = [part.exponent for part in parts if part.numerator > 0]
  let exponent = if nonzero.is_empty() { 0 } else { nonzero |> fold(nonzero[0]) { |low, e| if e < low { e } else { low } } }
  let numerators: List[Int] = collect {
    for part in parts {
      var numerator = part.numerator
      for _ in range(part.exponent - exponent) {
        numerator = numerator * 2
      }
      yield if part.numerator == 0 { 0 } else { numerator }
    }
  }
  Ok(Scaled(numerators:, exponent:))
}

## statistics.mean of values on a common scale: their exact sum over their count, rounded once.
export pure scaled_mean(total: Int, count: Int, exponent: Int) -> Result[Float, Error] {
  Ok(ratio(total, count)? * power_of_two(exponent))
}

## statistics.mean of non-negative floats.
export pure mean(values: List[Float]) -> Result[Float, Error] {
  let scaled = common_scale(values)?
  scaled_mean(scaled.numerators |> sum(), values.len(), scaled.exponent)
}

## statistics.mean of non-negative integers.
export pure int_mean(values: List[Int]) -> Result[Float, Error] {
  ratio(values |> sum(), values.len())
}

## sum() of floats: Neumaier-compensated, as CPython 3.12 and later add them.
export pure fsum(values: List[Float]) -> Float {
  var high = 0.0
  var low = 0.0
  for value in values {
    let total = high + value
    if high.abs() >= value.abs() {
      low += high - total + value
    } else {
      low += value - total + high
    }
    high = total
  }
  if low != 0.0 { high + low } else { high }
}

## format(value, ".{digits}f").
export pure fixed(value: Float, digits: Int) -> Str {
  value.format(precision: digits)
}

## format(value, ",.{digits}f").
export pure grouped(value: Float, digits: Int) -> Str {
  fixed(value, digits) |> group_digits(_)
}

## format(value, ",").
export pure grouped_int(value: Int) -> Str {
  group_digits(f"{value}")
}

pure group_digits(text: Str) -> Str {
  let negative = text.starts_with("-")
  let unsigned = if negative { text[1..] } else { text }
  let point = unsigned.find(".")
  let whole = if point == null { unsigned } else { unsigned[..point] }
  let rest = if point == null { "" } else { unsigned[point..] }
  var out = ""
  let width = whole.count_chars()
  for index in range(width) {
    if index > 0 and (width - index) % 3 == 0 {
      out += ","
    }
    out += whole[index..index + 1]
  }
  (if negative { "-" } else { "" }) + out + rest
}
