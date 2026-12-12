# host-trace {"section": "10.4", "model": {"with": [{}, {"releases": false}, {}], "body": "complete"}}
proc foreign_lock(lock_path: Path) [fs, error] -> Result[FsLock] {
  let locks = [lock_path, fp"{lock_path}.other"] |> par-map(jobs: 2) { |worker_path| fs.lock(worker_path)? }
  locks[0]
}

tempdir dir {
  let foreign = foreign_lock(fp"{dir}/foreign")?
  let caught = try {
    let outcome = with first = fs.lock(fp"{dir}/a")?, broken = foreign, last = fs.lock(fp"{dir}/c")? {
      print body
    }
    if outcome is Err(_) { print err } else { print ok }
  }
  if caught is Err(_) { print failed }
}
