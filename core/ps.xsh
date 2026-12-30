#!/bin/xsh
use lib.columns as column_text
use lib.procps

type Options = {all: Bool, terminals: Bool, full: Bool, wide: Bool, pids: Str?, parents: Str?, users: Str?, commands: Str?, output: List[Str], sort: Str?, no_headers: Bool, help: Bool, operands: List[Str]}
type Column = {field: Str, header: Str}

const TEXT_FIELDS = ["user", "comm", "args", "cmd", "command", "stat", "tty", "state", "lstart"]
const USAGE = """Usage: ps [-e] [-f] [-a] [-w] [-p PID,...] [--ppid PID,...] [-u USER,...] [-C NAME,...] [-o FIELD,...] [--sort FIELD]
       ps [axuwf][o FIELD,...] [PID...]
"""

proc columns(specs: List[Str]) [error] -> Result[List[Column]] {
  let out: List[Column] = collect {
    for spec in specs {
      for token in spec.split(",") {
        let parts = token.split("=")
        let field = parts[0]
        return Err(error.failure(f"ps: unsupported output field '{field}'")) when field not in [
          "pid",
          "ppid",
          "uid",
          "user",
          "comm",
          "args",
          "cmd",
          "command",
          "stat",
          "etime",
          "etimes",
          "start",
          "lstart",
          "time",
          "c",
          "pcpu",
          "%cpu",
          "pmem",
          "%mem",
          "rss",
          "vsz",
          "tty",
          "state",
          "ni",
          "pri",
          "nlwp",
          "pgid",
          "sid",
        ]
        let header = if parts.len() > 1 {
          parts[1]
        } else {
          match field {
            "pcpu" | "%cpu" => "%CPU"
            "pmem" | "%mem" => "%MEM"
            "comm" | "args" | "cmd" | "command" => "COMMAND"
            "etime" => "ELAPSED"
            "start" => "START"
            "lstart" => "STARTED"
            else => field.upper()
          }
        }
        yield {field: field, header: header}
      }
    }
  }
  out
}

pure status(row: LinuxProcessSample) -> Str {
  let priority = if row.nice < 0 { "<" } else if row.nice > 0 { "N" } else { "" }
  let session_flag = if row.session == row.pid { "s" } else { "" }
  let threads = if row.thread_count > 1 { "l" } else { "" }
  f"{row.status}{priority}{session_flag}{threads}"
}

# The clock time of a start within the last day, and the date of an earlier one.
proc started(row: LinuxProcessSample) [time, error] -> Result[Str] {
  time.format(row.start_time_ms * 1000000, if row.runtime_seconds < 86400 { "%H:%M" } else { "%b%d" })
}

proc cell(row: LinuxProcessSample, field: Str, memory_total: Int) [time, error] -> Str {
  match field {
    "pid" => f"{row.pid}"
    "ppid" => f"{row.parent_pid}"
    "uid" => f"{row.uid}"
    "user" => row.user
    "comm" => row.command
    "args" | "cmd" | "command" => row.argv
    "stat" => status(row)
    "time" => procps.clock(row.cpu_ticks / row.ticks_per_second)
    "c" => (100.0 * row.cpu_ticks.float() / row.ticks_per_second.float() / (if row.runtime_seconds <= 0 { 1.0 } else { row.runtime_seconds.float() })).format(0)
    "pcpu" | "%cpu" => (100.0 * row.cpu_ticks.float() / row.ticks_per_second.float() / (if row.runtime_seconds <= 0 { 1.0 } else { row.runtime_seconds.float() })).format(1)
    "pmem" | "%mem" => (100.0 * row.rss_bytes.float() / memory_total.float()).format(1)
    "rss" => f"{row.rss_bytes / 1024}"
    "vsz" => f"{row.vsize_bytes / 1024}"
    "tty" => row.tty
    "state" => row.status
    "ni" => f"{row.nice}"
    "pri" => f"{row.priority}"
    "nlwp" => f"{row.thread_count}"
    "pgid" => f"{row.pgrp}"
    "sid" => f"{row.session}"
    "etimes" => f"{row.runtime_seconds}"
    "etime" => procps.clock(row.runtime_seconds)
    "lstart" => time.format(row.start_time_ms * 1000000, "%a %b %e %H:%M:%S %Y") ?? row.start_time
    else => started(row) ?? row.start_time
  }
}

# The words of ps's old form, which has no dash, as options: `ps axo pid,comm 1` means `-e -o pid,comm -p 1`.
# There `x` adds the processes without a terminal to one's own, and `a` those of other users.
proc with_dashes(argv: List[Str]) [process, error] -> List[Str] {
  return argv when argv.is_empty()
  let first = if argv[0] in ["-aux", "-auxw", "-auxww"] { argv[0].byte_slice(1) } else { argv[0] }
  return ["-p", first, @argv[1..]] when rx"^[0-9]+(,[0-9]+)*$".matches(first)
  return argv when first.starts_with("-") or first == ""
  if ! rx"^[axuwfeo]+$".matches(first) { eprint f"ps: unsupported option '{first}'"; exit 2 }
  let options = collect {
    yield "-e" when "a" in first and "x" in first
    yield @["-u", f"{applet.current_euid()}"] when "x" in first and "a" not in first
    yield "-a" when "a" in first and "x" not in first
    yield "-w" when "w" in first
    yield @["-o", "user,pid,pcpu,pmem,vsz,rss,tty,stat,start,time,args"] when "u" in first and "o" not in first
    yield "-o" when "o" in first
  }
  let rest = argv[1..]
  return options when rest.is_empty()
  if rx"^[0-9]+$".matches(rest[0]) and "o" not in first { [@options, "-p", @rest] } else { [@options, @rest] }
}

