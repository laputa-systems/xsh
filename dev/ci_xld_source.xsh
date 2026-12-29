##! Verify the xld qualification checkout and record its inputs.

const PINS = ["Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml", ".github/tools.lock.json", ".github/forge.env", "Dockerfile.test", "dev/images.lock", "dev/bootstrap/xsh-run", "dev/bootstrap/xsh-runtime.lock"]

proc git(...args: List[Str]) [process, error] -> Result[Str, Error] {
  let result = run.capture --text git @args
  guard result.status.ok else { fail f"git {args.join(" ")} failed: {result.stderr.trim()}" }
  result.stdout.trim()
}

## Path packages can change their dependency edges without changing a pinned package.
export pure pins(text: Str) -> Result[Map[Any], Error] {
  var lock = toml.decode(text)?.require(Map[Any])?
  let packages = lock.get("package")?.require(List[Map[Any]])?
  lock["package"] = [if "source" in row { row } else { row.remove("dependencies") } for row in packages]
  lock
}

## A lock change must exercise the generated program even if no translator file changed.
export pure needs_build(paths: List[Str]) -> Bool {
  for file in paths {
    if file in ["Cargo.lock", "dev/ci_xld_source.xsh", "dev/ci_native_xld.xsh", "dev/ci_container.xsh", ".github/workflows/native-lex.yml"] or
      file.starts_with("experiments/native-lex/") or file.starts_with("src/runtime/eval/") or file.starts_with("src/sema/") { return true }
  }
  false
}

proc main() [fs, process, env, error, io] {
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else { fail "expected Linux x86-64" }
  let merge = env.get("GITHUB_SHA")?
  let head = env.get("CANDIDATE")?
  guard git("rev-parse", "HEAD")? == merge and git("status", "--porcelain", "--untracked-files=no")? == "" else {
    fail "expected a clean checkout at the tested revision"
  }
  let event = env.get("GITHUB_EVENT_NAME")?
  var base = ""
  if event == "pull_request" {
    let parents = git("show", "-s", "--format=%P", "HEAD")?.fields()
    guard parents.len() == 2 and parents[1] == head else { fail "unexpected pull request merge parents" }
    base = parents[0]
    guard pins(git("show", f"{base}:Cargo.lock")?)? == pins(p"Cargo.lock".read_text()?)? else {
      fail "the xld qualification requires unchanged Cargo package pins"
    }
  } else {
    guard event == "push" and head == merge else { fail "unexpected xld qualification event" }
    base = env.get("BASE")?
    let _ = run.capture --text git fetch -q --no-tags --depth=1 origin $base
  }
  let tree_ref = base + "^{tree}"
  let resolved = run.capture --text git rev-parse --verify --quiet $tree_ref
  var build = true
  var base_tree = "unknown"
  if resolved.status.ok {
    base_tree = resolved.stdout.trim()
    build = needs_build(git("diff", "--name-only", base, "HEAD")?.lines())
  }
  let tested = git("rev-parse", "HEAD^{tree}")?
  var lines = [f"base={base}", f"head={head}", f"merge={merge}", f"base_tree={base_tree}", f"merge_tree={tested}"]
  for file in PINS { lines += [f"{hash.sha256(fp"{file}")?.hex()}  {file}"] }
  p".work/native-xld".mkdir()
  p".work/native-xld/identity.txt".write_lines(lines)
  print f"translator={build}"
}
