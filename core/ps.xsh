#!/bin/xsh
use lib.columns as column_text
use lib.procps

type Options = {all: Bool, terminals: Bool, full: Bool, wide: Bool, pids: Str?, parents: Str?, users: Str?, commands: Str?, output: List[Str], sort: Str?, forest: Bool, no_headers: Bool, help: Bool, operands: List[Str]}
type Column = {field: Str, header: Str}

const TEXT_FIELDS = ["user", "comm", "args", "cmd", "command", "stat", "tty", "state", "lstart"]
const FIELDS = ["pid", "ppid", "uid", "user", "comm", "args", "cmd", "command", "stat", "etime", "etimes", "start", "lstart", "time", "c", "pcpu", "%cpu", "pmem", "%mem", "rss", "vsz", "tty", "state", "ni", "pri", "nlwp", "pgid", "sid", "psr"]

# Other names of these fields.
const SAME_FIELD: Map[Str] = {
  euid: "uid", euser: "user", ucmd: "comm", ucomm: "comm", cputime: "time", stime: "start", start_time: "start",
  rssize: "rss", rsz: "rss", vsize: "vsz", tt: "tty", tname: "tty", s: "state", nice: "ni", thcount: "nlwp",
  pgrp: "pgid", sess: "sid", session: "sid",
}

const USAGE = """Usage: ps [-e] [-f] [-a] [-w] [-p PID,...] [--ppid PID,...] [-u USER,...] [-C NAME,...] [-o FIELD,...] [--sort FIELD,...] [--forest]
       ps [axujwf][o FIELD,...] [PID...]
"""

