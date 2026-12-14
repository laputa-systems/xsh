const operand_rx = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2})$"
const utc_line_rx = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})Z .+$"
const offset_line_rx = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})([+-])([0-9]{2}):([0-9]{2}) .+$"

type Hit = {minute: Int, label: Str}

pure leap(year: Int) -> Bool {
  year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
}

pure month_days(year: Int, month: Int) -> Int {
  if month == 2 {
    if leap(year) { 29 } else { 28 }
  } else if month == 4 or month == 6 or month == 9 or month == 11 {
    30
  } else {
    31
  }
}

pure valid_date(year: Int, month: Int, day: Int) -> Bool {
  year >= 1 and month >= 1 and month <= 12 and day >= 1 and day <= month_days(year, month)
}

pure day_number(year: Int, month: Int, day: Int) -> Int {
  let prior = year - 1
  var total = prior * 365 + prior / 4 - prior / 100 + prior / 400
  for index in range(month - 1) {
    total += month_days(year, index + 1)
  }
  total + day - 1
}

pure two_digits(value: Int) -> Str {
  if value < 10 { f"0{value}" } else { f"{value}" }
}

pure four_digits(value: Int) -> Str {
  if value < 10 {
    f"000{value}"
  } else if value < 100 {
    f"00{value}"
  } else if value < 1000 {
    f"0{value}"
  } else {
    f"{value}"
  }
}

pure utc_label(year: Int, month: Int, day: Int, hour: Int, minute: Int, offset: Int) -> Str {
  var utc_minute = hour * 60 + minute - offset
  var utc_day = day
  var utc_month = month
  var utc_year = year

  if utc_minute < 0 {
    utc_minute += 1440
    utc_day -= 1
    if utc_day < 1 {
      utc_month -= 1
      if utc_month < 1 {
        utc_month = 12
        utc_year -= 1
      }
      utc_day = month_days(utc_year, utc_month)
    }
  } else if utc_minute >= 1440 {
    utc_minute -= 1440
    utc_day += 1
    if utc_day > month_days(utc_year, utc_month) {
      utc_day = 1
      utc_month += 1
      if utc_month > 12 {
        utc_month = 1
        utc_year += 1
      }
    }
  }

  f"{four_digits(utc_year)}-{two_digits(utc_month)}-{two_digits(utc_day)}T{two_digits(utc_minute / 60)}:{two_digits(utc_minute % 60)}"
}

pure operand_minute(text: Str) -> Int? {
  if !operand_rx.matches(text) {
    null
  } else {
    let fields = operand_rx.captures(text)
    let year = fields[1] as Int
    let month = fields[2] as Int
    let day = fields[3] as Int
    let hour = fields[4] as Int
    let minute = fields[5] as Int
    if valid_date(year, month, day) and hour <= 23 and minute <= 59 {
      day_number(year, month, day) * 1440 + hour * 60 + minute
    } else {
      null
    }
  }
}

pure log_minute(line: Str) -> Hit? {
  if utc_line_rx.matches(line) {
    let fields = utc_line_rx.captures(line)
    let year = fields[1] as Int
    let month = fields[2] as Int
    let day = fields[3] as Int
    let hour = fields[4] as Int
    let minute = fields[5] as Int
    let second = fields[6] as Int
    if valid_date(year, month, day) and hour <= 23 and minute <= 59 and second <= 59 {
      Hit(
        minute: day_number(year, month, day) * 1440 + hour * 60 + minute,
        label: utc_label(year, month, day, hour, minute, 0)
      )
    } else {
      null
    }
  } else if offset_line_rx.matches(line) {
    let fields = offset_line_rx.captures(line)
    let year = fields[1] as Int
    let month = fields[2] as Int
    let day = fields[3] as Int
    let hour = fields[4] as Int
    let minute = fields[5] as Int
    let second = fields[6] as Int
    let sign = fields[7]
    let offset_hour = fields[8] as Int
    let offset_minute = fields[9] as Int
    let offset = offset_hour * 60 + offset_minute
    let offset_valid = offset_hour < 14 and offset_minute <= 59 or (offset_hour == 14 and offset_minute == 0)
    if valid_date(year, month, day) and hour <= 23 and minute <= 59 and second <= 59 and offset_valid {
      let signed_offset = if sign == "+" { offset } else { 0 - offset }
      Hit(
        minute: day_number(year, month, day) * 1440 + hour * 60 + minute - signed_offset,
        label: utc_label(year, month, day, hour, minute, signed_offset)
      )
    } else {
      null
    }
  } else {
    null
  }
}

if args.len() != 2 {
  eprint "usage: main.xsh FROM TO"
  exit 2
}

let from_value = operand_minute(args[0])
let to_value = operand_minute(args[1])

if from_value == null or to_value == null or from_value >= to_value {
  eprint "usage: main.xsh FROM TO"
  exit 2
}

let from_minute = from_value ?? 0
let to_minute = to_value ?? 0

var skipped = 0
var counts: Map[Int] = {}

for line in p"/work/requests.log".lines()? {
  if line != "" {
    let hit = log_minute(line)
    if hit == null {
      skipped += 1
    } else {
      let item = hit ?? Hit(minute: 0, label: "")
      if item.minute >= from_minute and item.minute < to_minute {
        counts[item.label] = (counts.get(item.label) ?? 0) + 1
      }
    }
  }
}

let minutes = counts.keys()
var total = 0
var busiest_count = 0
var busiest_minutes: List[Str] = []

for minute in minutes {
  let count = counts.get(minute) ?? 0
  total += count
  if count > busiest_count {
    busiest_count = count
    busiest_minutes = [minute]
  } else if count == busiest_count {
    busiest_minutes += [minute]
  }
}

print f"requests {total}"
print f"skipped {skipped}"

if minutes.len() == 0 {
  print "busiest none"
} else {
  print f"busiest {busiest_minutes.join(",")} {busiest_count}"
}

for minute in minutes {
  let count = counts.get(minute) ?? 0
  var bar = ""
  for index in range(count) {
    bar += "#"
  }
  print f"{minute} {count} {bar}"
}
