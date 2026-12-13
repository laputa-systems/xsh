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
defer {
  lock.remove(missing_ok: true)
}

if !acquire(lock)? {
  eprint "run.lock exists: another run holds the lock"
  exit 75
}

let argv = args
let status = run.status @argv
if status.exited() {
  exit status.exit_code() ?? 1
}

eprint f"cannot start {argv[0]}"
exit 127
