#!/bin/xsh
use lib.gnu
use lib.monotonic
use lib.procps
use lib.tui_input as input
use lib.tui_surface
use lib.tui_terminal

const USAGE = """Usage: top [-b] [-c] [-i] [-d SECONDS] [-n COUNT] [-o FIELD] [-p PID,...] [-u USER]
Show the processes that use the most of the processor, again and again.
  -b            write to standard output, for a file or another program
  -c            whole command lines in place of names
  -d SECONDS    time between two looks, 3 seconds as a rule
  -i            leave out processes that did nothing since the last look
  -n COUNT      end after COUNT looks
  -o FIELD      sort by %CPU, %MEM, TIME+, PID, USER, RES, VIRT or COMMAND
  -p PID,...    only these processes
  -u USER       only the processes of USER
"""

const KEYS = [
  "q        leave", "Space    look again now", "P M T N  sort by processor, memory, time or process number", "R        turn the order around",
  "c        whole command lines or names", "i        with or without idle processes", "u        only one user's processes",
  "k        end a process", "d        time between two looks", "arrows   move through the list", "", "Any key goes back.",
]

const HEADING = "    PID USER      PR  NI    VIRT    RES    SHR S  %CPU  %MEM     TIME+ COMMAND"

# The time in which the first shares of the processor are measured.
const FIRST_LOOK_MS = 200

type Options = {batch: Bool, delay: Str, count: Str, pids: Str?, user: Str?, order: Str, full: Bool, busy: Bool, help: Bool, operands: List[Str]}

type Row = {sample: LinuxProcessSample, percent: Float, memory: Float}

type View = {order: Str, turned: Bool, full: Bool, busy: Bool, user: Str?, pids: List[Int], offset: Int}

# A question in the line above the list, and what was typed so far.
type Prompt = {kind: Str, text: Str}

const FIELDS: Map[Str] = {
  "%CPU": "P", CPU: "P", "%MEM": "M", MEM: "M", "TIME+": "T", TIME: "T", PID: "N", USER: "U", RES: "S", VIRT: "V", COMMAND: "C",
}

pure clock_time(seconds: Int) -> Str {
  let hours = seconds / 3600 % 24
  let minutes = seconds / 60 % 60
  let days = seconds / 86400
  let rest = if hours > 0 { f"{hours:>2}:{minutes:02}" } else { f"{minutes} min" }
  if days > 0 { f"{days} day{if days == 1 { "" } else { "s" }}, {rest}" } else { rest }
}

# KIBIBYTES in WIDTH letters: as they are, or in the next larger unit that fits.
pure scaled(kibibytes: Int, width: Int) -> Str {
  let plain = f"{kibibytes}"
  return plain when plain.byte_len() <= width
  var size = kibibytes.float()
  for unit in ["m", "g", "t", "p"] {
    size /= 1024.0
    let text = size.format(1) + unit
    return text when text.byte_len() <= width
  }
  "?"
}

# Minutes, seconds and hundredths.
pure used_time(row: LinuxProcessSample) -> Str {
  let hundredths = row.cpu_ticks * 100 / row.ticks_per_second
  let minutes = hundredths / 6000
  let text = f"{minutes}:{hundredths / 100 % 60:02}.{hundredths % 100:02}"
  if text.byte_len() <= 9 { text } else { f"{minutes}:{hundredths / 100 % 60:02}" }
}

# NAME in eight letters, with a + where it goes on.
pure short_name(name: Str) -> Str {
  if name.count_chars() > 8 { name.split("")[..7].join("") + "+" } else { tui.right_pad(name, 8) }
}

proc shared_kibibytes(pid: Int, page_size: Int) [fs, error] -> Int {
  let words = (fp"/proc/{pid}/statm".read_text() ?? "").words().collect()
  if words.len() > 2 { (words[2].parse_int() ?? 0) * page_size / 1024 } else { 0 }
}

# What each process used between two looks.
proc measured(before: LinuxSample, now: LinuxSample) -> List[Row] {
  let between = now.sampled_at_ms - before.sampled_at_ms
  let passed = if between > 0 { between } else { 1 }
  var older: Map[Int, LinuxProcessSample] = {}
  for row in before.processes { older = older.set(row.pid, row) }
  collect {
    for row in now.processes {
      let last = older.get(row.pid) ?? null
      let ticks = if last != null and last.start_ticks == row.start_ticks and last.cpu_ticks <= row.cpu_ticks { row.cpu_ticks - last.cpu_ticks } else if last == null { row.cpu_ticks } else { 0 }
      yield {
        sample: row,
        percent: ticks.float() * 100000.0 / passed.float() / now.ticks_per_second.float(),
        memory: 100.0 * row.rss_bytes.float() / now.memory.total.float(),
      }
    }
  }
}

