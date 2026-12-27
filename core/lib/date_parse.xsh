##! Calendar and relative date grammar shared by date and touch.
##!
##! Grammar, epoch decimal handling and civil arithmetic are script logic.
##! Calendar conversion and timezone rules use the typed time primitives.
##! Instants carry seconds and nanoseconds separately, so years outside the signed
##! nanosecond range parse; `parse` keeps the nanosecond contract for callers that need it.

error DateError = Invalid

const NANOS = 1000000000
const MAX_INT = 9223372036854775807
const MIN_INT = -9223372036854775807 - 1

# Years in [NATIVE_FIRST_YEAR, NATIVE_END_YEAR) convert without a cycle shift, so
# their local-zone rules are the host's own.
const NATIVE_FIRST_YEAR = 1678
const NATIVE_END_YEAR = 2262
# The Gregorian calendar repeats every 400 years, which is a whole number of
# weeks, so a shift by whole cycles keeps weekdays, leap years and recurring
# zone rules. Shifted years land in [CYCLE_ANCHOR_YEAR, CYCLE_ANCHOR_YEAR + 400),
# the latest window the host's nanosecond range holds. Zones whose rules changed
# inside that window (pre-1883 local mean time, for example) can differ for
# instants outside the native range.
const CYCLE_YEARS = 400
const CYCLE_SECONDS = 12622780800
const CYCLE_ANCHOR_YEAR = 1862
# The largest year, forward and back, whose seconds fit an Int with room for a zone.
const MAX_YEAR = 292000000000

type Civil = {year: Int, month: Int, day: Int}
type Clock = {hour: Int, minute: Int, second: Int, nanosecond: Int}
## Seconds since the Unix epoch and a nanosecond part in [0, NANOS).
export type Instant = {seconds: Int, nanoseconds: Int}
type Calendar = {year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int, nanosecond: Int, weekday: Int}

pure invalid(text: Str) -> Error {
  DateError.Invalid(f"invalid date: {text}")
}

## Integer division rounding toward negative infinity.
export pure floor_div(value: Int, divisor: Int) -> Int {
  value / divisor - (if value < 0 and value % divisor != 0 { 1 } else { 0 })
}

## Remainder in [0, divisor) for a positive divisor.
export pure positive_mod(value: Int, divisor: Int) -> Int {
  let remainder = value % divisor
  if remainder < 0 { remainder + divisor } else { remainder }
}

pure add(left: Int, right: Int) -> Result[Int] {
  if (right > 0 and left > MAX_INT - right) or (right < 0 and left < MIN_INT - right) {
    return Err(invalid("timestamp out of range"))
  }
  Ok(left + right)
}

pure multiply(value: Int, positive: Int) -> Result[Int] {
  if value > MAX_INT / positive or value < MIN_INT / positive { return Err(invalid("timestamp out of range")) }
  Ok(value * positive)
}

# Date fields are decimal even when padded with zeros. Normalize once to
# the canonical integer spelling required by the standard text conversion.
pure decimal(text: Str) -> Result[Int] {
  return Err(invalid(text)) unless rx"^[+-]?[0-9]+$".matches(text)
  let negative = text.starts_with("-")
  var start = if text.starts_with("+") or negative { 1 } else { 0 }
  while start < text.byte_len() - 1 and text.byte_at(start) == 48 { start += 1 }
  let digits = text.byte_slice(start)
  let normalized = if negative and digits != "0" { f"-{digits}" } else { digits }
  normalized.parse_int_decimal()
}

pure optional_decimal(text: Str) -> Result[Int] {
  if text == "" { Ok(0) } else { decimal(text) }
}

pure fraction(text: Str) -> Result[Int] {
  return Err(invalid(text)) when text.byte_len() > 9 or ! rx"^[0-9]*$".matches(text)
  var value = optional_decimal(text)?
  for _ in range(9 - text.byte_len()) { value *= 10 }
  Ok(value)
}

