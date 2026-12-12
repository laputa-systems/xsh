##! Keep Lake's bubblewrap sandbox compatible with the bounded proof check.
##!
##! Usage: check-sandbox.xsh BWRAP THREADS STACK_SIZE_KB ARG...; it replaces itself with BWRAP and the
##! adjusted Lake arguments. `check-fresh.xsh` copies it and `sandbox.xsh` into each workspace and points
##! `COMPARATOR_BWRAP` at a wrapper that runs the copy.

use sandbox

proc main(...argv: List[Str]) [process, error, io] {
  guard argv.len() >= 3 else {
    eprint "usage: check-sandbox.xsh BWRAP THREADS STACK_SIZE_KB ARG..."
    exit 2
  }
  let bwrap = argv[0]
  match sandbox.sandbox_args(argv[3..], threads: argv[1], stack_size_kb: argv[2]) {
    Ok(args) => unix.exec(process.command_argv(bwrap, [bwrap, @args]))?
    Err(failure) => {
      eprint f"check-sandbox: {failure.message}"
      exit 1
    }
  }
}
