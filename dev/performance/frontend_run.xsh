##! The owned runner of the frontend diagnostic scenario.
##!
##! `invoke` runs one command the way `dev/performance/consolidation_harness.xsh` does: in a
##! working directory, with exactly the environment it is given, as the leader
##! of its own process group, within a timeout. It captures both outputs and
##! the exit status, kills whatever is left of the group, and reports as
##! `effects` how the working directory changed. Under the native lease, the
##! lease is quarantined from just before the launch until the group's cleanup
##! is proven, so a run that dies in between stops the next one.
##!
##! `check_frontend` runs the edit-tier frontend cases and `run_main` holds the
##! command line, the lease and the exit statuses of
##! `dev/performance/frontend_scenario.xsh`.

use leases
use performance.frontend_cases as cases
use performance.inference_measurement as measurement

## The label every outcome line starts with.
export const LABEL = "frontend diagnostic"

# The program name of the usage text: the entry script, where the Python
# entry printed `frontend_scenario.py`.
const PROGRAM = "frontend_scenario.xsh"

const USAGE = "usage: frontend_scenario.xsh [-h] --xsh XSH --xsht XSHT --scratch SCRATCH"

## The marker detail of a launch under the native lease.
export const LAUNCH_DETAIL = "frontend diagnostic process launch"

# How long the runner waits for a killed group's leader before it gives up.
const CLEANUP_WAIT = 5s

# How long one wait for the child lasts. A signal hook runs only once a wait
# returns, so the runner waits in slices to stay cancellable.
const WAIT_SLICE = 50ms

## Why a frontend run did not pass. `Failure` is a check that failed: the run
## exits 1. `CleanupUnresolved` is a process whose cleanup could not be proven,
## with its status when one was observed.
export error FrontendError = Failure(message: Str) | CleanupUnresolved(message: Str, child_status: Int?)

## Python's `repr` of a string.
export pure str_repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var escaped = text.replace("\\", with: "\\\\").replace("\n", with: "\\n").replace("\r", with: "\\r").replace("\t", with: "\\t")
  if quote == "'" { escaped = escaped.replace("'", with: "\\'") }
  quote + escaped + quote
}

## Python's `repr` of a list of strings.
export pure argv_repr(argv: List[Str]) -> Str {
  "[" + [str_repr(word) for word in argv].join(", ") + "]"
}

# The kind, permission bits and content or target of every entry below
# `root`, by relative path.
proc snapshot(root: Path) [fs, error] -> Result[Map[Str]] {
  var result: Map[Str] = {}
  for entry in fs.walk(root, gitignore: false, hidden: true)? {
    let relative = entry.path.relative_to(root).display()
    continue when relative == "." or relative == ""
    let mode = f"{entry.mode % 4096}"
    result[relative] = match entry.kind {
      "symlink" => f"link {mode} {entry.path.readlink()?.display()}"
      "dir" => f"dir {mode}"
      "file" => f"file {mode} {hash.sha256(entry.path)?.hex()}"
      else => { fail f"unsupported fixture kind: {entry.path}" }
    }
  }

  Ok(result)
}

## The entries that differ between two snapshots, each as `BEFORE -> AFTER`.
export pure changes(before: Map[Str], after: Map[Str]) -> Map[Str] {
  var result: Map[Str] = {}
  var names = before.keys()
  names += after.keys() |> where { |name| name not in before.keys() }
  for name in names {
    let old = before.get(name) ?? "absent"
    let new = after.get(name) ?? "absent"
    if old != new { result[name] = f"{old} -> {new}" }
  }

  result
}

# The identity of the cleanup marker that a launch published.
type Quarantine = {lease_file: Path, marker: Path, dev: Int, ino: Int}

# Publishes the cleanup quarantine of the native lease before a launch.
proc prepare_cleanup_unresolved(lease_file: Path, detail: Str) [fs, error] -> Result[Quarantine] {
  leases.mark_cleanup_unresolved(leases.NativeLease(lease_file, []), detail)
  let marker = leases.marker_path(lease_file)
  let info = fs.stat(marker, follow_symlinks: false)?
  Ok(Quarantine(lease_file:, marker:, dev: info.dev, ino: info.ino))
}

# Lifts the quarantine after the launched group's cleanup was proven: clears
# the lease file, then removes the marker it published. A marker that changed
# meanwhile stays, and so does the quarantine.
proc resolve_cleanup_unresolved(held: Quarantine) [fs, error] {
  let info = fs.stat(held.marker, follow_symlinks: false)?
  if info.kind != "file" or info.dev != held.dev or info.ino != held.ino {
    fail "cleanup marker identity changed before resolution"
  }

  let lease = fs.stat(held.lease_file, follow_symlinks: false)?
  guard lease.kind == "file" else { fail f"unsafe lease path: {held.lease_file}" }
  held.lease_file.truncate(0)
  fs.sync_path(held.lease_file)
  match held.marker.remove(missing_ok: false) {
    Ok(_) => {}
    Err(failure) => {
      # Restore the lease sentinel so the quarantine stays whole.
      let message = bytes.from_text(f"{leases.UNRESOLVED_PREFIX} util-linux {LAUNCH_DETAIL}\n")
      let _ = try { bytes.write_at(held.lease_file, 0, message, regular: true)? }
      return Err(failure)
    }
  }

  fs.sync_path(held.marker.parent())
}

