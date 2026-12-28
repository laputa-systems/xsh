##! External wrong-target and modified actual-member checks on scratch only.
proc refuse(bootstrap: Path, proof: Path, kit: Path, digest: Str, envelope: Str, root: Path, name: Str, diagnostic: Str) [fs, process, error] {
  let work = fp"{root}/{name}-compile"
  let output = fp"{root}/{name}-output"
  let cmd = process.command_argv(bootstrap.display(), [bootstrap.display(), fp"{proof}/kit.xsh".display(), "--", "replay",
    kit.display(), digest, envelope, fp"{proof}/smoke.xsh".display(), work.display(), output.display()],
    cwd: root, stdout: fp"{root}/{name}.stdout", stderr: fp"{root}/{name}.stderr", timeout: 180s)
  let status = process.run(cmd)?
  fp"{root}/{name}.status".write(f"{status.shell_code()?}\n")
  guard !status.ok and diagnostic in fp"{root}/{name}.stderr".read_text()? and
    !work.exists(follow_symlinks: false) and !output.exists(follow_symlinks: false) else {
    fail f"{name}: did not refuse before generated work/output"
  }
}

proc main(...args: List[Str]) [fs, process, error, io] {
  guard args.len() == 6 else { fail "KIT MANIFEST_SHA ENVELOPE PROOF BOOTSTRAP WORK" }
  let original = fp"{args[0]}".resolve()?
  let proof = fp"{args[3]}".resolve()?
  let bootstrap = fp"{args[4]}".resolve()?
  let root = fp"{args[5]}"
  guard !root.exists(follow_symlinks: false) else { fail "existing negative controls directory" }
  root.mkdir()
  root.chmod(0o700)
  let source_manifest = fp"{original}/manifest.json"
  guard hash.sha256(source_manifest)?.hex() == args[1] else { fail "original manifest mismatch" }
  let manifest = json.read(source_manifest)?.require(Map[Any])?
  let target = fp"{root}/wrong-target"
  target.mkdir()
  let other = fp"{target}/manifest.json"
  other.write(json.encode(manifest.set("target", "aarch64-unknown-linux-musl"))? + "\n")
  refuse(bootstrap, proof, target, hash.sha256(other)?.hex(), args[2], root, "wrong-target", "kit identity mismatch")

  let corrupt = fp"{root}/corrupt-member"
  corrupt.mkdir()
  let prefix = f"{original}/"
  for item in fs.walk(original, hidden: true, gitignore: false)? {
    continue when item.path == original and item.kind == "dir"
    let absolute = item.path.display()
    guard absolute.starts_with(prefix) else { fail "unexpected source path" }
    let relative = absolute[prefix.byte_len()..]
    let destination = fp"{corrupt}/{relative}"
    if item.kind == "dir" {
      destination.mkdir(parents: true)
    } else {
      guard item.kind == "file" else { fail "non-regular kit member" }
      let mode = fs.stat(item.path)?.mode % 512
      fs.install(item.path, destination, mode, parents: true)
    }
  }
  # Modify only the private copy. The original kit is a read-only mount.
  fp"{corrupt}/bin/xsh".write("bad", mode: 0o755)
  refuse(bootstrap, proof, corrupt, args[1], args[2], root, "corrupt-member", "kit member identity mismatch")
  guard hash.sha256(source_manifest)?.hex() == args[1] else { fail "original kit manifest changed" }
  print "wrong target and modified actual member refused"
}
