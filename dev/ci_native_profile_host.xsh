##! Host orchestration for the explicit pinned native-profile qualification scope.
##! The workflow starts this with the exact base checkout's verified XSH bootstrap.

use ci_image
use performance.measure

const TARGET = "x86_64-unknown-linux-musl"
const PINS = [
  "Cargo.lock",
  "rust-toolchain.toml",
  ".cargo/config.toml",
  ".github/tools.lock.json",
  ".github/forge.env",
  "Dockerfile.test",
  "dev/images.lock",
  "dev/bootstrap/xsh-run",
  "dev/bootstrap/xsh-runtime.lock",
]
const GIT_OVERRIDES = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"]

proc output(argv: List[Str], root: Path, scratch: Path) -> Result[Str, Error] {
  let result = measure.launch(argv, root, {LC_ALL: "C"}, GIT_OVERRIDES, 30s, scratch)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"host identity command failed: {argv[0]}" }
  (result.stdout as Str).trim()
}

proc regular(path: Path) {
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" else { fail f"expected regular file: {path}" }
}

## Verifies both Git checkouts and records the exact source/merge and unchanged toolchain pins.
export proc verify_checkout(root: Path, base_root: Path, base: Str, head: Str, merge: Str, scratch: Path) -> Result[Str, Error] {
  guard base.byte_len() == 40 and head.byte_len() == 40 and merge.byte_len() == 40 else { fail "missing exact pull-request revisions" }
  guard output(["git", "rev-parse", "HEAD"], base_root, scratch)? == base and
    output(["git", "status", "--porcelain", "--untracked-files=all"], base_root, scratch)? == "" else {
    fail "trusted bootstrap checkout does not match the exact clean event base"
  }
  guard output(["git", "rev-parse", "HEAD"], root, scratch)? == merge and
    output(["git", "show", "-s", "--format=%P", "HEAD"], root, scratch)? == f"{base} {head}" and
    output(["git", "status", "--porcelain", "--untracked-files=no"], root, scratch)? == "" else {
    fail "candidate checkout does not match the exact clean event merge and parents"
  }
  let diff = measure.launch(["git", "diff", "--exit-code", base, "HEAD", "--", @PINS], root, {LC_ALL: "C"}, GIT_OVERRIDES, 30s, scratch)?
  guard diff.status == 0 and diff.stdout.is_empty() and diff.stderr.is_empty() else {
    fail "candidate changed a pinned bootstrap, lock, toolchain or image input"
  }
  for name in ["dev/bootstrap/xsh-run", "dev/bootstrap/xsh-runtime.lock"] {
    let trusted = fp"{base_root}/{name}"
    let candidate = fp"{root}/{name}"
    regular(trusted)
    regular(candidate)
    guard measure.sha256_file(trusted)? == measure.sha256_file(candidate)? else { fail "candidate bootstrap differs from trusted base bytes" }
  }
  let base_tree = output(["git", "rev-parse", f"{base}^{{tree}}"], root, scratch)?
  let merge_tree = output(["git", "rev-parse", "HEAD^{tree}"], root, scratch)?
  let rows = collect {
    yield f"base={base}"
    yield f"head={head}"
    yield f"merge={merge}"
    yield f"base_tree={base_tree}"
    yield f"merge_tree={merge_tree}"
    for name in PINS {
      let path = fp"{root}/{name}"
      regular(path)
      yield f"{measure.sha256_file(path)?}  {name}"
    }
  }
  rows.join("\n") + "\n"
}

proc verify_bootstrap(base_root: Path, scratch: Path) -> Result[Str, Error] {
  let lock = fp"{base_root}/dev/bootstrap/xsh-runtime.lock"
  let rows = collect {
    for line in lock.read_lines()? {
      let fields = line.split(" ")
      guard fields.len() == 5 else { fail "invalid trusted bootstrap runtime lock record" }
      yield fields when fields[0] == TARGET
    }
  }
  guard rows.len() == 1 else { fail "missing or duplicate pinned x86-64 bootstrap runtime" }
  let row = rows[0]
  let runtime = applet.current_exe()?.resolve()?
  regular(runtime)
  guard fs.stat(runtime)?.size == row[2] as Int and measure.sha256_file(runtime)? == row[3] and
    output([runtime.display(), "--version"], base_root, scratch)?.ends_with(f"({row[4]})") else {
    fail "executing XSH bootstrap does not match the trusted runtime lock"
  }
  f"bootstrap_runtime_sha256={row[3]}\nbootstrap_runtime_revision={row[4]}\n"
}

proc main(...args: List[Str]) {
  guard args in [["verify"], ["qualify"]] else { fail "expected verify or qualify" }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" and e"XSH_CI_TARGET"? == TARGET else {
    fail "wrong native profile qualification host"
  }
  let root = fs.cwd()?
  let base_root = fp"{root}/.work/native-profile-base"
  let work = fp"{root}/.work/native-profile"
  let scratch = fp"{work}/host-scratch"
  let identity = fp"{work}/identity.txt"
  if args[0] == "verify" {
    guard !work.exists(follow_symlinks: false) else { fail "native profile host work already exists" }
    work.mkdir()
    scratch.mkdir()
    scratch.chmod(0o700)
  } else {
    guard fs.stat(work, follow_symlinks: false)?.kind == "dir" and fs.stat(scratch, follow_symlinks: false)?.kind == "dir" else {
      fail "missing verified native profile host work"
    }
  }
  let merge = e"GITHUB_SHA"?
  let verified = verify_checkout(root, base_root, e"BASE"?, e"CANDIDATE"?, merge, scratch)? + verify_bootstrap(base_root, scratch)?
  if args[0] == "verify" {
    identity.write_atomic(verified)
    print "verified exact native profile checkout, bootstrap and toolchain pins"
    return
  }
  regular(identity)
  guard identity.read_text()? == verified and e"XSH_SOURCE_REVISION"? == merge else {
    fail "host identity changed after profile preflight"
  }
  let image = ci_image.pinned_image(root)?
  let pull = measure.launch(["docker", "pull", "--platform", "linux/amd64", image], root, {LC_ALL: "C"}, [], 180s, scratch)?
  fp"{work}/image-pull.stdout".write(pull.stdout)
  fp"{work}/image-pull.stderr".write(pull.stderr)
  guard pull.status == 0 else { fail "pinned profile container image pull failed" }
  guard output(["docker", "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", image], root, scratch)? == "linux/amd64" else {
    fail "pinned profile image is not Linux x86-64"
  }
  let cpu = output(["lscpu"], root, scratch)?
  identity.write_atomic(verified + f"image={image}\nprofile=source-built profiling\nsuite=native-profile\n{cpu}\n")
  let xsh = applet.current_exe()?.resolve()?
  let command = process.command_argv(
    xsh,
    [xsh, "dev/ci_container.xsh", "--", "native-profile"],
    cwd: root,
    stdout: fp"{work}/container.stdout",
    stderr: fp"{work}/container.stderr",
    timeout: 3900s,
  )
  let status = process.run(command)?
  guard status.ok else { fail f"native profile container failed: {status.shell_code()?}" }
}
