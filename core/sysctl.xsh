#!/bin/xsh
use lib.gnu
use lib.system_control as control

const USAGE = """Usage: sysctl [OPTION]... [KEY[=VALUE]]...
Read and write the kernel's settings.

  -a, --all          show every setting
  -r, --pattern RE   only settings whose name matches this expression
  -n, --values       print the values alone
  -N, --names        print the names alone
  -b, --binary       print the value without a newline
  -w, --write        every KEY needs a VALUE
  -p, --load[=FILE]  apply the settings of a file, /etc/sysctl.conf by default
      --system       apply every system configuration file
      --dry-run      show what would be set, and set nothing
  -e, --ignore       say nothing of settings that don't exist
  -q, --quiet        don't print what is set
      --deprecated   show settings that nothing should use any more too
  -h, --help         print this help
  -V, --version      print the version

A KEY may name a directory, as in net.ipv4.conf.lo, or hold wildcards.
"""

# Old names of settings that go by another one now.
const DEPRECATED = ["base_reachable_time", "retrans_time"]

type Operation = {path: Str, value: Str?, ignore_failure: Bool}
type Options = {
  all: Bool,
  pattern: Str?,
  values: Bool,
  names: Bool,
  binary: Bool,
  write: Bool,
  load: Str?,
  system: Bool,
  dry_run: Bool,
  ignore: Bool,
  quiet: Bool,
  deprecated: Bool,
  nothing: Bool,
  help: Bool,
  version: Bool,
  operands: List[Str],
}

# The fields without the need for the interface name to be free of dots.
proc read_setting(path: Str) [fs, process, error] -> Result[Str, Error] {
  if "." in path {
    Ok(control.setting_file(path).read_text()?.trim_end())
  } else {
    linux.sysctl_get(control.setting_key(path))
  }
}

proc write_setting(path: Str, value: Str) [fs, process, error] -> Result[Unit, Error] {
  if "." in path {
    control.setting_file(path).write(value + "\n")
  } else {
    linux.sysctl_set(control.setting_key(path), value)
  }
}

proc main(...argv: List[Str]) [fs, process, env, io, error] {
  let opts: Options = cli.applet(
    argv,
    {
      gnu: {status: 1},
      all: {form: "-a -A -X --all", default: false},
      pattern: {form: "-r --pattern RE"},
      values: {form: "-n --values", default: false},
      names: {form: "-N --names", default: false},
      binary: {form: "-b --binary", default: false},
      write: {form: "-w --write", default: false},
      load: {form: "-p -f --load[=FILE]", optional_default: ""},
      system: {form: "--system", default: false},
      dry_run: {form: "--dry-run", default: false},
      ignore: {form: "-e --ignore", default: false},
      quiet: {form: "-q --quiet", default: false},
      deprecated: {form: "--deprecated", default: false},
      nothing: {form: "-o -x", default: false},
      help: {form: "-h --help", default: false, stop: true},
      version: {form: "-V --version", default: false, stop: true},
      operands: {form: "...KEY"},
    },
  )?
  if opts.help {
    gnu.help(USAGE)
    return
  }
  if opts.version {
    gnu.version("sysctl")
    return
  }
  if opts.values and opts.names { gnu.usage_error("--values and --names are mutually exclusive") }
  if opts.binary and opts.names { gnu.usage_error("--binary and --names are mutually exclusive") }

  var failed = false
  var operations: List[Operation] = []
  if opts.all {
    for path in control.settings_at("")? {
      let name = path.split("/")[-1]
      if opts.deprecated or name not in DEPRECATED { operations += [{path, value: null, ignore_failure: false}] }
    }
  } else if opts.load != null or opts.system {
    let given = [fp"{name}" for name in opts.operands]
    let files = if opts.system {
      control.system_configuration()?
    } else if opts.load != null and opts.load != "" {
      [fp"{opts.load}", @given]
    } else if given.is_empty() {
      [p"/etc/sysctl.conf"]
    } else {
      given
    }
    var assignments = []
    for file in files {
      if opts.system and !opts.quiet { gnu.write_text(f"* Applying {file} ...\n") }
      match control.read_configuration(file) {
        Ok(found) => {
          for line in found.broken {
            gnu.error(f"{file}({line}): invalid syntax, continuing...")
            failed = true
          }
          assignments = [@assignments, @found.assignments]
        }
        Err(failure) => {
          gnu.error(f"cannot open \"{file}\": {gnu.strerror(failure)}")
          failed = true
        }
      }
    }
    for item in control.settled(assignments)? { operations += [{path: item.path, value: item.value, ignore_failure: item.ignore_failure}] }
  } else {
    if opts.operands.is_empty() { gnu.usage_error("no variables specified") }
    # Everything is read before anything is written.
    for operand in opts.operands {
      if "=" in operand {
        guard let item = control.assignment(operand) else { |failure|
          gnu.error(failure.message)
          exit 1
        }
        for written in control.settled([item])? { operations += [{path: written.path, value: written.value, ignore_failure: false}] }
      } else {
        if opts.write { gnu.usage_error(f"expected key=value: {operand}") }
        guard let path = control.setting_path(operand) else { |failure|
          gnu.error(failure.message)
          exit 1
        }
        operations += [{path, value: null, ignore_failure: false}]
      }
    }
  }

  let wanted = if let text = opts.pattern { regex.compile(text)? } else { rx"" }
  for item in operations {
    let paths = if item.value != null { [item.path] } else {
      let found = control.settings_at(item.path)?
      # What is not there is reported by the read.
      if found.is_empty() { [item.path] } else { found }
    }
    for path in paths {
      let key = control.setting_key(path)
      continue when !wanted.matches(key)
      if item.value == null {
        # Some settings can only be written.
        if let Ok(stat) = fs.stat(control.setting_file(path)) {
          continue when stat.mode.bit_and(0o400) == 0
          if opts.names {
            gnu.write_text(key + "\n")
            continue
          }
        }
      }
      let outcome = if let value = item.value {
        match if opts.dry_run { checked(path) } else { write_setting(path, value) } {
          Ok(_) => Ok(value)
          Err(failure) => Err(failure)
        }
      } else {
        read_setting(path)
      }
      match outcome {
        Ok(value) => {
          continue when opts.quiet and item.value != null and !opts.dry_run
          continue when item.value == null and value == "" and control.setting_file(path).read_text() == Ok("")
          let lines = if item.value == null and "\n" in value { value.split("\n") } else { [value] }
          for line in lines {
            let text = if opts.names { key } else if opts.values or opts.binary { line } else { f"{key} = {line}" }
            gnu.write_text(text + (if opts.binary { "" } else { "\n" }))
          }
        }
        Err(failure) => {
          let code = gnu.errno(failure)
          continue when item.ignore_failure or (code == 2 and (opts.ignore or opts.system))
          # Some have nothing to read yet, such as an address nobody made.
          continue when opts.all and code == 5
          let what = if code == 2 {
            f"cannot stat {control.setting_file(path)}: {gnu.strerror(failure)}"
          } else if code == 13 {
            f"permission denied on key \"{key}\""
          } else if item.value == null {
            f"reading key \"{key}\": {gnu.strerror(failure)}"
          } else {
            f"setting key \"{key}\": {gnu.strerror(failure)}"
          }
          gnu.error(what)
          # A list of all settings is one also where some are for root alone.
          if !opts.all { failed = true }
        }
      }
    }
  }
  if failed { exit 1 }
}

# Whether a setting could be written at all, for --dry-run.
proc checked(path: Str) [fs, error] {
  let _ = fs.stat(control.setting_file(path))?
  Ok(())
}
