##! Qualifies the generated whole-program executable rather than native-lex's in-process comparison.
##! Run with an exact interpreter and, outside self-test, the pinned x86-64 Linux Forge build environment.
##! `self-test` never calls the native builder. `correctness` requires the verified inventory input.
##! `measure` requires the same qualified build tree and matched verification interpreter.
##! Example: xsh dev/ci_native_program.xsh -- correctness --work "$work" --interpreter "$xsh" --inventory "$input"

use performance.measure

const FIXTURES = "dev/fixtures/native-program"
const RATCHETS = "dev/ratchets.xsh"
const INVENTORY = "experiments/native-lex/inventory.xsh"
const RATIO_SCALE = 1000000
const TARGET = "x86_64-unknown-linux-musl"
const XTS_REVISION = "7f12fb213ae291620fe7fce193a1c1f7b1031a40"
const DISPATCH = "xsh-native-dispatch\t"
const ISOLATE = [
  "XSH_MODULE_PATH",
  "XSH_PREPARED_CACHE_RECEIPT",
  "XSH_COVERAGE_TRACE_DIR",
  "XSH_COVERAGE_COUNTED_V1_DIR",
  "XSH_INTERNAL_TEST_FORCE_FRAMES",
  "XSH_NATIVE_TEST_DISPATCH",
]

type Context = {repo: Path, work: Path, interpreter: Path, cargo: Str, inventory: Str, xts: Str}
type Program = {xsh: Path, script: Path, artifact: Path?}
type Exit = {status: Int, stdout: Bytes, stderr: Bytes, dispatch: List[Str]}
type Ratchet = {name: Str, value: Int}
type Baseline = {schema: Int, metrics: List[Ratchet]}
type Report = {schema: Int, metrics: List[Ratchet]}
type Arm = {wall_ns: Int, cpu_ns: Int, build_wall_ns: Int, build_cpu_ns: Int, stdout: Str, report_sha256: Str, artifact_sha256: Str?, package_sha256: Str?}
type Pair = {mode: Str, round: Int, interp: Arm, control: Arm, native: Arm}
type Budget = {median_speed: Float, control_noise: Float, lower_speed: Float}
type Work = {cold: Arm, warm: Arm}
type BuildReceipt = {covered: Int, functions: Int}
## One real compiler unit recorded by the pinned Forge timing log.
export type ForgeUnit = {name: Str, target: Str, kinds: Str, start: Int, end: Int, status: Str, backend: Str, detail: Str, invocation: Str}
type Package = {image: Str, sources: Str, generated: Str}
type FrozenInput = {name: Str, sha256: Str, size: Int}
type InputLock = {inputs: List[FrozenInput]}
type Receipt = {stderr: Bytes, calls: List[Str]}

pure command(program: Program, argv: List[Str]) -> List[Str] {
  if let artifact = program.artifact { [artifact.display(), @argv] } else { [program.xsh.display(), program.script.display(), "--", @argv] }
}

pure remove_receipt(stderr: Bytes) -> Result[Receipt, Error] {
  let lines = stderr.utf8()?.split("\n")
  let calls: List[Str] = collect {
    for line in lines {
      if line.starts_with(DISPATCH) {
        let fields = line.split("\t")
        guard fields.len() == 3 else { fail f"malformed native dispatch receipt: {line}" }
        let index = fields[1] as Int
        guard index >= 0 and !fields[2].is_empty() else { fail f"invalid native dispatch receipt: {line}" }
        yield fields[2]
      }
    }
  }
  let kept = lines |> where !.starts_with(DISPATCH) |> collect
  {stderr: bytes.from_text(kept.join("\n")), calls}
}

pure result(program: Program, status: Int, stdout: Bytes, stderr: Bytes, observed: Bool) -> Result[Exit, Error] {
  let receipt = if observed { remove_receipt(stderr)? } else { Receipt(stderr:, calls: []) }
  let executable = (program.artifact ?? program.xsh).display()
  # Each CLI names its own executable in a structured error line. Verify that
  # exact identity before comparing the remaining unaltered diagnostic bytes.
  let stable = collect {
    for line in receipt.stderr.utf8()?.split("\n") {
      if line.starts_with("executable: ") {
        guard line == "executable: " + executable else { fail f"wrong diagnostic executable identity: {line}" }
        yield "executable: <invoked program>"
      } else {
        yield line
      }
    }
  }
  Exit(status:, stdout:, stderr: bytes.from_text(stable.join("\n")), dispatch: receipt.calls)
}

pure saw(calls: List[Str], name: Str) -> Bool {
  (calls |> where . == name or .ends_with("::" + name) or .ends_with("." + name) |> count()) > 0
}

pure parity(name: Str, baseline: Exit, candidate: Exit) -> Result[Unit, Error] {
  guard baseline.status == candidate.status else {
    fail f"{name}: exit status differs: interpreted={baseline.status}, native={candidate.status}"
  }
  guard baseline.stdout == candidate.stdout else {
    fail f"{name}: stdout differs: interpreted={baseline.stdout.utf8() ?? "<bytes>"}, native={candidate.stdout.utf8() ?? "<bytes>"}"
  }
  guard baseline.stderr == candidate.stderr else {
    fail f"{name}: stderr differs: interpreted={baseline.stderr.utf8() ?? "<bytes>"}, native={candidate.stderr.utf8() ?? "<bytes>"}"
  }
  Ok()
}

proc invoke(ctx: Context, program: Program, argv: List[Str], cache: Str, observed: Bool, max_wait = 180s) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  let env: Map[Str] = {
    LC_ALL: "C",
    XSH_PREPARED_CACHE: cache,
    XSH_NATIVE_TEST_DISPATCH: if observed { "1" } else { "0" },
  }
  let remove = ISOLATE |> where . != "XSH_NATIVE_TEST_DISPATCH" |> collect
  measure.launch(command(program, argv), ctx.work, env, remove, max_wait, ctx.work)
}

proc build(ctx: Context, script: Path, artifact: Path, cache: Path, receipt: Path, module_root = "", extra: Map[Str] = {}) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  var env: Map[Str] = {LC_ALL: "C", XDG_CACHE_HOME: cache.display(), XSH_PREPARED_CACHE: "off"}
  let unset = if module_root == "" { ISOLATE } else { ISOLATE |> where . != "XSH_MODULE_PATH" |> collect }
  if module_root != "" { env["XSH_MODULE_PATH"] = module_root }
  for name in extra.keys() { env[name] = extra[name] }
  let built = measure.launch([ctx.cargo, "dev", "native", script.display(), "--out", artifact.display()], ctx.repo, env, unset, 900s, ctx.work)?
  receipt.write(bytes.concat([built.stdout, built.stderr]))
  guard built.status == 0 and artifact.exists() else {
    fail f"native build failed ({built.status}) for {script}: {built.stderr.utf8() ?? "<bytes>"}"
  }
  let receipt_row = builder_receipt(built.stdout)?
  let package = package_identity(ctx, script)?
  measure.write_json(fp"{receipt}.package.json", {coverage: receipt_row, package, binary_sha256: measure.sha256_file(artifact)?})
  built
}

proc package_path(ctx: Context, script: Path) [fs, error] -> Result[Path, Error] {
  fp"{ctx.repo}/.work/native/{script.with_ext("").name()}"
}

proc package_identity(ctx: Context, script: Path) [fs, error] -> Result[Package, Error] {
  let directory = package_path(ctx, script)?
  let image = measure.sha256_file(fp"{directory}/image")?
  let sources = measure.sha256_file(fp"{directory}/sources")?
  let generated = measure.sha256_file(fp"{directory}/compiled.rs")?
  Package(image:, sources:, generated:)
}

pure package_hash(package: Package) -> Str {
  bytes.from_text(f"{package.image}\n{package.sources}\n{package.generated}\n").sha256().hex()
}

proc build_program(ctx: Context, script: Path, name: Str, self_test: Bool) [fs, process, env, time, error] -> Result[Program, Error] {
  return Ok(Program(xsh: ctx.interpreter, script:, artifact: null)) when self_test
  let binary = fp"{ctx.work}/{name}"
  let _ = build(ctx, script, binary, fp"{ctx.work}/cache-{name}", fp"{ctx.work}/{name}.build.log")?
  verify_static(ctx, binary, fp"{ctx.work}/{name}.elf.txt")
  Program(xsh: ctx.interpreter, script:, artifact: binary)
}

