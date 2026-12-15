##! Starts the in-container runner with only the comparators' shared environment.
##! Replace this process so the container init sees the runner's status and PID.

use consolidation_environment as clean

proc exec_clean(argv: List[Str]) [process, error] {
  guard ! argv.is_empty() else { fail "expected a program to launch" }
  unix.exec_env(process.command_argv(argv[0], argv), clean.SHARED_ENVIRONMENT)
}

exec_clean(args)
