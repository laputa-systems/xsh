# host-trace {"section": "10.4", "model": {"with": [{}, {"opened": false}, {}], "body": "complete"}}
tempdir dir {
  let caught = try {
    let outcome = with first = fs.lock(fp"{dir}/a")?, root = fs.open_root(fp"{dir}/absent")?, last = fs.lock(fp"{dir}/c")? {
      print body
    }
    if outcome is Err(_) { print err } else { print ok }
  }
  if caught is Err(_) { print failed }
}
