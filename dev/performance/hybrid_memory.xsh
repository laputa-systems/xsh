##! Peak-memory gate for a hybrid native-program workload (XSH-741).
##!
##!     xsh dev/performance/hybrid_memory.xsh -- measure BINARY ARGV OUTPUT RESULT [NAME]
##!     xsh dev/performance/hybrid_memory.xsh -- check BASELINE RESULT [TOLERANCE_BPS] [RSS_BPS]
##!     xsh dev/performance/hybrid_memory.xsh -- self-test
##!
##! `measure` runs BINARY with the argument lines of ARGV under
##! `XSH_NATIVE_PROFILE`, capturing the `xsht-native-profile/1` report, and
##! writes RESULT with the child's peak RSS, the report's allocation and
##! copy-on-write totals, the output file's size and SHA-256, and the exit
##! status. The profile counters are deterministic across runs of a fixed
##! program and workload; the peak RSS varies by a few percent with allocator
##! reuse. `check` compares RESULT to BASELINE: the exit status must be 0, the
##! output size and SHA-256 must match, peak live bytes, allocated bytes,
##! allocation count and COW bytes must stay within TOLERANCE_BPS (default 300,
##! i.e. 3 %) above the baseline, and peak RSS within RSS_BPS (default 800,
##! i.e. 8 %). A regression exits 1 and names the metric. `self-test` checks
##! both verdicts without running a workload.

use performance.measure

const SCHEMA = 1
const DEFAULT_TOLERANCE_BPS = 300
const DEFAULT_RSS_BPS = 800

## The profile document's format tag, parsed once where the JSON is read.
export enum Format { Native1 }
## The execution mode the profiler recorded.
export enum Mode { Native, Hybrid }
type ProfileAllocations = {alloc_count: Int, alloc_bytes: Int, live_bytes: Int, peak_live_bytes: Int}
type ProfileCow = {events: Int, items: Int, bytes: Int}
# The profile document as JSON decodes it; `format` and `mode` are parsed into enums at this edge.
type StoredProfile = {format: Str, mode: Str, samples: Int, dropped: Int, allocations: ProfileAllocations, cow: ProfileCow}

## One measured workload result, and the recorded baseline it may be compared to.
export type Memory = {
  schema: Int,
  name: Str,
  status: Int,
  output_bytes: Int,
  output_sha256: Str,
  peak_rss_bytes: Int,
  peak_live_bytes: Int,
  alloc_count: Int,
  alloc_bytes: Int,
  cow_events: Int,
  cow_bytes: Int,
  samples: Int,
  dropped: Int,
}

## What a failed check is about: a closed set, so a test names the same value the check decided.
export enum Check {
  ExitStatus,
  OutputBytes,
  OutputSha256,
  PeakRss,
  PeakLive,
  AllocBytes,
  AllocCount,
  CowBytes,
}

## The readable name of a failed check.
export pure check_name(check: Check) -> Str {
  match check {
    ExitStatus => "exit status"
    OutputBytes => "output bytes"
    OutputSha256 => "output sha256"
    PeakRss => "peak_rss_bytes"
    PeakLive => "peak_live_bytes"
    AllocBytes => "alloc_bytes"
    AllocCount => "alloc_count"
    CowBytes => "cow_bytes"
  }
}

## One failed check: its kind, the observed value (0 for the exit status or
## the digest checks) and the limit or expected value it is compared with.
export type Failure = {check: Check, value: Int, expected: Int, detail: Str}

pure parse_format(text: Str) -> Result[Format, Error] {
  guard text == "xsht-native-profile/1" else { fail f"unexpected native profile format: {text}" }
  Ok(Native1)
}

pure parse_mode(text: Str) -> Result[Mode, Error] {
  if text == "native" { return Ok(Native) }
  if text == "hybrid" { return Ok(Hybrid) }
  fail f"unexpected native profile mode: {text}"
}

pure limit_of(base: Int, tolerance_bps: Int) -> Int {
  base + (base * tolerance_bps + 9999) / 10000
}

## The failures of one comparison: an empty list means the result is within the
## baseline's output identity and tolerances.
export pure compare(baseline: Memory, result: Memory, tolerance_bps: Int, rss_bps: Int) -> Result[List[Failure], Error] {
  guard baseline.schema == SCHEMA and result.schema == SCHEMA else {
    fail f"unsupported result schema: baseline {baseline.schema}, result {result.schema}"
  }
  var failures: List[Failure] = []
  if result.status != 0 {
    failures += [Failure(check: ExitStatus, value: result.status, expected: 0, detail: f"exit status {result.status}")]
  }
  if result.output_bytes != baseline.output_bytes {
    failures += [Failure(check: OutputBytes, value: result.output_bytes, expected: baseline.output_bytes, detail: f"output bytes {result.output_bytes}, baseline {baseline.output_bytes}")]
  }
  if result.output_sha256 != baseline.output_sha256 {
    failures += [Failure(check: OutputSha256, value: 0, expected: 0, detail: f"output sha256 {result.output_sha256}, baseline {baseline.output_sha256}")]
  }
  for reading in readings(result, baseline, tolerance_bps, rss_bps) {
    let limit = limit_of(reading.base, reading.tolerance)
    if reading.value > limit {
      failures += [Failure(check: reading.check, value: reading.value, expected: limit, detail: f"{check_name(reading.check)} {reading.value} exceeds baseline {limit}")]
    }
  }
  Ok(failures)
}