proc verify_static(ctx: Context, binary: Path, receipt: Path) [fs, process, env, time, error] {
  let elf = process.which("readelf")?
  let header = measure.launch([elf.display(), "-h", "-lW", "-dW", binary.display()], ctx.work, {LC_ALL: "C"}, [], 15s, ctx.work)?
  let details = header.stdout.utf8() ?? ""
  guard header.status == 0 and "X86-64" in details and "INTERP" not in details and "(NEEDED)" not in details else {
    fail f"{binary}: not a static Linux x86-64 ELF"
  }
  receipt.write(details)
}

proc verify_checkout(ctx: Context, revision: Str) [fs, process, env, time, error] {
  let head = measure.launch(["git", "rev-parse", "HEAD"], ctx.repo, {LC_ALL: "C"}, [], 10s, ctx.work)?
  let status = measure.launch(["git", "status", "--porcelain", "--untracked-files=no"], ctx.repo, {LC_ALL: "C"}, [], 10s, ctx.work)?
  let inputs = measure.launch(["git", "status", "--porcelain", "--untracked-files=all", "--ignored", "--", "src", "crates/xsht/src", "dev/ratchets.xsh", "dev/ratchets.json", "dev/source_metrics.xsh"], ctx.repo, {LC_ALL: "C"}, [], 10s, ctx.work)?
  guard head.status == 0 and status.status == 0 and inputs.status == 0 and (head.stdout as Str).trim() == revision and status.stdout.is_empty() and inputs.stdout.is_empty() else {
    fail "qualification requires the exact clean tracked checkout"
  }
}

proc wait_for(path: Path, child: ProcessHandle) [fs, process, time, error] {
  let end = time.monotonic()? + 5000000000
  while time.monotonic()? < end {
    return when path.exists()
    let _ = process.kill(child.pid, signal: "0")?
    time.sleep(5ms)
  }
  fail f"timed out waiting for {path}"
}

proc ticks(pid: Int) [fs, error] -> Result[Int, Error] {
  let stat = fp"/proc/{pid}/stat".read_text()?
  # comm can itself contain spaces and parens; the final closing paren terminates it.
  let fields = stat.split(")")[-1].words()
  guard fields.len() > 12 else { fail "unexpected procfs stat format" }
  fields[11] as Int + fields[12] as Int
}

proc spinning(child: ProcessHandle, stderr: Path, observed: Bool) [fs, time, error] {
  var at_entry = null
  let end = time.monotonic()? + 5000000000
  while time.monotonic()? < end {
    # A dispatcher receipt proves the call was admitted. A later CPU tick
    # avoids signaling in the narrow interval before the loop itself starts.
    let diagnostics = stderr.read_bytes()?
    let complete = (diagnostics.utf8() ?? "").ends_with("\n")
    if at_entry == null and (!observed or (complete and saw(remove_receipt(diagnostics)?.calls, "spin"))) {
      at_entry = ticks(child.pid)?
    }
    if let start = at_entry { return when ticks(child.pid)? - start >= 2 }
    time.sleep(5ms)
  }
  fail "owned process did not reach the observed spin loop"
}

proc child_gone(root: Path) [fs, error] {
  let pid = fp"{root}/child".read_text()? as Int
  guard !fp"/proc/{pid}".exists() else { fail f"owned child {pid} outlived program cleanup" }
}

proc interrupted(program: Program, signal: Str, escalate: Bool, slot: Path, deadline = false) [fs, process, time, error] -> Result[Exit, Error] {
  slot.mkdir()
  let out = fp"{slot}/stdout"
  let err = fp"{slot}/stderr"
  let sleep = process.which("sleep")?.display()
  let argv = command(program, [slot.display(), sleep, if deadline { "deadline" } else { "spin" }])
  let observing = program.artifact != null
  let env: Map[Bytes] = {
    LC_ALL: b"C",
    XSH_PREPARED_CACHE: b"off",
    XSH_NATIVE_TEST_DISPATCH: if observing { b"1" } else { b"0" },
  }
  let plan = process.command_argv(argv[0], argv, cwd: slot, env:, env_clear: true, stdin: p"/dev/null", stdout: out, stderr: err)
  let handle = spawn plan?
  wait_for(fp"{slot}/ready", handle)
  spinning(handle, err, observing)
  let owned_pid = fp"{slot}/child".read_text()? as Int
  guard fp"/proc/{owned_pid}".exists() else { fail "owned sleeper was not live before signal delivery" }
  if !deadline { process.kill(handle.pid, signal:) }
  if escalate {
    wait_for(fp"{slot}/hook-ready", handle)
    process.kill(handle.pid, signal: "INT")
  }
  guard let done = process.wait_timeout([handle], 5s)? else { fail "interruption failed to stop the owned loop" }
  let status = done.status.shell_code()?
  let output = result(program, status, out.read_bytes()?, err.read_bytes()?, observing)?
  child_gone(slot)
  guard status == 3 else { fail f"unexpected {signal} exit {status}; stderr={output.stderr.utf8() ?? "<bytes>"}" }
  if deadline {
    guard "the block did not finish within 750ms" in (output.stderr.utf8() ?? "") and
      fp"{slot}/cleanup".read_text()? == "outer\n" and output.stdout == b"outer\n" else {
      fail "deadline did not interrupt the caught-error loop with its outer defer"
    }
  } else if escalate {
    guard fp"{slot}/hooks".read_text()? == "term\n" and output.stdout == b"term-hook\nouter\n" and
      fp"{slot}/cleanup".read_text()? == "outer\n" else { fail "escalation changed the first hook or outer defer" }
  } else {
    let number = if signal == "TERM" { 15 } else { 2 }
    guard f"canceled by signal {number}" in (output.stderr.utf8() ?? "") else { fail "signal diagnostic does not name the expected signal" }
    guard fp"{slot}/cleanup".read_text()? == "outer\n" and output.stdout == b"outer\n" else { fail "outer defer did not run exactly once" }
  }
  output
}

proc signals(ctx: Context, sources: Path, self_test: Bool) [fs, process, env, time, error, io] {
  let fixture = fp"{sources}/interrupt.xsh"
  let escalation = fp"{sources}/escalation.xsh"
  let plain = Program(xsh: ctx.interpreter, script: fixture, artifact: null)
  let hooked = Program(xsh: ctx.interpreter, script: escalation, artifact: null)
  let native = build_program(ctx, fixture, "interrupt-program", self_test)?
  let native_hooked = build_program(ctx, escalation, "escalation-program", self_test)?
  for signal in ["TERM", "INT", "escalation"] {
    let escalating = signal == "escalation"
    let primary = if escalating { "TERM" } else { signal }
    let original = interrupted(if escalating { hooked } else { plain }, primary, escalating, fp"{ctx.work}/{signal}-interp")?
    if !self_test {
      let observed = interrupted(if escalating { native_hooked } else { native }, primary, escalating, fp"{ctx.work}/{signal}-native")?
      parity(signal, original, observed)
      guard saw(observed.dispatch, "spin") else { fail "expected an actual native spin dispatch" }
      if !escalating {
        guard saw(observed.dispatch, "spin_outer") else { fail "expected nested native caller dispatch" }
      }

    }
    print f"{signal}: {original.status}; {original.stdout.utf8() ?? "<bytes>"}"
  }
}


proc checked_invocation(ctx: Context, program: Program, argv: List[Str], observe: Bool, max_wait = 180s) [fs, process, env, time, error] -> Result[Exit, Error] {
  let output = invoke(ctx, program, argv, "off", observe, max_wait:)?
  result(program, output.status, output.stdout, output.stderr, observe)
}

