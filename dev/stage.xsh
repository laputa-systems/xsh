##! Process-execution capability for development lifecycle stages.
use codegen
use stage_contract as contract

## Operational failures produced at the tool and command boundary.
export error StageError = MissingTool(tool: Str) | Failed(stage: Str, target: Str, detail: Str)

## Constructs a command request before it crosses the process boundary.
export pure command(
  stage: Str,
  target: Str,
  executable: Str,
  argv: List[Str],
  cwd: Path,
  environment: Record,
) -> contract.CommandSpec {
  {
    stage: stage,
    target: target,
    executable: executable,
    argv: argv,
    cwd: cwd,
    environment: environment,
  }
}

## Names the `xsh` in `directory` as `xshi` too, replacing any file of that name.
export pure shell_link(target: Str, directory: Path, cwd: Path) -> contract.CommandSpec {
  command("link-xshi", target, "ln", ["ln", "-sf", "xsh", fp"{directory}/xshi".display()], cwd, {})
}

## Resolves a required external program with a named diagnostic on absence.
export proc require_tool(name: Str) [process, error] -> Result[Path, Error] {
  if let Ok(tool_path) = process.which(name) {
    tool_path
  } else {
    Err(StageError.MissingTool(tool: name))
  }
}

## Creates a lifecycle directory when it does not already exist.
export proc ensure_dir(directory: Path) [fs, error] -> Result[Unit, Error] {
  if ! directory.exists() {
    directory.mkdir()
  }
}

proc execute_with(spec: contract.CommandSpec, executable: Str, argv: List[Str]) [process, error, io] {
  print f"[{spec.stage} target={spec.target}] {spec.argv.join(" ")}"
  let status = process.run(process.command_argv(executable, argv, cwd: spec.cwd, env: spec.environment))?
  return when status.ok

  let detail = if status.exited() {
    f"exit {status.exit_code()?}"
  } else if status.signaled() {
    f"signal {status.signal_number()?}"
  } else {
    "unknown process status"
  }
  return Err(StageError.Failed(stage: spec.stage, target: spec.target, detail:))
}

# Runs a step with the backend codegen selected, under `FORGE_BACKEND` when
# Forge's backend comes from beside `forge` rather than from the environment.
proc execute_selected(
  selection: codegen.Selection,
  executable: Str,
  argv: List[Str],
) [process, env, error, io] -> Result[Unit, Error] {
  if let backend = selection.backend {
    env ({FORGE_BACKEND: backend}) {
      execute_with(selection.spec, executable, argv)
    }
  } else {
    execute_with(selection.spec, executable, argv)
  }
}

## Executes one visible direct process boundary and classifies failed status.
## A Cargo build runs as `forge` when codegen selects Forge.
export proc execute(spec: contract.CommandSpec) [fs, process, env, error, io] -> Result[Unit, Error] {
  let selection = codegen.select(spec)?
  execute_selected(selection, selection.spec.executable, selection.spec.argv)
}

## Executes a command under flock with a 30-minute wait limit.
export proc execute_with_flock(
  spec: contract.CommandSpec,
  lock_file: Path,
) [fs, process, env, error, io] -> Result[Unit, Error] {
  let selection = codegen.select(spec)?
  let spec = selection.spec
  let flock = require_tool("flock")?
  var argv = ["flock", "-w", "1800", "-x", lock_file.display(), spec.executable]
  var skip_executable = true
  for word in spec.argv {
    if skip_executable {
      skip_executable = false
    } else {
      argv += [word]
    }
  }

  execute_selected(selection, flock.display(), argv)
}