pure shown(rows: List[Row], view: View) -> List[Row] {
  let wanted = [
    row for row in rows
    if (view.pids.is_empty() or row.sample.pid in view.pids) and (view.user == null or row.sample.user == view.user or f"{row.sample.uid}" == view.user) and (! view.busy or row.percent > 0.0)
  ]
  # Equal rows stand in the order of their numbers.
  let numbered = wanted |> sort-by .sample.pid |> collect
  let ordered = match view.order {
    "P" => numbered |> sort-by(desc: ! view.turned) .percent |> collect
    "M" | "S" => numbered |> sort-by(desc: ! view.turned) .sample.rss_bytes |> collect
    "T" => numbered |> sort-by(desc: ! view.turned) .sample.cpu_ticks |> collect
    "V" => numbered |> sort-by(desc: ! view.turned) .sample.vsize_bytes |> collect
    "U" => numbered |> sort-by(desc: view.turned) .sample.user |> collect
    "C" => numbered |> sort-by(desc: view.turned) .sample.command |> collect
    else => numbered |> sort-by(desc: ! view.turned) .sample.pid |> collect
  }
  ordered
}

proc summary(before: LinuxSample, now: LinuxSample) [fs, time, error] -> List[Str] {
  let cpu = procps.cpu_percent(now.cpu, before.cpu)?
  let parts = [f"{value.format(1):>4}" for value in [cpu.user, cpu.system, cpu.nice, cpu.idle, cpu.wait, cpu.irq, cpu.softirq, cpu.steal]]
  let names = ["us", "sy", "ni", "id", "wa", "hi", "si", "st"]
  let load = (p"/proc/loadavg".read_text() ?? "").words().collect()
  let memory = now.memory
  let caches = memory.buffers + memory.cached + memory.sreclaimable
  [
    f"top - {time.format(time.now() * 1000000, "%H:%M:%S")?} up {clock_time(now.uptime_ms / 1000)},  load average: {load[..3].join(", ")}",
    f"Tasks: {now.processes.len():>3} total, {in_state(now, "R"):>3} running, {in_state(now, "SDI"):>3} sleeping, {in_state(now, "Tt"):>3} stopped, {in_state(now, "Z"):>3} zombie",
    f"%Cpu(s): {[f"{parts[at]} {names[at]}" for at in range(8)].join(", ")}",
    f"MiB Mem : {mebibytes(memory.total)} total, {mebibytes(memory.free)} free, {mebibytes(memory.total - memory.available)} used, {mebibytes(caches)} buff/cache",
    f"MiB Swap: {mebibytes(memory.swap_total)} total, {mebibytes(memory.swap_free)} free, {mebibytes(memory.swap_total - memory.swap_free)} used. {mebibytes(memory.available)} avail Mem",
  ]
}

pure in_state(now: LinuxSample, letters: Str) -> Int {
  [row for row in now.processes if row.status.byte_slice(0, length: 1) in letters].len()
}

pure mebibytes(size: Int) -> Str { tui.left_pad((size.float() / 1048576.0).format(1), 8) }

proc line_of(row: Row, full: Bool, page_size: Int) [fs, error] -> Str {
  let {sample, percent, memory} = row
  let priority = if sample.priority < -99 { "rt" } else { f"{sample.priority}" }
  let command = if full and sample.argv != "" { sample.argv } else { sample.command }
  let sizes = f"{scaled(sample.vsize_bytes / 1024, 7):>7} {scaled(sample.rss_bytes / 1024, 6):>6} {scaled(shared_kibibytes(sample.pid, page_size), 6):>6}"
  let shares = f"{percent.format(1):>5} {memory.format(1):>5}"
  f"{sample.pid:>7} {short_name(sample.user)} {priority:>3} {sample.nice:>3} {sizes} {sample.status.byte_slice(0, length: 1)} {shares} {used_time(sample):>9} {tui_surface.escape_name(bytes.from_text(command))}"
}

type Look = {before: LinuxSample, now: LinuxSample}

# A look and what was worked out from it.
type Taken = {look: Look, rows: List[Row], head: List[Str]}

proc worked_out(look: Look) [fs, time, error] -> Taken {
  {look, rows: measured(look.before, look.now), head: summary(look.before, look.now)}
}

proc first_look() [fs, time, error] -> Look {
  let before = linux.sample()?
  time.sleep(time.millis(FIRST_LOOK_MS))
  {before, now: linux.sample()?}
}