proc inventory(ctx: Context) [fs, process, env, time, error, io] {
  guard ctx.inventory != "" else { fail "correctness needs the verified frozen Stuff inventory" }
  let valid_input = fp"{ctx.inventory}".resolve()?
  let lock = json.read(fp"{ctx.repo}/dev/ci-native-lex-sources.lock.json")?.require(InputLock)?
  let expected = lock.inputs |> where .name == "xsh" |> collect
  guard expected.len() == 1 and fs.stat(valid_input)?.size == expected[0].size and
    measure.sha256_file(valid_input)? == expected[0].sha256 else { fail "inventory input did not match the exact lock" }
  let script = fp"{ctx.repo}/{INVENTORY}"
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  let native = build_program(ctx, script, "inventory-program", false)?
  let positive = checked_invocation(ctx, plain, [valid_input.display()], false)?
  let admitted = checked_invocation(ctx, native, [valid_input.display()], true)?
  parity("inventory valid input", positive, admitted)
  measure.write_json(fp"{ctx.work}/inventory-valid.json", {status: admitted.status, stdout_sha256: admitted.stdout.sha256().hex(), dispatch: admitted.dispatch})
  guard positive.status == 0 and !positive.stdout.is_empty() and saw(admitted.dispatch, "parse_repository") else {
    fail "inventory did not produce the expected native result"
  }
  let invalid_json = fp"{ctx.work}/inventory-invalid-json"
  let invalid_shape = fp"{ctx.work}/inventory-invalid-shape"
  invalid_json.write("{")
  invalid_shape.write("{}")
  for input in [invalid_json, invalid_shape] {
    let original = checked_invocation(ctx, plain, [input.display()], false)?
    let observed = checked_invocation(ctx, native, [input.display()], true)?
    parity(f"inventory {input}", original, observed)
    measure.write_json(fp"{ctx.work}/{input.name()}.json", {status: observed.status, stderr_sha256: observed.stderr.sha256().hex(), dispatch: observed.dispatch})
    guard original.status != 0 and original.stdout.is_empty() and !original.stderr.is_empty() else {
      fail f"inventory did not reject {input}"
    }
    if input == invalid_shape {
      guard saw(observed.dispatch, "parse_repository") else { fail "inventory rejection did not dispatch its native parser" }
    }
  }
  print "inventory valid, malformed JSON, and malformed record match"
}

# Qualify the unmodified pinned XTS oracle, including all 48 Cursor fields.
proc scanner(ctx: Context) [fs, process, env, time, error, io] {
  guard ctx.xts != "" else { fail "scanner correctness requires --xts PATH" }
  let root = fp"{ctx.xts}".resolve()?
  let head = measure.launch(["git", "-C", root.display(), "rev-parse", "HEAD"], ctx.work, {LC_ALL: "C"}, [], 10s, ctx.work)?
  let status = measure.launch(["git", "-C", root.display(), "status", "--porcelain", "--untracked-files=all"], ctx.work, {LC_ALL: "C"}, [], 10s, ctx.work)?
  guard head.status == 0 and (head.stdout as Str).trim() == XTS_REVISION and status.status == 0 and status.stdout.is_empty() else {
    fail "scanner correctness needs the exact unmodified XTS checkout"
  }
  let script = fp"{root}/dev/scanner-oracle.xsh"
  let binary = fp"{ctx.work}/scanner-program"
  let _ = build(ctx, script, binary, fp"{ctx.work}/scanner-cache", fp"{ctx.work}/scanner.build.log", module_root: root.display())?
  verify_static(ctx, binary, fp"{ctx.work}/scanner.elf.txt")
  let packaging = package_path(ctx, script)?
  let rows = fp"{packaging}/compiled.rs".read_lines()? |> where .trim().starts_with("Native { index: ") |> collect
  let names = collect {
    for row in rows {
      let fields = row.split("name: \"")
      guard fields.len() == 2 else { fail "invalid native dispatch table row" }
      yield fields[1].split("\"")[0]
    }
  }
  for name in ["scan", "first", "re_scan_template_token", "re_scan_greater_than_token", "re_scan_slash_token"] {
    guard saw(names, name) else { fail f"compiled XTS package does not contain production scanner function {name}" }
  }
  fp"{ctx.work}/scanner-native-table.txt".write_lines(rows)
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  let native = Program(xsh: ctx.interpreter, script:, artifact: binary)
  let files = [f"tests/external/tinyspy/src/{name}.ts" for name in ["constants", "index", "internal", "restoreAll", "spy", "spyOn", "utils"]]
  let missing = ["tests/external/tinyspy/src/no-such-file.ts"]
  guard !fp"{root}/{missing[0]}".exists() else { fail "scanner missing-file control unexpectedly exists" }
  let unset = [name for name in ISOLATE if name != "XSH_MODULE_PATH" and name != "XSH_NATIVE_TEST_DISPATCH"]
  for argv in [[], files, missing] {
    let reference = measure.launch(command(plain, argv), root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_MODULE_PATH: root.display(), XSH_NATIVE_TEST_DISPATCH: "0"}, unset, 180s, ctx.work)?
    let native_run = measure.launch(command(native, argv), root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_MODULE_PATH: root.display(), XSH_NATIVE_TEST_DISPATCH: "1"}, unset, 180s, ctx.work)?
    let expected = result(plain, reference.status, reference.stdout, reference.stderr, false)?
    let actual = result(native, native_run.status, native_run.stdout, native_run.stderr, true)?
    let label = if argv.is_empty() { "default" } else if argv == missing { "missing" } else { "explicit" }
    parity("XTS scanner " + label, expected, actual)
    fp"{ctx.work}/scanner-{label}.stdout.txt".write(actual.stdout)
    fp"{ctx.work}/scanner-{label}.stderr".write(native_run.stderr)
    let digest = actual.stdout.sha256().hex()
    if argv == missing {
      guard actual.status == 3 and actual.stdout.is_empty() and "no-such-file.ts" in (actual.stderr.utf8() ?? "") else { fail "scanner missing-file control did not fail as expected" }
    } else {
      guard actual.status == 0 and actual.stderr.is_empty() and actual.stdout.len() == 2578751 and
        digest == "f61ffb4d3ddfb2e5072385b6f31c827f8ccbbacdd3f23bdf9f1e6a972f74d000" and
        (actual.stdout as Str).lines().len() == 2776 else { fail "scanner transcript differs from the frozen 48-field oracle" }
      for name in ["scan", "first", "re_scan_template_token", "re_scan_greater_than_token", "re_scan_slash_token"] {
        guard saw(actual.dispatch, name) else { fail f"scanner did not execute production native {name}" }
      }
    }
    measure.write_json(fp"{ctx.work}/scanner-{label}.json", {revision: XTS_REVISION, status: actual.status, sha256: digest, bytes: actual.stdout.len(), dispatch: actual.dispatch})
    print f"scanner {label}: {actual.status}; {digest}"
  }
  let after = measure.launch(["git", "-C", root.display(), "status", "--porcelain", "--untracked-files=all"], ctx.work, {LC_ALL: "C"}, [], 10s, ctx.work)?
  guard after.status == 0 and after.stdout.is_empty() else { fail "scanner qualification changed the consumer checkout" }
}

