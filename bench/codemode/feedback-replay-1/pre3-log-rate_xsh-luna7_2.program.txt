const operand_re = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2})$"
const request_re = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(Z|([+-])([0-9]{2}):([0-9]{2})) .+$"

pure leap(year: Int) -> Bool {
  year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
}

pure days_before_year(year: Int) -> Int {
  let previous = year - 1
  previous * 365 + previous / 4 - previous / 100 + previous / 400
}

pure day_number(year: Int, month: Int, day: Int) -> Int {
  let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
  var result = days_before_year(year)
  for index in range(month - 1) {
    result += month_days[index]
  }
  if month > 2 and leap(year) {
    result += 1
  }
  result + day - 1
}

pure parse_bound(text: Str) -> Int? {
  if !operand_re.matches(text) {
    null
  } else {
    let parts = operand_re.captures(text)
    let year = parts[1] as Int
    let month = parts[2] as Int
    let day = parts[3] as Int
    let hour = parts[4] as Int
    let minute = parts[5] as Int
    let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    if month < 1 or month > 12 or hour > 23 or minute > 59 {
      null
    } else {
      var max_day = month_days[month - 1]
      if month == 2 and leap(year) {
        max_day += 1
      }
      if day < 1 or day > max_day {
        null
      } else {
        day_number(year, month, day) * 1440 + hour * 60 + minute
      }
    }
  }
}

pure pad2(value: Int) -> Str {
  if value < 10 {
    f"0{value}"
  } else {
    f"{value}"
  }
}

pure minute_text(number: Int) -> Str {
  let day_number_value = number / 1440
  let minute_of_day = number - day_number_value * 1440

  var low = 1
  var high = 10000
  while low + 1 < high {
    let middle = (low + high) / 2
    if days_before_year(middle) <= day_number_value {
      low = middle
    } else {
      high = middle
    }
  }

  let year = low
  var day_of_year = day_number_value - days_before_year(year)
  let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
  var month = 1
  while month <= 12 {
    var days_in_month = month_days[month - 1]
    if month == 2 and leap(year) {
      days_in_month += 1
    }
    if day_of_year < days_in_month {
      break
    }
    day_of_year -= days_in_month
    month += 1
  }

  let day = day_of_year + 1
  let hour = minute_of_day / 60
  let minute = minute_of_day - hour * 60
  let year_text = f"{year}"
  let padded_year = if year < 10 {
    f"000{year}"
  } else if year < 100 {
    f"00{year}"
  } else if year < 1000 {
    f"0{year}"
  } else {
    year_text
  }
  f"{padded_year}-{pad2(month)}-{pad2(day)}T{pad2(hour)}:{pad2(minute)}"
}

if args.len() != 2 {
  eprint "usage: main.xsh FROM TO"
  exit 2
}

let parsed_start = parse_bound(args[0])
let parsed_end = parse_bound(args[1])
if parsed_start == null or parsed_end == null {
  eprint "usage: main.xsh FROM TO"
  exit 2
}
let start = parsed_start ?? -1
let end = parsed_end ?? -1
if start >= end {
  eprint "usage: main.xsh FROM TO"
  exit 2
}

let text = p"/work/requests.log".read_text()?
var counts: Map[Int] = {}
var skipped = 0
var requests = 0

for line in p"/work/requests.log".lines()? {
  if line != "" {
    if request_re.matches(line) {
      let parts = request_re.captures(line)
      let year = parts[1] as Int
      let month = parts[2] as Int
      let day = parts[3] as Int
      let hour = parts[4] as Int
      let minute = parts[5] as Int
      let second = parts[6] as Int
      var offset = 0
      if parts[7] != "Z" {
        offset = (parts[9] as Int) * 60 + (parts[10] as Int)
        if parts[8] == "-" {
          offset = 0 - offset
        }
      }
      let instant = day_number(year, month, day) * 1440 + hour * 60 + minute - offset
      if instant >= start and instant < end {
        let key = minute_text(instant)
        let count = (counts.get(key) ?? 0) + 1
        counts[key] = count
        requests += 1
      }
    } else {
      skipped += 1
    }
  }
}

print f"requests {requests}"
print f"skipped {skipped}"

if requests == 0 {
  print "busiest none"
} else {
  var maximum = 0
  var busiest: List[Str] = []
  for {key, value} in counts {
    if value > maximum {
      maximum = value
      busiest = [key]
    } else if value == maximum {
      busiest += [key]
    }
  }
  print f"busiest {busiest.join(",")} {maximum}"
}

for {key, value} in counts {
  var bar = ""
  for index in range(value) {
    bar += "#"
  }
  print f"{key} {value} {bar}"
}
