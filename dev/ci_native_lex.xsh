##! Builds and compares the existing native-lex experiment on the pinned test image.
##! The host then measures those exact static binaries on one selected CPU.
##! This is not a release build or a native whole-program qualification.

use performance.measure

const FORGE = "/opt/forge/bin/forge"
const LEX_FILES = ["crates/xsh-fs/src/lib.rs", "src/syntax/parser.rs"]
const REAL_INVENTORIES = ["xsh", "extensions", "mdevd-rs"]
const INVENTORY = "{\"repository\":\"ci-native-lex\",\"tags\":[\"offline-fixture\"],\"inputs\":[{\"path\":\"Cargo.toml\",\"blob\":\"example\"}],\"inputs_fingerprint\":\"ci-fixture-v1\",\"projects\":[{\"id\":\"xsh\",\"ecosystem\":\"cargo\",\"directory\":\".\"}],\"components\":[{\"purl\":\"pkg:cargo/xsh\",\"ecosystem\":\"cargo\",\"name\":\"xsh\",\"display_name\":\"XSH\"}],\"instances\":[{\"id\":\"xsh:test\",\"purl\":\"pkg:cargo/xsh\",\"component\":\"xsh\",\"version\":\"0.0.1\",\"source_kind\":\"registry\",\"context\":\"verification\",\"registry_url\":null,\"repository_url\":\"example\",\"vcs_url\":null,\"first_party\":true}],\"edges\":[{\"from\":\"xsh\",\"to\":\"xsh:test\",\"relation\":\"direct\",\"scope\":\"dev\",\"optional\":false,\"constraint\":\"^1\",\"condition\":null,\"source_kind\":\"git\",\"resolution\":\"resolved\",\"evidence\":[{\"path\":\"Cargo.toml\",\"locator\":\"workspace\"}]}],\"issues\":[{\"kind\":\"parse_error\",\"message\":\"fixture\",\"path\":\"Cargo.toml\"}]}"

type Product = {root: Path, binary: Path}
type Sample = {product: Str, wall_ns: Int, user_ns: Int, system_ns: Int, engine_us: Int, peak: Str, instructions: Int?}
type Workload = {name: Str, engine: Str, count: Int, files: List[Str]}

proc build(work: Path, product: Product, name: Str, triple: Str, files: List[Str]) [fs, process, env, time, error, io] {
  let target = fp"{work}/target-{name}"
  cd (product.root) {
    # The base is a Git archive nested under the job's checkout. Never let a
    # build-side Git lookup mistake it for the candidate repository.
    env ({CARGO_TARGET_DIR: target.display(), GIT_CEILING_DIRECTORIES: work.display()}) {
      run $FORGE build --locked --profile verification --target $triple -p xsh --features native-lex --bin native-lex
    }
  }
  let built = fp"{target}/{triple}/verification/native-lex"
  built.copy(to: product.binary)
  product.binary.chmod(0o755)
  let log = measure.launch([product.binary.display(), "compare", @files], product.root, {XSH_PREPARED_CACHE: "off"}, [], 120s, work)?
  let output = log.stdout as Str
  print f"{name}: {output}"
  guard log.status == 0 and log.stderr.is_empty() and output.trim().ends_with(" 0 differ") else {
    fail f"{name} native-lex comparison failed: {log.stderr.utf8() ?? "<binary>"}"
  }
  fp"{work}/{name}.compare.txt".write(output, mode: 0o644)
}

proc counted(report: Path) [fs, error] -> Result[Int?, Error] {
  return null unless report.exists()
  for line in report.lines()? {
    let fields = line.split(",")
    if fields.len() > 2 and fields[2].starts_with("instructions:u") {
      let value = fields[0]
      return null when value.is_empty()
      for index in range(value.byte_len()) {
        let digit = value.byte_at(index) ?? 0
        return null when digit < 48 or digit > 57
      }
      return value as Int
    }
  }
  null
}