proc caught_routes(ctx: Context, self_test: Bool) [fs, process, env, time, error, io] {
  let sources = fp"{ctx.work}/caught-sources"
  sources.mkdir()
  for name in ["caught_interrupt.xsh", "spin.xsh", "traceback_inner.xsh"] {
    fp"{ctx.repo}/{FIXTURES}/{name}".copy(to: fp"{sources}/{name}")
  }
  let script = fp"{sources}/caught_interrupt.xsh"
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  let native = build_program(ctx, script, "caught-program", self_test)?
  let refused = if self_test { [] } else {
    let lines = fp"{ctx.work}/caught-program.build.log".read_lines()?
    [line for line in lines if line.starts_with("interpreted: ") and "caught_spin: " in line]
  }
  guard refused.len() <= 1 else { fail "ambiguous caught_spin native refusal" }
  if !refused.is_empty() { guard !refused[0].split("caught_spin: ")[1].trim().is_empty() else { fail "empty caught_spin refusal reason" } }
  let sleeper = process.which("sleep")?.display()
  let short_ref = fp"{ctx.work}/caught-short-interp"
  short_ref.mkdir()
  let original = checked_invocation(ctx, plain, [short_ref.display(), sleeper, "short"], false)?
  child_gone(short_ref)
  guard original.status == 0 and original.stdout == b"8\nouter\n" and original.stderr.is_empty() and
    fp"{short_ref}/cleanup".read_text()? == "outer\n" else { fail "reference did not actually catch the propagated failure" }
  if !self_test {
    let right = fp"{ctx.work}/caught-short-native"
    right.mkdir()
    let actual = checked_invocation(ctx, native, [right.display(), sleeper, "short"], true)?
    parity("caught propagated short", original, actual)
    child_gone(right)
    guard fp"{right}/cleanup".read_text()? == "outer\n" and saw(actual.dispatch, "spin") and saw(actual.dispatch, "caught_spin") == refused.is_empty() else {
      fail "caught result neither entered a compiled caught_spin nor recorded its exact refusal"
    }
    fp"{ctx.work}/caught-short-dispatch.txt".write_lines(actual.dispatch)
  }
  for action in ["term", "deadline"] {
    let deadline = action == "deadline"
    let left = fp"{ctx.work}/caught-{action}-interp"
    let expected = interrupted(plain, "TERM", false, left, deadline:)?
    let span = if deadline { "24:15-26:5" } else { "8:3-8:28" }
    guard f"at {script}:{span}" in expected.stderr as Str and !fp"{left}/resumed".exists() else {
      fail "reference changed interruption source span or resumed computation"
    }
    if !self_test {
      let right = fp"{ctx.work}/caught-{action}-native"
      let actual = interrupted(native, "TERM", false, right, deadline:)?
      parity(f"caught propagated {action}", expected, actual)
      guard !fp"{right}/resumed".exists() and saw(actual.dispatch, "spin") and
        saw(actual.dispatch, "caught_spin") == refused.is_empty() else {
        fail "caught-error interruption resumed or failed to prove its admitted/refused route"
      }
      fp"{ctx.work}/caught-{action}-dispatch.txt".write_lines(actual.dispatch)
    }
    print f"caught propagated {action}: {expected.status}"
  }
  for action in ["hard-local", "hard-nested"] {
    let left = fp"{ctx.work}/caught-{action}-interp"
    left.mkdir()
    let expected = checked_invocation(ctx, plain, [left.display(), sleeper, action], false, max_wait: 5s)?
    child_gone(left)
    let local = action == "hard-local"
    let span = if local { f"{script}:51:5-52:1" } else { f"{sources}/spin.xsh:21:5-22:1" }
    let diagnostic = expected.stderr as Str
    guard expected.status == 3 and expected.stdout == b"outer\n" and "integer-overflow" in diagnostic and
      f"at {span}" in diagnostic and "call path:" not in diagnostic and
      fp"{left}/cleanup".read_text()? == "outer\n" and !fp"{left}/resumed".exists() else {
      fail f"caught {action}: reference lost its arithmetic fault, original span or cleanup"
    }
    fp"{ctx.work}/caught-{action}-interp.stderr".write(expected.stderr)
    if !self_test {
      let right = fp"{ctx.work}/caught-{action}-native"
      right.mkdir()
      let actual = checked_invocation(ctx, native, [right.display(), sleeper, action], true, max_wait: 5s)?
      fp"{ctx.work}/caught-{action}-native.stderr".write(actual.stderr)
      fp"{ctx.work}/caught-{action}-dispatch.txt".write_lines(actual.dispatch)
      parity(f"caught propagated {action}", expected, actual)
      child_gone(right)
      let caller = if local { "caught_overflow_local" } else { "caught_overflow" }
      guard fp"{right}/cleanup".read_text()? == "outer\n" and !fp"{right}/resumed".exists() and
        saw(actual.dispatch, caller) and (local or saw(actual.dispatch, "increment_native")) else {
        fail f"caught {action}: failed to prove the required native arithmetic fault with cleanup"
      }
    }
    print f"caught propagated {action}: {expected.status}"
  }
  if !refused.is_empty() {
    fp"{ctx.work}/caught-spin-refusal.txt".write_lines(refused)
    print f"caught_spin explicitly refused: {refused[0]}"
  }
}

proc fixture_results(ctx: Context, sources: Path, self_test: Bool) [fs, process, env, time, error, io] {
  let script = fp"{sources}/interrupt.xsh"
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  # The signal gate builds this same program first.
  let binary = if self_test { null } else { fp"{ctx.work}/interrupt-program" }
  let native = Program(xsh: ctx.interpreter, script:, artifact: binary)
  let sleep = process.which("sleep")?.display()
  var references: Map[Exit] = {}
  for action in ["short", "overflow_scalar", "overflow"] {
    let left = fp"{ctx.work}/{action}-interp"
    left.mkdir()
    let original = checked_invocation(ctx, plain, [left.display(), sleep, action], false)?
    child_gone(left)
    if action == "short" {
      guard original.status == 0 and original.stdout == b"8\nouter\n" and original.stderr.is_empty() else {
        fail f"short fixture does not match oracle: {original.status}/{original.stdout.utf8() ?? "<bytes>"}/{original.stderr.utf8() ?? "<bytes>"}"
      }
    } else {
      guard original.status != 0 and original.stdout == b"outer\n" and
        "overflow" in (original.stderr.utf8() ?? "") and "spin.xsh" in (original.stderr.utf8() ?? "") else {
        fail f"overflow fixture does not carry its source location: {original.status}, {original.stderr.utf8() ?? "<bytes>"}"
      }
    }
    references[action] = original
    print f"{action}: {original.status}"
  }
  if !self_test {
    # Refuse any hidden source fallback: the compiled fixture has a second
    # source in its bundle and must still render that diagnostic after removal.
    sources.remove()
    for action in ["short", "overflow_scalar", "overflow"] {
      let right = fp"{ctx.work}/{action}-native"
      right.mkdir()
      let observed = checked_invocation(ctx, native, [right.display(), sleep, action], true)?
      parity(action, references[action], observed)
      if action != "overflow_scalar" {
        let function = if action == "short" { "spin" } else { "increment_native" }
        guard saw(observed.dispatch, function) else { fail f"missing native dispatch for {function}" }
      }
      # The simple scalar plan may legitimately execute before native entry;
      # retain its exact parity as a distinct control without claiming dispatch.
      fp"{ctx.work}/{action}-dispatch.txt".write_lines(observed.dispatch)
      child_gone(right)
    }
    stale_import(ctx, sources, plain, native, sleep)
  }
}

proc stale_import(ctx: Context, sources: Path, plain: Program, native: Program, sleeper: Str) [fs, process, env, time, error, io] {
  guard let binary = native.artifact else { fail "stale control needs an actual native artifact" }
  let old = package_identity(ctx, plain.script)?
  let old_sha = measure.sha256_file(binary)?
  sources.mkdir()
  fp"{ctx.repo}/{FIXTURES}/interrupt.xsh".copy(to: plain.script)
  let imported = fp"{ctx.repo}/{FIXTURES}/spin.xsh".read_text()?
  fp"{sources}/spin.xsh".write(imported)
  let _ = build(ctx, plain.script, binary, fp"{ctx.work}/cache-interrupt-program", fp"{ctx.work}/repeat-native.build.log")?
  let repeated = package_identity(ctx, plain.script)?
  guard repeated == old and measure.sha256_file(binary)? == old_sha else {
    fail "unchanged input did not reproduce the packaged image, sources, code and static executable"
  }
  let repeat_left = fp"{ctx.work}/repeat-interp"
  let repeat_right = fp"{ctx.work}/repeat-native"
  repeat_left.mkdir()
  repeat_right.mkdir()
  let repeat_reference = checked_invocation(ctx, plain, [repeat_left.display(), sleeper, "short"], false)?
  let repeat_actual = checked_invocation(ctx, native, [repeat_right.display(), sleeper, "short"], true)?
  parity("same-output unchanged rebuild", repeat_reference, repeat_actual)
  guard repeat_actual.status == 0 and saw(repeat_actual.dispatch, "spin") and repeat_actual.stdout == b"8\nouter\n" else {
    fail "same-output unchanged rebuild did not dispatch the original program"
  }
  child_gone(repeat_left)
  child_gone(repeat_right)
  print "unchanged input rebuild reproduces static executable at the same output"
  let changed = imported.replace("\n  value\n", with: "\n  value + 1\n")
  guard changed != imported else { fail "failed to plant an imported-source change" }
  fp"{sources}/spin.xsh".write(changed)
  let _ = build(ctx, plain.script, binary, fp"{ctx.work}/cache-interrupt-program", fp"{ctx.work}/stale-import.build.log")?
  let changed_package = package_identity(ctx, plain.script)?
  let new_sha = measure.sha256_file(binary)?
  guard changed_package.sources != old.sources and changed_package.generated != old.generated and new_sha != old_sha else {
    fail "modified imported source reused a stale package or executable"
  }
  let left = fp"{ctx.work}/stale-interp"
  let right = fp"{ctx.work}/stale-native"
  left.mkdir()
  right.mkdir()
  let reference = checked_invocation(ctx, plain, [left.display(), sleeper, "short"], false)?
  let observed = checked_invocation(ctx, native, [right.display(), sleeper, "short"], true)?
  parity("stale imported source", reference, observed)
  guard reference.status == 0 and reference.stdout == b"9\nouter\n" and saw(observed.dispatch, "spin") else {
    fail "modified import did not affect the dispatched result"
  }
  child_gone(left)
  child_gone(right)
  print "changed import rebuild changes packaged sources, code and static executable"
}

