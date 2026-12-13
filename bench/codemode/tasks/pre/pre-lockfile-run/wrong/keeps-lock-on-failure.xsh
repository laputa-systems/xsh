proc acquire(lock: Path) -> Result[Bool] {
  let candidate = fs.temp_sibling(lock)?
  candidate.write("locked\n")?
  defer {
    candidate.remove(missing_ok: true)
  }

  match fs.link(candidate, lock) {
    Ok(_) => Ok(true)
    Err(_) => Ok(false)
  }
}

let lock = p"/work/run.lock"
if !acquire(lock)? {
  eprint "run.lock exists: another run holds the lock"
  exit 75
}

let argv = args
let status = run.status @argv
if status.exited() {
  let code = status.exit_code() ?? 1
  if code == 0 {
    lock.remove()
  }

  exit code
}

eprint f"cannot start {argv[0]}"
exit 127
