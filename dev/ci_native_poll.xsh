##! Times already-built matched static native polling products, never compilation.
use performance.measure

const UNSET = ["XSH_NATIVE_TEST_DISPATCH", "XSH_INTERNAL_TEST_FORCE_FRAMES", "XSH_PREPARED_CACHE_RECEIPT", "XSH_COVERAGE_TRACE_DIR", "XSH_COVERAGE_COUNTED_V1_DIR", "XSH_MODULE_PATH"]
const X86_TARGET = "x86_64-unknown-linux-musl"
const ARM_TARGET = "aarch64-unknown-linux-musl"
const ENVIRONMENT: Map[Str] = {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}

## One measured process, with the selected product label.
export type Sample = {product: Str, wall_ns: Int, user_ns: Int, system_ns: Int}
## One fixed-order A/B or A/A pair.
export type Pair = {round: Int, kind: Str, first: Sample, second: Sample}
## Relative improvements and noise in parts per million.
export type Assessment = {cpu_ab_min_ppm: Int, cpu_ab_median_ppm: Float, cpu_aa_max_ppm: Int, wall_ab_min_ppm: Int, wall_ab_median_ppm: Float, wall_aa_max_ppm: Int, gain: Bool, no_regression: Bool}

pure cpu_time(sample: Sample) -> Int { sample.user_ns + sample.system_ns }

pure improvement(first: Int, second: Int) -> Result[Int, Error] {
  guard first > 0 and second > 0 and first < 900000000000 and second < 900000000000 else {
    fail "timing sample must be positive, bounded and nonzero"
  }
  Ok((first - second) * 1000000 / first)
}

pure magnitude(value: Int) -> Int { if value < 0 { -value } else { value } }

## Every AB gain must beat the largest observed AA difference on CPU and wall.
## The interpreter control must not have a median loss beyond its own AA noise.
export pure assess(rows: List[Pair]) -> Result[Assessment, Error] {
  guard rows.len() == 14 else { fail "expected exactly seven AB and seven AA pairs" }
  var cpu_ab = []
  var cpu_aa = []
  var wall_ab = []
  var wall_aa = []
  for round in range(7) {
    let ab = [row for row in rows if row.round == round and row.kind == "ab"]
    let aa = [row for row in rows if row.round == round and row.kind == "aa"]
    guard ab.len() == 1 and aa.len() == 1 else { fail "missing or duplicate fixed pair" }
    let pair = ab[0]
    guard [pair.first.product, pair.second.product] in [["base", "candidate"], ["candidate", "base"]] else {
      fail "invalid AB product identities"
    }
    let baseline = if pair.first.product == "base" { pair.first } else { pair.second }
    let candidate = if pair.first.product == "candidate" { pair.first } else { pair.second }
    let control = aa[0]
    guard control.first.product == "base" and control.second.product == "base" else { fail "AA must use the same baseline" }
    cpu_ab += [improvement(cpu_time(baseline), cpu_time(candidate))?]
    wall_ab += [improvement(baseline.wall_ns, candidate.wall_ns)?]
    cpu_aa += [magnitude(improvement(cpu_time(control.first), cpu_time(control.second))?)]
    wall_aa += [magnitude(improvement(control.first.wall_ns, control.second.wall_ns)?)]
  }
  let cpu_gains = cpu_ab |> sort
  let wall_gains = wall_ab |> sort
  let cpu_controls = cpu_aa |> sort
  let wall_controls = wall_aa |> sort
  let cpu_min = cpu_gains[0]
  let wall_min = wall_gains[0]
  let cpu_noise = cpu_controls[-1]
  let wall_noise = wall_controls[-1]
  let cpu_median = measure.median(cpu_ab)?
  let wall_median = measure.median(wall_ab)?
  Ok(Assessment(
    cpu_ab_min_ppm: cpu_min, cpu_ab_median_ppm: cpu_median, cpu_aa_max_ppm: cpu_noise,
    wall_ab_min_ppm: wall_min, wall_ab_median_ppm: wall_median, wall_aa_max_ppm: wall_noise,
    gain: cpu_min > cpu_noise and wall_min > wall_noise,
    no_regression: cpu_median >= -cpu_noise.float() and wall_median >= -wall_noise.float(),
  ))
}