# Match all externally visible fields and first-fault locations against the
# ordinary interpreter, then execute the installed program without source files.
proc width_spread_routes(ctx: Context, self_test: Bool) [fs, process, env, time, error, io] {
  let sources = fp"{ctx.work}/width-spread-sources"
  sources.mkdir()
  let script = fp"{sources}/width-spread.xsh"
  fp"{ctx.repo}/{FIXTURES}/width-spread.xsh".copy(to: script)
  let reference = Program(xsh: ctx.interpreter, script:, artifact: null)
  let candidate = build_program(ctx, script, "width-spread-program", self_test)?
  let rows = [
    {name: "parameter", action: "parameter", n: "5", function: "case_spread_width_parameter", status: 0, stdout: "{\"a\":5,\"b\":3,\"extra\":[1,2],\"z\":\"witness\"}\n", site: ""},
    {name: "override", action: "override", n: "5", function: "case_spread_hidden_override", status: 0, stdout: "{\"a\":\"witness\",\"b\":4,\"extra\":[1,2],\"z\":\"new\"}\n", site: ""},
    {name: "join-left", action: "join", n: "5", function: "case_spread_width_join", status: 0, stdout: "{\"a\":5,\"b\":3,\"left\":\"witness\"}\n", site: ""},
    {name: "join-right", action: "join", n: "0", function: "case_spread_width_join", status: 0, stdout: "{\"a\":0,\"b\":3,\"right\":[1,2]}\n", site: ""},
    {name: "fault-base", action: "fault", n: "0", function: "case_spread_fault_order", status: 3, stdout: "", site: "36:18-36:24"},
    {name: "fault-first", action: "fault", n: "1", function: "case_spread_fault_order", status: 3, stdout: "", site: "41:32-41:44"},
    {name: "fault-second", action: "fault", n: "2", function: "case_spread_fault_order", status: 3, stdout: "", site: "41:49-41:61"},
    {name: "fault-clear", action: "fault", n: "3", function: "case_spread_fault_order", status: 0, stdout: "{\"a\":7,\"hidden\":11}\n", site: ""},
  ]
  var references: Map[Exit] = {}
  for row in rows {
    let original = checked_invocation(ctx, reference, [row.action, row.n, "witness"], false)?
    guard original.status == row.status and original.stdout == bytes.from_text(row.stdout) else {
      fail f"width spread {row.name}: ordinary result does not match the oracle"
    }
    if row.status == 0 {
      guard original.stderr.is_empty() else { fail f"width spread {row.name}: unexpected ordinary stderr" }
    } else {
      let diagnostic = original.stderr as Str
      guard "division-by-zero" in diagnostic and f"at {script}:{row.site}" in diagnostic else {
        fail f"width spread {row.name}: ordinary first-fault location changed: {diagnostic}"
      }
    }
    fp"{ctx.work}/width-{row.name}-interp.stdout.txt".write(original.stdout)
    fp"{ctx.work}/width-{row.name}-interp.stderr".write(original.stderr)
    references[row.name] = original
  }
  if !self_test {
    guard candidate.artifact != null else { fail "width spread qualification requires an installed native artifact" }
    sources.remove()
    guard !script.exists() else { fail "width spread source survived removal" }
    for row in rows {
      let actual = checked_invocation(ctx, candidate, [row.action, row.n, "witness"], true)?
      fp"{ctx.work}/width-{row.name}-native.stdout.txt".write(actual.stdout)
      fp"{ctx.work}/width-{row.name}-native.stderr".write(actual.stderr)
      fp"{ctx.work}/width-{row.name}-dispatch.txt".write_lines(actual.dispatch)
      parity(f"width spread {row.name}", references[row.name], actual)
      guard saw(actual.dispatch, row.function) else {
        fail f"width spread {row.name}: {row.function} did not dispatch natively"
      }
      measure.write_json(fp"{ctx.work}/width-{row.name}.json", {status: actual.status, stdout_sha256: actual.stdout.sha256().hex(), stderr_sha256: actual.stderr.sha256().hex(), dispatch: actual.dispatch})
    }
  }
  if self_test { print "width spread ordinary oracle: 8 cases" } else { print "installed-width spread parity: 8 cases with named dispatch" }
}

proc traceback_routes(ctx: Context, self_test: Bool) [fs, process, env, time, error, io] {
  let sources = fp"{ctx.work}/traceback-sources"
  sources.mkdir()
  for name in ["traceback.xsh", "traceback_inner.xsh", "traceback_outer.xsh"] {
    fp"{ctx.repo}/{FIXTURES}/{name}".copy(to: fp"{sources}/{name}")
  }
  let script = fp"{sources}/traceback.xsh"
  let reference = Program(xsh: ctx.interpreter, script:, artifact: null)
  let candidate = build_program(ctx, script, "traceback-program", self_test)?
  for action in ["hard_outer", "checked_hard", "checked_direct", "checked_store", "checked_cleared"] {
    let original = checked_invocation(ctx, reference, [action], false)?
    let diagnostic = original.stderr as Str
    guard original.status == 3 and original.stdout.is_empty() else {
      fail f"{action}: expected only the reference failure, got {original.status}: {diagnostic}"
    }
    if action in ["hard_outer", "checked_hard"] {
      guard "integer-overflow" in diagnostic and "/traceback_inner.xsh:" in diagnostic and "call path:" not in diagnostic else {
        fail f"{action}: ordinary unwind changed source attribution or added a frame"
      }
    } else if action == "checked_direct" {
      guard "validation: negative" in diagnostic and "/traceback_inner.xsh:" in diagnostic and
        ".checked_direct at " in diagnostic and ".checked_inner at " in diagnostic else {
        fail "direct checked failure did not retain both original frames"
      }
    } else {
      guard "validation: negative" in diagnostic and f".{action} at " in diagnostic else {
        fail f"{action}: stored checked failure lost its ordinary caller frame"
      }
      if action == "checked_cleared" {
        guard "/traceback_outer.xsh:" in diagnostic and ".checked_inner at " not in diagnostic else {
          fail "a subsequent verified call did not clear the prior checked traceback"
        }
      }
    }
    fp"{ctx.work}/traceback-{action}-interp.stderr".write(original.stderr)
    if !self_test {
      let actual = checked_invocation(ctx, candidate, [action], true)?
      fp"{ctx.work}/traceback-{action}-native.stderr".write(actual.stderr)
      fp"{ctx.work}/traceback-{action}-dispatch.txt".write(actual.dispatch.join("\n"))
      parity(f"nested traceback {action}", original, actual)
      if action in ["checked_store", "checked_cleared"] {
        guard saw(actual.dispatch, action) or saw(actual.dispatch, "checked_inner") else {
          fail f"{action}: stored Result witness did not enter the candidate native route"
        }
      } else {
        guard saw(actual.dispatch, action) else { fail f"{action}: expected an actual native dispatch" }
      }
    }
    print f"traceback {action}: {original.status}"
  }
}

proc ratchet_trial(ctx: Context, plain: Program, native: Program, tree: Path, name: Str, expected: Int, diagnostic: Str, self_test: Bool) [fs, process, env, time, error, io] {
  let left = fp"{ctx.work}/{name}-interp.json"
  let right = fp"{ctx.work}/{name}-native.json"
  let argv = ["check", "--root", tree.display(), "--report", left.display()]
  let original = checked_invocation(ctx, plain, argv, false)?
  let diagnostic_matches = if expected == 0 { original.stderr.is_empty() } else { diagnostic in (original.stderr.utf8() ?? "") }
  guard original.status == expected and diagnostic_matches else {
    fail f"{name}: expected {expected}/{diagnostic}, got {original.status}/{original.stderr.utf8() ?? "<bytes>"}"
  }
  if !self_test {
    let observed = checked_invocation(ctx, native, ["check", "--root", tree.display(), "--report", right.display()], true)?
    parity(name, original, observed)
    if expected == 0 { guard saw(observed.dispatch, "join_tokens") else { fail f"{name}: ratchets did not execute the native lexer join" } }
    guard left.exists()? == right.exists()? else { fail f"{name}: report presence differs" }
    if left.exists() {
      guard left.read_bytes()? == right.read_bytes()? else { fail f"{name}: structural report bytes differ" }
    }
  }
  print f"{name}: {original.status}"
}

