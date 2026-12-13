const stamp = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):[0-9]{2}(Z|[+-][0-9]{2}:[0-9]{2}) .+$"
const window = rx"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]$"

## The UTC minute, as YYYY-MM-DDTHH:MM, of a request line that matches the timestamp form.
proc minute_of(parts: List[Str]) -> Result[Str] {
  let moment = time.from_calendar(
    parts[1] as Int,
    parts[2] as Int,
    parts[3] as Int,
    parts[4] as Int,
    parts[5] as Int,
    utc: true,
  )?
  var shift = 0
  if parts[6] != "Z" {
    let zone = parts[6]
    let seconds = (zone.byte_slice(1, 2) as Int * 60 + zone.byte_slice(4, 2) as Int) * 60
    shift = if zone.starts_with("+") { seconds } else { 0 - seconds }
  }

  time.format(moment - shift * 1000000000, "%Y-%m-%dT%H:%M", utc: true)
}

cli main(window_start: Str, window_end: Str) {
  if ! window.matches(window_start) or ! window.matches(window_end) or window_start >= window_end {
    eprint "usage: FROM TO, both written YYYY-MM-DDTHH:MM, with FROM before TO"
    exit 2
  }

  var lines = p"/work/requests.log".read_text()?.split("\n")
  if lines[lines.len() - 1] == "" {
    lines = lines[0..lines.len() - 1]
  }

  var counts: Map[Int] = {}
  var skipped = 0
  for line in lines {
    if line == "" {
      continue
    }

    let parts = stamp.captures(line)
    if parts.is_empty() {
      skipped += 1
      continue
    }

    let key = minute_of(parts)?
    if key >= window_start and key < window_end {
      counts = counts.set(key, (counts.get(key) ?? 0) + 1)
    }
  }

  let minutes = counts.keys()
  var total = 0
  var best = 0
  for minute in minutes {
    let count = counts.get(minute) ?? 0
    total += count
    if count > best {
      best = count
    }
  }

  print f"requests {total}"
  print f"skipped {skipped}"
  if minutes.is_empty() {
    print "busiest none"
  } else {
    let leaders = [m for m in minutes if (counts.get(m) ?? 0) == best] |> take(1) |> collect()
    print f"busiest {leaders.join(",")} {best}"
    for minute in minutes {
      let count = counts.get(minute) ?? 0
      print f"{minute} {count} {["#" for _ in range(count)].join()}"
    }
  }
}
