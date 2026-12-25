##! Running a command whose standard output has no reader.

## The outcome of `run_closed`.
export type ClosedRun = {status: Str, stderr: Str}

## Run `argv` with a standard output pipe whose reader has already closed, and
## return its exit status and standard error.
export proc run_closed(ctx: TestContext, argv: List[Str]) [fs, process, error] -> Result[ClosedRun, Error] {
  let root = test.temp_dir(ctx, name: "closed-stdout")?
  fs.mkfifo(fp"{root}/closed", 0o600)
  let script = r"""{ read -r _ < closed; "$@"; echo $? > status; } 2> stderr | { exec 0<&-; echo > closed; }"""
  let words = ["sh", "-c", script, "closed-stdout"].extend(argv)
  let env = {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}
  let plan = process.command_argv(p"/bin/sh", words, root, env, b"", fp"{root}/stdout", fp"{root}/shell-stderr", timeout: 30s)
  assert process.run(plan)?.exited_with(0)
  Ok({status: fp"{root}/status".read_text()?.trim(), stderr: fp"{root}/stderr".read_text()?})
}