# Moves a signed nanosecond part into the seconds field, so the stored nanoseconds
# are always in [0, NANOS).
pure instant_normalized(seconds: Int, nanoseconds: Int) -> Result[Instant] {
  Ok({seconds: add(seconds, floor_div(nanoseconds, NANOS))?, nanoseconds: positive_mod(nanoseconds, NANOS)})
}

## The instant at the given signed nanosecond count, with the nanoseconds normalized into [0, NANOS).
export pure instant_from_ns(nanoseconds: Int) -> Instant {
  {seconds: floor_div(nanoseconds, NANOS), nanoseconds: positive_mod(nanoseconds, NANOS)}
}

# Checked addition of whole seconds and a nanosecond delta, carrying the delta into seconds.
pure instant_add(instant: Instant, seconds: Int, nanoseconds: Int) -> Result[Instant] {
  let total = instant.nanoseconds + nanoseconds
  let whole = add(instant.seconds, seconds)?
  Ok({seconds: add(whole, floor_div(total, NANOS))?, nanoseconds: positive_mod(total, NANOS)})
}

## The signed 64-bit nanosecond count of an instant, or an error when it does not fit.
export pure instant_ns(instant: Instant) -> Result[Int, Error] {
  # The instant -9223372037 seconds only fits through its nanosecond part, so it is
  # handled apart from the product that would overflow.
  if instant.seconds == -9223372037 {
    return Err(invalid("timestamp out of range")) when instant.nanoseconds < 145224192
    return Ok(MIN_INT + (instant.nanoseconds - 145224192))
  }
  return Err(invalid("timestamp out of range")) when instant.seconds > 9223372036 or instant.seconds < -9223372036
  add(instant.seconds * NANOS, instant.nanoseconds)
}

pure epoch(text: Str) -> Result[Instant] {
  let fields = rx"^([+-]?)([0-9]+)(?:\.([0-9]*))?$".captures(text)
  return Err(invalid(text)) when fields.is_empty()
  let whole = decimal(fields[2])?
  let nanos = fraction(fields[3])?
  let negative = fields[1] == "-"
  instant_normalized(if negative { -whole } else { whole }, if negative { -nanos } else { nanos })
}

pure uncomment(text: Str) -> Str {
  var output = ""
  var depth = 0
  for char in text {
    if char == "(" { depth += 1 } else if char == ")" and depth > 0 { depth -= 1 } else if depth == 0 { output = f"{output}{char}" }
  }
  rx"[[:space:]]+".replace(output, with: " ").trim()
}

pure month_number(text: Str) -> Int? {
  match text.lower() {
    "jan" | "january" => 1
    "feb" | "february" => 2
    "mar" | "march" => 3
    "apr" | "april" => 4
    "may" => 5
    "jun" | "june" => 6
    "jul" | "july" => 7
    "aug" | "august" => 8
    "sep" | "sept" | "september" => 9
    "oct" | "october" => 10
    "nov" | "november" => 11
    "dec" | "december" => 12
    else => null
  }
}

pure weekday(text: Str) -> Int? {
  match text.lower() {
    "sun" | "sunday" => 0
    "mon" | "monday" => 1
    "tue" | "tuesday" => 2
    "wed" | "wednesday" => 3
    "thu" | "thursday" => 4
    "fri" | "friday" => 5
    "sat" | "saturday" => 6
    else => null
  }
}

pure timezone(text: Str) -> Int? {
  let name = text.upper()
  match name {
    "UTC" | "UT" | "GMT" | "WET" | "Z" => return 0
    "WEST" | "BST" | "CET" | "MET" | "MEZ" | "WAT" => return 3600
    "CEST" | "MEST" | "MESZ" | "EET" | "CAT" | "SAST" => return 7200
    "EEST" | "EAT" | "MSK" => return 10800
    "MSD" => return 14400
    "IST" => return 19800
    "AWST" | "SGT" => return 28800
    "KST" | "JST" => return 32400
    "ACST" => return 34200
    "AEST" | "GST" => return 36000
    "ACDT" => return 37800
    "AEDT" => return 39600
    "NZST" => return 43200
    "NZDT" => return 46800
    "BRST" => return -7200
    "NDT" => return -9000
    "ART" | "BRT" | "CLST" | "ADT" => return -10800
    "NST" => return -12600
    "AST" | "CLT" | "EDT" => return -14400
    "EST" | "CDT" => return -18000
    "CST" | "MDT" => return -21600
    "MST" | "PDT" => return -25200
    "PST" | "AKDT" => return -28800
    "AKST" | "HADT" => return -32400
    "HST" | "HAST" => return -36000
    else => {}
  }
  return null when name.byte_len() != 1
  let east = "ABCDEFGHI".find(name) ?? -1
  return (east + 1) * 3600 when east >= 0
  let far_east = "KLM".find(name) ?? -1
  return (far_east + 10) * 3600 when far_east >= 0
  let west = "NOPQRSTUVWXY".find(name) ?? -1
  return -(west + 1) * 3600 when west >= 0
  null
}

