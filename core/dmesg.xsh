#!/bin/xsh
use lib.gnu
use lib.kernel_log as log
use lib.syslog_kmsg as kmsg

const USAGE = """Usage: dmesg [OPTION]...
Display the messages of the kernel.

  -T, --ctime           the date and time of each message; a sleep makes it wrong
  -e, --reltime         the time since the last message, and the date in between
  -d, --show-delta      the time since the boot and since the last message
      --time-format F   ctime, reltime, delta, iso or notime
  -t, --notime          no times
  -l, --level LIST      only these levels, as in err,warn or warn+
  -f, --facility LIST   only these facilities, such as kern or daemon
  -k, --kernel          only what the kernel wrote
  -u, --userspace       only what programs wrote
  -x, --decode          the level and the facility of each message in words
  -r, --raw             the level and the facility as a number
  -w, --follow          wait for more messages
  -W, --follow-new      wait, and print only new messages
  -H, --human           --reltime with color
  -L, --color[=WHEN]    color: auto (the default), always or never
  -P, --nopager         nothing to do: the output never goes to a pager
  -h, --help            display this help
  -V, --version         display the version
"""

type DmesgOptions = {
  ctime: Bool, reltime: Bool, delta: Bool, time_format: Str?, no_time: Bool, levels: Str?, facilities: Str?, kernel: Bool, userspace: Bool, decode: Bool, raw: Bool,
  follow: Bool, follow_new: Bool, human: Bool, color: Str, no_pager: Bool, help: Bool, version: Bool, operands: List[Str],
}

const CLEARING = "clearing the kernel log is not available"
const CONSOLE = "console log control is not available"

proc denied(failure: Error) [process, env, io, error] {
  gnu.error(f"read kernel buffer failed: {gnu.strerror(failure)}")
  exit 1
}

pure clock_of(opts: DmesgOptions) -> Result[log.Clock, Error] {
  if let named = opts.time_format {
    let clocks: Map[log.Clock] = {ctime: .Calendar, reltime: .Relative, delta: .Delta, iso: .Iso, notime: .Hidden}
    fail f"unknown time format: {named}" when named not in clocks
    return clocks[named]
  }
  Ok(if opts.no_time { .Hidden } else if opts.ctime { .Calendar } else if opts.reltime or opts.human { .Relative } else if opts.delta { .UptimeAndDelta } else { .Uptime })
}

proc main(...argv: List[Str]) [fs, process, env, time, net, error, io] {
  let opts: DmesgOptions = cli.applet(argv, {
    gnu: {unsupported: {"-c": "read-and-clear kernel log is not available", "--read-clear": "read-and-clear kernel log is not available", "-C": CLEARING, "--clear": CLEARING, "-D": CONSOLE, "--console-off": CONSOLE, "-E": CONSOLE, "--console-on": CONSOLE, "-n": "console log level control is not available", "--console-level": "console log level control is not available", "-s": "kernel log buffer sizing is not available", "--buffer-size": "kernel log buffer sizing is not available", "-J": "kernel log messages as JSON are not available", "--json": "kernel log messages as JSON are not available"}},
    ctime: {form: "-T --ctime", default: false},
    reltime: {form: "-e --reltime", default: false},
    delta: {form: "-d --show-delta", default: false},
    time_format: {form: "--time-format FORMAT"},
    no_time: {form: "-t --notime", default: false},
    levels: {form: "-l --level LIST"},
    facilities: {form: "-f --facility LIST"},
    kernel: {form: "-k --kernel", default: false},
    userspace: {form: "-u --userspace", default: false},
    decode: {form: "-x --decode", default: false},
    raw: {form: "-r --raw", default: false},
    follow: {form: "-w --follow", default: false},
    follow_new: {form: "-W --follow-new", default: false},
    human: {form: "-H --human", default: false},
    color: {form: "-L --color[=WHEN]", default: "auto", optional_default: "auto"},
    no_pager: {form: "-P --nopager", default: false},
    help: {form: "-h --help", default: false, stop: true},
    version: {form: "-V --version", default: false, stop: true},
    operands: {form: "...ARG"},
  })?
  if opts.help { io.write_stdout(USAGE); return }
  if opts.version { gnu.version("dmesg"); return }
  if ! opts.operands.is_empty() { gnu.extra_operand(opts.operands[0]) }
  if opts.color not in ["auto", "always", "never"] { gnu.usage_error(f"unsupported color mode: {gnu.quote(opts.color)}") }
  let clock = clock_of(opts) ?? { |failure| gnu.usage_error(failure.message); return }
  let levels = if let list = opts.levels { log.numbers_of(list, log.LEVELS, "level") ?? { |failure| gnu.usage_error(failure.message); return } } else { null }
  let facilities = if let list = opts.facilities {
    log.numbers_of(list, log.FACILITIES, "facility") ?? { |failure| gnu.usage_error(failure.message); return }
  } else if opts.kernel {
    [0]
  } else if opts.userspace {
    [number for number in range(1, 24)]
  } else {
    null
  }
  let look = log.Look(clock:, decode: opts.decode, raw: opts.raw, color: opts.color == "always" or (opts.color == "auto" and unix.isatty(1)))
  let boot = time.now() * 1000000 - time.boottime()?
  var before = null

  # The levels stand only in the records, and only these can be waited for. Without
  # either, the plain messages do, which a kernel without /dev/kmsg has too.
  let follows = opts.follow or opts.follow_new
  if ! (follows or opts.raw or opts.decode or look.color or levels != null or facilities != null) {
    # Opening the kernel buffer fails for an unprivileged reader when the host
    # restricts it; that is a diagnostic and status 1, not a runtime error.
    let messages = linux.dmesg() ?? { |failure| denied(failure); return }
    for message in messages {
      let entry = log.entry_of_line(message)
      gnu.write_text(f"{log.line_of(entry, look, boot, before)?}\n")
      before = entry.at
    }
    return
  }

  let fd = unix.open_fd(p"/dev/kmsg", nonblock: true) ?? { |failure| denied(failure); return }
  if opts.follow_new { let _ = unix.seek_fd(fd, 0, whence: "end")? }
  loop {
    let outcome = kmsg.classify(kmsg.device_read(fd)) ?? { |failure| denied(failure); return }
    let record = match outcome {
      kmsg.Message(found) => found
      # Older records were overwritten while they were read, and the next read goes on after them.
      kmsg.Overrun | .Malformed(_) => { continue }
      kmsg.Empty => {
        break unless follows
        io.flush_stdout()
        let _ = unix.poll_fd(fd, ["readable"], timeout_ms: -1)?
        continue
      }
    }
    let entry = log.entry_of(record)
    continue when levels != null and (entry.level ?? -1) not in levels
    continue when facilities != null and (entry.facility ?? -1) not in facilities
    gnu.write_text(f"{log.line_of(entry, look, boot, before)?}\n")
    before = entry.at
  }
  unix.close_fd(fd)
}