# Whether no process of group `pgid` is left, zombies included, within the
# cleanup wait.
proc group_gone(pgid: Int) [process, time, error] -> Result[Bool] {
  let deadline = time.monotonic()? + 5000000000
  while time.monotonic()? < deadline {
    match process.kill_group(pgid, "0") {
      Ok(_) => time.sleep(10ms)
      Err(failure) => return Ok((failure.errno ?? 0) == 3)
    }
  }

  Ok(false)
}

# The executable file that `program` names, searched on `search` when it has
# no slash, or null.
proc executable(program: Str, search: Str) [fs, error] -> Result[Path?] {
  let candidates = if "/" in program { [fp"{program}"] } else {
    [fp"{directory}/{program}" for directory in search.split(":") if directory != ""]
  }
  for candidate in candidates {
    if leases.entry_kind(candidate, follow: true)? == "file" and fs.stat(candidate)?.mode / 64 % 2 == 1 {
      return Ok(candidate)
    }
  }

  Ok(null)
}

# The status Python's `Popen.returncode` reports: the exit code, or the
# negated signal number.
proc return_code(status: Status) [error] -> Result[Int] {
  if status.signaled() { Ok(0 - status.signal_number()?) } else { status.exit_code() }
}

## Runs `argv` in `cwd` with exactly `environment` and no input, as the
## leader of its own process group, for at most `timeout_seconds`. The group
## is killed afterwards. With `lease_file`, the native lease is quarantined
## from just before the launch until the group's cleanup is proven.
export proc invoke(argv: List[Str], cwd: Path, environment: Map[Str], timeout_seconds: Int, lease_file: Path? = null) [fs, process, time, error] -> Result[measurement.ProcessRow, Error] {
  # `env` would report a missing program as status 127; Python's `Popen`
  # failed to launch it.
  guard executable(argv[0], environment.get("PATH") ?? "")? != null else {
    fail f"[Errno 2] No such file or directory: {str_repr(argv[0])}"
  }

  let before = snapshot(cwd)?
  let capture = fs.tempdir()?
  let stdout_path = fp"{capture.host_path()?}/stdout"
  let stderr_path = fp"{capture.host_path()?}/stderr"
  let assignments = [f"{key}={value}" for {key, value} in environment]
  # `env -i` gives the child exactly `environment`; an XSH `env` only adds.
  let command = process.command_argv("env", ["env", "-i", @assignments, @argv], cwd:, stdin: b"", stdout: stdout_path, stderr: stderr_path)
  var quarantine: Quarantine? = null
  if let file = lease_file { quarantine = prepare_cleanup_unresolved(file, LAUNCH_DETAIL)? }
  let started = spawn command
  let child = started ?? { |failure|
    if let held = quarantine { resolve_cleanup_unresolved(held) }
    return Err(failure)
  }
  var finished = false
  # An interruption ends the run here. The runtime has stopped the child by
  # then; the group is killed, and the quarantine is lifted only once no
  # member of the group is left.
  defer {
    if !finished {
      let _ = try { process.kill_group(child.pid, "KILL") }
      let _ = try { process.wait_timeout([child], 10ms)? }
      if group_gone(child.pid) ?? false {
        if let held = quarantine { let _ = try { resolve_cleanup_unresolved(held) } }
      }
    }
  }

  let deadline = time.monotonic()? + timeout_seconds * 1000000000
  var waited = process.wait_timeout([child], WAIT_SLICE)?
  while waited == null and time.monotonic()? < deadline {
    waited = process.wait_timeout([child], WAIT_SLICE)?
  }

  let timed_out = waited == null
  var problem = null
  match process.kill_group(child.pid, "KILL") {
    Ok(_) => {}
    Err(failure) => { if (failure.errno ?? 0) != 3 { problem = failure.message } }
  }

  var status = null
  if let done = waited {
    status = return_code(done.status)?
  } else if let done = process.wait_timeout([child], CLEANUP_WAIT)? {
    status = return_code(done.status)?
  } else {
    problem = problem ?? "the killed process group leader did not exit"
  }

  if problem == null {
    if let held = quarantine {
      match resolve_cleanup_unresolved(held) {
        Ok(_) => {}
        Err(failure) => problem = failure.message
      }
    }
  }

  finished = true
  let stdout = stdout_path.read_bytes() ?? b""
  let stderr = stderr_path.read_bytes() ?? b""
  if let cause = problem {
    return Err(FrontendError.CleanupUnresolved(
      f"process-group cleanup unresolved for {child.pid}; status={status ?? -1}; stdout={measurement.bytes_repr(stdout)}; stderr={measurement.bytes_repr(stderr)}: {cause}",
      child_status: status))
  }

  Ok(measurement.ProcessRow(status:, timed_out:, stdout:, stderr:, effects: changes(before, snapshot(cwd)?)))
}

