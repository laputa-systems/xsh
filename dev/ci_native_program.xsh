##! Qualifies the generated whole-program executable rather than native-lex's in-process comparison.
##! Run with an exact interpreter and, outside self-test, the pinned x86-64 Linux Forge build environment.
##! `self-test` never calls the native builder. `correctness` requires the verified inventory input.
##! `measure` requires the same qualified build tree and matched verification interpreter.
##! `measure-kit` qualifies inventory and ratchets with an installed revision-bound kit, then measures build+run.
##! `built-ratchets` qualifies a ratchets program that was already built, which `--program` names.
##! Example: xsh dev/ci_native_program.xsh -- correctness --work "$work" --interpreter "$xsh" --inventory "$input"

use performance.measure
use native_stuff_input as stuff_input

const FIXTURES = "dev/fixtures/native-program"
const RATCHETS = "dev/ratchets.xsh"
const INVENTORY = "experiments/native-lex/inventory.xsh"
const RATIO_SCALE = 1000000
const TARGET = "x86_64-unknown-linux-musl"
const XTS_REVISION = "7f12fb213ae291620fe7fce193a1c1f7b1031a40"
const DISPATCH = "xsh-native-dispatch\t"
const KIT_RECEIPT = "native-kit-receipt\t"
const PROOF_FILE = rx"^[0-9a-f]{64}\.proof-(whole|command-none|command-[0-9]+|module|unit)\.xshprep$"
const MEMO_FILE = rx"^[0-9a-f]{64}\.xshexe$"
const IMAGE_FILE = rx"^[0-9a-f]{64}\.(whole|command-none|command-[0-9]+|module|unit)\.xshprep$"
const OTHER_FILE = rx"^[0-9a-f]{64}\.(manifest|cli)\.xshprep$"
const ISOLATE = [
  "XSH_MODULE_PATH",
  "XSH_PREPARED_CACHE_RECEIPT",
  "XSH_COVERAGE_TRACE_DIR",
  "XSH_COVERAGE_COUNTED_V1_DIR",
  "XSH_INTERNAL_TEST_FORCE_FRAMES",
  "XSH_NATIVE_TEST_DISPATCH",
  "XSH_OWN_RSS_OBSERVATION",
]

type Kit = {dir: Path, manifest: Str, envelope: Str, revision: Str, translator: Str, require_proof: Bool}
type KitMember = {name: Str, size: Int, sha256: Str, mode: Int}
type KitBuildReceipt = {
  route: Str, runtime_revision: Str, target: Str, profile: Str,
  manifest_sha256: Str, toolchain_envelope: Str, translator_sha256: Str, rustc_units: Int,
  output: Str, output_sha256: Str, output_size: Int, program_sha256: Str, package_format: Str, package_members: List[KitMember],
}
type Context = {repo: Path, work: Path, interpreter: Path, cargo: Str, inventory: Str, xts: Str, kit: Kit?}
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
type Package = {image: Str, proof: Str, sources: Str, generated: Str}
type FrozenInput = {name: Str, sha256: Str, size: Int}
type InputLock = {inputs: List[FrozenInput]}
type Receipt = {stderr: Bytes, calls: List[Str]}
type StuffCase = {name: Str, argv: List[Str], skipped: Str?, status: Int, stdout: Str, stderr: Str?, witness: List[Str]}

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


pure kit_package_hash(row: KitBuildReceipt) -> Result[Str, Error] {
  let members = row.package_members |> sort-by .name |> collect
  bytes.from_text(json.encode({format: row.package_format, members})?).sha256().hex()
}

pure kit_build_receipt(output: Bytes, kit: Kit, script_sha: Str, artifact: Str, artifact_sha: Str, artifact_size: Int) -> Result[KitBuildReceipt, Error] {
  let rows = output.utf8()?.lines() |> where .starts_with(KIT_RECEIPT) |> collect
  guard rows.len() == 1 else { fail "missing or duplicate prebuilt kit receipt" }
  let row = json.decode(rows[0][KIT_RECEIPT.byte_len()..])?.require(KitBuildReceipt)?
  guard row.route == "prebuilt-kit" and row.runtime_revision == kit.revision and
    row.target == TARGET and row.profile == "verification" and row.manifest_sha256 == kit.manifest and
    row.toolchain_envelope == kit.envelope and row.translator_sha256 == kit.translator and row.rustc_units == 1 and
    row.output == artifact and row.output_sha256 == artifact_sha and row.output_size == artifact_size and artifact_size > 0 and
    row.program_sha256 == script_sha else {
    fail "native kit did not report the exact pinned build route and artifact"
  }
  var names: Set[Str] = set.empty()
  for member in row.package_members {
    guard member.name != "" and !(member.name in names) and member.size >= 0 and
      (member.name.split("/") |> all . != "" and . != "." and . != "..") and "\n" not in member.name and "\t" not in member.name and
      rx"^[0-9a-f]{64}$".matches(member.sha256) and member.mode >= 0 and member.mode < 512 else {
      fail "invalid or duplicate package member in native kit receipt"
    }
    if member.name in ["compiled.rs", "image", "sources", "proof"] {
      guard member.size > 0 else { fail "empty required package member in native kit receipt" }
    }
    names = names.add(member.name)
  }
  guard "compiled.rs" in names and "image" in names and "sources" in names else { fail "incomplete native kit package receipt" }
  let has_proof = "proof" in names
  guard (row.package_format == "embedded-proof" and has_proof) or
    (row.package_format == "full-verification" and !has_proof and !kit.require_proof) else { fail "native kit proof format contradicts its members or required proof pin" }
  row
}

# This is an already installed kit. Its manifest digest comes from a trusted
# input pin, not from the installed bytes. Verify the interpreter member before
# running any version, builder, or interpreted control command. The canonical
# builder independently revalidates the complete kit and toolchain every call.
proc verify_kit_input(ctx: Context, kit: Kit) [fs, error] {
  guard rx"^[0-9a-f]{40}$".matches(kit.revision) and rx"^[0-9a-f]{64}$".matches(kit.manifest) and
    rx"^[0-9a-f]{64}$".matches(kit.envelope) and rx"^[0-9a-f]{64}$".matches(kit.translator) else {
    fail "kit requires the exact revision and all trusted identity digests"
  }
  let path = fp"{kit.dir}/manifest.json"
  guard path.resolve()? == path and fs.stat(path, follow_symlinks: false)?.kind == "file" and
    measure.sha256_file(path)? == kit.manifest else { fail "kit manifest identity mismatch" }
  let manifest = json.read(path)?.require(Map[Any])?
  guard manifest.get("source_revision")?.require(Str)? == kit.revision and
    manifest.get("target")?.require(Str)? == TARGET and manifest.get("profile")?.require(Str)? == "verification" and
    manifest.get("envelope")?.require(Str)? == kit.envelope else { fail "kit manifest does not match the pinned runtime identity" }
  let members = manifest.get("members")?.require(List[KitMember])?
  let matched = members |> where .name == "bin/xsh" |> collect
  let interpreter = fp"{kit.dir}/bin/xsh"
  guard matched.len() == 1 and interpreter.resolve()? == interpreter and interpreter == ctx.interpreter and
    fs.stat(interpreter, follow_symlinks: false)?.kind == "file" and interpreter.executable() and
    fs.stat(interpreter)?.size == matched[0].size and fs.stat(interpreter)?.mode % 512 == matched[0].mode and
    measure.sha256_file(interpreter)? == matched[0].sha256 else {
    fail "interpreted control is not the installed kit's pinned interpreter"
  }
}