pure listed(text: Str?) -> List[Str] {
  if text == null { [] } else { [word for word in text.replace(" ", with: ",").split(",") if word != ""] }
}

# LINE cut to the width of the terminal that shows it. Other readers get all of it.
proc fitted(lines: List[Str], wide: Bool) [process, error] -> List[Str] {
  return lines when wide
  let size = unix.window_size(1) ?? { |_| return lines }
  if size.cols <= 0 { lines } else { [line[..size.cols] for line in lines] }
}

proc main(...argv: List[Str]) [fs, process, time, error] {
  let opts: Options = cli.applet(with_dashes(argv), {gnu: {status: 2}, all: {form: "-e -A --everyone", default: false}, terminals: {form: "-a", default: false}, full: {form: "-f -F --full", default: false}, wide: {form: "-w", default: false}, pids: {form: "-p -q --pid PID"}, parents: {form: "--ppid PID"}, users: {form: "-u -U --user USER"}, commands: {form: "-C NAME"}, output: {form: "-o --format FORMAT", repeated: true}, sort: {form: "--sort KEYS"}, no_headers: {form: "--no-headers --no-heading", default: false}, help: {form: "--help", default: false}, operands: {form: "...ARG"}})?
  if opts.help { print USAGE.trim_end(); return }
  if ! opts.operands.is_empty() { eprint "ps: unexpected operand"; exit 2 }
  let snapshot = linux.sample()?
  var rows: List[LinuxProcessSample] = snapshot.processes
  let pids = if opts.pids == null { [] } else { procps.ids(opts.pids)? }
  let parents = if opts.parents == null { [] } else { procps.ids(opts.parents)? }
  let users = listed(opts.users)
  let commands = listed(opts.commands)
  if ! pids.is_empty() or ! parents.is_empty() or ! users.is_empty() or ! commands.is_empty() {
    rows = rows |> where .pid in pids or .parent_pid in parents or .user in users or f"{.uid}" in users or .command in commands
  } else if opts.terminals and ! opts.all {
    rows = rows |> where .tty_number != 0 and .session != .pid
  } else if ! opts.all {
    let own_pid = process.current_pid()?
    let own = snapshot.processes |> where .pid == own_pid
    return Err(error.failure("ps: selecting process disappeared")) when own.is_empty()
    rows = rows |> where .uid == applet.current_euid() and .tty_number == own[0].tty_number and .tty_number != 0
  }
  let specs = if opts.output.is_empty() { if opts.full { ["user,pid,ppid,c,start,tty,time,args"] } else { ["pid,tty,time,comm"] } } else { opts.output }
  let fields = columns(specs)?
  var groups: List[List[LinuxProcessSample]] = [rows]
  for sorting in (opts.sort ?? "pid").split(",") {
    guard rx"^[+-]?(pid|ppid|uid|user|comm|start|rss|vsz|pcpu|%cpu)$".matches(sorting) else { eprint f"ps: unsupported sort key '{sorting}'"; exit 2 }
    let reverse = sorting.starts_with("-")
    let key = sorting.replace("-", with: "").replace("+", with: "")
    var next_groups = []
    for tied_rows in groups {
      var ordered = tied_rows
    match key {
    "pid" => { ordered = ordered |> sort-by(desc: reverse) .pid }
    "ppid" => { ordered = ordered |> sort-by(desc: reverse) .parent_pid }
    "uid" => { ordered = ordered |> sort-by(desc: reverse) .uid }
    "user" => { ordered = ordered |> sort-by(desc: reverse) .user }
    "comm" => { ordered = ordered |> sort-by(desc: reverse) .command }
    "start" => { ordered = ordered |> sort-by(desc: reverse) .start_time_ms }
    "rss" => { ordered = ordered |> sort-by(desc: reverse) .rss_bytes }
    "vsz" => { ordered = ordered |> sort-by(desc: reverse) .vsize_bytes }
    "pcpu" | "%cpu" => { ordered = ordered |> sort-by(desc: reverse) (if .runtime_seconds <= 0 { 0 } else { .cpu_ticks * 1000 / .ticks_per_second / .runtime_seconds }) }
    else => { eprint f"ps: unsupported sort key '{sorting}'"; exit 2 }
  }
      var segment = []
      var previous_value = null
      for row in ordered {
        let value = match key {
          "start" => f"{row.start_time_ms}"
          "rss" => f"{row.rss_bytes}"
          "vsz" => f"{row.vsize_bytes}"
          "pcpu" | "%cpu" => f"{if row.runtime_seconds <= 0 { 0 } else { row.cpu_ticks * 1000 / row.ticks_per_second / row.runtime_seconds }}"
          else => cell(row, key, snapshot.memory.total)
        }
        if previous_value != null and previous_value != value { next_groups += [segment]; segment = [] }
        segment += [row]
        previous_value = value
      }
      if ! segment.is_empty() { next_groups += [segment] }
    }
    groups = next_groups
  }
  rows = []
  for tied_rows in groups { rows = rows + tied_rows }
  let cells = collect {
    yield [field.header for field in fields] when ! opts.no_headers and ! (fields |> where .header != "").is_empty()
    for row in rows { yield [cell(row, field.field, snapshot.memory.total) for field in fields] }
  }
  for line in fitted(column_text.aligned(cells, [at for at in range(fields.len()) if fields[at].field in TEXT_FIELDS]), opts.wide) { print $line }
  if rows.is_empty() { exit 1 }
}
