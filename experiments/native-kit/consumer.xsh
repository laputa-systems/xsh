##! Independent small end-to-end smoke of the relocated kit. Not ratchet timing.
proc observe(tool: Path, args: List[Str], cwd: Path, work: Path, name: Str) [fs, process, error] {
  let command = process.command_argv(tool.display(), [tool.display(), @args], cwd: cwd,
    stdout: fp"{work}/{name}.stdout", stderr: fp"{work}/{name}.stderr", timeout: 180s)
  let status = process.run(command)?
  fp"{work}/{name}.status".write(f"{status.shell_code()?}\n")
  guard status.ok else { fail f"{name} failed; preserve receipts" }
}

proc refusal(bootstrap: Path, proof: Path, kit: Path, digest: Str, envelope: Str, script: Path, work: Path, name: Str, diagnostic: Str) [fs, process, error] {
  let build = fp"{work}/{name}-compile"
  let binary = fp"{work}/{name}-binary"
  let argv = [bootstrap.display(), fp"{proof}/kit.xsh".display(), "--", "replay", kit.display(), digest, envelope, script.display(), build.display(), binary.display()]
  let command = process.command_argv(bootstrap.display(), argv, cwd: work,
    stdout: fp"{work}/{name}.stdout", stderr: fp"{work}/{name}.stderr", timeout: 20s)
  let result = process.run(command)?
  fp"{work}/{name}.status".write(f"{result.shell_code()?}\n")
  guard !result.ok and diagnostic in fp"{work}/{name}.stderr".read_text()? and
    !build.exists(follow_symlinks: false) and !binary.exists(follow_symlinks: false) else {
    fail f"{name}: expected rejection before generated build/output"
  }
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
    let wrong = "0000000000000000000000000000000000000000000000000000000000000000"
    refusal(bootstrap, proof, kit, wrong, args[2], script, work, "wrong-manifest", "kit manifest digest mismatch")
    refusal(bootstrap, proof, kit, args[1], wrong, script, work, "wrong-envelope", "kit identity mismatch")
    let missing = fp"{work}/missing-kit"
    missing.mkdir()
    fs.install(fp"{kit}/manifest.json", fp"{missing}/manifest.json", 0o644)
    refusal(bootstrap, proof, missing, args[1], args[2], script, work, "missing-member", "kit member identity mismatch")
    let wrong_revision = fp"{work}/wrong-revision-kit"
    wrong_revision.mkdir()
    let manifest = json.read(fp"{kit}/manifest.json")?.require(Map[Any])?
    let edited = manifest.set("source_revision", "0000000000000000000000000000000000000000")
    let wrong_path = fp"{wrong_revision}/manifest.json"
    wrong_path.write(json.encode(edited)? + "\n")
    refusal(bootstrap, proof, wrong_revision, hash.sha256(wrong_path)?.hex(), args[2], script, work, "wrong-revision", "kit identity mismatch")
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