proc columns(specs: List[Str]) [error] -> Result[List[Column]] {
  let out: List[Column] = collect {
    for spec in specs {
      for token in spec.split(",") {
        let parts = token.split("=")
        let field = SAME_FIELD.get(parts[0]) ?? parts[0]
        return Err(error.failure(f"ps: unsupported output field '{field}'")) when field not in FIELDS
        let header = if parts.len() > 1 {
          parts[1]
        } else {
          match parts[0] {
            "pcpu" | "%cpu" => "%CPU"
            "pmem" | "%mem" => "%MEM"
            "comm" | "ucomm" | "args" | "command" => "COMMAND"
            "ucmd" => "CMD"
            "etime" | "etimes" => "ELAPSED"
            "lstart" => "STARTED"
            "start_time" => "START"
            "cputime" => "TIME"
            "rssize" => "RSS"
            "vsize" => "VSZ"
            "tname" => "TTY"
            "state" => "S"
            "nice" => "NI"
            "thcount" => "THCNT"
            "session" => "SESS"
            else => parts[0].upper()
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
    "psr" => f"{row.processor}"
    "pgid" => f"{row.pgrp}"
    "sid" => f"{row.session}"
    "etimes" => f"{row.runtime_seconds}"
    "etime" => procps.clock(row.runtime_seconds)
    "lstart" => time.format(row.start_time_ms * 1000000, "%a %b %e %H:%M:%S %Y") ?? row.start_time
    else => started(row) ?? row.start_time
  }
}

pure sort_field(sorting: Str) -> Str {
  if sorting.starts_with("-") or sorting.starts_with("+") { sorting.byte_slice(1) } else { sorting }
}

pure sort_number(row: LinuxProcessSample, key: Str) -> Int {
  match key {
    "pid" => row.pid
    "ppid" => row.parent_pid
    "uid" => row.uid
    "start" | "lstart" => row.start_time_ms
    "etime" | "etimes" => row.runtime_seconds
    "time" => row.cpu_ticks
    "rss" | "pmem" | "%mem" => row.rss_bytes
    "vsz" => row.vsize_bytes
    "ni" => row.nice
    "pri" => row.priority
    "nlwp" => row.thread_count
    "pgid" => row.pgrp
    "sid" => row.session
    "psr" => row.processor
    else => if row.runtime_seconds <= 0 { 0 } else { row.cpu_ticks * 1000 / row.ticks_per_second / row.runtime_seconds }
  }
}

# ROWS in the order of their keys. Rows with equal keys stay as they were, also backward.
pure ordered(rows: List[LinuxProcessSample], keys: List[Str], backward: Bool) -> List[LinuxProcessSample] {
  let last = rows.len() - 1
  let places = [{at: at, key: f"{keys[at]}\0{if backward { last - at } else { at }:010}"} for at in range(rows.len())]
  [rows[item.at] for item in places |> sort-by(desc: backward) .key]
}

type Branch = {row: LinuxProcessSample, prefix: Str}
type Waiting = {row: LinuxProcessSample, prefix: Str, below: Str}

# Every process below its parent, with the lines that lead to it.
pure forest(rows: List[LinuxProcessSample]) -> List[Branch] {
  let shown = [row.pid for row in rows]
  var children: Map[List[LinuxProcessSample]] = {}
  var waiting: List[Waiting] = []
  for row in rows {
    # What the first process has started or taken over stands beside it.
    if row.parent_pid > 1 and row.parent_pid in shown {
      let key = f"{row.parent_pid}"
      children = children.set(key, [@children.get(key) ?? [], row])
    } else {
      waiting = [{row: row, prefix: "", below: ""}, @waiting]
    }
  }
  var out: List[Branch] = []
  while ! waiting.is_empty() {
    let next = waiting[-1]
    waiting = waiting[..-1]
    out += [{row: next.row, prefix: next.prefix}]
    let below = children.get(f"{next.row.pid}") ?? []
    for at in range(below.len()) {
      let from_end = below.len() - 1 - at
      waiting += [{row: below[from_end], prefix: f"{next.below} \\_ ", below: f"{next.below}{if at == 0 { "    " } else { " |  " }}"}]
    }
  }
  out
}

# The words of ps's old form, which has no dash, as options: `ps axo pid,comm 1` means `-e -o pid,comm -p 1`.
# There `x` adds the processes without a terminal to one's own, and `a` those of other users.
proc with_dashes(argv: List[Str]) [process, error] -> List[Str] {
  return argv when argv.is_empty()
  let first = if argv[0] in ["-aux", "-auxw", "-auxww"] { argv[0].byte_slice(1) } else { argv[0] }
  return ["-p", first, @argv[1..]] when rx"^[0-9]+(,[0-9]+)*$".matches(first)
  return argv when first.starts_with("-") or first == ""
  if ! rx"^[axujwfeo]+$".matches(first) { eprint f"ps: unsupported option '{first}'"; exit 2 }
  let options = collect {
    yield "-e" when "a" in first and "x" in first
    yield @["-u", f"{applet.current_euid()}"] when "x" in first and "a" not in first
    yield "-a" when "a" in first and "x" not in first
    yield "-w" when "w" in first
    yield @["-o", "user,pid,pcpu,pmem,vsz,rss,tty,stat,start,time,args"] when "u" in first and "o" not in first
    yield @["-o", "ppid,pid,pgid,sid,tty,stat,uid,time,args"] when "j" in first and "o" not in first and "u" not in first
    yield "--forest" when "f" in first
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
  let opts: Options = cli.applet(with_dashes(argv), {gnu: {status: 2}, all: {form: "-e -A --everyone", default: false}, terminals: {form: "-a", default: false}, full: {form: "-f -F --full", default: false}, wide: {form: "-w", default: false}, pids: {form: "-p -q --pid PID"}, parents: {form: "--ppid PID"}, users: {form: "-u -U --user USER"}, commands: {form: "-C NAME"}, output: {form: "-o --format FORMAT", repeated: true}, sort: {form: "--sort KEYS"}, forest: {form: "-H --forest", default: false}, no_headers: {form: "--no-headers --no-heading", default: false}, help: {form: "--help", default: false}, operands: {form: "...ARG"}})?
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
  let keys = (opts.sort ?? "pid").split(",")
  for sorting in keys {
    let key = SAME_FIELD.get(sort_field(sorting)) ?? sort_field(sorting)
    guard key in FIELDS else { eprint f"ps: unsupported sort key '{sorting}'"; exit 2 }
  }
  # The last key is sorted by first, and equal rows keep their order.
  for sorting in ["pid", @[keys[keys.len() - 1 - at] for at in range(keys.len())]] {
    let key = SAME_FIELD.get(sort_field(sorting)) ?? sort_field(sorting)
    let backward = sorting.starts_with("-")
    rows = if key in TEXT_FIELDS and key != "lstart" {
      ordered(rows, [cell(row, key, snapshot.memory.total) for row in rows], backward)
    } else {
      ordered(rows, [f"{sort_number(row, key) + 4611686018427387904:020}" for row in rows], backward)
    }
  }
  var branches: List[Str] = [" " for _ in rows]
  if opts.forest {
    let tree = forest(rows)
    rows = [branch.row for branch in tree]
    branches = [branch.prefix for branch in tree]
  }
  let cells = collect {
    yield [field.header for field in fields] when ! opts.no_headers and ! (fields |> where .header != "").is_empty()
    for index in range(rows.len()) {
      yield [(if opts.forest and field.field in ["comm", "args", "cmd", "command"] { branches[index] } else { "" }) + cell(rows[index], field.field, snapshot.memory.total) for field in fields]
    }
  }
  for line in fitted(column_text.aligned(cells, [at for at in range(fields.len()) if fields[at].field in TEXT_FIELDS]), opts.wide) { print $line }
  if rows.is_empty() { exit 1 }
}
