##! The pieces of `check-fresh.xsh`: the sandbox workspace, the closed proof roots and a guarded process
##! runner that bounds wall time and address space and relays the output of the whole process group.

## The wall-time limit of the whole check: the clean-room cap of `xsh-lean.md`.
export const TOTAL_WALL_LIMIT_MS = 2700000
## The wall-time limit of the Lean build.
export const BUILD_WALL_LIMIT_MS = 1800000
## The wall-time limit of the export of the closed proof roots.
export const EXPORT_WALL_LIMIT_MS = 120000
## The wall-time limit of the six bundled kernels on the closed proof roots.
export const CLOSED_WALL_LIMIT_MS = 300000
const TERM_GRACE_MS = 5000
const ADDRESS_SPACE_LIMIT = 8GiB

## The Lean thread count and stack size, in KiB, from the `-j` and `-s` options of `moreLeanArgs`.
export type LeanLimits = {threads: Str, stack_size_kb: Str}

## The declarations of the closed obligations in the text of `coverage.json`.
export pure closed_roots(coverage: Str) -> Result[List[Str], Error] {
  let obligations = json.decode(coverage)?.require(Record)?.get("universal_theorems")?.require(List[Record])?
  let roots = collect {
    for obligation in obligations {
      continue unless obligation.get("status")?.require(Str)? == "closed"
      yield obligation.get("declaration")?.require(Str)?
    }
  }
  if roots.is_empty() { fail "coverage.json has no closed obligation" }
  Ok(roots)
}

## The command that exports `roots` and everything they depend on to `file`.
export pure export_command(lake: List[Str], roots: List[Str], file: Path) -> List[Str] {
  ["/bin/sh", "-c", "output=\$1; shift; exec \"\$@\" >\"\$output\"", "closed-roots", file.display(), @lake, "env", "leanexport", "Xsh", "--", @roots]
}

## Read the Lean limits from the text of `lakefile.toml`.
export pure lean_limits(lakefile: Str) -> Result[LeanLimits, Error] {
  let config = toml.decode(lakefile)?
  let args = if let record is Record = config { record.get("moreLeanArgs") ?? null } else { null }
  let values = if let items is List[Any] = args { [text_of(item) for item in items] } else { [] }
  if values.is_empty() { fail "lakefile.toml has no moreLeanArgs list" }
  Ok(LeanLimits(threads: option_value(values, "-j")?, stack_size_kb: option_value(values, "-s")?))
}

pure text_of(value: Any) -> Str {
  if let text is Str = value {
    text
  } else {
    ""
  }
}

pure option_value(values: List[Str], option: Str) -> Result[Str] {
  for index in range(values.len() - 1) {
    return Ok(values[index + 1]) when values[index] == option
  }
  fail f"moreLeanArgs has no value for {option}"
}

## Copy the Lake project into `workspace` with its sources, build and package directories inside it, so
## the sandbox can mount it read-only. `scripts` holds no proof sources.
export proc prepare_workspace(formal_dir: Path, workspace: Path) [fs, error] -> Result[Unit, Error] {
  var config = fp"{formal_dir}/lakefile.toml".read_text()?
  for setting in [["srcDir", "formal"], ["buildDir", ".lake/build"], ["packagesDir", ".lake/packages"]] {
    let key = setting[0]
    let pattern = regex.compile(f"(?m)^{key}\\s*=.*$")?
    if pattern.find(config).len() != 1 { fail f"expected exactly one {key} in lakefile.toml" }
    config = pattern.replace(config, with: f"{key} = \"{setting[1]}\"")
  }
  fp"{workspace}/lakefile.toml".write(config)
  let _ = fs.copy_file(fp"{formal_dir}/lean-toolchain", fp"{workspace}/lean-toolchain")?
  for adapter in ["check-sandbox.xsh", "sandbox.xsh"] {
    let _ = fs.copy_file(fp"{formal_dir}/scripts/{adapter}", fp"{workspace}/{adapter}")?
  }
  for entry in fs.walk(formal_dir, gitignore: false, stat: false, hidden: true)? {
    continue unless entry.name.ends_with(".lean") and entry.name != ".lean"
    let relative = entry.path.relative_to(formal_dir).display()
    continue when relative.split("/")[0] == "scripts"
    let destination = fp"{workspace}/formal/{relative}"
    destination.parent().mkdir()
    let _ = fs.copy_file(entry.path, destination, overwrite: true)?
  }
  Ok()
}

## A shell word that `sh` reads back as exactly `text`.
export pure shell_quote(text: Str) -> Str { "'" + text.replace("'", with: "'\\''") + "'" }

## The executable wrapper that Lake runs as `COMPARATOR_BWRAP`; it runs the workspace copy of
## `check-sandbox.xsh` with `xsh`.
export pure sandbox_wrapper(xsh: Path, adapter: Path, bwrap: Path, limits: LeanLimits) -> Str {
  let fixed = [xsh.display(), adapter.display(), "--", bwrap.display(), limits.threads, limits.stack_size_kb]
  "#!/bin/sh\nexec " + [shell_quote(word) for word in fixed].join(" ") + " \"$@\"\n"
}

# Seconds as Python prints the `float` or `int` limit.
pure seconds_text(milliseconds: Int) -> Str {
  return f"{milliseconds / 1000}" when milliseconds % 1000 == 0
  let fraction = f"{1000 + milliseconds % 1000}".byte_slice(1)
  var trimmed = fraction
  while trimmed.ends_with("0") { trimmed = trimmed.byte_slice(0, length: trimmed.byte_len() - 1) }
  f"{milliseconds / 1000}.{trimmed}"
}