type Reading = {check: Check, value: Int, base: Int, tolerance: Int}

pure readings(result: Memory, baseline: Memory, tolerance_bps: Int, rss_bps: Int) -> List[Reading] {
  [
    {check: PeakRss, value: result.peak_rss_bytes, base: baseline.peak_rss_bytes, tolerance: rss_bps},
    {check: PeakLive, value: result.peak_live_bytes, base: baseline.peak_live_bytes, tolerance: tolerance_bps},
    {check: AllocBytes, value: result.alloc_bytes, base: baseline.alloc_bytes, tolerance: tolerance_bps},
    {check: AllocCount, value: result.alloc_count, base: baseline.alloc_count, tolerance: tolerance_bps},
    {check: CowBytes, value: result.cow_bytes, base: baseline.cow_bytes, tolerance: tolerance_bps},
  ]
}

proc measure_workload(binary: Path, argv: Path, output: Path, result_path: Path, name: Str, scratch: Path) [fs, process, env, time, error, io] {
  guard binary.exists() else { fail f"missing binary: {binary}" }
  guard argv.exists() else { fail f"missing argv file: {argv}" }
  let arguments = argv.read_text()?.lines()? |> where !.is_empty() |> collect
  guard !arguments.is_empty() else { fail f"{argv}: no argument lines" }
  let profile = scratch / "native-profile.json"
  let stdout = scratch / "run.stdout"
  let stderr = scratch / "run.stderr"
  if profile.exists() { profile.remove()? }
  let variables = {XSH_NATIVE_PROFILE: profile.display(), XSH_NATIVE_PROFILE_HZ: "100", XSH_NATIVE_PROFILE_MODE: "hybrid"}
  let command = process.command_argv(
    binary.display(),
    [binary.display(), @arguments],
    cwd: scratch,
    env: variables,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    accept: [code for code in range(256)],
  )
  let measured = time.measure(command)?
  let status = measured.status.shell_code()?
  let diagnostics = stderr.read_bytes()?.utf8() ?? ""
  guard status == 0 else { fail f"{binary} exited {status}: {diagnostics}" }
  guard profile.exists() else { fail f"{binary} wrote no native profile: {diagnostics}" }
  let stored = json.read(profile)?.require(StoredProfile)?
  let format = parse_format(stored.format)?
  assert format == Native1
  let mode = parse_mode(stored.mode)?
  guard output.exists() else { fail f"workload wrote no output file: {output}" }
  let usage = measured.status.usage()?
  let result = Memory(
    schema: SCHEMA,
    name:,
    status:,
    output_bytes: fs.stat(output)?.size,
    output_sha256: measure.sha256_file(output)?,
    peak_rss_bytes: usage.max_rss_bytes,
    peak_live_bytes: stored.allocations.peak_live_bytes,
    alloc_count: stored.allocations.alloc_count,
    alloc_bytes: stored.allocations.alloc_bytes,
    cow_events: stored.cow.events,
    cow_bytes: stored.cow.bytes,
    samples: stored.samples,
    dropped: stored.dropped,
  )
  measure.write_json(result_path, result)?
  print f"{name}: peak_rss={result.peak_rss_bytes} peak_live={result.peak_live_bytes} alloc_bytes={result.alloc_bytes} alloc_count={result.alloc_count} cow_bytes={result.cow_bytes} output={result.output_bytes} B sha256={result.output_sha256}"
}

proc read_result(path: Path) [fs, error] -> Result[Memory, Error] {
  guard path.exists() else { fail f"missing result file: {path}" }
  json.read(path)?.require(Memory)
}

proc check(baseline_path: Path, result_path: Path, tolerance_bps: Int, rss_bps: Int) [fs, error, io] {
  let baseline = read_result(baseline_path)?
  let result = read_result(result_path)?
  let failures = compare(baseline, result, tolerance_bps, rss_bps)?
  guard failures.is_empty() else {
    let details = [failure.detail for failure in failures]
    fail f"{result.name}: memory regression against {baseline_path}: {details.join("; ")}"
  }
  print f"{result.name}: within the baseline (peak_rss={result.peak_rss_bytes} B, tolerance {rss_bps} bps, counters {tolerance_bps} bps)"
}