## The frontend sampler's run: `invoke` under the lease of `state`, which
## must complete with status 0, no errors, no effects and, when `state` names
## one, exactly the expected output.
export proc sample(state: measurement.SamplerState, argv: List[Str], cwd: Path, environment: Map[Str], timeout_seconds: Int) [fs, process, time, error] -> Result[measurement.ProcessRow, Error] {
  let row = invoke(argv, cwd, environment, timeout_seconds, lease_file: state.lease_file)?
  checked_row(state, argv, row)
}

## Checks one sampled row as the frontend sampler requires.
export proc checked_row(state: measurement.SamplerState, argv: List[Str], row: measurement.ProcessRow) [error] -> Result[measurement.ProcessRow, Error] {
  guard let status = row.status else { fail "frontend diagnostic did not report a child status" }
  if row.timed_out { fail "frontend diagnostic timed out before completion" }
  if status != 0 {
    let shown = measurement.bytes_repr(row.stderr[0..if row.stderr.len() < 4096 { row.stderr.len() } else { 4096 }])
    return Err(FrontendError.Failure(f"frontend diagnostic failed: argv={argv_repr(argv)} status={status} stderr={shown}"))
  }

  if !row.effects.is_empty() or !row.stderr.is_empty() {
    return Err(FrontendError.Failure("frontend diagnostic emitted errors or left effects"))
  }

  if let expected = state.expected_stdout {
    guard row.stdout == expected else {
      return Err(FrontendError.Failure("frontend diagnostic output differs from the oracle"))
    }
  }

  Ok(row)
}

## The frontend sampler under the native lease file `lease_file`.
export pure frontend_sampler(lease_file: Path?) -> measurement.Sampler {
  measurement.Sampler(sample, measurement.SamplerState(lease_file:, expected_stdout: null))
}

# Whether `file` is absolute, names itself after resolution and has `kind`.
proc canonical(file: Path, kind: Str) [fs, error] -> Bool {
  return false when !file.starts_with(p"/")
  let resolved = file.resolve() ?? fp"/"
  resolved == file and (leases.entry_kind(file, follow: true) ?? null) == kind
}

## Runs the edit-tier frontend cases with `sampler` in a fresh directory below
## `scratch` and returns how many passed.
export proc check_frontend(xsh: Path, xsht: Path, scratch: Path, sampler: measurement.Sampler) [fs, process, time, error] -> Result[Int, Error] {
  for product in [xsh, xsht] {
    guard canonical(product, "file") else { fail "frontend products must be absolute regular files" }
  }

  if !canonical(scratch, "dir") { fail "frontend scratch must be an existing absolute directory" }
  let unique = fs.temp_sibling(fp"{scratch}/frontend-scenario")?.name()
  let work = fp"{scratch}/frontend-scenario-{unique.split(".")[2]}"
  work.mkdir(parents: false)
  defer { let _ = work.remove() }
  let sources = cases.prepare_cases("edit", fp"{work}/sources")?
  let run_sample = sampler.invoke
  let selected = cases.representatives("edit")?
  for workload in selected {
    let directories = sources.get(workload.name)?
    cases.validate_sources(workload, directories)
    var frontend: Map[measurement.ProcessRow] = {}
    var runtime: Map[measurement.ProcessRow] = {}
    var phases: Map[measurement.PhaseDiagnostic] = {}
    for variant in measurement.VARIANTS {
      let source = directories.get(variant)?
      let entry = fp"{source}/{workload.entry}"
      let environment = measurement.environment_for(source)?
      frontend[variant] = run_sample(sampler.state, [xsht.display(), "frontend-stats", "--json", entry.display()], source, environment, 60)?
      let ran = run_sample(sampler.state, [xsh.display(), entry.display()], source, environment, 60)?
      if ran.stdout != workload.expected_stdout {
        return Err(FrontendError.Failure(f"{workload.name} {variant} runtime output differs from the oracle"))
      }

      runtime[variant] = ran
      let checking = measurement.Sampler(run_sample, {...sampler.state, expected_stdout: workload.expected_stdout})
      phases[variant] = measurement.collect_runtime_phase_diagnostic(xsht, entry, fp"{work}/{workload.name}-{variant}.json",
        checking, environment, workload.expected_stdout)?
    }

    let _ = cases.validate_case_evidence(workload, directories:, frontend_rows: frontend, runtime_rows: runtime,
      phase_diagnostics: phases)?
  }

  Ok(selected.len())
}