proc checked(binary: Path, fixture: Path, mode: Str, compiled: Bool, witness: Bool, work: Path) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  let argv = if compiled { [binary.display(), mode] } else { [binary.display(), fixture.display(), "--", mode] }
  var overlay = ENVIRONMENT
  if witness { overlay["XSH_NATIVE_TEST_DISPATCH"] = "1" }
  let unset = if witness { UNSET |> where . != "XSH_NATIVE_TEST_DISPATCH" |> collect } else { UNSET }
  let observed = measure.launch(argv, work, overlay, unset, 180s, work)?
  let expected = if mode == "short" { b"8\n" } else if mode == "control" { b"200000\n" } else { b"20000000\n" }
  guard observed.status == 0 and observed.stdout == expected else {
    fail f"{binary}/{mode}: wrong exit or output"
  }
  if witness {
    let lines = (observed.stderr as Str).lines() |> where . != "" |> collect
    guard lines.len() == 1 and lines[0].starts_with("xsh-native-dispatch\t") and
      (lines[0].ends_with("\tpolling_spin") or lines[0].ends_with(".polling_spin")) else {
      fail f"{binary}/{mode}: missing actual native polling loop dispatch"
    }
  } else {
    guard observed.stderr.is_empty() else { fail f"{binary}/{mode}: unexpected stderr" }
  }
  observed
}

proc verify_static(binary: Path, work: Path, target: Str) [fs, process, env, time, error] {
  let readelf = process.which("readelf")?
  let elf = measure.launch([readelf.display(), "-h", "-lW", "-dW", binary.display()], work, ENVIRONMENT, UNSET, 15s, work)?
  let details = elf.stdout as Str
  let machine = if target == ARM_TARGET { "AArch64" } else { "Advanced Micro Devices X86-64" }
  let machines = [line.trim() for line in details.lines() if line.trim().starts_with("Machine:")]
  guard elf.status == 0 and elf.stderr.is_empty() and machines.len() == 1 and machines[0].split(":")[1].trim() == machine and "INTERP" not in details and "(NEEDED)" not in details else {
    fail f"{binary}: expected static {machine} ELF"
  }
  fp"{work}/{binary.name()}-{measure.sha256_file(binary)?}.elf.txt".write(details)
}

proc diagnostic_code(binary: Path, name: Str, work: Path) [fs, process, env, time, error] {
  let receipt = fp"{work}/{name}-disassembly.txt"
  if let Ok(nm) = process.which("nm") {
    if let Ok(objdump) = process.which("objdump") {
      let symbols = measure.launch([nm.display(), "-P", binary.display()], work, ENVIRONMENT, UNSET, 30s, work)?
      if symbols.status == 0 {
        let names = [line.words()[0] for line in (symbols.stdout as Str).lines() if "polling_spin" in line and !line.words().is_empty()]
        if !names.is_empty() and names.len() <= 8 {
          var disassembly = ""
          for symbol in names {
            let result = measure.launch([objdump.display(), "-d", f"--disassemble={symbol}", binary.display()], work, ENVIRONMENT, UNSET, 30s, work)?
            guard result.status == 0 else { fail "disassembler refused a real retained polling symbol" }
            disassembly += result.stdout as Str + "\n"
          }
          receipt.write(disassembly)
          return
        }
      }
    }
  }
  receipt.write("No bounded retained polling_spin symbol/disassembler available; no disassembly claim.\n")
}

proc counted(binary: Path, name: Str, work: Path) [fs, process, env, time, error] {
  let receipt = fp"{work}/{name}-instructions.txt"
  if let Ok(perf) = process.which("perf") {
    let counters = fp"{work}/{name}-instructions.csv"
    let measured = measure.launch([perf.display(), "stat", "-x,", "-e", "instructions:u", "-o", counters.display(), "--",
      binary.display(), "long"], work, ENVIRONMENT, UNSET, 180s, work)?
    if measured.status == 0 {
      guard measured.stdout == b"20000000\n" and measured.stderr.is_empty() else { fail "instruction probe output differs" }
      receipt.write(counters.read_text()?)
      return
    }
    receipt.write(f"Hardware instruction counter unavailable (status {measured.status}): {measured.stderr.utf8() ?? "<bytes>"}")
    return
  }
  receipt.write("Hardware instruction counter unavailable; no perf executable.\n")
}

proc timed(binary: Path, product: Str, fixture: Path, mode: Str, compiled: Bool, work: Path) [fs, process, env, time, error] -> Result[Sample, Error] {
  let observed = checked(binary, fixture, mode, compiled, false, work)?
  Sample(product:, wall_ns: observed.wall_ns, user_ns: observed.user_ns, system_ns: observed.system_ns)
}

