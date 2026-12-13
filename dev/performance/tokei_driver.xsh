##! The driver that the Tokei correctness scenario runs inside its container
##! with the XSH product under test:
##!
##!     XSH tokei_driver.xsh -- XSH SCRIPT PROJECTION TOKEI XSH_REPORT TOKEI_REPORT WORK
##!
##! It checks the Tokei version, writes the XSH report of `SCRIPT --root
##! PROJECTION --json` and the Tokei JSON report of the projection, and prints
##! one JSON object that names the version and both reports. Each command runs
##! with a fixed environment, as the leader of its own process group, within 60
##! seconds, 16 MiB of stdout and 64 KiB of stderr; a command that fails,
##! writes to stderr or passes a bound fails the driver with status 1, and its
##! process group is killed.

const report_limit = 16777216
const stderr_limit = 65536
const deadline_ns = 60000000000
const expected_version = "tokei 14.0.0 compiled with serialization support: json"
const hex_digits = "0123456789abcdef"
const printable = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~"

type PollEntry = {fd: Int, events: List[Str]}

type Observation = {tokei_version: Str, xsh_report: Str, tokei_report: Str}

# A byte as Python's `repr` shows it inside `b'...'`.
pure byte_text(code: Int, quote: Int) -> Str {
  return "\\\\" when code == 92
  return "\\'" when code == 39 and quote == 39
  return "\\n" when code == 10
  return "\\t" when code == 9
  return "\\r" when code == 13
  return printable[code - 32..code - 31] when code >= 32 and code < 127
  "\\x" + hex_digits[code / 16..code / 16 + 1] + hex_digits[code % 16..code % 16 + 1]
}

pure bytes_repr(data: Bytes) -> Str {
  let doubled = data.find(b"'") != null and data.find(b"\"") == null
  let quote = if doubled { 34 } else { 39 }
  let mark = if doubled { "\"" } else { "'" }
  "b" + mark + [byte_text(data.byte_at(index) ?? 0, quote) for index in range(data.len())].join("") + mark
}

# Text in the form Python's `repr` gives it for the usual printable text.
pure text_repr(text: Str) -> Str {
  let doubled = "'" in text and ! ("\"" in text)
  let mark = if doubled { "\"" } else { "'" }
  let escaped = text.replace("\\", with: "\\\\")
    .replace("\n", with: "\\n")
    .replace("\r", with: "\\r")
    .replace("\t", with: "\\t")
  mark + (if doubled { escaped } else { escaped.replace("'", with: "\\'") }) + mark
}

proc drain(fd: Int, buffer: Bytes, limit: Int, failure: Str) [net, process, error] -> Result[Bytes?, Error] {
  let room = limit - buffer.len() + 1
  let chunk = unix.read_fd(fd, if room < 65536 { room } else { 65536 })?
  return Ok(null) when chunk.is_empty()
  guard buffer.len() + chunk.len() <= limit else { fail failure }
  Ok(bytes.concat([buffer, chunk]))
}

# Runs `program ARGUMENTS` with only the fixed environment and returns its
# stdout; writes it to `output` too when one is given.
proc run_child(
  program: Str,
  arguments: List[Str],
  work: Path,
  output: Path? = null,
) [fs, net, process, time, error] -> Result[Bytes, Error] {
  let environment = [
    "PATH=/usr/bin:/bin",
    "LC_ALL=C",
    "LANG=C",
    "TZ=UTC",
    f"HOME={work}",
    f"TMPDIR={work}",
    "RAYON_NUM_THREADS=2",
    "XSH_PREPARED_CACHE=off",
  ]
  let argv = ["env", "-i", @environment, program, @arguments]
  let deadline = time.monotonic()? + deadline_ns
  let scratch = fs.tempdir_in(work)?
  let base = scratch.host_path()?
  let out_path = fp"{base}/stdout"
  let err_path = fp"{base}/stderr"
  fs.mkfifo(out_path, 0o600)
  fs.mkfifo(err_path, 0o600)
  let out_fd = unix.open_fd(out_path, nonblock: true)?
  defer { let _ = unix.close_fd(out_fd) }
  let err_fd = unix.open_fd(err_path, nonblock: true)?
  defer { let _ = unix.close_fd(err_fd) }
  let out_holder = unix.open_fd(out_path, write: true, nonblock: true)?
  let err_holder = unix.open_fd(err_path, write: true, nonblock: true)?
  let started = spawn process.command_argv("env", argv, stdin: p"/dev/null", stdout: out_path, stderr: err_path)
  let _ = unix.close_fd(out_holder)
  let _ = unix.close_fd(err_holder)
  let child = started?
  var settled = false
  defer {
    if ! settled {
      let _ = try { process.kill_group(child.pid, "KILL") }
      let _ = process.wait_timeout([child], 1s)
    }
  }
  let expired = f"command exceeded deadline: {program}"
  var stdout = b""
  var stderr = b""
  var out_open = true
  var err_open = true
  while out_open or err_open {
    let left = deadline - time.monotonic()?
    guard left > 0 else { fail expired }
    let entries: List[PollEntry] = collect {
      yield PollEntry(out_fd, ["readable"]) when out_open
      yield PollEntry(err_fd, ["readable"]) when err_open
    }
    for ready in unix.poll_fds(entries, timeout: time.millis(left / 1000000 + 1))? {
      if ready.fd == out_fd {
        let failure = f"command stdout exceeded its {report_limit}-byte limit: {program}"
        if let more = drain(out_fd, stdout, report_limit, failure)? { stdout = more } else { out_open = false }
      } else {
        let failure = f"command stderr exceeded its {stderr_limit}-byte limit: {program}"
        if let more = drain(err_fd, stderr, stderr_limit, failure)? { stderr = more } else { err_open = false }
      }
    }
  }

  let left = deadline - time.monotonic()?
  guard left > 0 else { fail expired }
  guard let done = process.wait_timeout([child], time.millis(left / 1000000 + 1))? else { fail expired }
  settled = true
  let code = if done.status.signaled() { 0 - done.status.signal_number()? } else { done.status.exit_code()? }
  guard code == 0 and stderr.is_empty() else {
    fail f"command failed: {program} status={code} stderr={bytes_repr(stderr)}"
  }
  if let file = output { file.write(stdout) }
  Ok(stdout)
}

proc observe(arguments: List[Str]) [fs, net, process, time, error, io] {
  guard arguments.len() == 7 else {
    fail "usage: tokei_driver.xsh XSH SCRIPT PROJECTION TOKEI XSH_REPORT TOKEI_REPORT WORK"
  }
  let xsh = arguments[0]
  let script = arguments[1]
  let projection = arguments[2]
  let tokei = arguments[3]
  let xsh_report = arguments[4]
  let tokei_report = arguments[5]
  let work = fp"{arguments[6]}"
  let version = run_child(tokei, ["--version"], work)?.utf8()?.trim()
  guard version == expected_version else { fail f"unexpected Tokei version: {text_repr(version)}" }
  let _ = run_child(xsh, [script, "--root", projection, "--json"], work, output: fp"{xsh_report}")?
  let _ = run_child(
    tokei,
    ["--output", "json", "--types", "Rust", "--no-ignore", projection],
    work,
    output: fp"{tokei_report}",
  )?
  print (json.encode(Observation(tokei_version: version, xsh_report:, tokei_report:))?)
}

proc main(...arguments: List[Str]) [fs, net, process, time, error, io] {
  match observe(arguments) {
    Ok(_) => {}
    Err(failure) => {
      eprint $failure.message
      exit 1
    }
  }
}