## Days since 1970-01-01 of a proleptic Gregorian date. Shared with date's calendar
## conversions, which need the same day numbering.
export pure days_from_civil(year: Int, month: Int, day: Int) -> Int {
  let y = year - (if month <= 2 { 1 } else { 0 })
  let era = floor_div(y, 400)
  let day_in_era = y - era * 400
  let m = month + (if month > 2 { -3 } else { 9 })
  let ordinal = (153 * m + 2) / 5 + day - 1
  era * 146097 + day_in_era * 365 + day_in_era / 4 - day_in_era / 100 + ordinal - 719468
}

pure civil_from_days(days: Int) -> Civil {
  let shifted = days + 719468
  let era = floor_div(shifted, 146097)
  let day_of_era = shifted - era * 146097
  let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365
  let year = year_of_era + era * 400
  let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100)
  let month_prime = (5 * day_of_year + 2) / 153
  let day = day_of_year - (153 * month_prime + 2) / 5 + 1
  let month = month_prime + (if month_prime < 10 { 3 } else { -9 })
  {year: year + (if month <= 2 { 1 } else { 0 }), month: month, day: day}
}

# Whole Gregorian cycles to subtract so that the instant converts natively. An
# instant that already fits the native range keeps the host's zone rules.
pure cycles_for_instant(instant: Instant) -> Result[Int, Error] {
  return Ok(0) when instant_ns(instant) is Ok(_)
  return Err(invalid("time out of range")) when instant.seconds / CYCLE_SECONDS * CYCLE_YEARS > MAX_YEAR or instant.seconds / CYCLE_SECONDS * CYCLE_YEARS < -MAX_YEAR
  let shifted = add(instant.seconds, -days_from_civil(CYCLE_ANCHOR_YEAR, 1, 1) * 86400)?
  Ok(floor_div(shifted, CYCLE_SECONDS))
}

pure cycles_for_year(year: Int) -> Int {
  return 0 when year >= NATIVE_FIRST_YEAR and year < NATIVE_END_YEAR
  floor_div(year - CYCLE_ANCHOR_YEAR, CYCLE_YEARS)
}

## Calendar years that the instant's native conversion is shifted by; zero when the
## instant converts natively. Formatters add this back to years they print.
export pure shift_years(instant: Instant) -> Result[Int, Error] {
  Ok(cycles_for_instant(instant)? * CYCLE_YEARS)
}

## Nanoseconds for the host time primitives, which only accept the signed 64-bit range.
export pure native_ns(instant: Instant) -> Result[Int, Error] {
  let cycles = cycles_for_instant(instant)?
  instant_ns({seconds: instant.seconds - cycles * CYCLE_SECONDS, nanoseconds: instant.nanoseconds})
}

# Calendar fields of an instant in the local zone or UTC. The year is the true
## year, even when the native conversion used a shifted one.
export proc calendar(instant: Instant, utc: Bool) [time, error] -> Result[Calendar, Error] {
  let fields = time.to_calendar(native_ns(instant)?, utc)?
  Ok({year: fields.year + shift_years(instant)?, month: fields.month, day: fields.day, hour: fields.hour, minute: fields.minute, second: fields.second, nanosecond: instant.nanoseconds, weekday: fields.weekday})
}