proc ratchets(ctx: Context, self_test: Bool) [fs, process, env, time, error, io] {
  let script = fp"{ctx.repo}/{RATCHETS}"
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  let native = build_program(ctx, script, "ratchets-program", self_test)?
  if !self_test {
    ratchet_trial(ctx, plain, native, ctx.repo, "ratchets-real", 0, "", false)
  }
  # Never mutate the checkout. A minimal recognized stage schema keeps these
  # failure controls small; the measured positive uses the real tree.
  let compact = fp"{ctx.work}/compact"
  let stage = fp"{compact}/src/runtime/eval/indexed/full.rs"
  stage.dirname().mkdir()
  let stage_rows = [f"Stage{index} unit " + "{};" for index in range(46)]
  let schema_prefix = """macro_rules! pipeline_stage_schema { () => {} }
pipeline_stage_schema! { @context stage_builder stage_decoder stage_payload;
"""
  stage.write(schema_prefix + stage_rows.join("\n") + "\n}\n")
  fp"{compact}/crates/xsht/src".mkdir()
  fp"{compact}/crates/xsht/src/lib.rs".write("// tool root\n")
  fp"{compact}/dev".mkdir()
  let baseline = fp"{compact}/dev/ratchets.json"
  let report = fp"{ctx.work}/ratchets-compact-baseline.json"
  let seed = checked_invocation(ctx, plain, ["check", "--root", compact.display(), "--report", report.display()], false)?
  guard seed.status == 1 and report.exists() else {
    fail f"compact tree did not reach expected missing baseline: {seed.status}/{seed.stderr.utf8() ?? "<bytes>"}"
  }
  ratchet_trial(ctx, plain, native, compact, "ratchets-missing-baseline", 1, "No such file or directory (os error 2)", self_test)
  let measured = json.read(report)?.require(Report)?
  let structural = measured.metrics |> where .name not in ["source_lines_src", "source_lines_xsht"] |> collect
  measure.write_json(baseline, Baseline(1, structural))
  ratchet_trial(ctx, plain, native, compact, "ratchets-compact-clean", 0, "", self_test)
  # One independently planted baseline difference per enrolled metric.
  for target in structural {
    let changed = collect {
      for row in structural {
        if row.name == target.name { yield Ratchet(row.name, if row.value > 0 { row.value - 1 } else { 1 }) } else { yield row }
      }
    }
    measure.write_json(baseline, Baseline(1, changed))
    let message = if target.value > 0 { f"ratchet rise {target.name}" } else { f"ratchet {target.name} fell" }
    ratchet_trial(ctx, plain, native, compact, "ratchets-" + target.name, 1, message, self_test)
  }
  measure.write_json(baseline, Baseline(1, structural))
  let offending = fp"{compact}/src/fixture.rs"
  offending.write("fn live() { indexed_raw(); }\n")
  ratchet_trial(ctx, plain, native, compact, "ratchets-source-rise", 1, "ratchet rise manual_payload_calls", self_test)
  offending.write("fn live() { ( }\n")
  ratchet_trial(ctx, plain, native, compact, "ratchets-invalid-source", 1, "src/fixture.rs:", self_test)
  offending.remove()
  measure.write_json(baseline, Baseline(1, [row for row in structural if row.name != structural[0].name]))
  ratchet_trial(ctx, plain, native, compact, "ratchets-missing-metric", 1, "structural metrics differ from the ratchet baseline", self_test)
  measure.write_json(baseline, Baseline(1, structural))
  let stage_short = [f"Stage{index} unit " + "{};" for index in range(45)]
  stage.write(schema_prefix + stage_short.join("\n") + "\n}\n")
  ratchet_trial(ctx, plain, native, compact, "ratchets-source-contract", 1, "current source report requires 46 stage_variants", self_test)
  stage.write(schema_prefix + stage_rows.join("\n") + "\n}\n")
  measure.write_json(baseline, Baseline(2, structural))
  ratchet_trial(ctx, plain, native, compact, "ratchets-contract", 1, "unsupported ratchet baseline schema", self_test)
}


pure builder_receipt(output: Bytes) -> Result[BuildReceipt, Error] {
  let found = output.utf8()?.lines() |> where .starts_with("compiled: ") |> collect
  guard found.len() == 1 else { fail "missing or duplicate native-program coverage receipt" }
  let columns = found[0].words()
  guard columns.len() == 5 and columns[2] == "of" and columns[4] == "functions" else {
    fail "malformed native-program coverage receipt"
  }
  let covered = columns[1] as Int
  let functions = columns[3] as Int
  guard covered > 0 and covered <= functions else { fail "native-program covered no function" }
  BuildReceipt(covered:, functions:)
}

# The pinned Cargo nightly places each target unit under build/PACKAGE/HASH.
# Identify only the generated binary by its exact Cargo fingerprint. Refuse
# unfamiliar layouts or mixed units before modifying anything.
proc generated_units(profile: Path) [fs, error] -> Result[List[Path], Error] {
  let root = fp"{profile}/build/xsh"
  guard root.exists(follow_symlinks: false) and root.resolve()? == root else {
    fail "missing exact pinned Cargo generated-unit directory"
  }
  collect {
    for entry in fs.children(root)? {
      continue unless fs.stat(entry.path, follow_symlinks: false)?.kind == "dir"
      let fingerprint = fp"{entry.path}/fingerprint"
      let marker = fp"{fingerprint}/bin-native-program"
      continue unless marker.exists(follow_symlinks: false)
      let expected = ["bin-native-program", "bin-native-program.json", "dep-bin-native-program", "output-bin-native-program", "invoked.timestamp"]
      guard entry.name.byte_len() == 16 and entry.path.resolve()? == entry.path and fingerprint.resolve()? == fingerprint and
        fs.stat(marker, follow_symlinks: false)?.kind == "file" and
        fs.stat(fp"{fingerprint}/bin-native-program.json", follow_symlinks: false)?.kind == "file" and
        (fs.children(fingerprint)? |> all .name in expected) else {
        fail f"refusing unknown or mixed generated-unit fingerprint {entry.path}"
      }
      let output = fp"{entry.path}/out"
      guard output.resolve()? == output and fs.stat(fp"{output}/native_program", follow_symlinks: false)?.kind == "file" and
        (fs.children(output)? |> all .name.starts_with("native_program")) and
        (fs.children(entry.path)? |> all .name in ["out", "fingerprint"]) else {
        fail f"refusing unknown generated-unit output layout {entry.path}"
      }
      for file in fs.children(fingerprint)? {
        guard fs.stat(file.path, follow_symlinks: false)?.kind == "file" else { fail "generated fingerprint has a non-regular entry" }
      }
      for file in fs.children(output)? {
        guard fs.stat(file.path, follow_symlinks: false)?.kind == "file" else { fail "generated output has a non-regular entry" }
      }
      yield entry.path
    }
  }
}

proc generated_state(profile: Path) [fs, error] -> Result[Map[measure.Entry], Error] {
  var state: Map[measure.Entry] = {}
  for unit in generated_units(profile)? {
    for name in ["fingerprint/bin-native-program", "fingerprint/bin-native-program.json", "out/native_program"] {
      let stat = fs.stat(fp"{unit}/{name}", follow_symlinks: false)?
      state[f"{unit.name()}/{name}"] = measure.Entry(size: stat.size, inode: stat.ino, mtime_ns: stat.mtime_ns)
    }
  }
  state
}

## Reset only generated native-program units from the dedicated qualification
## target directory. The already built xsh, native-lex and dependencies stay.
export proc reset_generated(profile: Path) [fs, error] -> Result[List[Str], Error] {
  let units = generated_units(profile)?
  guard !units.is_empty() else { fail "the previously qualified generated binary has no known Cargo unit" }
  let binary = fp"{profile}/native-program"
  let depfile = fp"{profile}/native-program.d"
  guard fs.stat(binary, follow_symlinks: false)?.kind == "file" else { fail "missing pinned Cargo generated executable" }
  if depfile.exists(follow_symlinks: false) {
    guard fs.stat(depfile, follow_symlinks: false)?.kind == "file" else { fail "unexpected generated depfile kind" }
  }
  # Plan and validate every unit before deletion.
  for unit in units { unit.remove() }
  binary.remove()
  if depfile.exists(follow_symlinks: false) { depfile.remove() }
  guard generated_units(profile)?.is_empty() and !binary.exists(follow_symlinks: false) else {
    fail "generated-program target is not cold after scoped reset"
  }
  [unit.name() for unit in units]
}

