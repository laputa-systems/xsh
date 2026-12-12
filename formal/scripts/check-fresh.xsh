##! Run every bundled kernel with a process-group and memory guard.
##!
##! Builds the Lean project in a scratch copy under `.work/tmp`, then runs Lake's paranoid kernel check,
##! each in a new session with an 8 GiB address-space limit and a wall-time limit. Exit status 124 means a
##! limit expired, 128 plus the signal number an interruption, and 2 a missing tool or repository.

use fresh

# The label of the guarded run in progress, for the interruption hooks below.
let running = fs.tempfile()?

on SIGINT [fs, io] {
  let label = running.path.read_text() ?? ""
  if label != "" { eprint f"{label} was interrupted" }
  exit 130
}

on SIGTERM [fs, io] {
  let label = running.path.read_text() ?? ""
  if label != "" { eprint f"{label} was interrupted" }
  exit 143
}

# The output of a Git query, or the failure as Python's `CalledProcessError` printed it.
proc git_output(argv: List[Str]) [process, error, io] -> Result[Str] {
  let result = run.capture --text git @argv
  if result.stderr != "" { eprint (if result.stderr.ends_with("\n") { result.stderr.byte_slice(0, length: result.stderr.byte_len() - 1) } else { result.stderr }) }
  if !result.status.ok {
    let words = ["'git'", @[fresh_repr(word) for word in argv]]
    fail f"Command '[{words.join(", ")}]' returned non-zero exit status {result.status.shell_code()?}."
  }
  Ok(result.stdout.trim())
}

pure fresh_repr(text: Str) -> Str { if "'" in text { "\"" + text + "\"" } else { "'" + text + "'" } }

proc main() [fs, process, net, time, env, error, io] {
  let formal_dir = process.script_path()?.resolve()?.parent().parent()
  let located = try {
    let top = git_output(["-C", formal_dir.display(), "rev-parse", "--show-toplevel"])?
    let exclude = git_output(["-C", top, "rev-parse", "--git-path", "info/exclude"])?
    [top, exclude]
  }
  let paths = located ?? { |failure|
    eprint f"cannot locate the repository's git exclude file: {failure.message}"
    exit 2
  }
  let repo_root = fp"{paths[0]}"
  let given_exclude = if paths[1].starts_with("/") { fp"{paths[1]}" } else { fp"{repo_root}/{paths[1]}" }
  let exclude_path = given_exclude.resolve() ?? given_exclude
  if !(".work/" in exclude_path.read_lines()?) {
    let existing = exclude_path.read_text()?
    exclude_path.write(existing + ".work/\n")
  }

  let work_root = fp"{repo_root}/.work"
  let tmp_root = fp"{work_root}/tmp"
  let cache_root = fp"{work_root}/lake-cache"
  tmp_root.mkdir()
  cache_root.mkdir()

  let limits = fresh.lean_limits(fp"{formal_dir}/lakefile.toml".read_text()?)?
  var environment: Map[Str] = {}
  for variable in env.list()? { environment = environment.set(variable.name, variable.value) }
  environment = environment.set("LAKE_CACHE_DIR", cache_root.display())
  environment = environment.set("LEAN_NUM_THREADS", limits.threads)
  environment = environment.set("LEAN_STACK_SIZE_KB", limits.stack_size_kb)
  environment = environment.set("MALLOC_ARENA_MAX", limits.threads)
  let bwrap = if let Ok(found) = process.which("bwrap") {
    found
  } else {
    eprint "bubblewrap is required for paranoid kernel checking"
    exit 2
  }
  let scratch = fs.tempdir_in(tmp_root)?
  let workspace = scratch.host_path()?
  fresh.prepare_workspace(formal_dir, workspace)
  environment = environment.set("TMPDIR", workspace.display())
  let sandbox = fp"{workspace}/check-sandbox"
  sandbox.write(fresh.sandbox_wrapper(applet.current_exe()?, fp"{workspace}/check-sandbox.xsh", bwrap, limits), mode: 0o700)
  environment = environment.set("COMPARATOR_BWRAP", sandbox.display())
  let lake = ["lake", f"--dir={workspace}"]
  let built = fresh.run_guarded([@lake, "build"], workspace, environment, "Lean build", fresh.WALL_LIMIT_MS, note: running.path)?
  if built != 0 { exit status_byte(built) }
  let checked = fresh.run_guarded([@lake, "check", "--paranoid"], workspace, environment, "paranoid kernel check", fresh.PARANOID_WALL_LIMIT_MS, note: running.path)?
  exit status_byte(checked)
}

# The exit status for a runner result; a signal death, -N, exits as Python's `SystemExit(-N)` does.
pure status_byte(code: Int) -> Int { (code % 256 + 256) % 256 }
