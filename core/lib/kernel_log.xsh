##! Kernel log records, as /dev/kmsg hands them out, and how `dmesg` prints them.
use lib.syslog_kmsg as kmsg

## One message. A null level or facility was not told, and `at` is its time since boot in microseconds.
export type Entry = {level: Int?, facility: Int?, at: Int?, text: Str}

## The names of the levels, the most urgent first.
export const LEVELS = ["emerg", "alert", "crit", "err", "warn", "notice", "info", "debug"]

## The names of the facilities, by number.
export const FACILITIES = ["kern", "user", "mail", "daemon", "auth", "syslog", "lpr", "news", "uucp", "cron", "authpriv", "ftp"]

## How the time of a message is shown.
export enum Clock {
  Uptime,
  UptimeAndDelta,
  Delta,
  Relative,
  Calendar,
  Iso,
  Hidden,
}

## What stands before a message, and whether in color.
export type Look = {clock: Clock, decode: Bool, raw: Bool, color: Bool}

# TEXT with the bytes that the kernel wrote as `\xNN`, except for control characters, which stay so.
pure unescaped(text: Str) -> Str {
  return text unless "\\x" in text
  var from = 0
  let pieces = collect {
    for found in rx"\\x[0-9a-f]{2}".find(text) {
      let value = f"0{found.text.byte_slice(1)}".parse_int() ?? 0
      continue unless value >= 128 or value in [9, 10, 92]
      yield @[bytes.from_text(text.byte_slice(from, length: found.start - from)), bytes.from_ints([value]) ?? b""]
      from = found.end
    }
    yield bytes.from_text(text.byte_slice(from))
  }
  # What the bytes spell can be a control character as well: U+009B starts a sequence as ESC [ does.
  let spelled = bytes.concat(pieces).decode_lossy()
  return spelled unless rx"[\u{80}-\u{9f}]".matches(spelled)
  [if letter >= "\u{80}" and letter <= "\u{9f}" { f"\\xc2\\x{bytes.from_text(letter).slice(1).hex()}" } else { letter } for letter in spelled].join("")
}

## The message of one /dev/kmsg record.
export pure entry_of(record: kmsg.KernelRecord) -> Entry {
  Entry(level: record.severity, facility: record.facility, at: record.microseconds, text: unescaped(record.message.decode_lossy()))
}

## The message of one line that already has its time in front.
export pure entry_of_line(line: Str) -> Entry {
  let parts = rx"^\[\s*([0-9]+)\.([0-9]{6})\] ?(.*)$".captures(line)
  return Entry(level: null, facility: null, at: null, text: unescaped(line)) when parts.is_empty()
  Entry(level: null, facility: null, at: (parts[1].parse_uint() ?? 0) * 1000000 + (parts[2].parse_uint() ?? 0), text: unescaped(parts[3]))
}

## The numbers that a list such as `err,warn` or `warn+` names, where `+` stands for all that is more urgent, or less when it comes first.
export pure numbers_of(list: Str, names: List[Str], what: Str) -> Result[List[Int], Error] {
  var numbers = []
  for word in list.split(",") {
    let bare = word.replace("+", with: "")
    let known = [index for index in range(names.len()) if names[index] == bare or f"{index}" == bare]
    fail f"unknown {what} '{word}'" when known.is_empty()
    let first = if word.ends_with("+") { 0 } else { known[0] }
    let last = if word.starts_with("+") { names.len() - 1 } else { known[0] }
    numbers += collect { for number in range(first, last + 1) { yield number } }
  }
  Ok(numbers)
}

pure seconds_text(at: Int, width: Int, sign: Str) -> Str {
  let text = f"{sign}{at / 1000000}.{at % 1000000:06}"
  let missing = width - text.byte_len()
  if missing > 0 { f"{" ".repeat(missing) ?? ""}{text}" } else { text }
}

pure painted(text: Str, code: Str, look: Look) -> Str {
  if look.color and text != "" { f"\x1b[{code}m{text}\x1b[0m" } else { text }
}

## The time of ENTRY in brackets. BOOT is the time of the boot in nanoseconds,
## and BEFORE the time of the message that was printed last.
export proc time_text(entry: Entry, look: Look, boot: Int, before: Int?) [env, error, time] -> Result[Str, Error] {
  guard let at = entry.at else { return Ok("") }
  let since = if let earlier = before { if earlier > 0 and at > earlier { at - earlier } else { 0 } } else { 0 }
  let moment = boot + at * 1000
  Ok(match look.clock {
    Hidden => ""
    Uptime => f"[{seconds_text(at, 12, "")}] "
    UptimeAndDelta => f"[{seconds_text(at, 12, "")} <{seconds_text(since, 12, "")}>] "
    Delta => f"[<{seconds_text(since, 12, "")}>] "
    Calendar => f"[{time.format(moment, "%a %b %e %H:%M:%S %Y")?}] "
    Iso => f"{time.format(moment, "%Y-%m-%dT%H:%M:%S,%6N%:z")?} "
    Relative => {
      let minute = time.format(moment, "%b%e %H:%M")?
      if before != null and time.format(boot + before * 1000, "%b%e %H:%M")? == minute { f"[{seconds_text(since, 11, "+")}] " } else { f"[{minute}] " }
    }
  })
}

## The line of ENTRY, without a newline.
export proc line_of(entry: Entry, look: Look, boot: Int, before: Int?) [env, error, time] -> Result[Str, Error] {
  let level = entry.level ?? 6
  let facility = entry.facility ?? 0
  return Ok(f"<{facility * 8 + level}>[{seconds_text(entry.at ?? 0, 12, "")}] {entry.text}") when look.raw
  let named = if look.decode { f"{FACILITIES.get(facility) ?? f"{facility}":<6}:{LEVELS[level]:<6}: " } else { "" }
  let stamp = time_text(entry, look, boot, before)? |> painted(_, "32", look)
  let subsystem = if look.color { rx"^.*?: ".find(entry.text) } else { [] }
  let front = if subsystem.is_empty() { "" } else { subsystem[0].text }
  let rest = entry.text.byte_slice(front.byte_len())
  let body = match level {
    0 | 1 => painted(rest, "7;31", look)
    2 => painted(rest, "1;31", look)
    3 => painted(rest, "31", look)
    4 => painted(rest, "1", look)
    else => if "segfault" in rest { painted(rest, "2m\x1b[31", look) } else { rest }
  }
  Ok(f"{named}{stamp}{painted(front, "33", look)}{body}")
}