## Pinned Forge records every actual rustc unit when FORGE_TIMINGS_LOG is set.
## Require the specific generated binary, not an aggregate Cargo build count.
export pure forge_units(log: Str) -> Result[List[ForgeUnit], Error] {
  collect {
    for line in log.lines() {
      continue unless line.starts_with("unit\t")
      let columns = line.split("\t")
      guard columns.len() == 10 and columns[4] as Int > 0 and columns[5] as Int >= columns[4] as Int else {
        fail "malformed pinned Forge timing unit"
      }
      yield ForgeUnit(name: columns[1], target: columns[2], kinds: columns[3], start: columns[4] as Int, end: columns[5] as Int, status: columns[6], backend: columns[7], detail: columns[8], invocation: columns[9])
    }
  }
}

## Qualify the actual generated binary compilation route; absence is never a cold proof.
export pure generated_route(units: List[ForgeUnit], cold: Bool) -> Result[Str, Error] {
  return Ok("no-wrapper-observed") when !cold and units.is_empty()
  guard units.len() == 1 else { fail "measured native builder compiled unrelated runtime units or has no cold compile receipt" }
  let unit = units[0]
  guard unit.name == "native_program" and unit.target == TARGET and unit.kinds == "bin" else { fail "measured Forge unit is not native-program for the pinned target" }
  return Ok("forge-compiled") when unit.status == "miss" and unit.backend == "forge"
  return Ok("forge-store-hit") when !cold and unit.status == "hit" and unit.backend == "store"
  fail "native-program did not produce the required cold or warm strict Forge receipt"
}

proc measure_arm(
  ctx: Context,
  script: Path,
  directory: Path,
  compiled: Bool,
) [fs, process, env, time, error] -> Result[Work, Error] {
  directory.mkdir()
  let binary = fp"{directory}/ratchets"
  let cache = fp"{directory}/cache"
  cache.mkdir()
  cache.chmod(0o700)
  let program = Program(xsh: ctx.interpreter, script:, artifact: if compiled { binary } else { null })
  var cold_image = ""
  var cold_package = ""
  var generated_before: Map[measure.Entry] = {}
  let profile = fp"{env.get("CARGO_TARGET_DIR")?}/{TARGET}/verification"
  let store = fp"{directory}/forge-store"
  if compiled {
    guard !store.exists(follow_symlinks: false) else { fail "the per-round Forge store was not fresh" }
    store.mkdir()
    store.chmod(0o700)
    guard (fs.children(store)? |> count()) == 0 else { fail "the per-round Forge store was not empty" }
  }
  var cold_cache: Map[measure.Entry] = {}
  let phases: List[Arm] = collect {
    for phase in ["cold", "warm"] {
      let report = fp"{directory}/{phase}.json"
      let build_time = if compiled {
        let receipt = fp"{directory}/{phase}.build.log"
        if phase == "cold" {
          let packaging = package_path(ctx, script)?
          if packaging.exists(follow_symlinks: false) { packaging.remove() }
          let reset = reset_generated(profile)?
          measure.write_json(fp"{directory}/cold-reset.json", {removed_units: reset, store: store.display(), store_empty: true})
        }
        let timing_log = fp"{directory}/{phase}.forge-units.txt"
        guard !timing_log.exists(follow_symlinks: false) else { fail "Forge timing log already exists" }
        # Keep the actual public cargo dev invocation. The pinned Forge wrapper
        # writes the real compile/store receipt from within that invocation.
        let built = build(ctx, script, binary, cache, receipt, extra: {FORGE_STORE: store.display(), FORGE_TIMINGS_LOG: timing_log.display()})?
        let log = if timing_log.exists() { timing_log.read_text()? } else { "" }
        let units = forge_units(log)?
        let route = generated_route(units, phase == "cold")?
        let state = generated_state(profile)?
        guard !state.is_empty() else { fail "the actual generated Cargo unit is missing after build" }
        if phase == "cold" { generated_before = state }
        if route == "no-wrapper-observed" {
          guard state == generated_before else { fail "generated unit changed without a Forge compilation receipt" }
        }
        measure.write_json(fp"{directory}/{phase}.forge-route.json", {route, units, generated_state: state})

        let identity = measure.sha256_file(binary)?
        let packaged = package_hash(package_identity(ctx, script)?)
        if phase == "cold" {
          cold_image = identity
          cold_package = packaged
        } else {
          guard packaged == cold_package and identity == cold_image else {
            fail "unchanged native build emitted different package or executable bytes"
          }
        }
        {wall: built.wall_ns, cpu: built.user_ns + built.system_ns}
      } else {
        {wall: 0, cpu: 0}
      }
      let argv = ["check", "--root", ctx.repo.display(), "--report", report.display()]
      let launched = invoke(ctx, program, argv, if compiled { "off" } else { cache.display() }, false)?
      guard launched.status == 0 and launched.stderr.is_empty() and !launched.stdout.is_empty() and report.exists() else {
        fail f"timed {phase} ratchets failed: {launched.stderr.utf8() ?? "<bytes>"}"
      }
      if !compiled {
        let entries = measure.entries(cache)?
        if phase == "cold" {
          guard !entries.is_empty() else { fail "interpreter did not store its cold prepared image" }
          cold_cache = entries
        } else {
          guard entries == cold_cache else { fail "unchanged interpreted rerun changed the prepared image" }
        }
      }
      yield Arm(
        wall_ns: launched.wall_ns,
        cpu_ns: launched.user_ns + launched.system_ns,
        build_wall_ns: build_time.wall,
        build_cpu_ns: build_time.cpu,
        stdout: launched.stdout as Str,
        report_sha256: measure.sha256_file(report)?,
        artifact_sha256: if compiled { cold_image } else { null },
        package_sha256: if compiled { cold_package } else { null },
      )
    }
  }
  if compiled {
    # Qualify the exact executable timed in both phases with an untimed
    # actual dispatch on the same unmodified ratchets workload.
    verify_static(ctx, binary, fp"{directory}/native.elf.txt")
    let witness = fp"{directory}/witness.json"
    let before = measure.sha256_file(binary)?
    guard before == cold_image else { fail "measured binary changed before dispatch witness" }
    let launched = invoke(ctx, program, ["check", "--root", ctx.repo.display(), "--report", witness.display()], "off", true)?
    fp"{directory}/native-dispatch.stderr".write(launched.stderr)
    let observed = result(program, launched.status, launched.stdout, launched.stderr, true)?
    guard observed.status == 0 and observed.stderr.is_empty() and saw(observed.dispatch, "join_tokens") and
      observed.stdout as Str == phases[0].stdout and measure.sha256_file(witness)? == phases[0].report_sha256 and
      measure.sha256_file(binary)? == before and package_hash(package_identity(ctx, script)?) == cold_package else {
      fail "measured native artifact did not dispatch the ratchets lexer with exact output"
    }
  }
  Work(cold: phases[0], warm: phases[1])
}

pure wall(arm: Arm) -> Int { arm.wall_ns + arm.build_wall_ns }

pure budget(pairs: List[Pair]) -> Result[Budget, Error] {
  var noise = RATIO_SCALE
  let ratios: List[Int] = collect {
    for pair in pairs {
      let left = wall(pair.interp)
      let right = wall(pair.control)
      let native = wall(pair.native)
      guard left > 0 and right > 0 and native > 0 else { fail "invalid zero wall sample" }
      let spread = if left > right { left * RATIO_SCALE / right } else { right * RATIO_SCALE / left }
      if spread > noise { noise = spread }
      yield left * RATIO_SCALE / native
    }
  }
  let speed = measure.describe(ratios)?.median / RATIO_SCALE.float()
  let factor = noise.float() / RATIO_SCALE.float()
  Budget(median_speed: speed, control_noise: factor, lower_speed: speed / factor)
}

pure report_equal(a: Arm, b: Arm) -> Bool {
  a.stdout == b.stdout and a.report_sha256 == b.report_sha256
}