proc kit_build(ctx: Context, kit: Kit, script: Path, artifact: Path, cache: Path, receipt: Path, module_root: Str, extra: Map[Str]) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  guard extra.is_empty() else { fail "kit builds cannot inherit the source Cargo timing route" }
  let before = measure.sha256_file(script)?
  let builder = fp"{ctx.repo}/dev/main.xsh"
  var overlay: Map[Str] = {LC_ALL: "C", XDG_CACHE_HOME: cache.display(), XSH_PREPARED_CACHE: "off"}
  let unset = if module_root == "" { ISOLATE } else { ISOLATE |> where . != "XSH_MODULE_PATH" |> collect }
  if module_root != "" { overlay["XSH_MODULE_PATH"] = module_root }
  let argv = [ctx.interpreter.display(), builder.display(), "--", "native", "--target", TARGET,
    script.display(), "--out", artifact.display(), "--kit-dir", kit.dir.display(),
    "--kit-manifest", kit.manifest, "--kit-envelope", kit.envelope, "--kit-revision", kit.revision, "--kit-translator", kit.translator]
  let built = measure.launch(argv, ctx.repo, overlay, unset, 900s, ctx.work)?
  receipt.write(bytes.concat([built.stdout, built.stderr]))
  guard built.status == 0 and artifact.exists(follow_symlinks: false) and artifact.resolve()? == artifact and
    fs.stat(artifact, follow_symlinks: false)?.kind == "file" and artifact.executable() and measure.sha256_file(script)? == before else {
    fail f"prebuilt kit build failed or changed its source ({built.status}): {built.stderr.utf8() ?? "<bytes>"}"
  }
  let coverage = builder_receipt(built.stdout)?
  let artifact_before = fs.stat(artifact, follow_symlinks: false)?
  guard artifact_before.kind == "file" and artifact_before.size > 0 else { fail "native artifact is not a nonempty regular file" }
  let artifact_sha = measure.sha256_file(artifact)?
  let artifact_after = fs.stat(artifact, follow_symlinks: false)?
  guard artifact_after.kind == "file" and artifact_before.dev == artifact_after.dev and
    artifact_before.ino == artifact_after.ino and artifact_before.mode == artifact_after.mode and
    artifact_before.size == artifact_after.size and artifact_before.mtime_ns == artifact_after.mtime_ns and
    artifact_before.ctime_ns == artifact_after.ctime_ns else { fail "native artifact changed during identity observation" }
  let row = kit_build_receipt(built.stdout, kit, before, artifact.display(), artifact_sha, artifact_before.size)?
  measure.write_json(fp"{receipt}.kit.json", row)
  measure.write_json(fp"{receipt}.package.json", {coverage, package_sha256: kit_package_hash(row)?, binary_sha256: row.output_sha256})
  built
}

proc build(ctx: Context, script: Path, artifact: Path, cache: Path, receipt: Path, module_root = "", extra: Map[Str] = {}) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  if let kit = ctx.kit { return kit_build(ctx, kit, script, artifact, cache, receipt, module_root, extra) }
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
  let proof = measure.sha256_file(fp"{directory}/proof")?
  let sources = measure.sha256_file(fp"{directory}/sources")?
  let generated = measure.sha256_file(fp"{directory}/compiled.rs")?
  Package(image:, proof:, sources:, generated:)
}

