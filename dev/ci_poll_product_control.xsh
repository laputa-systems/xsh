##! Compare actual release-profile interpreters, not native-lex executables.
##! The fixed workload and no-regression rule are the same as the polling gate.
use ci_native_poll as polling
use performance.measure

const ENVIRONMENT: Map[Str] = {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}
const UNSET = [
  "XSH_NATIVE_TEST_DISPATCH", "XSH_INTERNAL_TEST_FORCE_FRAMES",
  "XSH_PREPARED_CACHE_RECEIPT", "XSH_COVERAGE_TRACE_DIR",
  "XSH_COVERAGE_COUNTED_V1_DIR", "XSH_MODULE_PATH",
]

proc checked(binary: Path, fixture: Path, mode: Str, expected: Bytes, work: Path) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  let output = measure.launch([binary.display(), fixture.display(), "--", mode], work, ENVIRONMENT, UNSET, 180s, work)?
  guard output.status == 0 and output.stdout == expected and output.stderr.is_empty() else {
    fail f"{binary}/{mode}: release interpreter changed status or output"
  }
  output
}

proc sample(binary: Path, label: Str, fixture: Path, work: Path) -> Result[polling.Sample, Error] {
  let output = checked(binary, fixture, "control", b"200000\n", work)?
  polling.Sample(product: label, wall_ns: output.wall_ns, user_ns: output.user_ns, system_ns: output.system_ns)
}

proc revision(binary: Path, expected: Str, work: Path) [fs, process, env, time, error] {
  let output = measure.launch([binary.display(), "--version"], work, ENVIRONMENT, UNSET, 15s, work)?
  guard expected.byte_len() == 40 and output.status == 0 and output.stderr.is_empty() and
    (output.stdout as Str).trim().ends_with(f"({expected})") else {
    fail "release product has the wrong source revision"
  }
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  guard args.len() == 6 else { fail "expected BASE_XSH CANDIDATE_XSH FIXTURE WORK BASE_REV CANDIDATE_REV" }
  let base = fp"{args[0]}".resolve()?
  let candidate = fp"{args[1]}".resolve()?
  let fixture = fp"{args[2]}".resolve()?
  let work = fp"{args[3]}"
  guard !work.exists(follow_symlinks: false) else { fail "release comparison directory already exists" }
  work.mkdir()
  let affinity = process.affinity()?
  guard affinity.len() == 1 else { fail "release comparison requires a single CPU" }
  revision(base, args[4], work)
  revision(candidate, args[5], work)
  let files = [base, candidate, fixture]
  let hashes = [measure.sha256_file(file)? for file in files]
  guard hashes[0] != hashes[1] else { fail "release comparison has identical revision-bound executables" }
  measure.write_json(fp"{work}/identity.json", {
    base_revision: args[4], candidate_revision: args[5],
    profile: "dist", codegen: "llvm", libc: "crabc",
    files: [file.display() for file in files], hashes, affinity,
  })
  for binary in [base, candidate] {
    let _ = checked(binary, fixture, "short", b"8\n", work)?
  }
  let rows: List[polling.Pair] = collect {
    for round in range(7) {
      let order = if round % 2 == 0 { ["ab", "aa"] } else { ["aa", "ab"] }
      for kind in order {
        let other = if kind == "ab" { candidate } else { base }
        let name = if kind == "ab" { "candidate" } else { "base" }
        let reverse = round in [1, 2, 4]
        let first = if reverse { sample(other, name, fixture, work)? } else { sample(base, "base", fixture, work)? }
        let second = if reverse { sample(base, "base", fixture, work)? } else { sample(other, name, fixture, work)? }
        let pair = polling.Pair(round:, kind:, first:, second:)
        measure.write_json(fp"{work}/interpreter-200k-{round}-{kind}.json", pair)
        yield pair
      }
    }
  }
  let assessment = polling.assess(rows)?
  guard [measure.sha256_file(file)? for file in files] == hashes else { fail "release comparison inputs changed" }
  measure.write_json(fp"{work}/decision.json", {assessment, accepted: assessment.no_regression})
  print json.encode({scenario: "dist-interpreter-200k", assessment})?
  guard assessment.no_regression else { fail "hold polling promotion: release interpreter regressed beyond A/A noise" }
}
