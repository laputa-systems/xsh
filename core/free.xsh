#!/bin/xsh
use lib.gnu

const USAGE = """Usage: free [OPTION]...
Display how much memory is free and used.

  -b, -k, -m, -g        in bytes, KiB (the default), MiB or GiB
      --kilo, --mega, --giga
                        in kB, MB or GB
  -h, --human           each number in the unit that fits it
      --si              powers of 1000, not of 1024
  -t, --total           a line with the sum of memory and swap
  -w, --wide            buffers and cache in columns of their own
  -s, --seconds N       again every N seconds
  -c, --count N         stop after N times
      --help            display this help
"""

type Options = {
  human: Bool, si: Bool, bytes: Bool, kibi: Bool, mebi: Bool, gibi: Bool, kilo: Bool, mega: Bool, giga: Bool, total: Bool, wide: Bool,
  seconds: Str?, count: Str?, help: Bool, operands: List[Str],
}
type Scale = {divisor: Int, human: Bool, base: Int}

pure size(value: Int, unit: Scale) -> Str {
  return f"{value / unit.divisor}" unless unit.human
  return f"{value}B" when value < unit.base
  var letters = ["K", "M", "G", "T", "P"]
  var scale = unit.base
  var at = 0
  while at < letters.len() - 1 and value >= scale * unit.base { scale *= unit.base; at += 1 }
  let suffix = f"{letters[at]}{if unit.base == 1024 { "i" } else { "" }}"
  # Three digits have no room for a decimal place.
  let short = f"{(value.float() / scale.float()).format(1)}{suffix}"
  if short.byte_len() <= 3 + suffix.byte_len() { short } else { f"{value / scale}{suffix}" }
}

pure row(name: Str, values: List[Int], unit: Scale) -> Str {
  f"{name:<8}{[f"{size(value, unit):>12}" for value in values].join("")}"
}

proc main(...argv: List[Str]) [fs, process, env, time, error, io] {
  let opts: Options = cli.applet(argv, {
    gnu: {status: 1},
    human: {form: "-h --human", default: false},
    si: {form: "--si", default: false},
    bytes: {form: "-b --bytes", default: false},
    kibi: {form: "-k --kibi", default: false},
    mebi: {form: "-m --mebi", default: false},
    gibi: {form: "-g --gibi", default: false},
    kilo: {form: "--kilo", default: false},
    mega: {form: "--mega", default: false},
    giga: {form: "--giga", default: false},
    total: {form: "-t --total", default: false},
    wide: {form: "-w --wide", default: false},
    seconds: {form: "-s --seconds SECONDS"},
    count: {form: "-c --count COUNT"},
    help: {form: "--help", default: false, stop: true},
    operands: {form: "...ARG"},
  })?
  if opts.help { io.write_stdout(USAGE); return }
  if ! opts.operands.is_empty() { gnu.extra_operand(opts.operands[0]) }
  if [chosen for chosen in [opts.human, opts.bytes, opts.kibi, opts.mebi, opts.gibi, opts.kilo, opts.mega, opts.giga] if chosen].len() > 1 {
    gnu.usage_error("Multiple unit options don't make sense.")
  }
  let count = if opts.count == null { if opts.seconds == null { 1 } else { 9223372036854775807 } } else { opts.count as Int }
  let delay = (opts.seconds ?? "1") as Float
  if delay <= 0.0 or count <= 0 { gnu.error("interval and count must be positive"); exit 1 }
  # --si counts in powers of 1000, whatever the unit.
  let step = if opts.si or opts.kilo or opts.mega or opts.giga { 1000 } else { 1024 }
  let divisor = if opts.bytes { 1 } else if opts.gibi or opts.giga { step * step * step } else if opts.mebi or opts.mega { step * step } else { step }
  let unit = Scale(divisor:, human: opts.human, base: if opts.si { 1000 } else { 1024 })
  let caches = if opts.wide { ["buffers", "cache"] } else { ["buff/cache"] }
  var iterations = 0
  loop {
    let memory = linux.meminfo()?
    let used = memory.total - memory.available
    let cached = memory.cached + memory.sreclaimable
    let swap = memory.swap_total - memory.swap_free
    print f"{"":<8}{[f"{name:>12}" for name in ["total", "used", "free", "shared", @caches, "available"]].join("")}"
    print (row("Mem:", [memory.total, used, memory.free, memory.shared, @if opts.wide { [memory.buffers, cached] } else { [memory.buffers + cached] }, memory.available], unit))
    print (row("Swap:", [memory.swap_total, swap, memory.swap_free], unit))
    print (row("Total:", [memory.total + memory.swap_total, used + swap, memory.free + memory.swap_free], unit)) when opts.total
    iterations += 1
    break when iterations >= count
    io.flush_stdout()
    time.sleep(time.millis((delay * 1000.0).ceil()?))
    print ""
  }
}
