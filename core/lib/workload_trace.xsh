##! Linux syscall census for a trusted disposable workload. Only successful
##! calls in the selected families are counted, including child processes.
##! `openat` leaves out files opened with `open`, which musl uses on x86-64.
use lib.workload

enum Call: Str {
  Execve = "execve",
  Openat = "openat",
  Close = "close",
  Read = "read",
  Write = "write",
  Writev = "writev",
}

## Why a trace of a valid plan gave no counts.
export error TraceError = LaunchFailed(message: Str)

const CALLS: List[Call] = [.Execve, .Openat, .Close, .Read, .Write, .Writev]

## Successful calls, including zeroes omitted by the tracer.
export type Counts = {execve: Int, openat: Int, close: Int, read: Int, write: Int, writev: Int}

## Counts from strace's summary and the exit code it returned.
export type Summary = {calls: Counts, exit_code: Int}

## Decode only the calls,name table for this census, including its total.
export pure counts(data: Bytes) -> Result[Counts, Error] {
  guard data.len() <= 1024 else { fail "oversize syscall summary" }
  let lines = data.utf8()?.lines()
  guard lines.len() >= 5 and lines.len() <= CALLS.len() + 4 and lines[0].fields() == ["calls", "syscall"] else {
    fail "missing syscall summary"
  }
  guard lines[1] == "--------- ----------------" and lines[-2] == lines[1] else {
    fail "invalid syscall summary separators"
  }
  var calls = Counts(execve: 0, openat: 0, close: 0, read: 0, write: 0, writev: 0)
  var seen: List[Call] = []
  var total = 0
  for line in lines[2..lines.len() - 2] {
    let fields = line.fields()
    guard fields.len() == 2 else { fail "invalid syscall summary" }
    let named = [call for call in CALLS if f"{call}" == fields[1] and call not in seen]
    guard named.len() == 1 else { fail "invalid syscall summary" }
    let count = fields[0].parse_int() ?? 0
    guard count > 0 and count <= 9223372036854775807 - total else { fail "invalid syscall count" }
    calls = counted(calls, named[0], count)
    seen += named
    total += count
  }
  guard calls.execve > 0 and lines[-1].fields() == [f"{total}", "total"] else {
    fail "incomplete syscall summary"
  }
  calls
}

pure counted(calls: Counts, call: Call, count: Int) -> Counts {
  match call {
    Execve => {...calls, execve: count},
    Openat => {...calls, openat: count},
    Close => {...calls, close: count},
    Read => {...calls, read: count},
    Write => {...calls, write: count},
    Writev => {...calls, writev: count},
  }
}

## Start an owned test command by absolute path with empty input, discarded
## output and a temporary working directory. No sandbox is provided. Requires
## strace with --kill-on-exit. The deadline may be at most ten seconds; a
## program that reaches it fails with an error that implements `Timeout`, and
## one that cannot start with `TraceError.LaunchFailed`.
export proc owned(argv: List[Str], limit: Duration) [fs, process, env, time, error] -> Result[Summary, Error] {
  guard system.uname()?.sysname == "Linux" else { fail "syscall census requires Linux" }
  guard limit > 0s and limit <= 10s else { fail "invalid syscall census deadline" }
  guard !argv.is_empty() and argv[0].starts_with("/") else { fail "expected absolute executable path" }
  let tracer = process.which("strace")?
  tempdir root {
    let report = fp"{root}/summary"
    let work = fp"{root}/work"
    work.mkdir()
    let selected = [f"{call}" for call in CALLS].join(",")
    let command = process.command_argv(tracer, [
      "strace", "--kill-on-exit", "-f", "-qq", "-c", "-U", "calls,name",
      "-e", f"trace={selected}", "-e", "status=successful", "-o", "../summary", "--", @argv,
    ], cwd: work, env_clear: true, env: {LC_ALL: "C"}, timeout: limit,
       stdin: p"/dev/null", stdout: p"/dev/null", stderr: p"/dev/null")
    let run_result = workload.measure_private(command)?
    let file = fs.open_file(report, writable: false)?
    let table = file.read_at(0, 1025)?
    if table.is_empty() { return Err(TraceError.LaunchFailed("the tracer could not start the program")) }
    Summary(counts(table)?, run_result.exit_code)
  }?
}