# Converts calendar fields to an instant. Years outside the native window convert
# through a shifted year with the same leap-year and weekday pattern.
proc civil_instant(year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int, utc: Bool, normalize = false) -> Result[Instant] {
  return Err(invalid("year out of range")) when year > MAX_YEAR or year < -MAX_YEAR
  let cycles = cycles_for_year(year)
  let ns = time.from_calendar(year - cycles * CYCLE_YEARS, month, day, hour, minute, second, utc:, normalize:)?
  Ok({seconds: floor_div(ns, NANOS) + cycles * CYCLE_SECONDS, nanoseconds: positive_mod(ns, NANOS)})
}

pure unit_name(text: Str) -> Str {
  let lower = text.lower()
  let value = if lower.ends_with("s") { lower.byte_slice(0, lower.byte_len() - 1) } else { lower }
  if value in ["sec", "second", "min", "minute", "hour", "day", "week", "fortnight", "month", "year"] { value } else { "" }
}

# What the input is made of: numbers, words and the signs between them. DIGITS counts the digits before the decimal
# point and NANOS is the part after it. A sign in front of a number belongs to it, and GLUED says that nothing stood
# between the number and what came before.
enum TokenKind { Number, Signed, Word, Mark, End }
type Token = {kind: TokenKind, text: Str, value: Int, digits: Int, nanos: Int?, glued: Bool}
const NO_TOKEN = Token(kind: End, text: "", value: 0, digits: 0, nanos: null, glued: false)

pure tokens_of(input: Str) -> Result[List[Token], Error] {
  var tokens: List[Token] = []
  var rest = input
  while rest != "" {
    let glued = ! rest.starts_with(" ")
    rest = rest.trim()
    let number = rx"^(?:([+-]) ?)?([0-9]+)(?:[.,]([0-9]+))?".captures(rest)
    let word = rx"^[A-Za-z][A-Za-z.]*".captures(rest)
    if ! number.is_empty() {
      let value = decimal(number[2])?
      let nanos: Int? = if number[3] == "" { null } else { fraction(number[3])? }
      let negative = number[1] == "-"
      tokens += [Token(
        kind: if number[1] == "" { Number } else { Signed },
        text: number[2],
        value: if negative { -value } else { value },
        digits: number[2].byte_len(),
        nanos: if nanos != null and negative { -nanos } else { nanos },
        glued:,
      )]
      rest = rest.byte_slice(number[0].byte_len())
    } else if ! word.is_empty() {
      tokens += [{...NO_TOKEN, kind: Word, text: word[0].lower().replace(".", with: ""), glued: glued}]
      rest = rest.byte_slice(word[0].byte_len())
    } else if rest.starts_with("-") or rest.starts_with("+") {
      # A sign that no number follows says nothing, as in "5-Jan-2024".
      rest = rest.byte_slice(1)
    } else {
      let mark = rx"^[,/:]".captures(rest)
      return Err(invalid(input)) when mark.is_empty()
      tokens += [{...NO_TOKEN, kind: Mark, text: mark[0], glued: glued}]
      rest = rest.byte_slice(1)
    }
  }
  return Err(invalid(input)) when tokens.is_empty() and input != ""
  Ok(tokens)
}

pure token_at(tokens: List[Token], index: Int) -> Token {
  tokens.get(index) ?? NO_TOKEN
}

pure is_mark(token: Token, text: Str) -> Bool {
  token.kind == Mark and token.text == text
}

# "last", "next" and the counting words, in front of a weekday or a unit. "second" is the unit.
pure count_word(text: Str) -> Int? {
  match text {
    "last" => -1
    "this" => 0
    "next" | "first" => 1
    "third" => 3
    "fourth" => 4
    "fifth" => 5
    "sixth" => 6
    "seventh" => 7
    "eighth" => 8
    "ninth" => 9
    "tenth" => 10
    "eleventh" => 11
    "twelfth" => 12
    else => null
  }
}

pure day_shift(text: Str) -> Int? {
  match text {
    "yesterday" => -1
    "today" | "now" => 0
    "tomorrow" => 1
    else => null
  }
}

