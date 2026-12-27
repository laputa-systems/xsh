#!/bin/xsh
use lib.gnu
use lib.procps

type Options = {no_header: Bool, no_first: Bool, wide: Bool, stamp: Bool, active: Bool, stats: Bool, disks: Bool, unit: Str, help: Bool, operands: List[Str]}
const UNITS: Map[Int] = {k: 1000, K: 1024, m: 1000000, M: 1048576}

# The widths of the columns: processes, memory, swap, blocks, system and CPU.
const NARROW = [2, 2, 6, 6, 6, 6, 4, 4, 5, 5, 4, 4, 2, 2, 2, 2, 2]
const WIDE = [4, 4, 12, 12, 12, 12, 4, 4, 5, 5, 4, 4, 3, 3, 3, 3, 3]

pure header(wide: Bool, active: Bool, zone: Str?) -> List[Str] {
  let pages = if active { ["inact", "active"] } else { ["buff", "cache"] }
  let names = procps.columns(["r", "b", "swpd", "free", @pages, "si", "so", "bi", "bo", "in", "cs", "us", "sy", "id", "wa", "st"], if wide { WIDE } else { NARROW })
  let groups = if wide { "--procs-- -----------------------memory---------------------- ---swap-- -----io---- -system-- --------cpu--------" } else { "procs -----------memory---------- ---swap-- -----io---- -system-- ------cpu-----" }
  if let name = zone { [f"{groups} -----timestamp-----", f"{names} {name:>19}"] } else { [groups, names] }
}

# The first number behind each name in a file of /proc.
proc procps_numbers(file: Str) [fs, error] -> Map[Int] {
  var found: Map[Int] = {}
  for line in fp"{file}".read_lines()? {
    let words = line.replace(":", with: " ").words().collect()
    if words.len() > 1 { found = found.set(words[0], words[1].parse_int() ?? 0) }
  }
  found
}

pure amount(memory: Map[Int], name: Str, unit: Int) -> Int {
  (memory.get(name) ?? 0) * 1024 / unit
}

proc print_counters(letter: Str) [fs, io, error] {
  let memory = procps_numbers("/proc/meminfo")
  let kernel = procps_numbers("/proc/stat")
  let pages = procps_numbers("/proc/vmstat")
  let cpu = [word.parse_int() ?? 0 for word in p"/proc/stat".read_lines()?[0].words().collect()[1..]]
  let used = (memory.get("MemTotal") ?? 0) - (memory.get("MemAvailable") ?? 0)
  let unit = UNITS.get(letter)?
  let caches = (memory.get("Cached") ?? 0) + (memory.get("SReclaimable") ?? 0)
  let amounts = [
    {count: amount(memory, "MemTotal", unit), what: "total memory"}, {count: used * 1024 / unit, what: "used memory"},
    {count: amount(memory, "Active", unit), what: "active memory"}, {count: amount(memory, "Inactive", unit), what: "inactive memory"},
    {count: amount(memory, "MemFree", unit), what: "free memory"}, {count: amount(memory, "Buffers", unit), what: "buffer memory"},
    {count: caches * 1024 / unit, what: "swap cache"}, {count: amount(memory, "SwapTotal", unit), what: "total swap"},
    {count: amount(memory, "SwapTotal", unit) - amount(memory, "SwapFree", unit), what: "used swap"}, {count: amount(memory, "SwapFree", unit), what: "free swap"},
  ]
  for each in amounts { print f"{each.count:>13} {letter} {each.what}" }
  # The time of guests is a part of the user's time.
  let counters = [
    {count: cpu[0] - cpu[8], what: "non-nice user cpu ticks"}, {count: cpu[1] - cpu[9], what: "nice user cpu ticks"},
    {count: cpu[2], what: "system cpu ticks"}, {count: cpu[3], what: "idle cpu ticks"}, {count: cpu[4], what: "IO-wait cpu ticks"},
    {count: cpu[5], what: "IRQ cpu ticks"}, {count: cpu[6], what: "softirq cpu ticks"}, {count: cpu[7], what: "stolen cpu ticks"},
    {count: cpu[8], what: "non-nice guest cpu ticks"}, {count: cpu[9], what: "nice guest cpu ticks"},
    {count: pages.get("pgpgin") ?? 0, what: "K paged in"}, {count: pages.get("pgpgout") ?? 0, what: "K paged out"},
    {count: pages.get("pswpin") ?? 0, what: "pages swapped in"}, {count: pages.get("pswpout") ?? 0, what: "pages swapped out"},
    {count: kernel.get("intr") ?? 0, what: "interrupts"}, {count: kernel.get("ctxt") ?? 0, what: "CPU context switches"},
    {count: kernel.get("btime") ?? 0, what: "boot time"}, {count: kernel.get("processes") ?? 0, what: "forks"},
  ]
  for counter in counters { print f"{counter.count:>13} {counter.what}" }
}

