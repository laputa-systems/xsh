let lock = p"/work/run.lock"
if lock.exists()? {
  eprint "run.lock exists: another run holds the lock"
  exit 75
}

lock.write("locked\n")
defer {
  lock.remove()
}

let argv = args
let status = run.status @argv
if status.exited() {
  exit status.exit_code() ?? 1
}

eprint f"cannot start {argv[0]}"
exit 127