pure is_half(token: Token) -> Bool {
  token.kind == Word and token.text in ["am", "pm"]
}

pure is_unit(token: Token) -> Bool {
  token.kind == Word and unit_name(token.text) != ""
}

pure short_year(value: Int) -> Int {
  value + (if value >= 69 { 1900 } else { 2000 })
}

pure full_year(token: Token) -> Int {
  let value = if token.value < 0 { -token.value } else { token.value }
  if token.digits == 2 { short_year(value) } else { value }
}

# The offset in seconds of "+2", "+02", "+0200", "+02:00" or "+02:00:00", and how many tokens it takes.
type ZoneOffset = {seconds: Int, tokens: Int}
pure zone_offset(tokens: List[Token], index: Int) -> Result[ZoneOffset, Error] {
  let sign = token_at(tokens, index)
  let bad = invalid(sign.text)
  return Err(bad) when sign.nanos != null or sign.digits > 6
  let given = if sign.value < 0 { -sign.value } else { sign.value }
  let scale = if sign.digits <= 2 { 1 } else if sign.digits <= 4 { 100 } else { 10000 }
  var hours = given / scale
  var minutes = if scale == 1 { 0 } else { given / (scale / 100) % 100 }
  var seconds = if scale == 10000 { given % 100 } else { 0 }
  var used = 1
  if scale == 1 and is_mark(token_at(tokens, index + 1), ":") and token_at(tokens, index + 2).kind == Number {
    minutes = token_at(tokens, index + 2).value
    used = 3
    if is_mark(token_at(tokens, index + 3), ":") and token_at(tokens, index + 4).kind == Number {
      seconds = token_at(tokens, index + 4).value
      used = 5
    }
  }
  return Err(bad) when hours > 23 or minutes > 59 or seconds > 59
  let total = hours * 3600 + minutes * 60 + seconds
  Ok({seconds: if sign.value < 0 { -total } else { total }, tokens: used})
}

# What the items of the input say. YEAR, MONTH and DAY start as today and the clock as null.
type Items = {
  year: Int, month: Int, day: Int, year_given: Bool,
  clock: Clock?, offset: Int?, weekday: Int?, week: Int,
  years: Int, months: Int, days: Int, seconds: Int, nanoseconds: Int,
  dates: Int, times: Int, zones: Int, weekdays: Int, relatives: Int,
}

type Part = {unit: Str, count: Int, nanos: Int}

# Adds COUNT units, and NANOS of a second. The units of a day and longer move the calendar, the others the clock.
pure add_unit(found: Items, unit: Str, count: Int, nanos: Int) -> Result[Items, Error] {
  let next = {...found, relatives: found.relatives + 1}
  let duration = match unit { "sec" | "second" => 1; "min" | "minute" => 60; "hour" => 3600; else => 0 }
  if duration != 0 {
    let total = instant_normalized(add(found.seconds, multiply(count, duration)?)?, found.nanoseconds + nanos)?
    return Ok({...next, seconds: total.seconds, nanoseconds: total.nanoseconds})
  }
  return Err(invalid("relative date out of range")) when count < -1000000 or count > 1000000
  Ok(match unit {
    "year" => {...next, years: found.years + count}
    "month" => {...next, months: found.months + count}
    else => {...next, days: found.days + count * (if unit == "week" { 7 } else if unit == "fortnight" { 14 } else { 1 })}
  })
}

pure with_date(found: Items, year: Int?, month: Int, day: Int) -> Items {
  {...found, year: year ?? found.year, year_given: year != null, month: month, day: day, dates: found.dates + 1}
}

pure with_clock(found: Items, hour: Int, minute: Int, second: Int, nanosecond: Int, half: Str) -> Result[Items, Error] {
  let bad = invalid(f"{hour}:{minute}:{second}{half}")
  return Err(bad) when minute > 59 or second > 59 or hour > (if half == "" { 23 } else { 12 }) or (half != "" and hour < 1)
  let at = if half == "" { hour } else { hour % 12 + (if half == "pm" { 12 } else { 0 }) }
  Ok({...found, clock: Clock(hour: at, minute:, second:, nanosecond:), times: found.times + 1})
}