pure package_hash(package: Package) -> Str {
  bytes.from_text(f"{package.image}\n{package.proof}\n{package.sources}\n{package.generated}\n").sha256().hex()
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

# Remove only witnesses bound to the exact generated index/name table, and
# the exact executable identity of a single structured status-3 diagnostic.
pure stuff_result(program: Program, status: Int, stdout: Bytes, stderr: Bytes, observed: Bool, table: Map[Str]) -> Result[Exit, Error] {
  let executable = (program.artifact ?? program.xsh).display()
  var calls: List[Str] = []
  var diagnostics = 0
  let stable = collect {
    for line in stderr.utf8()?.split("\n") {
      if line.starts_with(DISPATCH) {
        guard observed else { fail "unexpected dispatch in ordinary or uninstrumented execution" }
        let fields = line.split("\t")
        guard fields.len() == 3 and fields[0] == "xsh-native-dispatch" else { fail "malformed Stuff dispatch receipt" }
        let index = fields[1] as Int
        guard index >= 0 and f"{index}" == fields[1] and fields[1] in table and table[fields[1]] == fields[2] else { fail "Stuff dispatch differs from exact generated table" }
        calls += [fields[2]]
      } else if line.starts_with("executable: ") {
        guard status == 3 and line == "executable: " + executable else { fail "wrong Stuff diagnostic executable identity" }
        diagnostics += 1
        yield "executable: <invoked program>"
      } else {
        yield line
      }
    }
  }
  guard diagnostics == (if status == 3 { 1 } else { 0 }) else { fail "missing or duplicate diagnostic executable identity" }
  Exit(status:, stdout:, stderr: bytes.from_text(stable.join("\n")), dispatch: calls)
}

proc stuff_table(ctx: Context, script: Path) [fs, error] -> Result[Map[Str], Error] {
  let packaging = package_path(ctx, script)?
  let rows = fp"{packaging}/compiled.rs".read_lines()? |> where .trim().starts_with("Native { index: ") |> collect
  var table: Map[Str] = {}
  for row in rows {
    let fields = row.trim().split(", name: \"")
    guard fields.len() == 2 and fields[0].starts_with("Native { index: ") else { fail "invalid Stuff generated table row" }
    let key = fields[0]["Native { index: ".byte_len()..]
    let index = key as Int
    let name = fields[1].split("\"")[0]
    guard index >= 0 and f"{index}" == key and !name.is_empty() and key not in table else { fail "invalid or duplicate Stuff generated table row" }
    table[key] = name
  }
  guard !table.is_empty() else { fail "Stuff generated dispatch table is empty" }
  fp"{ctx.work}/stuff-native-table.txt".write_lines(rows)
  table
}

proc stuff_observation(ctx: Context, stuff: Path, script: Path, revision: Str) [fs, error] -> Result[Package, Error] {
  let path = fp"{ctx.repo}/.work/native-program/real-stuff-observation.json"
  let qualification = fp"{ctx.repo}/.work/native-program/real-stuff-observation-qualification.json"
  for file in [path, qualification] {
    guard file.resolve()? == file and fs.stat(file, follow_symlinks: false)?.kind == "file" else { fail "Stuff observation receipt must be canonical regular file" }
  }
  let raw = json.read(path)?.require(Map[Any])?
  let receipt = json.read(qualification)?.require(Map[Any])?
  guard receipt["revision"].require(Str)? == revision and receipt["stuff_revision"].require(Str)? == stuff_input.REVISION and
    receipt["observation_sha256"].require(Str)? == measure.sha256_file(path)? and receipt["clean_checkout_before_and_after"].require(Bool)? and
    receipt["named_test_passed"].require(Bool)? and receipt["authority"].require(Str)? == "none" and
    raw["format"].require(Str)? == "xsh-native-stuff-path-filter-observation/1" and raw["authority"].require(Str)? == "none" and
    raw["kit_identity"].require(Str)? == "not-checked" and raw["runtime_eligibility"].require(Str)? == "not-checked" and
    raw["observed_proof_identity"].require(Str)? == f"xsh-native-embedded-v1:{revision}" and
    raw["operand"].require(Str)? == script.display() and raw["canonical"].require(Str)? == script.display() and
    raw["importer"].require(Str)? == script.display() and raw["cwd"].require(Str)? == ctx.repo.display() and
    raw["project_root"].require(Str)? == stuff.display() else { fail "Stuff observation does not bind exact revision and checkout" }
  let image = raw["image_sha256"].require(Str)?
  let proof = raw["proof_sha256"].require(Str)?
  let sources = raw["sources_sha256"].require(Str)?
  guard [image, proof, sources] |> all rx"^[0-9a-f]{64}$".matches(.) else { fail "invalid Stuff observed member digest" }
  measure.write_json(fp"{ctx.work}/stuff-observed-package.json", {revision, receipt_sha256: measure.sha256_file(path)?,
    qualification_sha256: measure.sha256_file(qualification)?, image, proof, sources, authority: "none"})
  Package(image:, proof:, sources:, generated: "")
}

proc stuff_checked_package(ctx: Context, script: Path) [fs, error] -> Result[Package, Error] {
  let packaging = package_path(ctx, script)?
  guard packaging.resolve()? == packaging else { fail "noncanonical Stuff build package directory" }
  for name in ["image", "proof", "sources", "compiled.rs"] {
    let file = fp"{packaging}/{name}"
    let metadata = fs.stat(file, follow_symlinks: false)?
    guard file.resolve()? == file and metadata.kind == "file" and metadata.size > 0 else { fail "invalid Stuff build package member" }
  }
  package_identity(ctx, script)
}

# Exercise the actual checkout, never a copied source or synthetic wrapper.
proc stuff_invoke(ctx: Context, stuff: Path, program: Program, row: StuffCase, label: Str, observe: Bool, table: Map[Str]) [fs, process, env, time, error] -> Result[Exit, Error] {
  var overlay: Map[Str] = {LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_NATIVE_TEST_DISPATCH: if observe { "1" } else { "0" }}
  let remove = [@ISOLATE, "XSH_PREPARED_CACHE_VERIFY", "XSH_PREPARED_CACHE_ORACLE", "SKIPPED_OK"] |> where . != "XSH_NATIVE_TEST_DISPATCH" |> collect
  if let skipped = row.skipped { overlay["SKIPPED_OK"] = skipped }
  let unset = remove |> where { |name| !(name in overlay.keys()) } |> collect
  let argv = command(program, row.argv)
  let launched = measure.launch(argv, stuff, overlay, unset, 180s, ctx.work)?
  let prefix = fp"{ctx.work}/stuff-{row.name}-{label}"
  fp"{prefix}.stdout.txt".write(launched.stdout)
  fp"{prefix}.stderr".write(launched.stderr)
  let actual = stuff_result(program, launched.status, launched.stdout, launched.stderr, observe, table)?
  fp"{prefix}.canonical.stderr".write(actual.stderr)
  measure.write_json(fp"{prefix}.json", {argv, cwd: stuff.display(), overlay, unset, status: launched.status,
    stdout_sha256: launched.stdout.sha256().hex(), stderr_sha256: launched.stderr.sha256().hex(), canonical_stderr_sha256: actual.stderr.sha256().hex(), dispatch: actual.dispatch})
  actual
}

proc stuff_routes(ctx: Context, stuff: Path) [fs, process, env, time, error, io] {
  guard !ctx.work.starts_with(stuff) and !ctx.repo.starts_with(stuff) else { fail "Stuff proof must not write into the consumer checkout" }
  stuff_input.verify(stuff, ctx.repo, ctx.work)
  let source = fp"{stuff}/xsh/ci/path_filter.xsh"
  let revision = stuff_input.output(["git", "rev-parse", "HEAD"], ctx.repo, ctx.work)?
  guard env.get("XSH_SOURCE_REVISION")? == revision and stuff == fp"{ctx.repo}/.work/native-program/stuff" else { fail "Stuff scope must use the same tested revision and checkout as observation" }
  let expected = stuff_observation(ctx, stuff, source, revision)?
  guard !package_path(ctx, source)?.exists(follow_symlinks: false) else { fail "Stuff qualification needs a fresh build package directory" }
  let program = Program(xsh: ctx.interpreter, script: source, artifact: null)
  let candidate = build_program(ctx, source, "stuff-path-filter-program", false)?
  guard let artifact = candidate.artifact else { fail "Stuff qualification requires actual native executable" }
  let artifact_sha = measure.sha256_file(artifact)?
  guard artifact.resolve()? == artifact and fs.stat(artifact, follow_symlinks: false)?.kind == "file" and artifact.executable() else { fail "invalid Stuff native artifact" }
  let interpreter_sha = measure.sha256_file(ctx.interpreter)?
  let package = stuff_checked_package(ctx, source)?
  guard package.image == expected.image and package.proof == expected.proof and package.sources == expected.sources else { fail "Stuff canonical package differs from the same-load observation" }
  let table = stuff_table(ctx, source)?
  measure.write_json(fp"{ctx.work}/stuff-built-package.json", {revision, package, artifact_sha256: artifact_sha, interpreter_sha256: interpreter_sha, route: "source-cargo-direct"})
  let paths_table = ".github/ci-changed-paths.txt"
  let clear = "build=false\nfleet=false\n"
  let fleet = "build=false\nfleet=true\n"
  let all = "build=true\nfleet=true\n"
  let a = ["parse_job", "job_result", "problems"]
  let p = ["report", "groups_of", "glob_matches"]
  let rows: List[StuffCase] = [
    {name: "aggregate-success", argv: ["aggregate", "python-free=success"], skipped: null, status: 0, stdout: "", stderr: "", witness: a},
    {name: "aggregate-real-gate", argv: ["aggregate", "changes=success", "fleet-policy=success", "rust=skipped", "ecosystem-smoke=skipped", "mypypi-linux-native=skipped", "dynamic-musl=skipped", "pipeline-independence=skipped", "worker-runtime=skipped"], skipped: "true", status: 0, stdout: "", stderr: "", witness: a},
    {name: "aggregate-skip-allowed", argv: ["aggregate", "python-free=skipped"], skipped: "true", status: 0, stdout: "", stderr: "", witness: a},
    {name: "aggregate-skip-refused", argv: ["aggregate", "python-free=skipped"], skipped: "false", status: 1, stdout: "", stderr: "not ok: python-free was skipped, but the filter did not skip it\n", witness: a},
    {name: "aggregate-failure-order", argv: ["aggregate", "rust=failure", "ecosystem-smoke=cancelled", "worker-runtime="], skipped: "true", status: 1, stdout: "", stderr: "not ok: rust failure\nnot ok: ecosystem-smoke cancelled\nnot ok: worker-runtime has no result\n", witness: a},
    {name: "aggregate-required", argv: ["aggregate", "changes=skipped", "fleet-policy=skipped", "rust=success"], skipped: "true", status: 1, stdout: "", stderr: "not ok: changes was skipped, but the filter did not skip it\nnot ok: fleet-policy was skipped, but the filter did not skip it\n", witness: a},
    {name: "aggregate-verbatim", argv: ["aggregate", "rust=unknown=more", "job space=failed with space", "Δ=失敗"], skipped: null, status: 1, stdout: "", stderr: "not ok: rust unknown=more\nnot ok: job space failed with space\nnot ok: Δ 失敗\n", witness: a},
    {name: "aggregate-dash", argv: ["aggregate", "--flag=success"], skipped: null, status: 0, stdout: "", stderr: "", witness: a},
    {name: "aggregate-malformed", argv: ["aggregate", "rust=success", "--"], skipped: null, status: 3, stdout: "", stderr: null, witness: []},
    {name: "aggregate-empty", argv: ["aggregate", ""], skipped: null, status: 3, stdout: "", stderr: null, witness: []},
    {name: "paths-empty", argv: ["paths", paths_table], skipped: null, status: 0, stdout: clear, stderr: "", witness: []},
    {name: "paths-docs", argv: ["paths", paths_table, "docs/roadmap.md"], skipped: null, status: 0, stdout: clear, stderr: "", witness: p},
    {name: "paths-fleet", argv: ["paths", paths_table, "xsh/repomod/cli.xsh"], skipped: null, status: 0, stdout: fleet, stderr: "", witness: p},
    {name: "paths-mixed", argv: ["paths", paths_table, "docs/roadmap.md", "xsh/repomod/cli.xsh", "Cargo.lock"], skipped: null, status: 0, stdout: all, stderr: "", witness: p},
    {name: "paths-space-unicode", argv: ["paths", paths_table, "tests/fixtures/sp ace/a b.txt", "Δ/名字"], skipped: null, status: 0, stdout: all, stderr: "", witness: p},
    {name: "paths-literal-empty", argv: ["paths", paths_table, ""], skipped: null, status: 0, stdout: all, stderr: "", witness: p},
  ]
  for row in rows {
    let ordinary = stuff_invoke(ctx, stuff, program, row, "ordinary", false, table)?
    guard ordinary.status == row.status and ordinary.stdout == bytes.from_text(row.stdout) else { fail f"Stuff {row.name}: ordinary result differs from pinned oracle" }
    if let stderr = row.stderr {
      guard ordinary.stderr == bytes.from_text(stderr) else { fail f"Stuff {row.name}: ordinary stderr differs from pinned oracle" }
    } else {
      guard !ordinary.stderr.is_empty() else { fail f"Stuff {row.name}: ordinary failure lacked diagnostic" }
    }
    let native = stuff_invoke(ctx, stuff, candidate, row, "native", false, table)?
    let observed = stuff_invoke(ctx, stuff, candidate, row, "dispatch", true, table)?
    parity(f"Stuff {row.name} native", ordinary, native)
    parity(f"Stuff {row.name} dispatch", ordinary, observed)
    guard row.witness.is_empty() or (row.witness |> any { |name| saw(observed.dispatch, name) }) else {
      fail f"Stuff {row.name}: no actual named workload helper dispatched"
    }
    guard measure.sha256_file(artifact)? == artifact_sha and measure.sha256_file(ctx.interpreter)? == interpreter_sha and stuff_checked_package(ctx, source)? == package else { fail "Stuff executable, interpreter or generated package changed" }
  }
  stuff_input.verify(stuff, ctx.repo, ctx.work)
  measure.write_json(fp"{ctx.work}/stuff-execution-summary.json", {format: "xsh-native-stuff-execution/1", authority: "none", route: "source-cargo-direct", revision, package, interpreter_sha256: interpreter_sha,
    stuff_revision: stuff_input.REVISION, cwd: stuff.display(), source: source.display(), artifact_sha256: artifact_sha, rows: rows.len(), passed: true})
  print f"real Stuff ordinary/native/dispatch parity: {rows.len()} rows"
}

# Observe the same owned native inventory executable once, after its existing
# semantic witness passed. This diagnostic never enters a timed arm.
proc observe_inventory_rss(ctx: Context, program: Program, input: Path, admitted: Exit) [fs, process, time, error] {
  guard let artifact = program.artifact else { fail "own RSS observation needs the actual native executable" }
  let executable_sha = measure.sha256_file(artifact)?
  let argv = command(program, [input.display()])
  let out = fp"{ctx.work}/inventory-own-rss.stdout.txt"
  let err = fp"{ctx.work}/inventory-own-rss.stderr"
  let receipt = fp"{ctx.work}/inventory-own-rss.json"
  guard !out.exists(follow_symlinks: false) and !err.exists(follow_symlinks: false) and !receipt.exists(follow_symlinks: false) else {
    fail "own RSS observation evidence already exists"
  }
  let env: Map[Bytes] = {LC_ALL: b"C", XSH_PREPARED_CACHE: b"off", XSH_NATIVE_TEST_DISPATCH: b"1", XSH_OWN_RSS_OBSERVATION: b"1"}
  let plan = process.command_argv(argv[0], argv, cwd: ctx.work, env:, env_clear: true, stdin: p"/dev/null", stdout: out, stderr: err, timeout: 180s)
  let handle = spawn plan?
  guard let done = process.wait_timeout([handle], 180s)? else { fail "own RSS observation did not complete" }
  let status = done.status.shell_code()?
  let stdout = out.read_bytes()?
  let stderr = err.read_bytes()?
  let text = stderr as Str
  let lines = text.split("\n")
  guard lines.len() >= 2 and lines[-1] == "" and (lines |> where .starts_with("xsh-own-rss-observation ") |> count()) == 1 else {
    fail "own RSS observation requires exactly one complete final marker"
  }
  let marker = lines[-2]
  let prefix = f"xsh-own-rss-observation version=1 pid={handle.pid} source=linux-proc-self-status-vmhwm point=after-program-return peak_rss_bytes="
  guard marker.starts_with(prefix) else { fail "own RSS marker identity differs from the owned child" }
  let peak_text = marker[prefix.byte_len()..]
  guard rx"^[0-9]+$".matches(peak_text) else { fail "own RSS observation unavailable or malformed" }
  let peak = peak_text as Int
  guard peak > 0 else { fail "own RSS observation is not positive" }
  let without_marker = bytes.from_text(text[..text.byte_len() - marker.byte_len() - 1])
  let observed = result(program, status, stdout, without_marker, true)?
  parity("inventory own RSS opt-in", admitted, observed)
  guard observed.dispatch == admitted.dispatch and executable_sha == measure.sha256_file(artifact)? else {
    fail "own RSS observation changed native dispatch or executable identity"
  }
  measure.write_json(receipt, {version: 1, pid: handle.pid, source: "linux-proc-self-status-vmhwm", point: "after-program-return",
    peak_rss_bytes: peak, status, argv, executable_sha256: executable_sha, stdout_sha256: stdout.sha256().hex(),
    stderr_sha256: stderr.sha256().hex(), semantic_stderr_sha256: observed.stderr.sha256().hex(), dispatch: observed.dispatch})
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
  observe_inventory_rss(ctx, native, valid_input, admitted)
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
    embedded_proof_parity(ctx, native, sleep, references["short"])
    stale_import(ctx, sources, plain, native, sleep)
  }
}

