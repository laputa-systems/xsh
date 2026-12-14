##! The core trace diagnostic: runs one core workload under `xsht trace
##! --syscalls` and checks its output, its cleanup and its helper trace.
##!
##! This is the port of `core_trace.py`. The entry
##! `dev/performance/core_trace.xsh -- --xsht XSHT --scratch DIR [--case NAME]`
##! parses the command line with `parse_request`, takes the native campaign
##! lease through `owned_case.execute` and calls `detail` with it. The case
##! must print exactly the workload's expected stdout, nothing on stderr and
##! leave its working directory alone; its trace must show every helper (a
##! pipeline segment, a spawned child or a run) complete, as many as the
##! workload starts. The verdict is `LABEL passed; N completed helpers; M
##! syscalls observed`.
##!
##! `xsht trace --syscalls` works only on Linux, and `owned_case.execute`
##! reports any other host as incomplete before it takes the lease. `check_case`
##! itself does not look at the host, so a native test can run it with a fake
##! `xsht` that writes a trace.

use leases
use performance.cli_options as options
use performance.core_cases as cases
use performance.frontend_run as frontend
use performance.inference_measurement as measurement
use performance.owned_case
use performance.results
use performance.workloads as traces

## The label every outcome line starts with.
export const LABEL = "core trace correctness"

## The cases the diagnostic accepts, the first one by default.
export const CASE_NAMES = [
  "core-pipeline-small",
  "core-pipeline-medium",
  "core-pipeline-large",
  "core-sort-small",
  "core-wc-small",
  "core-wc-medium",
  "core-awk-small",
  "core-traversal-small",
  "core-traversal-medium",
  "core-traversal-large",
  "core-spawn-small",
  "core-spawn-medium",
  "core-spawn-large",
  "core-json-small",
]

## The program name of the usage text.
export const PROGRAM = "core_trace.xsh"

## The usage text that precedes every usage error.
export const USAGE = "usage: core_trace.xsh [-h] --xsht XSHT --scratch SCRATCH\n                      [--case {core-pipeline-small,core-pipeline-medium,core-pipeline-large,core-sort-small,core-wc-small,core-wc-medium,core-awk-small,core-traversal-small,core-traversal-medium,core-traversal-large,core-spawn-small,core-spawn-medium,core-spawn-large,core-json-small}]\n"

## The text of `--help`.
export const HELP = USAGE + "\noptions:\n  -h, --help            show this help message and exit\n  --xsht XSHT\n  --scratch SCRATCH\n  --case {core-pipeline-small,core-pipeline-medium,core-pipeline-large,core-sort-small,core-wc-small,core-wc-medium,core-awk-small,core-traversal-small,core-traversal-medium,core-traversal-large,core-spawn-small,core-spawn-medium,core-spawn-large,core-json-small}\n"

## The traced product, the scratch directory below which the case works and
## the case to run.
export type Request = {xsht: Path, scratch: Path, case: Str}

# How long the traced child may run.
const TIMEOUT_SECONDS = 60

# How much of the child's stderr a failure reports.
const STDERR_LIMIT = 4096

## The command line, as `argparse` read it. A failure is a `Refusal`: `Help`
## or `Invalid` with the message that follows `core_trace.xsh: error: `.
export pure parse_request(argv: List[Str]) -> Result[Request, Error] {
  let specification = [
    options.single("--xsht", required: true),
    options.single("--scratch", required: true),
    options.choice("--case", CASE_NAMES),
  ]
  let values = options.parse(specification, argv)?
  Ok(
    Request(
      xsht: options.normalized(options.last(values, "--xsht") ?? ""),
      scratch: options.normalized(options.last(values, "--scratch") ?? ""),
      case: options.last(values, "--case") ?? CASE_NAMES[0],
    ),
  )
}

# Whether `file` is absolute, names itself after resolution and has `kind`.
proc canonical(file: Path, kind: Str) [fs, error] -> Result[Bool, Error] {
  return Ok(false) unless file.starts_with(p"/")
  let resolved = file.resolve() ?? fp"/"
  Ok(resolved == file and (leases.entry_kind(file, follow: true) ?? null) == kind)
}

# The stderr text a failure shows: Python's `repr` of its first bytes.
pure shown(stderr: Bytes) -> Str {
  measurement.bytes_repr(stderr.slice(0, length: if stderr.len() < STDERR_LIMIT { stderr.len() } else { STDERR_LIMIT }))
}