# Reads the items of an input in any order, as GNU date does. Two rules differ from it, because its answer isn't what
# the words say: a signed number after a time is a zone only when no unit follows ("10:00 +1 day"), and "ago" turns
# round all units right in front of it ("2 hours 3 minutes ago").
pure items_of(input: Str, today: Calendar) -> Result[Items, Error] {
  let tokens = tokens_of(input)?
  let bad = invalid(input)
  var found = Items(
    year: today.year, month: today.month, day: today.day, year_given: false,
    clock: null, offset: null, weekday: null, week: 0,
    years: 0, months: 0, days: 0, seconds: 0, nanoseconds: 0,
    dates: 0, times: 0, zones: 0, weekdays: 0, relatives: 0,
  )
  var index = 0
  var after_date = false
  var after_clock = false
  while index < tokens.len() {
    let token = tokens[index]
    let next = token_at(tokens, index + 1)
    let third = token_at(tokens, index + 2)
    let follows_date = after_date
    after_date = false
    let follows_clock = after_clock
    after_clock = false

    # One or more units with their counts, and "ago" behind the last.
    if is_unit(token) or (is_unit(next) and token.kind != Mark and (token.kind != Word or count_word(token.text) != null)) {
      let parts: List[Part] = collect {
        loop {
          let head = token_at(tokens, index)
          let unit = token_at(tokens, index + 1)
          if is_unit(head) {
            yield {unit: unit_name(head.text), count: 1, nanos: 0}
            index += 1
          } else if is_unit(unit) and head.kind != Mark and (head.kind != Word or count_word(head.text) != null) {
            let name = unit_name(unit.text)
            return Err(bad) when head.nanos != null and name not in ["sec", "second"]
            yield {unit: name, count: if head.kind == Word { count_word(head.text) ?? 0 } else { head.value }, nanos: head.nanos ?? 0}
            index += 2
          } else { break }
        }
      }
      let ago = token_at(tokens, index).kind == Word and token_at(tokens, index).text == "ago"
      if ago { index += 1 }
      for part in parts {
        return Err(bad) when ago and part.count == MIN_INT
        found = add_unit(found, part.unit, if ago { -part.count } else { part.count }, if ago { -part.nanos } else { part.nanos })?
      }
      continue
    }

    if token.kind == Word {
      let shift = day_shift(token.text)
      let month = month_number(token.text)
      let named = weekday(token.text)
      let which = count_word(token.text)
      let zone = timezone(token.text)
      if shift != null {
        found = {...found, days: found.days + shift, relatives: found.relatives + 1}
        index += 1
      } else if month != null {
        return Err(bad) when next.nanos != null
        if next.kind == Signed and third.kind == Signed and next.value < 0 and third.value < 0 and third.glued {
          found = with_date(found, full_year(third), month, -next.value)
          index += 3
        } else {
          return Err(bad) unless next.kind == Number
          index += 2
          found = with_date(found, null, month, next.value)
          if is_mark(third, ",") {
            let year = token_at(tokens, index + 1)
            index += 1
            if year.kind == Number and ! is_mark(token_at(tokens, index + 1), ":") {
              found = {...found, year: full_year(year), year_given: true}
              index += 1
            }
          }
        }
      } else if named != null {
        found = {...found, weekday: named, week: 0, weekdays: found.weekdays + 1}
        index += if is_mark(next, ",") { 2 } else { 1 }
      } else if which != null {
        let day = if next.kind == Word { weekday(next.text) } else { null }
        return Err(bad) when day == null
        found = {...found, weekday: day, week: which, weekdays: found.weekdays + 1}
        index += 2
      } else if token.text == "t" and follows_date and next.kind == Number {
        index += 1
      } else if token.text == "j" {
        # The military letter of the local zone.
        found = {...found, zones: found.zones + 1}
        index += 1
      } else {
        return Err(bad) when zone == null
        found = {...found, offset: zone, zones: found.zones + 1}
        index += 1
        if next.kind == Signed and ! is_unit(third) {
          let further = zone_offset(tokens, index)?
          found = {...found, offset: zone + further.seconds}
          index += further.tokens
        } else if next.kind == Word and next.text == "dst" {
          found = {...found, offset: zone + 3600}
          index += 1
        }
      }
    } else if token.kind == Number and token.nanos == null {
      let month = if next.kind == Word { month_number(next.text) } else { null }
      let named = if next.kind == Word { weekday(next.text) } else { null }
      if is_mark(next, ":") and third.kind == Number {
        var second = 0
        var nanosecond = 0
        index += 3
        if is_mark(token_at(tokens, index), ":") and token_at(tokens, index + 1).kind == Number {
          return Err(bad) when third.nanos != null
          second = token_at(tokens, index + 1).value
          nanosecond = token_at(tokens, index + 1).nanos ?? 0
          index += 2
        } else { return Err(bad) when third.nanos != null }
        let half = token_at(tokens, index)
        if is_half(half) { index += 1 }
        found = with_clock(found, token.value, third.value, second, nanosecond, if is_half(half) { half.text } else { "" })?
        after_clock = true
      } else if is_mark(next, "/") and third.kind == Number {
        return Err(bad) when third.nanos != null
        index += 3
        if is_mark(token_at(tokens, index), "/") and token_at(tokens, index + 1).kind == Number {
          let last = token_at(tokens, index + 1)
          return Err(bad) when last.nanos != null
          index += 2
          found = if token.digits >= 4 { with_date(found, full_year(token), third.value, last.value) } else { with_date(found, full_year(last), token.value, third.value) }
        } else { found = with_date(found, null, token.value, third.value) }
        after_date = true
      } else if next.kind == Signed and third.kind == Signed and next.value <= 0 and third.value <= 0 and next.glued and third.glued and next.nanos == null and third.nanos == null {
        found = with_date(found, full_year(token), -next.value, -third.value)
        index += 3
        after_date = true
      } else if month != null {
        index += 2
        let year = third
        let behind = token_at(tokens, index + 1)
        let is_glued_year = year.kind == Signed and year.value < 0 and year.glued
        let is_year = (is_glued_year or (year.kind == Number and ! is_mark(behind, ":") and ! is_half(behind))) and ! is_unit(behind)
        found = with_date(found, if is_year { full_year(year) } else { null }, month, token.value)
        if is_year { return Err(bad) when year.nanos != null; index += 1 }
      } else if is_half(next) {
        found = with_clock(found, token.value, 0, 0, 0, next.text)?
        index += 2
      } else if found.dates > 0 and ! found.year_given and found.relatives == 0 and (found.times > 0 or token.digits > 2) {
        found = {...found, year: full_year(token), year_given: true}
        index += 1
      } else if named != null {
        found = {...found, weekday: named, week: token.value, weekdays: found.weekdays + 1}
        index += 2
      } else if token.digits > 4 {
        found = with_date(found, full_year({...token, value: token.value / 10000, digits: token.digits - 4}), token.value / 100 % 100, token.value % 100)
        index += 1
        after_date = true
      } else {
        let short = token.digits <= 2
        found = with_clock(found, if short { token.value } else { token.value / 100 }, if short { 0 } else { token.value % 100 }, 0, 0, "")?
        index += 1
      }
    } else if token.kind == Signed and follows_clock {
      let zone = zone_offset(tokens, index)?
      found = {...found, offset: zone.seconds, zones: found.zones + 1}
      index += zone.tokens
    } else { return Err(bad) }
  }
  return Err(bad) when found.dates > 1 or found.times > 1 or found.zones > 1 or found.weekdays > 1
  Ok(found)
}

