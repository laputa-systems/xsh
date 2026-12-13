const cli_pattern = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2})$"
const z_pattern = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})Z (.+)$"
const offset_pattern = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})([+-])([0-9]{2}):([0-9]{2}) (.+)$"

proc utc_minute(year: Str, month: Str, day: Str, hour: Str, minute: Str, second: Str, offset: Int) -> Str {
  let epoch = time.from_calendar(
    year: year as Int,
    month: month as Int,
    day: day as Int,
    hour: hour as Int,
    minute: minute as Int,
    second: second as Int,
    utc: true
  )?
  time.format(epoch - offset * 60000000000, "%Y-%m-%dT%H:%M", utc: true)?
}

if args.len() != 2 {
  eprint "usage: xsh main.xsh -- FROM TO"
  exit 2
}

let from_parts = cli_pattern.captures(args[0])
let to_parts = cli_pattern.captures(args[1])

if from_parts.len() != 6 or to_parts.len() != 6 {
  eprint "usage: xsh main.xsh -- FROM TO"
  exit 2
}

let from_text = args[0]
let to_text = args[1]
if from_text >= to_text {
  eprint "usage: FROM must be earlier than TO"
  exit 2
}

let log_text = p"/work/requests.log".read_text()?
var counts: Map[Int] = {}
var request_total = 0
var skipped_total = 0

for line in log_text.lines()? {
  if line != "" {
    let z_parts = z_pattern.captures(line)
    if z_parts.len() == 8 {
      let minute_text = utc_minute(
        z_parts[1], z_parts[2], z_parts[3], z_parts[4], z_parts[5], z_parts[6], 0
      ) ?? ""
      if minute_text != "" and minute_text >= from_text and minute_text < to_text {
        request_total += 1
        counts[minute_text] = (counts.get(minute_text) ?? 0) + 1
      }
      if minute_text == "" {
        skipped_total += 1
      }
    } else {
      let offset_parts = offset_pattern.captures(line)
      if offset_parts.len() == 11 {
        let offset_hour = offset_parts[8] as Int
        let offset_minute = offset_parts[9] as Int
        if offset_hour < 14 or (offset_hour == 14 and offset_minute == 0) {
          var offset = offset_hour * 60 + offset_minute
          if offset_parts[7] == "-" {
            offset = 0 - offset
          }
          let minute_text = utc_minute(
            offset_parts[1], offset_parts[2], offset_parts[3],
            offset_parts[4], offset_parts[5], offset_parts[6], offset
          ) ?? ""
          if minute_text != "" and minute_text >= from_text and minute_text < to_text {
            request_total += 1
            counts[minute_text] = (counts.get(minute_text) ?? 0) + 1
          }
          if minute_text == "" {
            skipped_total += 1
          }
        } else {
          skipped_total += 1
        }
      } else {
        skipped_total += 1
      }
    }
  }
}

print f"requests {request_total}"
print f"skipped {skipped_total}"

let minutes = counts.keys()
if minutes.len() == 0 {
  print "busiest none"
} else {
  var largest = 0
  for minute_text in minutes {
    let amount = counts.get(minute_text) ?? 0
    if amount > largest {
      largest = amount
    }
  }

  var busiest: List[Str] = []
  for minute_text in minutes {
    if (counts.get(minute_text) ?? 0) == largest {
      busiest += [minute_text]
    }
  }
  print f"busiest {busiest.join(",")} {largest}"

  for minute_text in minutes {
    let amount = counts.get(minute_text) ?? 0
    var bar = ""
    for i in range(amount) {
      bar += "#"
    }
    print f"{minute_text} {amount} {bar}"
  }
}
