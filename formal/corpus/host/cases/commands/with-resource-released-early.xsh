# host-trace {"section": "10.4", "model": {"with": [{"releasedEarly": true}, {}], "body": "complete"}}
tempdir dir {
  let caught = try {
    let outcome = with first = fs.lock(fp"{dir}/a")?, second = fs.lock(fp"{dir}/b")? {
      fs.unlock(first)
      print body
    }
    if outcome is Err(_) { print err } else { print ok }
  }
  if caught is Err(_) { print failed }
}