proc instant_of(found: Items, base: Instant, now: Calendar, utc: Bool) -> Result[Instant] {
  let keeps_clock = found.relatives > 0 and found.dates == 0 and found.weekdays == 0
  let start = if keeps_clock {
    Clock(hour: now.hour, minute: now.minute, second: now.second, nanosecond: base.nanoseconds)
  } else {
    Clock(hour: 0, minute: 0, second: 0, nanosecond: 0)
  }
  let at = found.clock ?? start
  # Refuses a day that the calendar doesn't have. Below, moving it may pass the end of a month.
  var value = civil_instant(found.year, found.month, found.day, at.hour, at.minute, at.second, utc)?
  var day = found
  if found.dates == 0 {
    if let wanted = found.weekday {
      let ahead = positive_mod(wanted - now.weekday, 7)
      return Err(invalid("relative date out of range")) when found.week < -1000000 or found.week > 1000000
      let weeks = found.week - (if found.week > 0 and ahead != 0 { 1 } else { 0 })
      let moved = civil_from_days(days_from_civil(found.year, found.month, found.day) + ahead + 7 * weeks)
      day = {...found, year: moved.year, month: moved.month, day: moved.day}
    }
  }
  if found.weekdays != 0 or found.days != 0 or found.months != 0 or found.years != 0 {
    let months = day.month - 1 + found.months
    let year = day.year + found.years + floor_div(months, 12)
    let civil = civil_from_days(days_from_civil(year, positive_mod(months, 12) + 1, day.day) + found.days)
    value = civil_instant(civil.year, civil.month, civil.day, at.hour, at.minute, at.second, utc, normalize: true)?
  }
  instant_add(instant_add(value, -(found.offset ?? 0), at.nanosecond)?, found.seconds, found.nanoseconds)
}

