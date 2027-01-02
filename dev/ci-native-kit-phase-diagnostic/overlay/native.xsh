##! Builds one XSH program as a static executable, with the functions that the native translator covers compiled.
use build as builds
use cargo_steps
use context
use native_kit
use native_kit_timing as timing
use stage as stages

const profile = "verification"

proc cargo_build(ctx: context.Context, binary: Str, overrides: Record) [fs, process, env, error, io] -> Result[Path, Error] {
  cargo_steps.run_build(
    stages.command(
      f"native-{binary}",
      ctx.target.triple,
      "cargo",
      ["cargo", "build", "--locked", "--profile", profile, "--target", ctx.target.triple, "-p", "xsh", "--features", "native-lex", "--bin", binary],
      ctx.root,
      overrides,
    ),
  )
  fp"{ctx.target_dir}/{ctx.target.triple}/{profile}/{binary}"
}

## Publishes a built executable atomically; repeated builds may replace only
## an existing regular executable, never the input or Cargo's own artifact.
export proc publish_executable(built: Path, program: Path, out: Path) [fs, error] {
  let replace = out.exists(follow_symlinks: false)?
  if replace {
    let destination = fs.stat(out, follow_symlinks: false)?
    guard destination.kind == "file" and out.executable() else {
      fail f"native output must be absent or a regular executable: {out}"
    }
    for protected in [built, program] {
      let input = fs.stat(protected)?
      guard destination.dev != input.dev or destination.ino != input.ino else {
        fail f"native output aliases a build input: {out}"
      }
    }
  }
  fs.install(built, out, 0o755, parents: true, overwrite: replace)
}

## Writes the executable of `program` to `out`. It needs neither this checkout nor `xsh` to run.
export proc build(ctx: context.Context, program: Path, out: Path) [fs, process, env, error, io] -> Result[Unit, Error] {
  builds.prepare_native_musl(ctx)
  let work = fp"{ctx.root}/.work/native/{program.with_ext("").name()}"
  work.mkdir()
  let translator = cargo_build(ctx, "native-lex", {})?
  stages.execute(
    stages.command("native-package", ctx.target.triple, translator.display(), [translator.display(), "package", program.display(), work.display()], ctx.root, {}),
  )
  let built = cargo_build(ctx, "native-program", {XSH_NATIVE_PROGRAM: work.display()})?
  publish_executable(built, program, out)
  print $out
}

## Explicit prebuilt route, with no fallback to the source Cargo builder.
## The install/archive acquisition receipt is supplied by the caller's Buildlib step.
export proc build_prebuilt(ctx: context.Context, program: Path, out: Path, kit: Path, pin: native_kit.Pin) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let observe = env.get_or("XSH_NATIVE_KIT_PHASES", "")? == "1"
  let total_started = timing.stamp(observe)?
  native_kit.validate_pin(pin)
  guard ctx.target.triple == pin.target else { fail "native kit target differs from requested build target" }
  let installed = kit.resolve()?
  guard installed == kit or installed == context.repo_path(ctx.root, kit.display()) else {
    fail "native kit path must resolve canonically"
  }
  let output = context.repo_path(ctx.root, out.display())
  guard !output.starts_with(installed) else { fail "native output aliases the kit" }
  let root = fp"{ctx.root}/.work/native"
  guard !root.starts_with(installed) else { fail "native work aliases the kit" }
  # The owned temporary work is independent of the installed kit. Compile
  # verifies the full installed tree before any generated compiler invocation.
  root.mkdir()
  guard root.resolve()? == root else { fail "native work root must be canonical" }
  let handle = fs.tempdir_in(root)?
  let work = handle.host_path()?
  let result = native_kit.compile(installed, pin, program, work, output, observe)?
  let publish_started = timing.stamp(observe)?
  publish_executable(result.built, program, result.output)
  guard hash.sha256(result.output)?.hex() == result.output_sha256 else { fail "native published bytes differ from built output" }
  let publish_ns = timing.elapsed(observe, publish_started)?
  let total_wall_ns = timing.elapsed(observe, total_started)?
  let observation = if let phases = result.phases { timing.account(total_wall_ns, phases, publish_ns)? } else { null }
  print $result.package_report
  let receipt = {route: "prebuilt-kit", runtime_revision: pin.runtime_revision, target: pin.target,
      profile: pin.profile, manifest_sha256: pin.manifest_sha256, toolchain_envelope: pin.toolchain_envelope,
      translator_sha256: pin.translator_sha256, rustc_units: 1, output: result.output.display(),
      program_sha256: result.program_sha256, output_sha256: result.output_sha256, package_format: result.package_format,
      package_members: result.package_members}
  print f"native-kit-receipt\t{json.encode(receipt)?}"
  if let observed = observation {
    let phase_receipt = {schema: "xsh-native-kit-phases/1", route: "prebuilt-kit", runtime_revision: pin.runtime_revision,
      target: pin.target, profile: pin.profile, manifest_sha256: pin.manifest_sha256, toolchain_envelope: pin.toolchain_envelope,
      translator_sha256: pin.translator_sha256, program_sha256: result.program_sha256, output_sha256: result.output_sha256,
      rustc_units: 1, timing: observed}
    print f"native-kit-phases\t{json.encode(phase_receipt)?}"
  }
  print $result.output
}
