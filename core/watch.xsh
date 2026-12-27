#!/bin/xsh
use lib.gnu

const USAGE = """Usage: watch [OPTION]... COMMAND [ARG]...
Run COMMAND again and again and show what it prints, one screen of it.

  -n, --interval SECONDS       wait this long between two runs (default 2)
  -d, --differences[=permanent]
                               show what changed since the last run, or since the first
  -g, --chgexit                stop when the output changes
  -q, --equexit CYCLES         stop when the output stays the same that often
  -e, --errexit                stop when COMMAND fails
  -b, --beep                   beep when COMMAND fails
  -c, --color                  let the colors of COMMAND through
  -t, --no-title               no line with the command and the time
  -w, --no-wrap                cut long lines
  -p, --precise                count the time that COMMAND takes as waiting
  -x, --exec                   run COMMAND itself, not through `sh -c`
      --help                   display this help
"""

type WatchOptions = {
  interval: Str, differences: Str?, exit_change: Bool, exit_equal: Int, exit_error: Bool, beep: Bool, color: Bool, no_title: Bool, no_wrap: Bool, precise: Bool,
  exec: Bool, help: Bool, operands: List[Str],
}

const HOME = "\x1b[H"
const CLEAR = "\x1b[H\x1b[2J"

pure uncolored(text: Str) -> Str { rx"\x1b\[[0-9;?]*[ -/]*[@-~]".replace(text, with: "") }

# What clears the rest of the line after ROW. When ROW fills the line, the cursor still stands on its last letter, which would go too.
pure rest_cleared(row: Str, columns: Int) -> Str {
  let width = uncolored(row).count_chars()
  if width > 0 and width % columns == 0 { "" } else { "\x1b[K" }
}

# As much of TEXT as a screen of ROWS and COLUMNS has room for, line by line.
pure screenful(text: Str, rows: Int, columns: Int, wrap: Bool) -> List[Str] {
  var left = rows
  collect {
    for line in text.lines() {
      break when left <= 0
      let plain = uncolored(line)
      let width = plain.count_chars()
      if width <= columns { left -= 1; yield line; continue }
      # Only a line without colors can be cut anywhere.
      if ! wrap or width > columns * left {
        let room = if wrap { columns * left } else { columns }
        yield plain.split("")[..room].join("")
        left -= if wrap { left } else { 1 }
        continue
      }
      left -= (width + columns - 1) / columns
      yield line
    }
  }
}

# LINE with every character reversed that isn't the same in FORMER.
pure compared(line: Str, former: Str) -> Str {
  return line when line == former
  let before = former.split("")
  let pieces = collect {
    for index, letter in line.split("") {
      yield if index < before.len() and before[index] == letter { letter } else { f"\x1b[7m{letter}\x1b[27m" }
    }
  }
  pieces.join("").replace("\x1b[27m\x1b[7m", with: "")
}

type ScreenSize = {rows: Int, cols: Int}

# The size of the screen. A serial line and some pseudo-terminals say 0 by 0,
# and then LINES and COLUMNS or the usual size stand in.
proc screen_size() [process, env] -> ScreenSize {
  let told = unix.window_size(1) ?? {rows: 0, cols: 0, xpixel: 0, ypixel: 0}
  {rows: dimension(told.rows, "LINES", 24), cols: dimension(told.cols, "COLUMNS", 80)}
}

proc dimension(told: Int, name: Str, usual: Int) [env] -> Int {
  return told when told > 0
  let set = (env.get_or(name, "") ?? "").parse_int() ?? 0
  if set > 0 { set } else { usual }
}

proc title(heading: Str, columns: Int) [env, time, error] -> Str {
  let right = f"{system.hostname() ?? ""}: {time.format(time.now() * 1000000, "%a %b %e %H:%M:%S %Y")?}"
  let room = columns - right.count_chars() - 1
  return "" when room < -1
  # With no room for a part of the command, the host and the time stand alone.
  let letters = heading.split("")
  let left = if letters.len() <= room { heading } else if room > 3 { f"{letters[..room - 3].join("")}..." } else { "" }
  tui.right_pad(left, columns - right.count_chars()) + right
}

proc main(...argv: List[Str]) [process, env, time, error, io] {
  let opts: WatchOptions = cli.applet(argv, {
    gnu: {status: 1, permute: false},
    interval: {form: "-n --interval SECONDS", default: "2"},
    differences: {form: "-d --differences[=permanent]", optional_default: ""},
    exit_change: {form: "-g --chgexit", default: false},
    exit_equal: {form: "-q --equexit CYCLES", kind: "Int", default: 0},
    exit_error: {form: "-e --errexit", default: false},
    beep: {form: "-b --beep", default: false},
    color: {form: "-c --color", default: false},
    no_title: {form: "-t --no-title", default: false},
    no_wrap: {form: "-w --no-wrap", default: false},
    precise: {form: "-p --precise", default: false},
    exec: {form: "-x --exec", default: false},
    help: {form: "--help", default: false, stop: true},
    operands: {form: "...COMMAND"},
  })?
  if opts.help { io.write_stdout(USAGE); return }
  if opts.operands.is_empty() { eprint "watch: command required"; exit 1 }
  let parsed = opts.interval.replace(",", with: ".").parse_float()
  if let Err(_) = parsed { eprint f"watch: failed to parse argument: '{opts.interval}': Invalid argument"; exit 1 }
  # procps clamps a small or negative interval to its 0.1 second floor.
  let interval = if parsed? < 0.1 { 0.1 } else { parsed? }
  let line = opts.operands.join(" ")
  let words = if opts.exec { opts.operands } else { ["sh", "-c", line] }
  let command = words[0]
  let command_args = words[1..]
  let terminal = unix.isatty(1)

  let about = f"Every {interval.format(1)}s: {line}"

  var previous = null
  var base = []
  var same = 0
  loop {
    let began = time.monotonic()?
    let captured = run.capture --text $command @command_args
    let raw = captured.stdout + captured.stderr
    let text = if opts.color or ! terminal { raw } else { uncolored(raw) }
    let size = if terminal { screen_size() } else { null }
    let columns = if let known = size { known.cols } else { 80 }
    let heading = if opts.no_title { [] } else { [if terminal { title(about, columns) } else { about }, ""] }
    let shown = if let known = size { screenful(text, known.rows - heading.len(), columns, ! opts.no_wrap) } else { text.lines() }
    let marked = if opts.differences == null or previous == null { shown } else { [compared(row, base.get(index) ?? "") for {index, value: row} in shown |> enumerate()] }
    let rows = heading + marked
    # On a terminal each line replaces the one before it, so that nothing flickers.
    gnu.write_text(if terminal { f"{if previous == null { CLEAR } else { HOME }}{[f"{row}{rest_cleared(row, columns)}" for row in rows].join("\n")}\x1b[J" } else { f"{CLEAR}{[f"{row}\n" for row in rows].join("")}" })
    gnu.write_text("\x07") when opts.beep and ! captured.status.ok
    io.flush_stdout()
    exit 1 when opts.exit_error and ! captured.status.exited_with(0)

    # The first run only sets what the others are compared with.
    let changed = previous != null and previous != raw
    return when opts.exit_change and changed
    same = if previous == raw { same + 1 } else { 0 }
    return when opts.exit_equal > 0 and same >= opts.exit_equal
    if previous == null or opts.differences != "permanent" { base = shown }
    previous = raw
    let took = if opts.precise { (time.monotonic()? - began) / 1000000 } else { 0 }
    let pause = (interval * 1000.0).ceil()? - took
    time.sleep(time.millis(pause)) when pause > 0
  }
}