proc timed(product: Product, name: Str, row: Workload, count: Int, work: Path, perf: Str?) [fs, process, env, time, error] -> Result[Sample, Error] {
  let counters = fp"{work}/perf.csv"
  let command = [product.binary.display(), "run", row.engine, f"{count}", @row.files]
  let argv = if let tool = perf {
    [tool, "stat", "-x,", "-e", "instructions:u", "-o", counters.display(), "--", @command]
  } else {
    command
  }
  let observed = measure.launch(argv, product.root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 120s, work)?
  let lines = (observed.stdout as Str).trim().lines()
  guard observed.status == 0 and observed.stderr.is_empty() and lines.len() == 2 and lines[0].ends_with(" us") and lines[1].starts_with("peak ") else {
    fail f"{name}/{row.name}/{count}: invalid native run: {observed.stderr.utf8() ?? "<binary>"}"
  }
  let instructions = if perf != null { counted(counters)? } else { null }
  guard perf == null or instructions != null else { fail "perf probe passed but an instruction sample was missing" }
  {product: name, wall_ns: observed.wall_ns, user_ns: observed.user_ns, system_ns: observed.system_ns, engine_us: lines[0].words()[0] as Int, peak: lines[1], instructions}
}

proc measurements(base: Product, head: Product, work: Path, lex: List[Str], inventory: Str, real_inventories: List[Str]) [fs, process, env, time, error, io] {
  let probe_output = fp"{work}/perf-probe.csv"
  var perf = null
  if let Ok(program) = process.which("perf") {
    let probe = measure.launch([program.display(), "stat", "-x,", "-e", "instructions:u", "-o", probe_output.display(), "--", "/bin/true"], head.root, {LC_ALL: "C"}, [], 10s, work)?
    if probe.status == 0 and counted(probe_output)? != null {
      perf = program.display()
    } else {
      eprint f"optional hardware instruction counter unavailable: {probe.stderr.utf8() ?? "<binary>"}"
    }
  } else {
    eprint "optional hardware instruction counter unavailable: no perf on runner"
  }
  let rows: List[Workload] = [
    {name: "lex-native", engine: "native", count: 30, files: lex},
    {name: "lex-interpreter", engine: "interpreter", count: 3, files: lex},
    {name: "inventory-native", engine: "native", count: 2000, files: [inventory]},
    {name: "inventory-interpreter", engine: "interpreter", count: 200, files: [inventory]},
    {name: "stuff-inventory-native", engine: "native", count: 30, files: real_inventories},
    {name: "stuff-inventory-interpreter", engine: "interpreter", count: 3, files: real_inventories},
  ]
  for row in rows {
    let zero_base = timed(base, "base", row, 0, work, perf)?
    let zero_head = timed(head, "candidate", row, 0, work, perf)?
    print json.encode({scenario: row.name, pair: "count-zero", zero_base, zero_head})?
    for round in range(7) {
      let pairs = if round % 2 == 0 { ["ab", "aa"] } else { ["aa", "ab"] }
      for pair in pairs {
        let reverse = round in [1, 2, 4]
        let other = if pair == "aa" { base } else { head }
        let other_name = if pair == "aa" { "base" } else { "candidate" }
        let first = if reverse { timed(other, other_name, row, row.count, work, perf)? } else { timed(base, "base", row, row.count, work, perf)? }
        let second = if reverse { timed(base, "base", row, row.count, work, perf)? } else { timed(other, other_name, row, row.count, work, perf)? }
        print json.encode({scenario: row.name, count: row.count, pair, round, first, second})?
      }
    }
  }
}

proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {
  let root = fs.cwd()?
  let work = fp"{root}/.work/native-lex"
  let base = Product(root: fp"{work}/base", binary: fp"{work}/base-lex")
  let head = Product(root:, binary: fp"{work}/candidate-lex")
  let fixture = fp"{work}/inventory.json"
  let lex = [fp"{root}/{path}".display() for path in LEX_FILES]
  let real_inventories = [fp"{work}/real-{name}.json".display() for name in REAL_INVENTORIES]
  guard base.root.exists() else { fail "expected the verified base tree at .work/native-lex/base" }
  match arguments {
    ["build", triple] => {
      guard env.get_or("FORGE_NO_LLVM_FALLBACK", "")? == "1" and env.get_or("CARGO_BUILD_TARGET", "")? == triple else {
        fail "native-lex requires the pinned Forge and matching native target"
      }
      run rustc -vV
      fixture.write(INVENTORY, mode: 0o644)
      let files = [@lex, fixture.display(), @real_inventories]
      build(work, base, "base", triple, files)
      build(work, head, "candidate", triple, files)
    }
    ["measure"] => measurements(base, head, work, lex, fixture.display(), real_inventories)?
    else => fail "usage: ci_native_lex.xsh -- build TARGET | measure",
  }
}