# The script and arguments of `case` as `xsht trace` takes them.
pure script_words(case: cases.Workload) -> List[Str] {
  let tail = if case.arguments.is_empty() { [] } else { ["--", @case.arguments] }
  [case.script.display(), @tail]
}

# Runs the traced command under the lease file and gives its row. A child
# whose cleanup is unproven is a case-level cleanup error.
proc traced_run(
  command: List[Str],
  execution: Path,
  lease_file: Path?,
  timeout_seconds: Int,
) [fs, process, time, error] -> Result[measurement.ProcessRow, Error] {
  let environment: Map[Str] = {
    PATH: "/usr/bin:/bin",
    LC_ALL: "C",
    LANG: "C",
    TZ: "UTC",
    HOME: execution.display(),
    TMPDIR: execution.display(),
  }
  match frontend.invoke(command, execution, environment, timeout_seconds, lease_file:) {
    Ok(row) => Ok(row)
    Err(frontend.FrontendError.CleanupUnresolved {message, child_status}) => Err(
      owned_case.WorkloadError.ProcessCleanupUnresolved(message, child_status:),
    )
    Err(failure) => Err(failure)
  }
}

## Runs `name` under `xsht trace --syscalls` below `scratch`, with the scripts
## of the checkout `source_root`, and returns the reconciled trace: its
## syscall count and the helpers it completed. `lease_file` is the native
## lease to quarantine around the launch, or null. The child gets
## `timeout_seconds` (one minute by default). Wrong output or a wrong
## helper count is `WorkloadFailure`; a malformed trace or a refused request
## is a plain failure, which `owned_case` calls incomplete.
export proc check_case(
  xsht: Path,
  scratch: Path,
  lease_file: Path?,
  name: Str,
  source_root: Path,
  timeout_seconds = TIMEOUT_SECONDS,
) [fs, net, process, time, error] -> Result[traces.TraceCounts, Error] {
  guard name in CASE_NAMES else { fail "unknown core trace workload" }
  guard canonical(xsht, "file") else { fail "pipeline XSHT product must be an absolute regular file" }
  guard canonical(scratch, "dir") else { fail "pipeline scratch must be an existing absolute directory" }
  let pid = process.current_pid()?
  let measured = tempdir directory at fp"{scratch}/core-trace-{pid}" {
    let work = directory.resolve()?
    let fixtures = fp"{work}/fixtures"
    let execution = fp"{work}/execution"
    fixtures.mkdir()
    execution.mkdir()
    let case = cases.prepare_case(name, fixtures:, source_root:)?
    let trace = fp"{work}/trace.jsonl"
    let command = [
      xsht.display(),
      "trace",
      "--syscalls",
      "--trace-format",
      "jsonl",
      "--trace-file",
      trace.display(),
      @script_words(case),
    ]
    let row = traced_run(command, execution, lease_file, timeout_seconds)?
    guard let status = row.status else { fail "core trace did not report a child status" }
    if row.timed_out { fail "core trace timed out before completion" }
    if status != 0 {
      return Err(
        owned_case.WorkloadError.WorkloadFailure(f"core trace failed: status={status} timeout=False stderr={shown(row.stderr)}"),
      )
    }

    if ! row.effects.is_empty() or row.stdout != case.expected_stdout or ! row.stderr.is_empty() {
      return Err(
        owned_case.WorkloadError.WorkloadFailure(f"core output or cleanup differs from the oracle: stderr={shown(row.stderr)}"),
      )
    }

    cases.validate_case(case, fixtures:, source_root:)
    let records = results.trace_records(trace)?
    let counts = if name.starts_with("core-pipeline-") {
      let pipelines = cases.work_counts(case)?.get("completed_pipelines") ?? 0
      traces.trace_counts(records, expected_pipeline_segments: [2 for _ in range(pipelines)])?
    } else {
      traces.trace_counts(records)?
    }
    if counts.subprocesses != case.expected_subprocesses {
      return Err(owned_case.WorkloadError.WorkloadFailure("core helper count differs from the workload"))
    }

    counts
  }?
  Ok(measured)
}

## The detail that follows `LABEL passed; `: what `check_case` observed for the
## request, under the native lease whose file is `lease.native`. The scripts
## are those of the checkout `root`.
export proc detail(
  request: Request,
  root: Path,
  lease: leases.NativeLease,
) [fs, net, process, env, time, error, io] -> Result[Str, Error] {
  let counts = check_case(request.xsht, request.scratch, lease.native, request.case, root)?
  Ok(f"{counts.subprocesses} completed helpers; {counts.syscalls} syscalls observed")
}