proc paired(base: Path, candidate: Path, fixture: Path, scenario: Str, mode: Str, compiled: Bool, work: Path) [fs, process, env, time, error, io] -> Result[Assessment, Error] {
  let rows: List[Pair] = collect {
    for round in range(7) {
      let order = if round % 2 == 0 { ["ab", "aa"] } else { ["aa", "ab"] }
      for kind in order {
        let other = if kind == "ab" { candidate } else { base }
        let name = if kind == "ab" { "candidate" } else { "base" }
        let reverse = round in [1, 2, 4]
        let first = if reverse { timed(other, name, fixture, mode, compiled, work)? } else { timed(base, "base", fixture, mode, compiled, work)? }
        let second = if reverse { timed(base, "base", fixture, mode, compiled, work)? } else { timed(other, name, fixture, mode, compiled, work)? }
        let pair = Pair(round:, kind:, first:, second:)
        measure.write_json(fp"{work}/{scenario}-{round}-{kind}.json", pair)
        yield pair
      }
    }
  }
  let result = assess(rows)?
  measure.write_json(fp"{work}/{scenario}-assessment.json", result)
  print json.encode({scenario, result})?
  result
}

proc revision(binary: Path, expected: Str, work: Path) [fs, process, env, time, error] {
  let version = measure.launch([binary.display(), "--version"], work, ENVIRONMENT, UNSET, 15s, work)?
  guard expected.byte_len() == 40 and version.status == 0 and version.stderr.is_empty() and
    (version.stdout as Str).trim().ends_with(f"({expected})") else { fail "matched interpreted product has wrong source revision" }
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  guard args.len() == 9 else { fail "expected BASE_NATIVE CANDIDATE_NATIVE BASE_XSH CANDIDATE_XSH FIXTURE WORK BASE_REV CANDIDATE_REV TARGET" }
  let target = args[8]
  guard target in [X86_TARGET, ARM_TARGET] else { fail "expected pinned Linux musl target" }
  let host = system.uname()?
  let machine = if target == ARM_TARGET { "aarch64" } else { "x86_64" }
  guard host.sysname == "Linux" and host.machine == machine else { fail "native timing requires an actual native target host" }
  let base = fp"{args[0]}".resolve()?
  let candidate = fp"{args[1]}".resolve()?
  let base_xsh = fp"{args[2]}".resolve()?
  let candidate_xsh = fp"{args[3]}".resolve()?
  let fixture = fp"{args[4]}".resolve()?
  let work = fp"{args[5]}"
  guard !work.exists(follow_symlinks: false) else { fail "measurement work must be fresh" }
  work.mkdir()
  work.chmod(0o700)
  let affinity = process.affinity()?
  guard affinity.len() == 1 else { fail "pin both products and controls to a single CPU" }
  revision(base_xsh, args[6], work)
  revision(candidate_xsh, args[7], work)
  let files = [base, candidate, base_xsh, candidate_xsh, fixture]
  let hashes = [measure.sha256_file(file)? for file in files]
  guard hashes[0] != hashes[1] and hashes[2] != hashes[3] else { fail "expected different revision-bound products" }
  measure.write_json(fp"{work}/identity.json", {base_revision: args[6], candidate_revision: args[7], target, files: [file.display() for file in files], hashes, affinity})
  for file in [base, candidate, base_xsh, candidate_xsh] { verify_static(file, work, target) }
  for mode in ["short", "long"] {
    for binary in [base, candidate] {
      let observed = checked(binary, fixture, mode, true, true, work)?
      fp"{work}/{binary.name()}-{measure.sha256_file(binary)?}-{mode}.dispatch.txt".write(observed.stderr)
    }
    for binary in [base_xsh, candidate_xsh] { let _ = checked(binary, fixture, mode, false, false, work)? }
  }
  diagnostic_code(base, "base", work)
  diagnostic_code(candidate, "candidate", work)
  counted(base, "base", work)
  counted(candidate, "candidate", work)
  let native = paired(base, candidate, fixture, "native-20m", "long", true, work)?
  let interpreter = paired(base_xsh, candidate_xsh, fixture, "interpreter-200k", "control", false, work)?
  guard [measure.sha256_file(file)? for file in files] == hashes else { fail "measurement inputs changed" }
  measure.write_json(fp"{work}/decision.json", {native, interpreter, accepted: native.gain and interpreter.no_regression})
  guard native.gain and interpreter.no_regression else {
    fail "hold polling promotion: native gain did not exceed A/A noise or interpreter regressed"
  }
}