proc self_test(scratch: Path) [fs, error, io] {
  let baseline = Memory(
    schema: SCHEMA, name: "self-test", status: 0, output_bytes: 4096, output_sha256: "abc",
    peak_rss_bytes: 900000000, peak_live_bytes: 1000000, alloc_count: 500, alloc_bytes: 2000000, cow_events: 10, cow_bytes: 5000, samples: 7, dropped: 0,
  )
  let accepted = Memory(
    schema: SCHEMA, name: "self-test", status: 0, output_bytes: 4096, output_sha256: "abc",
    peak_rss_bytes: 940000000, peak_live_bytes: 1020000, alloc_count: 510, alloc_bytes: 2040000, cow_events: 10, cow_bytes: 5100, samples: 7, dropped: 0,
  )
  let over = Memory(
    schema: SCHEMA, name: "self-test", status: 0, output_bytes: 4096, output_sha256: "abc",
    peak_rss_bytes: 980000000, peak_live_bytes: 1000000, alloc_count: 500, alloc_bytes: 2000000, cow_events: 10, cow_bytes: 5000, samples: 7, dropped: 0,
  )
  let changed = Memory(
    schema: SCHEMA, name: "self-test", status: 0, output_bytes: 4096, output_sha256: "abd",
    peak_rss_bytes: 900000000, peak_live_bytes: 1000000, alloc_count: 500, alloc_bytes: 2000000, cow_events: 10, cow_bytes: 5000, samples: 7, dropped: 0,
  )
  guard (compare(baseline, accepted, DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?).is_empty() else { fail "self-test: a result within tolerance was rejected" }
  let first = compare(baseline, over, DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?
  guard first.len() == 1 and first[0].check == PeakRss else { fail f"self-test: expected one PeakRss failure, got {first.len()}" }
  let second = compare(baseline, changed, DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?
  guard second.len() == 1 and second[0].check == OutputSha256 else { fail f"self-test: expected one OutputSha256 failure, got {second.len()}" }
  measure.write_json(scratch / "baseline.json", baseline)?
  measure.write_json(scratch / "result.json", over)?
  let rejected = match try { check(scratch / "baseline.json", scratch / "result.json", DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?; false } {
    Ok(_) => false,
    Err(_) => true,
  }
  guard rejected else { fail "self-test: check accepted a regression" }
  let bad_format = match try { let _ = parse_format("xsht-native-profile/0")?; false } { Ok(_) => false, Err(_) => true }
  guard bad_format else { fail "self-test: an unknown profile format was accepted" }
  let bad_mode = match try { let _ = parse_mode("interpreted")?; false } { Ok(_) => false, Err(_) => true }
  guard bad_mode else { fail "self-test: an unknown profile mode was accepted" }
  let bad_schema = Memory(schema: 2, name: "self-test", status: 0, output_bytes: 4096, output_sha256: "abc",
    peak_rss_bytes: 900000000, peak_live_bytes: 1000000, alloc_count: 500, alloc_bytes: 2000000, cow_events: 10, cow_bytes: 5000, samples: 7, dropped: 0)
  let wrong_schema = match try { let _ = compare(baseline, bad_schema, DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?; false } { Ok(_) => false, Err(_) => true }
  guard wrong_schema else { fail "self-test: an unsupported schema was accepted" }
  print "self-test: ok"
}

proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {
  let scratch = tempdir created {
    match arguments {
      ["measure", binary, argv, output, result] => {
        measure_workload(fp"{binary}", fp"{argv}", fp"{output}", fp"{result}", fp"{result}".name(), created)?
      }
      ["measure", binary, argv, output, result, name] => {
        measure_workload(fp"{binary}", fp"{argv}", fp"{output}", fp"{result}", name, created)?
      }
      ["check", baseline, result] => check(fp"{baseline}", fp"{result}", DEFAULT_TOLERANCE_BPS, DEFAULT_RSS_BPS)?
      ["check", baseline, result, tolerance] => {
        let tolerance_bps = match tolerance.parse_int() {
          Ok(value) => value,
          Err(_) => { fail f"tolerance is not an integer: {tolerance}" }
        }
        check(fp"{baseline}", fp"{result}", tolerance_bps, DEFAULT_RSS_BPS)?
      }
      ["check", baseline, result, tolerance, rss] => {
        let tolerance_bps = match tolerance.parse_int() {
          Ok(value) => value,
          Err(_) => { fail f"tolerance is not an integer: {tolerance}" }
        }
        let rss_bps = match rss.parse_int() {
          Ok(value) => value,
          Err(_) => { fail f"RSS tolerance is not an integer: {rss}" }
        }
        check(fp"{baseline}", fp"{result}", tolerance_bps, rss_bps)?
      }
      ["self-test"] => self_test(created)?
      else => fail "usage: hybrid_memory.xsh -- measure BINARY ARGV OUTPUT RESULT [NAME] | check BASELINE RESULT [TOLERANCE_BPS] [RSS_BPS] | self-test",
    }
  }
}
