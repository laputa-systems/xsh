##! Explicit source-built native profile gate using the pinned unprivileged Linux image.
##! This separate scope never substitutes for native-program, XLD, or ratchets qualification.

use performance.measure

const TARGET = "x86_64-unknown-linux-musl"
const FORGE = "/opt/forge/bin/forge"
const BACKEND = "/opt/forge/lib/librustc_codegen_forge.so"
const XSH = "/opt/xsh/xsh"

proc private_dir(path: Path) {
  guard !path.exists(follow_symlinks: false) else { fail f"profile work already exists: {path}" }
  path.mkdir()
  path.chmod(0o700)
}

proc public_dir(path: Path) {
  guard !path.exists(follow_symlinks: false) else { fail f"profile evidence already exists: {path}" }
  path.mkdir()
  path.chmod(0o755)
}

proc publish_file(source: Path, destination: Path) {
  if source.exists(follow_symlinks: false) and fs.stat(source, follow_symlinks: false)?.kind == "file" {
    source.copy(to: destination)
    destination.chmod(0o644)
  }
}

proc publish_evidence(work: Path, qualification: Path) {
  let evidence = fp"{work}/evidence"
  public_dir(evidence)
  for name in ["build.stdout", "build.stderr", "tool-identity.json", "native.stdout", "native.stderr", "hybrid.stdout", "hybrid.stderr"] {
    publish_file(fp"{qualification}/{name}", fp"{evidence}/{name}")
  }
  for mode in ["native", "hybrid"] {
    let source = fp"{qualification}/{mode}"
    continue unless source.exists(follow_symlinks: false) and fs.stat(source, follow_symlinks: false)?.kind == "dir"
    let destination = fp"{evidence}/{mode}"
    public_dir(destination)
    for name in ["reference.stdout", "reference.stderr", "attempt.json", "sampled.stdout", "sampled.stderr", "profile.json",
      "independent-package.stdout", "independent-package.stderr", "identity.json"] {
      publish_file(fp"{source}/{name}", fp"{destination}/{name}")
    }
    let stages = fp"{source}/stages"
    if stages.exists(follow_symlinks: false) and fs.stat(stages, follow_symlinks: false)?.kind == "dir" {
      let stage_dest = fp"{destination}/stages"
      public_dir(stage_dest)
      publish_file(fp"{stages}/stages.tsv", fp"{stage_dest}/stages.tsv")
      for stage in ["native-lex", "package", "native-program", "execute"] {
        for channel in ["stdout", "stderr"] {
          publish_file(fp"{stages}/{stage}.{channel}", fp"{stage_dest}/{stage}.{channel}")
        }
      }
    }
  }
}

proc output(argv: List[Str], root: Path, scratch: Path) -> Result[Str, Error] {
  let result = measure.launch(argv, root, {LC_ALL: "C"}, ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"], 30s, scratch)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"profile identity check failed: {argv[0]}" }
  (result.stdout as Str).trim()
}

proc verify_checkout(root: Path, revision: Str, scratch: Path) {
  guard revision.byte_len() == 40 and output(["git", "rev-parse", "HEAD"], root, scratch)? == revision and
    output(["git", "status", "--porcelain", "--untracked-files=all"], root, scratch)? == "" else {
    fail "profile gate requires exact clean tested source revision"
  }
}

proc main(...args: List[Str]) {
  guard args == [TARGET] else { fail "native profile gate needs pinned x86-64 musl" }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" and e"CARGO_BUILD_TARGET"? == TARGET and
    e"FORGE_NO_LLVM_FALLBACK"? == "1" and e"XSH_CODEGEN"? == "forge" and e"FORGE_BACKEND"? == BACKEND else {
    fail "wrong pinned native profile host/backend"
  }
  let root = fs.cwd()?
  let work = fp"{root}/.work/native-profile"
  guard fs.stat(work, follow_symlinks: false)?.kind == "dir" else { fail "missing owned native profile work directory" }
  let qualification = fp"{work}/qualification"
  private_dir(qualification)
  defer { publish_evidence(work, qualification) }
  let scratch = fp"{qualification}/scratch"
  private_dir(scratch)
  let revision = e"XSH_SOURCE_REVISION"?
  verify_checkout(root, revision, scratch)
  let tools = fp"{qualification}/tools"
  private_dir(tools)
  let build = measure.launch(
    [FORGE, "build", "--locked", "--profile", "verification", "--target", TARGET,
      "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht", "--message-format=json"],
    root,
    {CARGO_TARGET_DIR: tools.display(), XSH_SOURCE_REVISION: revision, XSH_PREPARED_CACHE: "off", LC_ALL: "C"},
    [],
    900s,
    scratch,
  )?
  fp"{qualification}/build.stdout".write(build.stdout)
  fp"{qualification}/build.stderr".write(build.stderr)
  guard build.status == 0 else { fail "exact pinned profile wrapper build failed" }
  let interpreter = fp"{tools}/{TARGET}/verification/xsh"
  let xsht = fp"{tools}/{TARGET}/verification/xsht"
  let cargo = fp"{output(["rustup", "which", "cargo"], root, scratch)?}".resolve()?
  let cargo_hash = measure.sha256_file(cargo)?
  let xsht_hash = measure.sha256_file(xsht)?
  let interpreter_hash = measure.sha256_file(interpreter)?
  # The two modes reuse only the same private tool/runtime build cache; each
  # mode independently saves its observed generated executable and receipt.
  let shared_target = fp"{qualification}/shared-profile-target"
  private_dir(shared_target)
  measure.write_json(fp"{qualification}/tool-identity.json", {
    revision,
    target: TARGET,
    profile: "verification",
    rustc: output(["rustc", "-vV"], root, scratch)?,
    forge_sha256: measure.sha256_file(p"/opt/forge/bin/forge")?,
    forge_backend_sha256: measure.sha256_file(p"/opt/forge/lib/librustc_codegen_forge.so")?,
    interpreter_sha256: interpreter_hash,
    xsht_sha256: xsht_hash,
    cargo_sha256: cargo_hash,
    cargo_version: output([cargo.display(), "--version"], root, scratch)?,
    shared_target: shared_target.display(),
  })
  var failed = false
  for mode in ["native", "hybrid"] {
    let invocation = measure.launch(
      [XSH, "dev/performance/native_profile_smoke.xsh", "--", root.display(), xsht.display(), interpreter.display(),
        fp"{root}/dev/fixtures/native-profile".display(), fp"{qualification}/{mode}".display(), revision, mode, shared_target.display(), cargo.display()],
      root, {LC_ALL: "C"}, [], 1500s, scratch,
    )?
    fp"{qualification}/{mode}.stdout".write(invocation.stdout)
    fp"{qualification}/{mode}.stderr".write(invocation.stderr)
    failed = failed or invocation.status != 0
    print f"profile qualification {mode}: status {invocation.status}"
  }
  verify_checkout(root, revision, scratch)
  guard xsht_hash == measure.sha256_file(xsht)? and interpreter_hash == measure.sha256_file(interpreter)? and cargo_hash == measure.sha256_file(cargo)? else {
    fail "profile qualification altered exact wrapper or interpreter"
  }
  guard !failed else { fail "native/hybrid profile scope refused; no qualification" }
  print "both native and hybrid executed with content-bound recorded elapsed sample receipts; no CPU or performance claim"
}
