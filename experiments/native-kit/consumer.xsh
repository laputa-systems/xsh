##! Independent small end-to-end smoke of the relocated kit. Not ratchet timing.
proc observe(tool: Path, args: List[Str], cwd: Path, work: Path, name: Str) [fs, process, error] {
  let command = process.command_argv(tool.display(), [tool.display(), @args], cwd: cwd,
    stdout: fp"{work}/{name}.stdout", stderr: fp"{work}/{name}.stderr", timeout: 180s)
  let status = process.run(command)?
  fp"{work}/{name}.status".write(f"{status.shell_code()?}\n")
  guard status.ok else { fail f"{name} failed; preserve receipts" }
}

proc main(...args: List[Str]) [fs, process, env, error, io] {
  guard args.len() == 6 else { fail "KIT MANIFEST_SHA256 ENVELOPE_SHA256 PROOF_DIR BOOTSTRAP WORK" }
  let kit = fp"{args[0]}".resolve()?
  let proof = fp"{args[3]}".resolve()?
  let bootstrap = fp"{args[4]}".resolve()?
  let work = fp"{args[5]}"
  guard !work.exists(follow_symlinks: false) and work.parent().resolve()? == work.parent() else {
    fail "expected fresh consumer work"
  }
  work.mkdir()
  work.chmod(0o700)
  let output = fp"{work}/smoke"
  let script = fp"{proof}/smoke.xsh"
  env ({LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_NATIVE_BOUNDARY_STATS: "0"}) {
    observe(bootstrap, [fp"{proof}/kit.xsh".display(), "--", "replay", kit.display(), args[1], args[2],
      script.display(), fp"{work}/compile".display(), output.display()], work, work, "build")
    observe(fp"{kit}/bin/xsh", [script.display()], work, work, "interpreted")
    observe(output, [], work, work, "native")
  }
  for name in ["interpreted", "native"] {
    guard fp"{work}/{name}.stdout".read_bytes()? == b"70\n" and fp"{work}/{name}.stderr".read_bytes()? == b"" else {
      fail f"{name} differs from independent smoke oracle"
    }
  }
  env ({LC_ALL: "C", XSH_PREPARED_CACHE: "off", XSH_NATIVE_BOUNDARY_STATS: "1"}) {
    observe(output, [], work, work, "dispatch")
  }
  let stderr = fp"{work}/dispatch.stderr".read_text()?.trim()
  let columns = stderr.words()
  guard fp"{work}/dispatch.stdout".read_bytes()? == b"70\n" and columns.len() == 3 and
    columns[0] == "xsh-native-boundary" and columns[1].starts_with("calls=") and
    columns[2].starts_with("ns=") and columns[1][6..] as Int > 0 and columns[2][3..] as Int >= 0 else {
    fail "missing actual native execution witness"
  }
  let report = fp"{work}/compile/package.log".read_lines()?
  guard (report |> any .starts_with("compiled: ")) and !(report |> any .starts_with("interpreted: sum:")) else {
    fail "the smoke sum function was not admitted"
  }
  print "prebuilt-kit smoke: exact interpreted/native/independent output and native dispatch"
}
