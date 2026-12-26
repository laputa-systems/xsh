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
  out.parent().mkdir()
  built.copy(to: out)
  out.chmod(0o755)
  print $out
}