type ImagePhase = {count: Int, ns: Int}
type ImagePhases = {decode: ImagePhase, structure: ImagePhase, proof: ImagePhase, full: ImagePhase}
type EmbeddedReceipt = {phases: ImagePhases}
type EmbeddedProofWitness = {mode: Str, phases: ImagePhases, dispatch: List[Str]}

# Execute the installed native binary with the trusted proof, forced full verification,
# and the independent full-verifier oracle, while proving actual dispatch and load phases.
proc embedded_proof_parity(ctx: Context, native: Program, sleeper: Str, expected: Exit) [fs, process, env, time, error, io] {
  for mode in ["trusted", "full", "oracle"] {
    let slot = fp"{ctx.work}/embedded-proof-{mode}"
    slot.mkdir()
    let receipt = fp"{slot}/prepared.json"
    let env: Map[Str] = {
      LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_NATIVE_TEST_DISPATCH: "1",
      XSH_PREPARED_CACHE_RECEIPT: receipt.display(),
      XSH_PREPARED_CACHE_VERIFY: if mode == "full" { "full" } else { "" },
      XSH_PREPARED_CACHE_ORACLE: if mode == "oracle" { "1" } else { "" },
    }
    let remove = ISOLATE |> where . != "XSH_NATIVE_TEST_DISPATCH" and . != "XSH_PREPARED_CACHE_RECEIPT" |> collect
    let launched = measure.launch(command(native, [slot.display(), sleeper, "short"]), ctx.work, env, remove, 180s, ctx.work)?
    let actual = result(native, launched.status, launched.stdout, launched.stderr, true)?
    parity(f"embedded proof {mode}", expected, actual)
    guard actual.status == 0 and saw(actual.dispatch, "spin") else { fail f"embedded proof {mode} lacked native dispatch" }
    child_gone(slot)
    let phases = (json.read(receipt)?.require(EmbeddedReceipt)?).phases
    guard phases.decode.count > 0 and phases.structure.count > 0 else { fail f"embedded proof {mode} lacked structural verification" }
    if mode == "trusted" {
      guard phases.proof.count > 0 and phases.full.count == 0 else { fail "embedded proof did not take the verified trust path" }
    } else if mode == "full" {
      guard phases.full.count > 0 and phases.proof.count == 0 else { fail "forced full verification did not run" }
    } else {
      guard phases.proof.count > 0 and phases.full.count > 0 else { fail "embedded proof oracle did not run both paths" }
    }
    measure.write_json(fp"{ctx.work}/embedded-proof-{mode}.json", EmbeddedProofWitness(mode, phases, actual.dispatch))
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
  guard changed_package.sources != old.sources and changed_package.proof != old.proof and changed_package.generated != old.generated and new_sha != old_sha else {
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

proc ratchets(ctx: Context, self_test: Bool, built: Path? = null) [fs, process, env, time, error, io] {
  let script = fp"{ctx.repo}/{RATCHETS}"
  let plain = Program(xsh: ctx.interpreter, script:, artifact: null)
  let native = if let artifact = built {
    Program(xsh: ctx.interpreter, script:, artifact:)
  } else {
    build_program(ctx, script, "ratchets-program", self_test)?
  }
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

# A read-only witness for the exact observed Cargo layout. It never follows a
# symlink or reads an unknown file's contents. The reset still validates its
# original complete allowlist and refuses any unfamiliar unit before deletion.
type LayoutMember = {name: Str, kind: Str, mode: Int, size: Int, inode: Int, mtime_ns: Int}
type LayoutDirectory = {kind: Str, canonical: Bool, mode: Int?, inode: Int?, mtime_ns: Int?, members: List[LayoutMember]}

proc layout_directory(path: Path) -> Result[LayoutDirectory, Error] {
  guard path.exists(follow_symlinks: false) else { return LayoutDirectory(kind: "missing", canonical: false, mode: null, inode: null, mtime_ns: null, members: []) }
  let stat = fs.stat(path, follow_symlinks: false)?
  let canonical = stat.kind == "dir" and path.resolve()? == path
  let members: List[LayoutMember] = if canonical {
    collect {
      for child in fs.children(path)? {
        let member = fs.stat(child.path, follow_symlinks: false)?
        yield LayoutMember(name: child.name, kind: member.kind, mode: member.mode.bit_and(0o7777),
                           size: member.size, inode: member.ino, mtime_ns: member.mtime_ns)
      }
    }
  } else { [] }
  LayoutDirectory(kind: stat.kind, canonical:, mode: stat.mode.bit_and(0o7777), inode: stat.ino, mtime_ns: stat.mtime_ns,
                  members: members |> sort-by .name |> collect)
}

proc layout_marker(root: Path, facts: LayoutDirectory, name: Str) -> Result[Str?, Error] {
  if !facts.canonical or !(facts.members |> any .name == name and .kind == "file") { return null }
  let path = fp"{root}/{name}"
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and path.resolve()? == path else {
    fail "generated layout marker changed during read-only observation"
  }
  measure.sha256_file(path)
}

# Forge adds one identity stamp alongside the generated executable and depfile.
proc generated_output_known(path: Path, output: LayoutDirectory) [fs, error] -> Result[Bool, Error] {
  guard output.canonical and (output.members |> any .name == "native_program" and .kind == "file") else { return false }
  for member in output.members {
    continue if member.name == ".forge-ids" and member.kind == "dir"
    guard member.name in ["native_program", "native_program.d"] and member.kind == "file" else { return false }
  }
  let ids = layout_directory(fp"{path}/.forge-ids")?
  ids.canonical and ids.members.len() == 1 and ids.members[0].name == "native_program" and
    ids.members[0].kind == "file"
}

# Record the exact generated-unit layout and marker identity before any reset.
proc generated_layout_receipt(profile: Path, receipt: Path) {
  guard profile.resolve()? == profile and receipt.parent().resolve()? == receipt.parent() and
    !receipt.starts_with(profile) and !receipt.exists(follow_symlinks: false) else {
    fail "generated layout receipt must be fresh and outside the canonical target profile"
  }
  let root = fp"{profile}/build/xsh"
  let observed = layout_directory(root)?
  let candidates = collect {
    for entry in observed.members {
      continue unless entry.kind == "dir"
      let unit = fp"{root}/{entry.name}"
      let layout = layout_directory(unit)?
      continue unless layout.canonical
      let fingerprint = fp"{unit}/fingerprint"
      let fp_layout = layout_directory(fingerprint)?
      continue unless fp_layout.canonical and (fp_layout.members |> any .name == "bin-native-program")
      let output = layout_directory(fp"{unit}/out")?
      yield {
        name: entry.name, unit: layout, fingerprint: fp_layout, output: output,
        marker_sha256: layout_marker(fingerprint, fp_layout, "bin-native-program")?,
        fingerprint_sha256: layout_marker(fingerprint, fp_layout, "bin-native-program.json")?,
        output_canonical: output.canonical,
        output_executable_regular: output.members |> any .name == "native_program" and .kind == "file",
        output_names_known: generated_output_known(fp"{unit}/out", output)?,
        unit_names_known: layout.members |> all .name in ["out", "fingerprint"],
      }
    }
  }
  measure.write_json(receipt, {profile: profile.display(), root: observed, candidates: candidates})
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
      guard generated_output_known(output, layout_directory(output)?) and
        (fs.children(entry.path)? |> all .name in ["out", "fingerprint"]) else {
        fail f"refusing unknown generated-unit output layout {entry.path}"
      }
      for file in fs.children(fingerprint)? {
        guard fs.stat(file.path, follow_symlinks: false)?.kind == "file" else { fail "generated fingerprint has a non-regular entry" }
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

type CacheMember = {size: Int, inode: Int, mtime_ns: Int, mode: Int, sha256: Str}
type CacheEntryReceipt = {lookup: Str, store: Str, proof: Str}
type CacheReceipt = {receipt: Str, version: Int, policy: Str, entry: CacheEntryReceipt, phases: ImagePhases}
enum CacheObservation { ColdStore, ProofPromotion, TrustedHit }

pure cache_observation(line: Str) -> Result[CacheObservation, Error] {
  let row = json.decode(line)?.require(CacheReceipt)?
  guard row.receipt == "xsh-prepared-cache" and row.version == 1 and row.policy == "directory" else {
    fail "unexpected prepared-cache receipt identity"
  }
  let entry = row.entry
  return ColdStore when entry.lookup == "miss" and entry.store == "stored" and entry.proof == "none"
  guard entry.lookup == "hit" and entry.store == "none" and row.phases.decode.count > 0 and row.phases.structure.count > 0 else {
    fail "unexpected prepared-cache lookup, store or verification phases"
  }
  return ProofPromotion when entry.proof == "promoted" and row.phases.full.count > 0
  return TrustedHit when entry.proof == "trusted" and row.phases.proof.count > 0 and row.phases.full.count == 0
  fail "unexpected prepared-cache proof or verification phases"
}

# All cache files stay private; evidence contains only exact names, metadata and digests.
proc cache_snapshot(cache: Path) -> Result[Map[CacheMember], Error] {
  var members: Map[CacheMember] = {}
  for member in fs.children(cache)? {
    let kind = fs.stat(member.path, follow_symlinks: false)?
    guard kind.kind == "file" and kind.mode % 512 == 0o600 and member.path.resolve()? == member.path and
      (PROOF_FILE.matches(member.name) or MEMO_FILE.matches(member.name) or IMAGE_FILE.matches(member.name) or OTHER_FILE.matches(member.name)) else {
      fail f"unexpected prepared cache member: {member.name}"
    }
    guard kind.size > 0 else { fail f"empty prepared cache member: {member.name}" }
    members[member.name] = CacheMember(size: kind.size, inode: kind.ino, mtime_ns: kind.mtime_ns, mode: kind.mode % 512, sha256: measure.sha256_file(member.path)?)
  }
  members
}

# The current revision writes the first-hit proof in a separate sealed file.
# Neither an existing proof nor its image/manifest may be rewritten; only one
# executable fingerprint memo may be introduced by the fixed interpreter.
pure validate_promotion(cold: Map[CacheMember], promoted: Map[CacheMember]) -> Result[List[Str], Error] {
  guard cold.keys() |> any IMAGE_FILE.matches(.) else { fail "cold interpreter did not store a prepared image" }
  guard promoted.values() |> all .mode == 0o600 and .size > 0 and rx"^[0-9a-f]{64}$".matches(.sha256) else { fail "invalid promoted cache metadata" }
  for name in cold.keys() {
    guard name in promoted and promoted[name] == cold[name] else { fail f"first interpreted hit removed or changed cold member: {name}" }
  }
  let added = promoted.keys() |> where { |name| !(name in cold) } |> sort |> collect
  for name in added {
    if PROOF_FILE.matches(name) {
      let image = name.replace(".proof-", with: ".")
      guard image in cold and IMAGE_FILE.matches(image) else { fail f"proof has no unchanged cold image: {name}" }
      guard promoted[name].size > 64 else { fail f"proof is not a nonempty sealed section: {name}" }
    } else {
      guard MEMO_FILE.matches(name) and promoted[name].size == 64 else { fail f"unexpected first-hit cache addition: {name}" }
    }
  }
  let memos = promoted.keys() |> where MEMO_FILE.matches(.) |> count()
  guard memos <= 1 else { fail "multiple executable fingerprint memos for one interpreter" }
  guard added |> any PROOF_FILE.matches(.) else { fail "fresh prepared cache hit did not add a proof for an unchanged cold image" }
  added
}

# Only timing and its receipt witness use the explicit default trust policy.
# The separate embedded proof forced-full/oracle fixtures retain their options.
proc timing_invoke(ctx: Context, program: Program, argv: List[Str], cache: Str, receipt: Path? = null, observed = false) -> Result[measure.Launch, Error] {
  var overlay: Map[Str] = {LC_ALL: "C", XSH_PREPARED_CACHE: cache, XSH_NATIVE_TEST_DISPATCH: if observed { "1" } else { "0" }}
  if let path = receipt { overlay["XSH_PREPARED_CACHE_RECEIPT"] = path.display() }
  let remove = ISOLATE |> where . != "XSH_NATIVE_TEST_DISPATCH" and (receipt == null or . != "XSH_PREPARED_CACHE_RECEIPT") |> collect
  measure.launch(command(program, argv), ctx.work, overlay, [@remove, "XSH_PREPARED_CACHE_VERIFY", "XSH_PREPARED_CACHE_ORACLE"], 180s, ctx.work)
}

# Opt-in receipts are an untimed same-workload witness; no timed arm has their
# additional bookkeeping. Keep its raw streams, phase receipt and exact cache snapshots.
proc cache_policy_witness(ctx: Context, script: Path) -> Result[Arm, Error] {
  let cache = fp"{ctx.work}/cache-witness-cache"
  cache.mkdir()
  cache.chmod(0o700)
  let program = Program(xsh: ctx.interpreter, script:, artifact: null)
  var cold: Map[CacheMember] = {}
  var promoted: Map[CacheMember] = {}
  let arms: List[Arm] = collect {
    for expected in [ColdStore, ProofPromotion, TrustedHit] {
      let phase = match expected {
        ColdStore => "cold"
        ProofPromotion => "promotion"
        TrustedHit => "warm"
      }
      let report = fp"{ctx.work}/cache-witness-{phase}.json"
      let receipt = fp"{ctx.work}/cache-witness-{phase}.receipt.json"
      let launched = timing_invoke(ctx, program, ["check", "--root", ctx.repo.display(), "--report", report.display()], cache.display(), receipt)?
      fp"{ctx.work}/cache-witness-{phase}.stdout.txt".write(launched.stdout)
      fp"{ctx.work}/cache-witness-{phase}.stderr".write(launched.stderr)
      guard launched.status == 0 and launched.stderr.is_empty() and !launched.stdout.is_empty() and report.exists() and receipt.exists() else {
        fail f"prepared cache witness {phase} failed"
      }
      let lines = receipt.read_lines()?
      guard lines.len() == 1 else { fail f"prepared cache witness {phase} has no unique receipt" }
      guard cache_observation(lines[0])? == expected else { fail f"unexpected prepared cache transition for {phase}" }
      let snapshot = cache_snapshot(cache)?
      measure.write_json(fp"{ctx.work}/cache-witness-{phase}.members.json", snapshot)
      if expected == ColdStore {
        cold = snapshot
      } else if expected == ProofPromotion {
        let added = validate_promotion(cold, snapshot)?
        guard added |> any PROOF_FILE.matches(.) else {
          fail "first hit did not promote a verified proof for an unchanged cold image"
        }
        promoted = snapshot
        measure.write_json(fp"{ctx.work}/cache-witness-promotion-added.json", added)
      } else {
        guard snapshot == promoted else { fail "steady warm prepared hit changed cache members" }
      }
      yield Arm(wall_ns: launched.wall_ns, cpu_ns: launched.user_ns + launched.system_ns, build_wall_ns: 0, build_cpu_ns: 0, stdout: launched.stdout as Str,
        report_sha256: measure.sha256_file(report)?, artifact_sha256: null, package_sha256: null)
    }
  }
  guard report_equal(arms[0], arms[1]) and report_equal(arms[0], arms[2]) else { fail "prepared cache witness outputs differ" }
  measure.write_json(fp"{ctx.work}/cache-witness-timing.json", {instrumented: true, cold_wall_ns: arms[0].wall_ns, promotion_wall_ns: arms[1].wall_ns, warm_wall_ns: arms[2].wall_ns})
  arms[2]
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
  let profile = if ctx.kit == null { fp"{env.get("CARGO_TARGET_DIR")?}/{TARGET}/verification" } else { directory }
  let store = fp"{directory}/forge-store"
  if compiled and ctx.kit == null {
    guard !store.exists(follow_symlinks: false) else { fail "the per-round Forge store was not fresh" }
    store.mkdir()
    store.chmod(0o700)
    guard (fs.children(store)? |> count()) == 0 else { fail "the per-round Forge store was not empty" }
  }
  var cold_cache: Map[CacheMember] = {}
  var promoted_cache: Map[CacheMember] = {}
  let phase_names = if compiled { ["cold", "warm"] } else { ["cold", "promotion", "warm"] }
  let phases: List[Arm] = collect {
    for phase in phase_names {
      let report = fp"{directory}/{phase}.json"
      let build_time = if compiled {
        let receipt = fp"{directory}/{phase}.build.log"
        if ctx.kit != null {
          # Cold uses a new output and the builder creates a fresh package and
          # one rustc unit. Warm still executes a real unchanged builder call.
          if phase == "cold" {
            guard !binary.exists(follow_symlinks: false) else { fail "kit cold executable already exists" }
          } else {
            guard measure.sha256_file(binary)? == cold_image else { fail "kit warm executable changed before rebuild" }
          }
          let built = build(ctx, script, binary, cache, receipt)?
          let row = json.read(fp"{receipt}.kit.json")?.require(KitBuildReceipt)?
          let identity = measure.sha256_file(binary)?
          let packaged = kit_package_hash(row)?
          if phase == "cold" {
            cold_image = identity
            cold_package = packaged
          } else {
            guard identity == cold_image and packaged == cold_package else {
              fail "unchanged kit rebuild emitted different package or executable bytes"
            }
          }
          {wall: built.wall_ns, cpu: built.user_ns + built.system_ns}
        } else {
          if phase == "cold" {
            generated_layout_receipt(profile, fp"{directory}/cold-generated-layout.json")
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
        }
      } else {
        {wall: 0, cpu: 0}
      }
      let argv = ["check", "--root", ctx.repo.display(), "--report", report.display()]
      let launched = timing_invoke(ctx, program, argv, if compiled { "off" } else { cache.display() })?
      guard launched.status == 0 and launched.stderr.is_empty() and !launched.stdout.is_empty() and report.exists() else {
        fail f"timed {phase} ratchets failed: {launched.stderr.utf8() ?? "<bytes>"}"
      }
      if !compiled {
        let entries = cache_snapshot(cache)?
        measure.write_json(fp"{directory}/cache-{phase}.json", entries)
        if phase == "cold" {
          guard entries.keys() |> any IMAGE_FILE.matches(.) else { fail "interpreter did not store its cold prepared image" }
          cold_cache = entries
        } else if phase == "promotion" {
          let added = validate_promotion(cold_cache, entries)?
          guard added |> any PROOF_FILE.matches(.) else { fail "fresh timed interpreter did not promote a proof for an unchanged cold image" }
          promoted_cache = entries
          measure.write_json(fp"{directory}/cache-promotion-added.json", added)
        } else {
          guard entries == promoted_cache else { fail "steady interpreted rerun changed the verified prepared cache" }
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
    let launched = timing_invoke(ctx, program, ["check", "--root", ctx.repo.display(), "--report", witness.display()], "off", observed: true)?
    fp"{directory}/native-dispatch.stderr".write(launched.stderr)
    let observed = result(program, launched.status, launched.stdout, launched.stderr, true)?
    let package_after = if ctx.kit != null {
      kit_package_hash(json.read(fp"{directory}/warm.build.log.kit.json")?.require()?)?
    } else { package_hash(package_identity(ctx, script)?) }
    guard observed.status == 0 and observed.stderr.is_empty() and saw(observed.dispatch, "join_tokens") and
      observed.stdout as Str == phases[0].stdout and measure.sha256_file(witness)? == phases[0].report_sha256 and
      measure.sha256_file(binary)? == before and package_after == cold_package else {
      fail "measured native artifact did not dispatch the ratchets lexer with exact output"
    }
  }
  if !compiled {
    guard report_equal(phases[0], phases[1]) and report_equal(phases[0], phases[2]) else { fail "cold, first-hit and steady interpreted reports differ" }
    measure.write_json(fp"{directory}/first-hit-promotion-timing.json", {instrumented: false, wall_ns: phases[1].wall_ns, cpu_ns: phases[1].cpu_ns, report_sha256: phases[1].report_sha256})
  }
  Work(cold: phases[0], warm: phases[-1])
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


pure different_pin(value: Str) -> Str {
  (if value.starts_with("a") { "b" } else { "a" }) + value[1..]
}

# Negative identities and an incomplete installation must be refused before
# the public builder produces an executable, never rerouted through Cargo.
proc kit_refusals(ctx: Context, kit: Kit, script: Path) [fs, process, env, time, error] {
  let root = fp"{ctx.work}/kit-refusals"
  root.mkdir()
  let missing = fp"{root}/missing"
  missing.mkdir()
  fs.install(fp"{kit.dir}/manifest.json", fp"{missing}/manifest.json", 0o644)
  let cases = [
    {name: "manifest", candidate: {...kit, manifest: different_pin(kit.manifest)}},
    {name: "revision", candidate: {...kit, revision: different_pin(kit.revision)}},
    {name: "envelope", candidate: {...kit, envelope: different_pin(kit.envelope)}},
    {name: "translator", candidate: {...kit, translator: different_pin(kit.translator)}},
    {name: "missing-member", candidate: {...kit, dir: missing}},
  ]
  for case in cases {
    let artifact = fp"{root}/{case.name}-binary"
    let receipt = fp"{root}/{case.name}.log"
    guard kit_build(ctx, case.candidate, script, artifact, fp"{root}/cache", receipt, "", {}) is Err(_) and
      !artifact.exists(follow_symlinks: false) and receipt.exists() else {
      fail f"invalid installed kit was not refused before publication: {case.name}"
    }
    let log = receipt.read_text()?
    guard KIT_RECEIPT not in log and "compiled: " not in log else { fail f"invalid kit reached packaging: {case.name}" }
  }
}

# The installed route builds a fresh package. Independently alter the entry
# and then a reachable import, while reusing the output location, to prove
# the checked source closure and generated executable are not stale.
proc kit_invalidation(ctx: Context) [fs, process, env, time, error, io] {
  let root = fp"{ctx.work}/kit-invalidation"
  root.mkdir()
  let entry = fp"{root}/entry.xsh"
  let imported = fp"{root}/part.xsh"
  let artifact = fp"{root}/binary"
  let plain = Program(xsh: ctx.interpreter, script: entry, artifact: null)
  let native = Program(xsh: ctx.interpreter, script: entry, artifact:)
  var previous_package = ""
  var previous_binary = ""
  for phase in ["original", "entry", "import"] {
    let increment = if phase == "original" { 1 } else { 2 }
    let multiplier = if phase == "import" { 3 } else { 2 }
    if phase != "import" {
      entry.write("use part\npure fixture_value(n: Int) -> Int {\n  var total = 0\n  for i in range(n) { total = i + 1 }\n" +
        f"  total + {increment}\n" + "}\n" +
        "proc main() [io] { print fixture_value(part.answer(3)) }\n")
    }
    if phase != "entry" {
      imported.write("##! Independently changed import fixture.\n## Value from the independently changed import.\n" +
        f"export pure answer(n: Int) -> Int {{ n * {multiplier} }}\n")
    }
    let receipt = fp"{root}/{phase}.build.log"
    let _ = build(ctx, entry, artifact, fp"{root}/cache", receipt)?
    let row = json.read(fp"{receipt}.kit.json")?.require(KitBuildReceipt)?
    let package = kit_package_hash(row)?
    guard previous_package != package and previous_binary != row.output_sha256 else {
      fail f"kit retained a stale package or output after changing {phase}"
    }
    let original = checked_invocation(ctx, plain, [], false)?
    let observed = checked_invocation(ctx, native, [], true)?
    parity("kit source invalidation " + phase, original, observed)
    guard original.status == 0 and original.stderr.is_empty() and
      original.stdout == bytes.from_text(f"{3 * multiplier + increment}\n") and saw(observed.dispatch, "fixture_value") else {
      fail f"kit source invalidation did not execute the changed source: {phase}"
    }
    previous_package = package
    previous_binary = row.output_sha256
  }
  print "kit independently changed entry and import, with exact output and native dispatch"
}

proc benchmark(ctx: Context, rounds: Int) [fs, process, env, time, error, io] {
  guard rounds >= 3 and rounds <= 5 else { fail "timed ratchets require 3 to 5 interleaved rounds" }
  let script = fp"{ctx.repo}/{RATCHETS}"
  let revision = env.get("XSH_SOURCE_REVISION")?
  guard rx"^[0-9a-f]{40}$".matches(revision) else { fail "timing requires an exact source revision" }
  verify_checkout(ctx, revision)
  let runtime = if let kit = ctx.kit {
    verify_kit_input(ctx, kit)
    let inputs = measure.launch(["git", "status", "--porcelain", "--untracked-files=all", "--ignored", "--", "dev"], ctx.repo, {LC_ALL: "C"}, [], 10s, ctx.work)?
    guard inputs.status == 0 and inputs.stdout.is_empty() else { fail "kit builder requires a clean dev source tree" }
    guard process.affinity()?.len() == 1 else { fail "kit timing requires one explicitly selected CPU" }
    kit.dir.display()
  } else {
    let directory = env.get("CARGO_TARGET_DIR")?
    guard directory.starts_with("/") and fs.stat(fp"{directory}")?.kind == "dir" else {
      fail "timing requires the pinned prewarmed Cargo target directory"
    }
    # Only the dedicated pinned hosted target is eligible for destructive
    # generated-unit reset. Alternative build-dir layouts must qualify first.
    let expected_target = fp"{ctx.repo}/.work/native-program/target"
    guard fp"{directory}" == expected_target and expected_target.resolve()? == expected_target and
      env.get_or("CARGO_BUILD_BUILD_DIR", "")? == "" and env.get_or("CARGO_INCREMENTAL", "")? == "0" else {
      fail "cold timing requires the dedicated pinned non-incremental Cargo target layout"
    }
    for name in ["FORGE_TURBO", "FORGE_CGU_CACHE", "FORGE_FAST_NOOP", "FORGE_STORE_INCREMENTAL"] {
      guard env.get_or(name, "")? in ["", "0", "false", "no", "off"] else {
        fail f"cold timing requires disabled shared secondary cache: {name}"
      }
    }
    guard env.get_or("FORGE_TIMINGS_LOG", "")? == "" else { fail "unexpected inherited Forge timing log" }
    guard env.get("CARGO_BUILD_TARGET")? == TARGET and env.get("XSH_CODEGEN")? == "forge" and
      env.get("FORGE_NO_LLVM_FALLBACK")? == "1" else { fail "timing requires the pinned strict Forge/musl build" }
    let matched_xsh = fp"{directory}/{TARGET}/verification/xsh"
    guard matched_xsh.resolve()? == ctx.interpreter else { fail "benchmark requires the same-revision verification xsh" }
    directory
  }
  let runtime_revision = if let kit = ctx.kit { kit.revision } else { revision }
  verify_static(ctx, ctx.interpreter, fp"{ctx.work}/interpreter.elf.txt")
  let version = measure.launch([ctx.interpreter.display(), "--version"], ctx.work, {LC_ALL: "C"}, ISOLATE, 10s, ctx.work)?
  let version_text = version.stdout as Str
  guard version.status == 0 and version.stderr.is_empty() and version_text.starts_with("xsh ") and version_text.trim().ends_with(f"({runtime_revision})") else {
    fail "matched interpreter does not report the exact clean runtime revision"
  }
  let interpreter_sha = measure.sha256_file(ctx.interpreter)?
  let original_script = measure.sha256_file(script)?
  let original_metrics = measure.sha256_file(fp"{ctx.repo}/dev/source_metrics.xsh")?
  let cpu_affinity = process.affinity()?
  if let kit = ctx.kit {
    # The actual installed route, not source-Cargo parity, must qualify the
    # real inventory, live subject/baseline changes, and planted failures.
    inventory(ctx)
    ratchets(ctx, false)
    kit_refusals(ctx, kit, script)
    kit_invalidation(ctx)
  }
  let trusted_witness = cache_policy_witness(ctx, script)?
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
  if let kit = ctx.kit {
    verify_kit_input(ctx, kit)
    let inputs = measure.launch(["git", "status", "--porcelain", "--untracked-files=all", "--ignored", "--", "dev"], ctx.repo, {LC_ALL: "C"}, [], 10s, ctx.work)?
    guard inputs.status == 0 and inputs.stdout.is_empty() else { fail "kit builder dev source tree changed during measurement" }
    guard process.affinity()? == cpu_affinity else { fail "kit timing CPU affinity changed" }
  }
  guard interpreter_sha == measure.sha256_file(ctx.interpreter)? and original_script == measure.sha256_file(script)? and
    original_metrics == measure.sha256_file(fp"{ctx.repo}/dev/source_metrics.xsh")? else {
    fail "ratchet source or matched interpreter changed during measurement"
  }
  let row0 = samples[0].interp
  guard report_equal(trusted_witness, row0) else { fail "timed workload differs from the prepared cache policy witness" }
  for pair in samples {
    guard report_equal(row0, pair.interp) else { fail "input report changed across rounds" }
  }
  if ctx.kit != null {
    let first = samples[0].native
    guard samples |> all .native.artifact_sha256 == first.artifact_sha256 and .native.package_sha256 == first.package_sha256 else {
      fail "kit generated package or executable changed across matched rounds"
    }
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
    runtime_revision,
    route: if ctx.kit == null { "source-cargo" } else { "prebuilt-kit" },
    acquisition: if ctx.kit == null { "not-applicable" } else { "not-measured-installed-runtime-only" },
    kit: if let kit = ctx.kit { {manifest_sha256: kit.manifest, toolchain_envelope: kit.envelope, translator_sha256: kit.translator, require_proof: kit.require_proof} } else { null },
    cpu_affinity,
    interpreted_warm_policy: "steady-trusted-hit",
    first_hit_promotion: "separately-measured-excluded-from-speed-ratio",
    cold,
    warm,
    samples: samples,
  })
  print f"ratchets cold build+run: {cold.median_speed}x median, {cold.lower_speed}x after A/A control"
  print f"ratchets unchanged rebuild+run: {warm.median_speed}x median, {warm.lower_speed}x after A/A control"
  guard cold.lower_speed >= 2.0 and warm.lower_speed >= 2.0 else { fail "ratchets below the 2x end-to-end promotion gate" }
  if ctx.kit != null { print "installed-runtime timing gate passed; first acquisition and production promotion are not qualified by this run" }
}


# Exercise strict proof-only promotion accounting without a cache or process.
pure check_cache_transition_control() -> Result[Unit, Error] {
  let ran = ImagePhase(count: 1, ns: 1)
  let idle = ImagePhase(count: 0, ns: 0)
  let cold_row = CacheReceipt(receipt: "xsh-prepared-cache", version: 1, policy: "directory",
    entry: CacheEntryReceipt(lookup: "miss", store: "stored", proof: "none"), phases: ImagePhases(decode: idle, structure: idle, proof: idle, full: idle))
  let first: CacheReceipt = {...cold_row, entry: {lookup: "hit", store: "none", proof: "promoted"},
    phases: {decode: ran, structure: ran, proof: idle, full: ran}}
  let steady: CacheReceipt = {...first, entry.proof: "trusted", phases.proof: ran, phases.full: idle}
  guard cache_observation(json.encode(cold_row)?)? == ColdStore and cache_observation(json.encode(first)?)? == ProofPromotion and
    cache_observation(json.encode(steady)?)? == TrustedHit else { fail "prepared cache receipt misclassified" }
  for invalid in [
    {...steady, policy: "off"}, {...first, phases: steady.phases}, {...steady, phases: first.phases},
    {...steady, entry.store: "stored"}, {...steady, entry.proof: "unknown"}, {...cold_row, entry.lookup: "hit"},
  ] {
    if let Ok(_) = cache_observation(json.encode(invalid)?) { fail "invalid prepared cache receipt was accepted" }
  }

  let digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  let other = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
  let image = f"{digest}.whole.xshprep"
  let locator = f"{other}.manifest.xshprep"
  let proof = f"{digest}.proof-whole.xshprep"
  let memo = f"{digest}.xshexe"
  let original = CacheMember(size: 100, inode: 1, mtime_ns: 1, mode: 0o600, sha256: digest)
  var cold: Map[CacheMember] = {}
  cold[image] = original
  cold[locator] = CacheMember(size: 120, inode: 2, mtime_ns: 1, mode: 0o600, sha256: other)
  var good = cold
  good[proof] = CacheMember(size: 80, inode: 3, mtime_ns: 2, mode: 0o600, sha256: digest)
  good[memo] = CacheMember(size: 64, inode: 4, mtime_ns: 2, mode: 0o600, sha256: other)
  guard validate_promotion(cold, good)? == [proof, memo] else { fail "proof-only cache promotion control rejected a legitimate transition" }
  var mutants: List[Map[CacheMember]] = []
  for changed in [
    {...original, size: 101}, {...original, inode: 9}, {...original, mtime_ns: 9}, {...original, mode: 0o644}, {...original, sha256: other},
  ] {
    var mutation = good
    mutation[image] = changed
    mutants += [mutation]
  }
  mutants += [good.remove(locator)]
  var orphan = good
  orphan[f"{other}.proof-module.xshprep"] = original
  mutants += [orphan]
  var unknown = good
  unknown["unexpected.xshprep"] = original
  mutants += [unknown]
  var multiple = good
  multiple[f"{other}.xshexe"] = good[memo]
  mutants += [multiple]
  var bad_size = good
  bad_size[memo] = original
  mutants += [bad_size]
  var short_proof = good
  short_proof[proof] = {...original, size: 64}
  mutants += [short_proof, cold, good.remove(proof)]
  for mutation in mutants {
    if let Ok(_) = validate_promotion(cold, mutation) { fail "proof-only cache promotion oracle accepted a mutation" }
  }
  Ok(())
}

pure check_budget_control() -> Result[Unit, Error] {
  check_cache_transition_control()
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


## Exercises fail-closed package and route receipt controls without running a builder.
export pure check_kit_receipt_control() -> Result[Unit, Error] {
  let digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  let revision = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
  let kit = Kit(dir: p"/kit", manifest: digest, envelope: digest, revision:, translator: digest, require_proof: true)
  let members = [KitMember(name:, size: 1, sha256: digest, mode: 0o644) for name in ["compiled.rs", "image", "sources", "proof"]]
  let expected = KitBuildReceipt(route: "prebuilt-kit", runtime_revision: revision, target: TARGET, profile: "verification",
    manifest_sha256: digest, toolchain_envelope: digest, translator_sha256: digest, rustc_units: 1,
    output: "/out", output_sha256: digest, output_size: 123, program_sha256: digest, package_format: "embedded-proof", package_members: members)
  let line = KIT_RECEIPT + json.encode(expected)? + "\n"
  let actual = kit_build_receipt(bytes.from_text(line), kit, digest, "/out", digest, 123)?
  for observed_size in [0, -1, 122, 124] {
    if let Ok(_) = kit_build_receipt(bytes.from_text(line), kit, digest, "/out", digest, observed_size) { fail "kit receipt oracle accepted a wrong observed output size" }
  }
  let prior = {route: expected.route, runtime_revision: expected.runtime_revision, target: expected.target, profile: expected.profile,
    manifest_sha256: expected.manifest_sha256, toolchain_envelope: expected.toolchain_envelope, translator_sha256: expected.translator_sha256,
    rustc_units: expected.rustc_units, output: expected.output, output_sha256: expected.output_sha256, program_sha256: expected.program_sha256,
    package_format: expected.package_format, package_members: expected.package_members}
  if let Ok(_) = kit_build_receipt(bytes.from_text(KIT_RECEIPT + json.encode(prior)? + "\n"), kit, digest, "/out", digest, 123) {
    fail "kit receipt oracle accepted a missing output size"
  }
  guard actual == expected and kit_package_hash(actual)? == kit_package_hash({...expected, output_size: 124})? and
    kit_package_hash(actual)? == kit_package_hash({...expected, package_members: [members[3], members[1], members[0], members[2]]})? else {
    fail "kit receipt oracle did not bind the actual member set"
  }
  let legacy = {...expected, package_format: "full-verification", package_members: members[..3]}
  let legacy_bytes = bytes.from_text(KIT_RECEIPT + json.encode(legacy)? + "\n")
  guard kit_build_receipt(legacy_bytes, {...kit, require_proof: false}, digest, "/out", digest, 123)? == legacy else { fail "kit receipt oracle rejected a proof-less full-verification package" }
  if let Ok(_) = kit_build_receipt(legacy_bytes, kit, digest, "/out", digest, 123) { fail "kit receipt oracle accepted a legacy package when proof was required" }
  let different_proof = {...members[3], sha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}
  guard kit_package_hash(actual)? != kit_package_hash({...expected, package_members: [members[0], members[1], members[2], different_proof]})? else {
    fail "kit package identity ignored the proof member"
  }
  for mutant in [
    {...expected, route: "source-cargo"}, {...expected, rustc_units: 0}, {...expected, runtime_revision: "wrong"},
    {...expected, target: "wrong"}, {...expected, profile: "release"}, {...expected, manifest_sha256: "wrong"},
    {...expected, toolchain_envelope: "wrong"}, {...expected, translator_sha256: "wrong"},
    {...expected, output: "/other"}, {...expected, output_sha256: "wrong"}, {...expected, program_sha256: "wrong"},
    {...expected, output_size: 0}, {...expected, output_size: -1}, {...expected, output_size: 122}, {...expected, output_size: 124},
    {...expected, package_members: members[..3]}, {...expected, package_members: [@members, members[0]]},
    {...expected, package_format: "full-verification"}, {...expected, package_format: "unknown"},
    {...expected, package_members: [{...members[0], size: 0}, members[1], members[2], members[3]]},
  ] {
    let encoded = bytes.from_text(KIT_RECEIPT + json.encode(mutant)? + "\n")
    if let Ok(_) = kit_build_receipt(encoded, kit, digest, "/out", digest, 123) { fail "kit receipt oracle accepted a wrong identity or route" }
  }
  if let Ok(_) = kit_build_receipt(bytes.from_text(line + line), kit, digest, "/out", digest, 123) { fail "kit receipt oracle accepted duplicate receipts" }
  Ok()
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  let options = cli.parse(args, {
    action: {positional: true, form: "self-test|correctness|built-ratchets|measure|measure-kit"},
    repo: {form: "--repo PATH", default: "."},
    work: {form: "--work PATH"},
    interpreter: {form: "--interpreter PATH"},
    cargo: {form: "--cargo PATH", default: "cargo"},
    inventory: {form: "--inventory PATH", default: ""},
    xts: {form: "--xts PATH", default: ""},
    stuff: {form: "--stuff PATH", default: ""},
    scope: {form: "--scope all|inventory|interruptions|scanner|width|ratchets|stuff", default: "all"},
    program: {form: "--program PATH", default: ""},
    rounds: {form: "--rounds N", default: 3},
    kit_dir: {form: "--kit-dir PATH", default: ""},
    kit_manifest: {form: "--kit-manifest SHA256", default: ""},
    kit_envelope: {form: "--kit-envelope SHA256", default: ""},
    kit_revision: {form: "--kit-revision REV", default: ""},
    kit_translator: {form: "--kit-translator SHA256", default: ""},
    kit_require_proof: {form: "--kit-require-proof", default: false},
  })?
  guard let work = options.work else { fail "--work is required" }
  guard let interpreter = options.interpreter else { fail "--interpreter is required" }
  let pins = [options.kit_dir, options.kit_manifest, options.kit_envelope, options.kit_revision, options.kit_translator]
  let kit = if options.action == "measure-kit" {
    guard pins |> all !.is_empty() else { fail "measure-kit requires every kit identity pin and installed directory" }
    Kit(dir: fp"{options.kit_dir}".resolve()?, manifest: options.kit_manifest, envelope: options.kit_envelope,
      revision: options.kit_revision, translator: options.kit_translator, require_proof: options.kit_require_proof)
  } else {
    guard (pins |> all .is_empty()) and !options.kit_require_proof else { fail "kit options require measure-kit; no source-build fallback" }
    null
  }
  let ctx = Context(
    repo: fp"{options.repo}".resolve()?,
    work: fp"{work}".resolve()?,
    interpreter: fp"{interpreter}".resolve()?,
    cargo: options.cargo,
    inventory: options.inventory,
    xts: options.xts,
    kit:,
  )
  guard (fs.children(ctx.work)? |> count()) == 0 and fs.stat(ctx.work)?.mode % 64 == 0 else {
    fail "qualification requires an empty, private work directory"
  }
  guard options.stuff == "" or (options.action == "correctness" and options.scope == "stuff") else { fail "--stuff requires correctness --scope stuff" }
  if options.action in ["measure", "measure-kit"] { benchmark(ctx, options.rounds); return }
  guard options.program != "" == (options.action == "built-ratchets") else { fail "--program names the program of built-ratchets" }
  if options.action == "built-ratchets" { ratchets(ctx, false, built: fp"{options.program}".resolve()?); return }
  guard options.action in ["self-test", "correctness"] else { fail "unknown qualification mode" }
  let self_test = options.action == "self-test"
  let scope = options.scope
  guard scope in ["all", "inventory", "interruptions", "scanner", "width", "ratchets", "stuff"] else { fail "unknown correctness scope" }
  guard !self_test or scope == "all" else { fail "self-test exercises all interpreter controls" }
  if scope == "stuff" {
    guard !self_test and options.stuff != "" else { fail "Stuff execution gate requires a pinned real checkout" }
    let stuff = fp"{options.stuff}"
    guard stuff.resolve()? == stuff else { fail "Stuff checkout path must be absolute and canonical" }
    stuff_routes(ctx, stuff)
    return
  }
  if self_test { check_budget_control(); check_kit_receipt_control() }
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
