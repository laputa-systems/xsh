##! Shared control policy over typed kernel operations.
use gnu

error ControlError = Invalid | Unsupported

## A sysctl write. `path` is the setting below /proc/sys, which may hold
## wildcards; `value` is null for a line that keeps its settings out of the
## wildcards of others.
export type Assignment = {path: Str, value: Str?, ignore_failure: Bool}

const SETTINGS = p"/proc/sys"
const CONFIGURATION_DIRECTORIES = ["etc/sysctl.d", "run/sysctl.d", "usr/local/lib/sysctl.d", "usr/lib/sysctl.d", "lib/sysctl.d"]

# `a.b/c` is the setting a/b.c: the first separator tells which of the two
# parts a name, and the other is then the one that a name can hold, as in
# net.ipv4.conf.eth0/100.forwarding and net/ipv4/conf/eth0.100/forwarding.
pure swapped(text: Str) -> Str {
  text.replace("/", with: "\0").replace(".", with: "/").replace("\0", with: ".")
}

## The path below /proc/sys of a setting written with dots or with slashes.
export pure setting_path(key: Str) -> Result[Str, Error] {
  let dot = key.find(".") ?? key.byte_len()
  let slash = key.find("/") ?? key.byte_len()
  let path = if dot < slash { swapped(key) } else { key }
  let parts = path.split("/")
  if "" in parts or "." in parts or ".." in parts {
    return Err(ControlError.Invalid(f"invalid sysctl key: {key}"))
  }
  Ok(path)
}

## The file that holds a setting.
export pure setting_file(path: Str) -> Path {
  fp"{SETTINGS}/{path}"
}

## The usual writing of a setting's path, with dots.
export pure setting_key(path: Str) -> Str {
  swapped(path)
}

## Parse a sysctl assignment without performing any writes.
export pure assignment(text: Str, config = false) -> Result[Assignment, Error] {
  let fields = text.split("=", maxsplit: 1)
  var key = fields[0].trim()
  let ignore_failure = config and key.starts_with("-")
  if ignore_failure { key = key.byte_slice(1) }
  if fields.len() != 2 and !ignore_failure { return Err(ControlError.Invalid(f"expected key=value: {text}")) }
  Ok({path: setting_path(key)?, value: if fields.len() == 2 { fields[1].trim() } else { null }, ignore_failure})
}

## The settings that a path stands for: itself, everything below a directory,
## or what its wildcards match. Empty when there is none.
export proc settings_at(path: Str) [fs, error] -> Result[List[Str], Error] {
  let wild = "*" in path or "?" in path or "[" in path
  let found = if wild { SETTINGS.glob(path)? } else { [fp"{SETTINGS}/{path}"] }
  let out: List[Str] = collect {
    for item in found {
      continue when !item.exists()
      if item.is_dir() {
        for entry in fs.files(item, gitignore: false, hidden: true, stat: false)? { yield below_settings(entry.path) }
      } else {
        yield below_settings(item)
      }
    }
  }
  Ok(out |> sort() |> collect())
}

pure below_settings(path: Path) -> Str {
  path.display().byte_slice(SETTINGS.display().byte_len() + 1)
}

## One configuration file: its assignments, and the lines that are none.
export type Configuration = {assignments: List[Assignment], broken: List[Int]}

## Read a configuration file before any of it is applied.
export proc read_configuration(file: Path) [fs, error] -> Result[Configuration, Error] {
  var assignments: List[Assignment] = []
  var broken = []
  for index, line in file.read_lines()? {
    let text = line.trim()
    continue when text == "" or text.starts_with("#") or text.starts_with(";")
    if let Ok(item) = assignment(text, true) {
      assignments += [item]
    } else {
      broken += [index + 1]
    }
  }
  Ok({assignments, broken})
}

## Settles what a set of assignments writes: wildcards become the settings they
## match, without those that a line of their own names.
export proc settled(assignments: List[Assignment]) [fs, error] -> Result[List[Assignment], Error] {
  let named = {[item.path]: true for item in assignments}
  let out: List[Assignment] = collect {
    for item in assignments {
      continue when item.value == null
      if "*" in item.path or "?" in item.path or "[" in item.path {
        for path in settings_at(item.path)? {
          yield {...item, path} when path not in named
        }
      } else {
        yield item
      }
    }
  }
  Ok(out)
}

## The files of `--system` in the order they count: by name whatever their
## directory, where the first directory with a name wins, then /etc/sysctl.conf.
export proc system_configuration(root = p"/") [fs, error] -> Result[List[Path], Error] {
  let base = if root == p"/" { "" } else { root.display() }
  var files: Map[Str, Path] = {}
  for directory in CONFIGURATION_DIRECTORIES {
    for file in fp"{base}/{directory}".glob("*.conf")? {
      if file.name not in files { files[file.name] = file }
    }
  }
  let names = files.keys() |> sort() |> collect()
  let last = fp"{base}/etc/sysctl.conf"
  Ok([@[files[name] for name in names], @if last.exists() { [last] } else { [] }])
}

## Preserve child exit codes and map signal deaths to shell status codes.
export proc status_code(status: Status) [error] -> Result[Int, Error] {
  return status.exit_code() when status.exited()
  Ok(128 + status.signal_number()?)
}

## Resolve an executable before any locking or session transition.
export proc command(argv: List[Str], new_session = false, detach = false) [process, error] -> Result[Command, Error] {
  return Err(ControlError.Invalid("missing command")) when argv.is_empty()
  let executable = process.which(argv[0])?
  Ok(process.command_argv(executable, argv, new_session:, detach:))
}

## Require explicit direct-kernel shutdown and sync unless disabled.
export proc power(action: Str, no_sync: Bool, force: Bool) {
  guard force else { return Err(ControlError.Unsupported("service manager shutdown is not available; use --force for the direct kernel operation")) }
  if ! no_sync { fs.sync() }
  match action {
    "reboot" => linux.reboot()
    "poweroff" => linux.poweroff()
    "halt" => linux.halt()
    else => return Err(ControlError.Invalid(f"unknown power action {action}"))
  }
}

## Convert a kernel millisecond timestamp without wrapping the formatter's nanoseconds.
export pure epoch_nanoseconds(epoch_ms: Int) -> Result[Int, Error] {
  if epoch_ms > 9223372036854 or epoch_ms < -9223372036854 {
    return Err(ControlError.Invalid("clock value exceeds the formatter timestamp range"))
  }
  Ok(epoch_ms * 1000000)
}
