#!/bin/xsh
use lib.gnu
use lib.procps

type Options = {no_header: Bool, no_first: Bool, wide: Bool, stamp: Bool, unit: Str, help: Bool, operands: List[Str]}
const UNITS: Map[Int] = {k: 1000, K: 1024, m: 1000000, M: 1048576}

# The widths of the columns: processes, memory, swap, blocks, system and CPU.
const NARROW = [2, 2, 6, 6, 6, 6, 4, 4, 5, 5, 4, 4, 2, 2, 2, 2, 2]
const WIDE = [4, 4, 12, 12, 12, 12, 4, 4, 5, 5, 4, 4, 3, 3, 3, 3, 3]

pure header(wide: Bool, zone: Str?) -> List[Str] {
  let names = procps.columns(["r", "b", "swpd", "free", "buff", "cache", "si", "so", "bi", "bo", "in", "cs", "us", "sy", "id", "wa", "st"], if wide { WIDE } else { NARROW })
  let groups = if wide { "--procs-- -----------------------memory---------------------- ---swap-- -----io---- -system-- --------cpu--------" } else { "procs -----------memory---------- ---swap-- -----io---- -system-- ------cpu-----" }
  if let name = zone { [f"{groups} -----timestamp-----", f"{names} {name:>19}"] } else { [groups, names] }
}

proc main(...argv: List[Str]) [env, fs, io, process, time, error] {
  let opts: Options = cli.applet(argv, {gnu: {status: 2}, no_header: {form: "-n --one-header", default: false}, no_first: {form: "-y --no-first", default: false}, wide: {form: "-w --wide", default: false}, stamp: {form: "-t --timestamp", default: false}, unit: {form: "-S --unit CHARACTER", default: "K"}, help: {form: "-h --help", default: false}, operands: {form: "...ARG"}})?
  if opts.help {
    print "Usage: vmstat [-n] [-t] [-w] [-y] [-S k|K|m|M] [INTERVAL [COUNT]]"
    print "  -n, --one-header  don't write the header again after a screen of lines"
    print "  -t, --timestamp   end each line with the time"
    print "  -w, --wide        wide columns for the memory"
    print "  -y, --no-first    leave out the line with the averages since the start"
    print "  -S, --unit CHARACTER  count memory in units of 1000 (k), 1024 (K), 1000000 (m) or 1048576 (M) bytes"
    return
  }
  if opts.unit not in UNITS { gnu.usage_error(f"-S needs k, K, m or M, not {gnu.quote(opts.unit)}") }
  let unit = UNITS.get(opts.unit)?
  let sampling = procps.sampling_args(opts.operands)?
  # The header comes again when the lines have pushed the last one off the screen.
  let rows = if let Ok(size) = unix.window_size(1) { size.rows } else { 0 }
  let screen = if rows > 3 { rows - 3 } else { 22 }
  let zone = if opts.stamp { time.format(time.now() * 1000000, "%Z")? } else { null }
  var previous = null
  var index = 0
  var written = 0
  while index < sampling.count {
    let current = linux.sample()?
    let cpu_usage = procps.cpu_percent(current.cpu, if previous == null { null } else { previous.cpu })?
    let milliseconds = if previous == null { current.uptime_ms } else { current.sampled_at_ms - previous.sampled_at_ms }
    return Err(error.failure("sampling clock did not advance")) when milliseconds <= 0
    let scale = 1000.0 / milliseconds.float()
    let si = procps.delta(current.swap_in_pages, if previous == null { 0 } else { previous.swap_in_pages })?.float() * current.page_size.float() / 1024.0 * scale
    let so = procps.delta(current.swap_out_pages, if previous == null { 0 } else { previous.swap_out_pages })?.float() * current.page_size.float() / 1024.0 * scale
    let bi = procps.delta(current.page_in_kib, if previous == null { 0 } else { previous.page_in_kib })?.float() * scale
    let bo = procps.delta(current.page_out_kib, if previous == null { 0 } else { previous.page_out_kib })?.float() * scale
    let interrupts = procps.delta(current.interrupts, if previous == null { 0 } else { previous.interrupts })?.float() * scale
    let switches = procps.delta(current.context_switches, if previous == null { 0 } else { previous.context_switches })?.float() * scale
    let memory = current.memory
    let stamp = if opts.stamp { f" {time.format(time.now() * 1000000, "%Y-%m-%d %H:%M:%S")?}" } else { "" }
    if ! (opts.no_first and previous == null) {
      if written == 0 or (! opts.no_header and written % screen == 0) { for line in header(opts.wide, zone) { print $line } }
      let counts = [current.running, current.blocked, (memory.swap_total - memory.swap_free) / unit, memory.free / unit, memory.buffers / unit, (memory.cached + memory.sreclaimable) / unit]
      let rates = [si, so, bi, bo, interrupts, switches]
      let shares = [cpu_usage.user + cpu_usage.nice, cpu_usage.system + cpu_usage.irq + cpu_usage.softirq, cpu_usage.idle, cpu_usage.wait, cpu_usage.steal]
      let row = procps.columns([@[f"{count}" for count in counts], @[rate.format(0) for rate in rates], @[share.format(0) for share in shares]], if opts.wide { WIDE } else { NARROW }) + stamp
      print $row
      written += 1
    }
    previous = current
    index = index + 1
    if index < sampling.count { time.sleep(time.millis((sampling.interval * 1000.0).ceil()?)) }
  }
}
