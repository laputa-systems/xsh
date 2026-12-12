##! Check observable parity, then measure fresh processes in one pinned image.
##!
##!     xsh bench/consolidation/run.xsh -- --image IMAGE --xsh ABS --fixtures DIR \
##!         --output FILE --scratch DIR --source-commit COMMIT [--measure] ...
##!
##! On the host it starts the comparator image once and runs this script in it
##! with `--inside`, using the mounted XSH. It exits 0 on success, 1 when a
##! check fails, 2 for a refused command line, and 143 or 130 when TERM or INT
##! stops it, after the process group of the running workload was killed and
##! scratch was removed. The harness is `runner.xsh`.

use runner

on TERM [process] { exit 143 }

on INT [process] { exit 130 }

proc main(...argv: List[Str]) [fs, net, process, env, time, error, io] {
  let script = process.script_path()?
  let absolute = if script.starts_with(p"/") { script } else { fp"{fs.cwd()?}/{script}" }
  # Inside the image the workloads get exactly their own environment, as
  # Python's `env=` gave them: an XSH command only adds to the inherited one,
  # so the in-container runner restarts itself with an empty environment.
  if "--inside" in argv and ! env.entries()?.is_empty() {
    let program = applet.current_exe()?
    let restart = process.command_argv(program, [program, absolute, "--", @argv])
    let empty: Map[Str] = {}
    unix.exec_env(restart, empty)
  }

  exit runner.run_main(argv, absolute.normalize().parent())?
}