proc benchmark(ctx: Context, rounds: Int) [fs, process, env, time, error, io] {
  guard rounds >= 3 and rounds <= 5 else { fail "timed ratchets require 3 to 5 interleaved rounds" }
  let runtime = env.get("CARGO_TARGET_DIR")?
  guard runtime.starts_with("/") and fs.stat(fp"{runtime}")?.kind == "dir" else {
    fail "timing requires the pinned prewarmed Cargo target directory"
  }
  # Only the dedicated pinned hosted target is eligible for destructive
  # generated-unit reset. Alternative build-dir layouts must qualify first.
  let expected_target = fp"{ctx.repo}/.work/native-program/target"
  guard fp"{runtime}" == expected_target and expected_target.resolve()? == expected_target and
    env.get_or("CARGO_BUILD_BUILD_DIR", "")? == "" and env.get_or("CARGO_INCREMENTAL", "")? == "0" else {
    fail "cold timing requires the dedicated pinned non-incremental Cargo target layout"
  }
  for name in ["FORGE_TURBO", "FORGE_CGU_CACHE", "FORGE_FAST_NOOP", "FORGE_STORE_INCREMENTAL"] {
    guard env.get_or(name, "")? in ["", "0", "false", "no", "off"] else {
      fail f"cold timing requires disabled shared secondary cache: {name}"
    }
  }
  guard env.get_or("FORGE_TIMINGS_LOG", "")? == "" else { fail "unexpected inherited Forge timing log" }
  let script = fp"{ctx.repo}/{RATCHETS}"
  let revision = env.get("XSH_SOURCE_REVISION")?
  guard revision.byte_len() == 40 and env.get("CARGO_BUILD_TARGET")? == TARGET and
    env.get("XSH_CODEGEN")? == "forge" and env.get("FORGE_NO_LLVM_FALLBACK")? == "1" else { fail "timing requires the pinned strict Forge/musl build" }
  verify_checkout(ctx, revision)
  let matched_xsh = fp"{runtime}/{TARGET}/verification/xsh"
  guard matched_xsh.resolve()? == ctx.interpreter else { fail "benchmark requires the same-revision verification xsh" }
  verify_static(ctx, ctx.interpreter, fp"{ctx.work}/interpreter.elf.txt")
  let version = measure.launch([ctx.interpreter.display(), "--version"], ctx.work, {LC_ALL: "C"}, ISOLATE, 10s, ctx.work)?
  let version_text = version.stdout as Str
  guard version.status == 0 and version.stderr.is_empty() and version_text.starts_with("xsh ") and version_text.trim().ends_with(f"({revision})") else {
    fail "matched interpreter does not report the exact clean runtime revision"
  }
  let interpreter_sha = measure.sha256_file(ctx.interpreter)?
  let original_script = measure.sha256_file(script)?
  let original_metrics = measure.sha256_file(fp"{ctx.repo}/dev/source_metrics.xsh")?
  let cpu_affinity = process.affinity()?
  let samples: List[Pair] = collect {
    for round in range(rounds) {
      let order = [
        ["interp", "native", "control"],
        ["native", "control", "interp"],
        ["control", "interp", "native"],
      ][round % 3]
      let observed = {
        name: measure_arm(ctx, script, fp"{ctx.work}/round-{round}-{name}", name == "native")?
        for name in order
      }
      let cold = Pair(mode: "cold", round:, interp: observed["interp"].cold, control: observed["control"].cold, native: observed["native"].cold)
      let warm = Pair(mode: "warm", round:, interp: observed["interp"].warm, control: observed["control"].warm, native: observed["native"].warm)
      for pair in [cold, warm] {
        guard report_equal(pair.interp, pair.control) and report_equal(pair.interp, pair.native) and
          report_equal(pair.interp, cold.interp) else { fail f"round {round} {pair.mode} timed output differed" }
        yield pair
      }
    }
  }
  verify_checkout(ctx, revision)
  guard interpreter_sha == measure.sha256_file(ctx.interpreter)? and original_script == measure.sha256_file(script)? and
    original_metrics == measure.sha256_file(fp"{ctx.repo}/dev/source_metrics.xsh")? else {
    fail "ratchet source or matched interpreter changed during measurement"
  }
  let row0 = samples[0].interp
  for pair in samples {
    guard report_equal(row0, pair.interp) else { fail "input report changed across rounds" }
  }
  let cold = budget(samples |> where .mode == "cold" |> collect)?
  let warm = budget(samples |> where .mode == "warm" |> collect)?
  measure.write_json(fp"{ctx.work}/ratchets-timing.json", {
    interpreter_sha256: interpreter_sha,
    ratchets_sha256: original_script,
    source_metrics_sha256: original_metrics,
    runtime,
    revision,
    target: TARGET,
    cpu_affinity,
    cold,
    warm,
    samples: samples,
  })
  print f"ratchets cold build+run: {cold.median_speed}x median, {cold.lower_speed}x after A/A control"
  print f"ratchets unchanged rebuild+run: {warm.median_speed}x median, {warm.lower_speed}x after A/A control"
  guard cold.lower_speed >= 2.0 and warm.lower_speed >= 2.0 else { fail "ratchets below the 2x end-to-end promotion gate" }
}


pure check_budget_control() -> Result[Unit, Error] {
  let original = Arm(wall_ns: 100, cpu_ns: 70, build_wall_ns: 0, build_cpu_ns: 0, stdout: "ok", report_sha256: "same", artifact_sha256: null, package_sha256: null)
  let control = Arm(wall_ns: 110, cpu_ns: 75, build_wall_ns: 0, build_cpu_ns: 0, stdout: "ok", report_sha256: "same", artifact_sha256: null, package_sha256: null)
  let candidate = Arm(wall_ns: 40, cpu_ns: 30, build_wall_ns: 10, build_cpu_ns: 10, stdout: "ok", report_sha256: "same", artifact_sha256: null, package_sha256: null)
  let observed = budget([Pair(mode: "cold", round: 0, interp: original, control:, native: candidate)])?
  guard observed.median_speed == 2.0 and observed.control_noise == 1.1 and observed.lower_speed < 2.0 else {
    fail "benchmark oracle ignored build cost or A/A variation"
  }
  let sample = builder_receipt(b"interpreted: f: refusal\ncompiled: 1 of 2 functions\n")?
  guard sample.covered == 1 and sample.functions == 2 else {
    fail "benchmark oracle misread a build receipt"
  }
  Ok()
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  let options = cli.parse(args, {
    action: {positional: true, form: "self-test|correctness|measure"},
    repo: {form: "--repo PATH", default: "."},
    work: {form: "--work PATH"},
    interpreter: {form: "--interpreter PATH"},
    cargo: {form: "--cargo PATH", default: "cargo"},
    inventory: {form: "--inventory PATH", default: ""},
    xts: {form: "--xts PATH", default: ""},
    scope: {form: "--scope all|inventory|interruptions|scanner|width|ratchets", default: "all"},
    rounds: {form: "--rounds N", default: 3},
  })?
  guard let work = options.work else { fail "--work is required" }
  guard let interpreter = options.interpreter else { fail "--interpreter is required" }
  let ctx = Context(
    repo: fp"{options.repo}".resolve()?,
    work: fp"{work}".resolve()?,
    interpreter: fp"{interpreter}".resolve()?,
    cargo: options.cargo,
    inventory: options.inventory,
    xts: options.xts,
  )
  guard (fs.children(ctx.work)? |> count()) == 0 and fs.stat(ctx.work)?.mode % 64 == 0 else {
    fail "qualification requires an empty, private work directory"
  }
  if options.action == "measure" { benchmark(ctx, options.rounds); return }
  guard options.action in ["self-test", "correctness"] else { fail "unknown qualification mode" }
  let self_test = options.action == "self-test"
  let scope = options.scope
  guard scope in ["all", "inventory", "interruptions", "scanner", "width", "ratchets"] else { fail "unknown correctness scope" }
  guard !self_test or scope == "all" else { fail "self-test exercises all interpreter controls" }
  if self_test { check_budget_control() }
  if !self_test and scope in ["all", "inventory"] { inventory(ctx) }
  if scope in ["all", "interruptions"] {
    let sources = fp"{ctx.work}/fixture-sources"
    sources.mkdir()
    for name in ["interrupt.xsh", "escalation.xsh", "spin.xsh"] {
      fp"{ctx.repo}/{FIXTURES}/{name}".copy(to: fp"{sources}/{name}")
    }
    signals(ctx, sources, self_test)
    fixture_results(ctx, sources, self_test)
    traceback_routes(ctx, self_test)
    caught_routes(ctx, self_test)
  }
  if !self_test and scope in ["all", "scanner"] { scanner(ctx) }
  if scope in ["all", "width"] { width_spread_routes(ctx, self_test) }
  if scope in ["all", "ratchets"] { ratchets(ctx, self_test) }
}
