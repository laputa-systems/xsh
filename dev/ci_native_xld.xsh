##! Whole-program native gate: builds the unchanged xld linker with the candidate
##! native translator through `cargo dev native`, so generated Rust that does not
##! compile fails the translator pull request before it merges. Runs inside the
##! pinned unprivileged Linux test image; the workflow checks out xld at
##! XLD_SOURCE_REVISION into .work/native-xld/xld.

const TARGET = "x86_64-unknown-linux-musl"
const XLD = ".work/native-xld/xld"
const OUT = ".work/native-xld/xld-native"

proc checked(argv: List[Str]) [process, error, io] {
  print f"+ {argv.join(" ")}"
  let command = argv.require(NonEmpty[Str])?
  let status = run.status @command ?
  guard status.ok else { fail f"{argv[0]} exited {status.shell_code()?}" }
}

proc output(argv: List[Str]) [process, error] -> Result[Str, Error] {
  let command = argv.require(NonEmpty[Str])?
  let done = run.capture --text @command
  guard done.status.ok else { fail f"{argv[0]} exited {done.status.shell_code()?}" }
  done.stdout.trim()
}

## Builds the xld program at the pinned xld revision with the tested translator.
export proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  guard args.len() == 2 and args[0] == "gate" and args[1] == TARGET else {
    fail "expected gate on the pinned x86-64 musl image"
  }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" and env.get("CARGO_BUILD_TARGET")? == TARGET and
    env.get("FORGE_NO_LLVM_FALLBACK")? == "1" and env.get("XSH_CODEGEN")? == "forge" and
    env.get("FORGE_BACKEND")? == "/opt/forge/lib/librustc_codegen_forge.so" else { fail "wrong native gate host/backend" }
  let root = fs.cwd()?
  let revision = env.get("XSH_SOURCE_REVISION")?
  guard revision.byte_len() == 40 else { fail "missing exact tested merge revision" }
  let xld_revision = env.get("XLD_SOURCE_REVISION")?
  guard xld_revision.byte_len() == 40 else { fail "missing pinned xld revision" }
  guard output(["git", "rev-parse", "HEAD"])? == revision else { fail "native gate requires the exact tested checkout" }
  guard output(["git", "status", "--porcelain", "--untracked-files=no"])? == "" else { fail "native gate requires a clean checkout" }
  guard output(["git", "-C", XLD, "rev-parse", "HEAD"])? == xld_revision else { fail "xld checkout is not at the pinned revision" }
  let script = fp"{root}/{XLD}/src/main.xsh"
  guard script.exists() else { fail f"missing xld source at {XLD}; the workflow checks out xld there" }
  let out = fp"{root}/{OUT}"
  if out.exists(follow_symlinks: false) { fail f"native gate output already exists: {out}" }
  let cargo = process.which("cargo")?
  env ({CARGO_TARGET_DIR: ".work/native-xld/target", XSH_PREPARED_CACHE: "off", LC_ALL: "C"}) {
    checked([cargo.display(), "dev", "native", script.display(), "--out", out.display()])
  }
  guard out.exists(follow_symlinks: false) else { fail "native gate produced no executable" }
  let header = output(["readelf", "-h", "-lW", "-dW", out.display()])?
  guard "X86-64" in header and "INTERP" not in header and "(NEEDED)" not in header else {
    fail f"{out}: not a static Linux x86-64 ELF"
  }
  print f"native-xld: the generated xld program compiles (xsh {revision}, xld {xld_revision})"
}