# The address-space limit for the child, in KiB: 8 GiB, or a lower hard limit of this process.
proc address_space_kb() [process, error] -> Result[Int] {
  let hard = process.rlimit("as")?.hard
  let limit = if let ceiling = hard { if ceiling < ADDRESS_SPACE_LIMIT { ceiling } else { ADDRESS_SPACE_LIMIT } } else { ADDRESS_SPACE_LIMIT }
  Ok(limit / 1024)
}

# Copy whatever the group has written, without waiting. Returns true at end of file.
proc relay_ready(reader: Int, output: Int, wait_ms: Int) [net, process, error] -> Result[Bool] {
  let timeout = time.millis(if wait_ms > 0 { wait_ms } else { 0 })
  let ready = unix.poll_fds([{fd: reader, events: ["readable"]}], timeout:)?
  return Ok(false) when ready.is_empty()
  let chunk = unix.read_fd(reader, 65536)?
  return Ok(true) when chunk.is_empty()
  let _ = unix.write_fd(output, chunk)?
  Ok(false)
}

proc remaining_ms(deadline: Int) [time, error] -> Result[Int] { Ok((deadline - time.monotonic()?) / 1000000) }

proc emit(fd: Int, text: Str) [net, process, error] {
  let _ = unix.write_fd(fd, bytes.from_text(text + "\n"))?
  Ok()
}

## Run `argv` as the leader of its own process group with an 8 GiB address-space limit (not on Darwin, which cannot enforce it), its output and
## errors relayed to standard output as they arrive. Returns its exit status, or 124 when it or a descendant that holds its
## output runs past `wall_limit_ms`; the whole group then gets `SIGTERM` and, after 5 seconds, `SIGKILL`.
## `note` names a file that holds `label` while the command runs, for an interruption hook to read.
## Output goes to descriptor `output` and this runner's own errors to `errors`.
export proc run_guarded(argv: List[Str], cwd: Path, environment: Map[Str], label: Str, wall_limit_ms: Int, note: Path? = null, output = 1, errors = 2) [fs, process, net, time, env, error, io] -> Result[Int, Error] {
  let deadline = time.monotonic()? + wall_limit_ms * 1000000
  let search = environment.get("PATH") ?? ""
  let executable = if "/" in argv[0] { fp"{argv[0]}" } else {
    let found = [fp"{directory}/{argv[0]}" for directory in search.split(":") if directory != "" and (fp"{directory}/{argv[0]}".is_file() ?? false)]
    if found.is_empty() {
      emit(errors, f"could not start {label}: [Errno 2] No such file or directory: {quoted(argv[0])}")
      return Ok(2)
    }
    found[0]
  }
  let scratch = fs.tempdir()?
  let fifo = fp"{scratch.host_path()?}/output"
  fs.mkfifo(fifo, 0o600)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer { let _ = unix.close_fd(reader) }
  # Hold a writer until the child has its own, so the reader cannot see end of file before the child starts.
  let holder = unix.open_fd(fifo, write: true, nonblock: true)?
  let limit = address_space_kb()?
  # Darwin refuses a finite RLIMIT_AS below the address space a process already maps (the shared cache
  # alone exceeds 8 GiB), so only the other hosts get the limit.
  let confine = system.uname()?.sysname != "Darwin"
  let script = if confine { "ulimit -v \"$1\" || exit 2; shift; exec \"$@\"" } else { "shift; exec \"$@\"" }
  let limited = ["sh", "-c", script, "check-fresh", f"{limit}", executable.display(), @argv[1..]]
  var child_environment: Map[Bytes] = {}
  for name in environment.keys() { child_environment = child_environment.set(name, bytes.from_text(environment.get(name)?)) }
  let command = process.command_argv("/bin/sh", limited, cwd:, env: child_environment, stdout: fifo, stderr: fifo)
  if let file = note { file.write(label) }
  let started = spawn command
  let _ = unix.close_fd(holder)
  let child = started ?? { |failure|
    emit(errors, f"could not start {label}: {failure.message}")
    return Ok(2)
  }
  var finished = false
  var eof = false
  while !eof and remaining_ms(deadline)? > 0 { eof = relay_ready(reader, output, remaining_ms(deadline)?)? }
  var status = null
  if eof {
    let left = remaining_ms(deadline)?
    if let done = process.wait_timeout([child], time.millis(if left > 0 { left } else { 0 }))? {
      status = done.status
      finished = remaining_ms(deadline)? > 0
    }
  }
  if let file = note { file.write("") }
  if finished {
    if let done = status {
      return Ok(0 - done.signal_number()?) when done.signaled()
      let code = done.exit_code()?
      if code == 0 { emit(output, f"{label} passed") }
      return Ok(code)
    }
  }
  emit(errors, f"{label} exceeded {seconds_text(wall_limit_ms)}s and was terminated")
  let grace = time.monotonic()? + TERM_GRACE_MS * 1000000
  let _ = try { process.kill_group(child.pid, "TERM") }
  var drained = eof
  while !drained and remaining_ms(grace)? > 0 { drained = relay_ready(reader, output, remaining_ms(grace)?)? }
  if status == null {
    let left = remaining_ms(grace)?
    if let done = process.wait_timeout([child], time.millis(if left > 0 { left } else { 0 }))? { status = done.status }
  }
  let _ = try { process.kill_group(child.pid, "KILL") }
  if status == null { let _ = process.wait_timeout([child], time.millis(TERM_GRACE_MS))? }
  let last = time.monotonic()? + TERM_GRACE_MS * 1000000
  while !drained and remaining_ms(last)? > 0 { drained = relay_ready(reader, output, remaining_ms(last)?)? }
  Ok(124)
}

# A Python string representation for the names that `could not start` quotes.
pure quoted(text: Str) -> Str { if "'" in text { "\"" + text + "\"" } else { "'" + text + "'" } }