proc batch(view: View, delay_ms: Int, count: Int) [fs, io, time, error] {
  var look = first_look()
  var done = 0
  loop {
    let rows = shown(measured(look.before, look.now), view)
    let lines = [@summary(look.before, look.now), "", HEADING, @[line_of(row, view.full, look.now.page_size) for row in rows]]
    print (lines.join("\n") + "\n")
    done += 1
    break when done >= count
    time.sleep(time.millis(delay_ms))
    look = {before: look.now, now: linux.sample()?}
  }
}

# The text of a screen, each line as wide as the terminal at most.
# The line with the number REVERSED is the heading of the list.
pure frame(lines: List[Str], reversed: Int, size: tui_terminal.Size) -> Str {
  let kept = lines[..if lines.len() < size.rows { lines.len() } else { size.rows }]
  let drawn = collect {
    for at in range(kept.len()) {
      let text = tui_surface.clip_end(kept[at], size.cols)
      yield if at == reversed { f"\x1b[7m{tui.cell_right_pad(text, size.cols)}\x1b[0m" } else { f"{text}\x1b[K" }
    }
  }
  "\x1b[H" + drawn.join("\r\n") + "\x1b[J"
}

proc draw(taken: Taken, view: View, prompt: Prompt?, said: Str, size: tui_terminal.Size) [fs, io, error] -> Int {
  let {look, rows: all, head} = taken
  let rows = shown(all, view)
  let room = size.rows - head.len() - 2
  let most = if rows.len() > room { rows.len() - room } else { 0 }
  let offset = if view.offset > most { most } else { view.offset }
  let end = if offset + room < rows.len() { offset + room } else { rows.len() }
  let line = if let question = prompt { asked(question.kind) + question.text } else { said }
  let list = if room > 0 { [line_of(row, view.full, look.now.page_size) for row in rows[offset..end]] } else { [] }
  tui_terminal.present(frame([@head, line, HEADING, @list], head.len() + 1, size))
  offset
}

pure asked(kind: Str) -> Str {
  match kind {
    "k" => "End which process? PID: "
    "u" => "Which user (none for all)? "
    else => "Seconds between two looks: "
  }
}

# What a finished question changes, or what is wrong with it.
type Answer = {view: View, delay_ms: Int, said: Str}

proc answered(prompt: Prompt, view: View, delay_ms: Int) [env, process, error] -> Answer {
  let text = prompt.text.trim()
  match prompt.kind {
    "u" => { {view: {...view, user: if text == "" { null } else { text }, offset: 0}, delay_ms, said: ""} }
    "d" => {
      if let Ok(seconds) = text.parse_float() {
        return {view, delay_ms: (seconds * 1000.0).ceil()?, said: ""} when seconds >= 0.1
      }
      {view, delay_ms, said: f"{gnu.quote(text)} is no number of seconds"}
    }
    else => {
      return {view, delay_ms, said: ""} when text == ""
      let pid = text.parse_int() ?? 0
      return {view, delay_ms, said: f"{gnu.quote(text)} is no process number"} when pid <= 0
      if let Err(failure) = process.kill(pid, "TERM") { return {view, delay_ms, said: f"{pid}: {gnu.strerror(failure)}"} }
      {view, delay_ms, said: f"Asked process {pid} to end"}
    }
  }
}

# A terminal that tells no size is taken for a usual one.
proc screen_size() [process, error] -> tui_terminal.Size {
  let size = tui_terminal.size()?
  {rows: if size.rows > 0 { size.rows } else { 24 }, cols: if size.cols > 0 { size.cols } else { 80 }}
}

