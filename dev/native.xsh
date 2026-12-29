##! Builds one XSH program as a static executable, with the functions that the native translator covers compiled.
use build as builds
use cargo_steps
use context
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