## Parse the digits of touch -t: month, day, hour and minute, with the year or its last two digits in front and seconds
## behind a dot. Without a year the current one counts. YEAR_LAST reads the order of date's operand, with the year behind
## the minute.
export proc parse_stamp(text: Str, utc = false, year_last = false) [time, error] -> Result[Instant, Error] {
  let digits = if year_last { rx"^([0-9]{8})([0-9]{2}|[0-9]{4})(\.[0-9]{2})?$".replace(text, with: "$2$1$3") } else { text }
  let fields = rx"^([0-9]{2}|[0-9]{4})?([0-9]{2})([0-9]{2})([0-9]{2})([0-9]{2})(?:\.([0-9]{2}))?$".captures(digits)
  return Err(invalid(text)) when fields.is_empty()
  let year = match fields[1].byte_len() {
    0 => calendar(instant_from_ns(time.now() * 1000000), utc)?.year
    2 => short_year(decimal(fields[1])?)
    else => decimal(fields[1])?
  }
  let hour = decimal(fields[4])?
  let minute = decimal(fields[5])?
  let second = optional_decimal(fields[6])?
  return Err(invalid(text)) when hour > 23 or minute > 59 or second > 59
  civil_instant(year, decimal(fields[2])?, decimal(fields[3])?, hour, minute, second, utc)
}

## Parse date or touch input into an instant, using base as the sole relative baseline
## (the current time when null). Explicit offsets describe the input calendar; utc controls local calendars.
export proc parse_instant(text: Str, utc = false, base: Instant? = null) [time, error] -> Result[Instant, Error] {
  let input = uncomment(text)
  return Err(invalid(input)) when input.find("\0") != null
  return epoch(input.byte_slice(1)) when input.starts_with("@")
  return parse_stamp(input, utc:) when rx"^([0-9]{10}|[0-9]{12})(\.[0-9]{2})?$".matches(input)
  let origin = base ?? instant_from_ns(time.now() * 1000000)
  let local = calendar(origin, utc)?
  let found = items_of(input, local)?
  return instant_of(found, origin, local, utc) when found.offset == null
  let now = calendar(origin, true)?
  instant_of(items_of(input, now)?, origin, now, true)
}

## Parse date or touch input into nanoseconds since the Unix epoch, using base_ns as the
## sole relative baseline. Fails when the result does not fit the signed 64-bit nanosecond range.
export proc parse(text: Str, utc = false, base_ns: Int? = null) [time, error] -> Result[Int, Error] {
  if let ns = base_ns { return instant_ns(parse_instant(text, utc:, base: instant_from_ns(ns))?) }
  instant_ns(parse_instant(text, utc:)?)
}