## The parsed command line, or the usage error to print.
export type Request = {xsh: Path, xsht: Path, scratch: Path}

# `text` as Python's `PurePosixPath` normalizes it: without empty or `.`
# components and without a trailing slash.
pure normalized(text: Str) -> Path {
  let parts = text.split("/") |> where . != "" and . != "."
  let joined = parts.join("/")
  if text.starts_with("/") { fp"/{joined}" } else if joined == "" { fp"." } else { fp"{joined}" }
}

# The option that `word` names, exactly or as an unambiguous prefix; an
# ambiguous prefix fails with argparse's wording.
proc option_for(word: Str) [error] -> Result[Str?] {
  let name = word.split("=")[0]
  return Ok(name) when name in ["--xsh", "--xsht", "--scratch"]
  let matches = ["--xsh", "--xsht", "--scratch"] |> where .starts_with(name)
  return Ok(null) when matches.is_empty() or !name.starts_with("--") or name.byte_len() < 3
  if matches.len() > 1 {
    fail f"ambiguous option: {name} could match {matches.join(", ")}"
  }

  Ok(matches[0])
}

## Parses the arguments as the Python entry's `argparse` parser did. A usage
## error fails with the text to print on standard error; `-h` fails with the
## help text, prefixed `help:`.
export proc parse_request(argv: List[Str]) [error] -> Result[Request, Error] {
  var values: Map[Str] = {}
  var extra = []
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if word == "-h" or (word.starts_with("--h") and "--help".starts_with(word)) {
      fail "help:" + USAGE + "\n\noptions:\n  -h, --help         show this help message and exit\n  --xsh XSH\n  --xsht XSHT\n  --scratch SCRATCH"
    }

    if word == "--" {
      # Python's argparse reports the terminator with what follows it.
      extra += argv[index - 1..]
      break
    }

    let option = option_for(word) ?? { |failure| fail f"{USAGE}\n{PROGRAM}: error: {failure.message}\n" }
    guard let name = option else {
      extra += [word]
      continue
    }
    if let at = word.find("=") {
      values[name] = word.byte_slice(at + 1)
    } else if index < argv.len() and !(argv[index].starts_with("-") and argv[index] != "-") {
      values[name] = argv[index]
      index += 1
    } else {
      fail f"{USAGE}\n{PROGRAM}: error: argument {name}: expected one argument\n"
    }

  }

  let missing = ["--xsh", "--xsht", "--scratch"] |> where { |name| name not in values.keys() }
  if !missing.is_empty() {
    fail f"{USAGE}\n{PROGRAM}: error: the following arguments are required: {missing.join(", ")}\n"
  }

  if !extra.is_empty() {
    fail f"{USAGE}\n{PROGRAM}: error: unrecognized arguments: {extra.join(" ")}\n"
  }

  Ok(Request(xsh: normalized(values.get("--xsh")?), xsht: normalized(values.get("--xsht")?), scratch: normalized(values.get("--scratch")?)))
}

## Runs the scenario for the checkout at `root` and prints its outcome line.
## Returns 0 when it passed, 1 when a check failed, 2 when it could not
## complete or the command line was refused.
export proc run_main(root: Path, argv: List[Str]) [fs, process, time, io, error] -> Result[Int, Error] {
  let request = parse_request(argv) ?? { |failure|
    if failure.message.starts_with("help:") {
      print (failure.message.byte_slice(5))
      return Ok(0)
    }

    io.write_stderr(failure.message)
    return Ok(2)
  }
  let lease = leases.native_lease(root) ?? { |failure|
    print f"{LABEL} incomplete: {failure.message}"
    return Ok(2)
  }
  let outcome = check_frontend(request.xsh, request.xsht, request.scratch, frontend_sampler(lease.native))
  let status = match outcome {
    Ok(count) => {
      print f"{LABEL} passed; {count} workloads; disposal execution and scaling unqualified"
      0
    }
    Err(FrontendError.Failure {message}) => {
      print f"{LABEL} failed: {message}"
      1
    }
    Err(FrontendError.CleanupUnresolved {message, child_status}) => {
      let failed = if let code = child_status { code > 0 or (code < 0 and code != -9) } else { false }
      print f"{LABEL} {if failed { "failed" } else { "incomplete" }}: {message}"
      if failed { 1 } else { 2 }
    }
    Err(failure) => {
      print f"{LABEL} incomplete: {failure.message}"
      2
    }
  }
  # The lease is held until the outcome is known.
  let _ = lease.locks.len()
  Ok(status)
}
