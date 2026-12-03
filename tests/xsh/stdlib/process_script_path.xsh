test test_script_path_is_the_script_as_invoked { |ctx|
  let root = test.temp_dir(ctx, name: "script-path")?.resolve()?
  let script = fp"{root}/probe.xsh"
  script.write("""proc main(...argv: List[Str]) [error, io, process] -> Result[Unit] {
  print process.script_path()?.display()
}
""")
  fp"{root}/alias".symlink(to: p"probe.xsh")

  let plain = run.text ${ctx.xsh_bin} $script
  assert plain == f"{script}\n"

  let separated = run.text ${ctx.xsh_bin} -- $script extra
  assert separated == f"{script}\n"

  let alias = fp"{root}/alias"
  let aliased = run.text ${ctx.xsh_bin} $alias
  assert aliased == f"{alias}\n", "a symlink alias must keep its own name"

  let stdout = fp"{root}/relative.txt"
  let relative = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, "./alias"], cwd: root, stdout:)
  assert process.run(relative)?.exited_with(0)
  assert stdout.read_text()? == "./alias\n", "a relative path must stay relative and unresolved"
}

test test_observers_preserve_the_entry_script_alias { |ctx|
  let root = test.temp_dir(ctx, name: "observed-path")?.resolve()?
  fp"{root}/helper.xsh".write("##! Invocation probe.\n## Reports the original script operand.\nexport proc entry() { process.script_path()?.display() }")
  fp"{root}/probe.xsh".write("use helper\nprint helper.entry()?")
  fp"{root}/alias".symlink(to: p"probe.xsh")
  let report = fp"{root}/report"
  let alias = fp"{root}/alias"
  let ordinary = run.text ${ctx.xsh_bin} $alias
  assert ordinary == f"{alias}\n"
  let measured = run.text "xsht" runtime-stats --json $report $alias
  let profiled = run.text "xsht" profile --quiet --json $report $alias
  let traced = run.text "xsht" trace --trace-file $report $alias
  assert measured == ordinary, measured
  assert profiled == ordinary, profiled
  assert traced == ordinary, traced
}
