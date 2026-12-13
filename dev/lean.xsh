##! Lean steps of the development loop. `lake` and `lean` come from PATH, or
##! from elan's default install in `~/.elan/bin`, which a login shell may not
##! put on PATH; the toolchain is the one `formal/lean-toolchain` pins. The
##! Lake workspace lives in `.work/`, which a fresh worktree does not have yet.

## A Lean tool missing from PATH and from `~/.elan/bin`.
export error LeanError = MissingTool(detail: Str)

# `name` on PATH, else in elan's default install directory.
proc tool(name: Str) [fs, process, env, error] -> Result[Str, Error] {
  if let Ok(found) = process.which(name) {
    return Ok(found.display())
  }
  let home = env.get_or("HOME", "")?
  let installed = fp"{home}/.elan/bin/{name}"
  return Ok(installed.display()) when home != "" and installed.exists()?

  Err(LeanError.MissingTool(detail: f"{name} is not on PATH or in ~/.elan/bin; install elan and the toolchain in formal/lean-toolchain"))
}

## Builds `Xsh.Syntax.Grammar.Productions` and writes the Rust grammar files
## generated from it; with `check`, only reports the stale files and fails.
export proc grammar(root: Path, check: Bool) [fs, process, env, error, io] -> Result[Unit, Error] {
  let lake = tool("lake")?
  let lean = tool("lean")?
  let work = fp"{root}/.work"
  work.mkdir(parents: true)?
  let toolchain = fp"{root}/formal/lean-toolchain".read_text()?.trim()
  let workspace = f"--dir={work.display()}"
  let lakefile = f"--file={root}/formal/lakefile.toml"
  let export_args = if check { ["--check"] } else { [] }
  cd (root) {
    env ({ELAN_TOOLCHAIN: toolchain, LEAN_PATH: f"{work.display()}/formal-build/lib/lean"}) {
      run $lake $workspace $lakefile build Xsh.Syntax.Grammar.Productions
      run $lean --run formal/scripts/ExportGrammar.lean @export_args
    }?
  }?
}