proc interactive(start: View, start_delay_ms: Int, count: Int) [env, fs, process, io, time, error] {
  let session = tui_terminal.enter()?
  defer tui_terminal.leave(session)
  var view = start
  var delay_ms = start_delay_ms
  var taken = worked_out(first_look())
  var decoder = input.initial()
  var prompt: Prompt? = null
  var help = false
  var said = ""
  var done = 0
  var size = screen_size()
  var next_ms = monotonic.now()?.ms + delay_ms
  var dirty = true
  var quit = false
  while ! quit {
    let now_ms = monotonic.now()?.ms
    if now_ms >= next_ms {
      taken = worked_out({before: taken.look.now, now: linux.sample()?})
      next_ms = now_ms + delay_ms
      done += 1
      break when done >= count
      dirty = true
    }
    let measured_size = screen_size()
    if measured_size != size { size = measured_size; dirty = true }
    if dirty {
      if help { tui_terminal.present(frame(KEYS, -1, size)) } else { view = {...view, offset: draw(taken, view, prompt, said, size)} }
      dirty = false
    }
    let left = next_ms - monotonic.now()?.ms
    let wait_ms = input.wait_ms(decoder, monotonic.now()?.ms, if left < 0 { 0 } else if left > 250 { 250 } else { left })
    let timed = input.timeout(decoder, monotonic.now()?.ms)
    decoder = timed.state
    var events = timed.events
    if "readable" in unix.poll_fd(0, ["readable"], timeout_ms: wait_ms)? {
      let chunk = unix.read_fd(0, 64)?
      let decoded = if chunk.is_empty() { input.finish(decoder) } else { input.push(decoder, chunk, monotonic.now()?.ms) }
      decoder = decoded.state
      events = [@events, @decoded.events]
    }
    for event in events {
      continue when event is .Paste(_)
      let key = if let .Pressed(pressed) = event { pressed } else { input.Cancel }
      dirty = true
      said = ""
      if help {
        help = false
        quit = key == .Cancel
        continue
      }
      if let question = prompt {
        match key {
          input.Enter => {
            let answer = answered(question, view, delay_ms)
            view = answer.view
            delay_ms = answer.delay_ms
            said = answer.said
            next_ms = monotonic.now()?.ms + delay_ms
            prompt = null
          }
          input.Escape | .Cancel => { prompt = null }
          input.Backspace => { prompt = {...question, text: question.text.split("")[..-1].join("")} unless question.text == "" }
          input.Text(text) => { prompt = {...question, text: question.text + text} }
          else => {}
        }
        continue
      }
      let page = if size.rows > 8 { size.rows - 7 } else { 1 }
      match key {
        input.Cancel => { quit = true }
        input.Up => { view = {...view, offset: if view.offset > 0 { view.offset - 1 } else { 0 }} }
        input.Down => { view = {...view, offset: view.offset + 1} }
        input.PageUp => { view = {...view, offset: if view.offset > page { view.offset - page } else { 0 }} }
        input.PageDown => { view = {...view, offset: view.offset + page} }
        input.Home => { view = {...view, offset: 0} }
        input.End => { view = {...view, offset: 4611686018427387904} }
        input.Enter => { next_ms = 0 }
        input.Text(text) => match text {
          "q" => { quit = true }
          " " => { next_ms = 0 }
          "P" | "M" | "T" | "N" => { view = {...view, order: text, turned: false, offset: 0} }
          "R" => { view = {...view, turned: ! view.turned} }
          "c" => { view = {...view, full: ! view.full} }
          "i" => { view = {...view, busy: ! view.busy} }
          "k" | "u" => { prompt = {kind: text, text: ""} }
          "d" | "s" => { prompt = {kind: "d", text: ""} }
          "h" | "?" => { help = true }
          else => { said = f"No such key: {tui_surface.escape_name(bytes.from_text(text))} (h for help)" }
        }
        else => {}
      }
    }
  }
}

proc main(...argv: List[Str]) [env, fs, process, io, time, error] {
  let opts: Options = cli.applet(argv, {
    gnu: {status: 1},
    batch: {form: "-b --batch", default: false}, delay: {form: "-d --delay SECONDS", default: "3"},
    count: {form: "-n --iterations COUNT", default: "9223372036854775807"}, pids: {form: "-p --pid PID"}, user: {form: "-u --filter-only-euser USER"},
    order: {form: "-o --sort-override FIELD", default: "%CPU"}, full: {form: "-c --cmdline-toggle", default: false},
    busy: {form: "-i --idle-toggle", default: false}, help: {form: "-h --help", default: false, stop: true}, operands: {form: "...ARG"},
  })?
  if opts.help { gnu.help(USAGE); return }
  if ! opts.operands.is_empty() { gnu.extra_operand(opts.operands[0]) }
  let field = if opts.order.starts_with("-") or opts.order.starts_with("+") { opts.order.byte_slice(1) } else { opts.order }
  let order = FIELDS.get(field.upper()) ?? ""
  if order == "" { gnu.usage_error(f"unknown field {gnu.quote(opts.order)}") }
  let sampling = procps.sampling_args([opts.delay, opts.count])?
  let view = {
    order, turned: opts.order.starts_with("-"), full: opts.full, busy: opts.busy, user: opts.user,
    pids: if opts.pids == null { [] } else { procps.ids(opts.pids)? }, offset: 0,
  }
  let delay_ms = (sampling.interval * 1000.0).ceil()?
  if opts.batch { batch(view, delay_ms, sampling.count); return }
  if ! unix.isatty(0) or ! unix.isatty(1) {
    gnu.error("the list needs a terminal; use -b to write it elsewhere")
    exit 1
  }
  interactive(view, delay_ms, sampling.count)
}
