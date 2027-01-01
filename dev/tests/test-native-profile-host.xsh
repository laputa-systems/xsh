use ci_native_profile_host as host
use performance.measure

proc git(root: Path, scratch: Path, argv: List[Str]) -> Result[Str, Error] {
  let result = measure.launch(
    ["git", "-c", "user.name=Profile Fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false", @argv],
    root, {LC_ALL: "C", GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1"},
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"], 30s, scratch,
  )?
  guard result.status == 0 else { fail f"git fixture command failed: {result.stderr.utf8() ?? "<bytes>"}" }
  (result.stdout as Str).trim()
}

test test_profile_host_verifier_refuses_wrong_parents_and_changed_committed_pins { |ctx|
  let work = test.temp_dir(ctx, name: "native-profile-host")?
  let root = fp"{work}/candidate"
  let base_root = fp"{work}/base"
  let scratch = fp"{work}/scratch"
  root.mkdir()
  scratch.mkdir()
  let _ = git(root, scratch, ["init", "-q", "-b", "base"])?
  for name in ["Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml", ".github/tools.lock.json", ".github/forge.env",
    "Dockerfile.test", "dev/images.lock", "dev/bootstrap/xsh-run", "dev/bootstrap/xsh-runtime.lock"] {
    let path = fp"{root}/{name}"
    path.parent().mkdir()
    path.write(f"fixture {name}\n")
  }
  let _ = git(root, scratch, ["add", "--all"])?
  let _ = git(root, scratch, ["commit", "-q", "-m", "fixture base"])?
  let base = git(root, scratch, ["rev-parse", "HEAD"])?
  let _ = git(root, scratch, ["clone", "-q", "--no-hardlinks", root.display(), base_root.display()])?
  fp"{root}/workload.xsh".write("print 7\n")
  let _ = git(root, scratch, ["add", "--all"])?
  let _ = git(root, scratch, ["commit", "-q", "-m", "fixture candidate"])?
  let head = git(root, scratch, ["rev-parse", "HEAD"])?
  let _ = git(root, scratch, ["checkout", "-q", "--detach", base])?
  let _ = git(root, scratch, ["merge", "-q", "--no-ff", "-m", "fixture merge", head])?
  let merge = git(root, scratch, ["rev-parse", "HEAD"])?
  let record = host.verify_checkout(root, base_root, base, head, merge, scratch)?
  assert f"base={base}\n" in record and f"head={head}\n" in record and f"merge={merge}\n" in record
  assert f"base_tree={git(root, scratch, ["rev-parse", base + "^{tree}"])?}\n" in record
  assert f"{measure.sha256_file(fp"{root}/dev/bootstrap/xsh-run")?}  dev/bootstrap/xsh-run\n" in record
  if let Ok(_) = host.verify_checkout(root, base_root, base, base, merge, scratch) { fail "wrong merge parents accepted" }
  fp"{base_root}/dev/bootstrap/xsh-run".write("different trusted bootstrap\n")
  if let Ok(_) = host.verify_checkout(root, base_root, base, head, merge, scratch) { fail "changed base checkout accepted" }
  let _ = git(base_root, scratch, ["checkout", "-q", "--", "dev/bootstrap/xsh-run"])?
  let _ = git(root, scratch, ["checkout", "-q", "--detach", base])?
  fp"{root}/dev/bootstrap/xsh-run".write("committed changed bootstrap\n")
  let _ = git(root, scratch, ["add", "--all"])?
  let _ = git(root, scratch, ["commit", "-q", "-m", "fixture pin change"])?
  let mutant = git(root, scratch, ["rev-parse", "HEAD"])?
  let _ = git(root, scratch, ["checkout", "-q", "--detach", base])?
  let _ = git(root, scratch, ["merge", "-q", "--no-ff", "-m", "fixture mutant merge", mutant])?
  let changed_merge = git(root, scratch, ["rev-parse", "HEAD"])?
  if let Ok(_) = host.verify_checkout(root, base_root, base, mutant, changed_merge, scratch) { fail "committed bootstrap pin change accepted" }
}