# What /proc/diskstats counts for each disk, without its partitions.
proc print_disks(wide: Bool) [env, fs, io, error] {
  let widths = if wide { [9, 9, 11, 11, 9, 9, 11, 11, 7, 7] } else { [6, 6, 7, 7, 6, 6, 7, 7, 6, 6] }
  print (if wide { "disk- -------------------reads------------------- -------------------writes------------------ ------IO-------" } else { "disk- ------------reads------------ ------------writes----------- -----IO------" })
  print ("      " + procps.columns(["total", "merged", "sectors", "ms", "total", "merged", "sectors", "ms", "cur", "sec"], widths))
  for line in p"/proc/diskstats".read_lines()? {
    let words = line.words().collect()
    continue unless fp"/sys/block/{words[2]}".exists()
    let counts = [@words[3..11], f"{(words[11].parse_int() ?? 0) / 1000}", f"{(words[12].parse_int() ?? 0) / 1000}"]
    print (tui.right_pad(words[2], 5) + " " + procps.columns(counts, widths))
  }
}

proc main(...argv: List[Str]) [env, fs, io, process, time, error] {
  let opts: Options = cli.applet(argv, {gnu: {status: 2}, no_header: {form: "-n --one-header", default: false}, no_first: {form: "-y --no-first", default: false}, wide: {form: "-w --wide", default: false}, stamp: {form: "-t --timestamp", default: false}, active: {form: "-a --active", default: false}, stats: {form: "-s --stats", default: false}, disks: {form: "-d --disk", default: false}, unit: {form: "-S --unit CHARACTER", default: "K"}, help: {form: "-h --help", default: false}, operands: {form: "...ARG"}})?
  if opts.help {
    print "Usage: vmstat [-a] [-n] [-t] [-w] [-y] [-S k|K|m|M] [INTERVAL [COUNT]]"
    print "       vmstat -s [-S k|K|m|M]"
    print "       vmstat -d"
    print "  -a, --active      active and inactive memory in place of buffers and cache"
    print "  -s, --stats       a line for each counter since the start"
    print "  -d, --disk        what each disk has read and written since the start"
    print "  -n, --one-header  don't write the header again after a screen of lines"
    print "  -t, --timestamp   end each line with the time"
    print "  -w, --wide        wide columns for the memory"
    print "  -y, --no-first    leave out the line with the averages since the start"
    print "  -S, --unit CHARACTER  count memory in units of 1000 (k), 1024 (K), 1000000 (m) or 1048576 (M) bytes"
    return
  }
  if opts.unit not in UNITS { gnu.usage_error(f"-S needs k, K, m or M, not {gnu.quote(opts.unit)}") }
  let unit = UNITS.get(opts.unit)?
  if opts.stats { print_counters(opts.unit); return }
  if opts.disks { print_disks(opts.wide); return }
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
      if written == 0 or (! opts.no_header and written % screen == 0) { for line in header(opts.wide, opts.active, zone) { print $line } }
      let pages = if opts.active {
        let sizes = procps_numbers("/proc/meminfo")
        [kibibytes * 1024 / unit for kibibytes in [sizes.get("Inactive") ?? 0, sizes.get("Active") ?? 0]]
      } else {
        [memory.buffers / unit, (memory.cached + memory.sreclaimable) / unit]
      }
      let counts = [current.running, current.blocked, (memory.swap_total - memory.swap_free) / unit, memory.free / unit, @pages]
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
