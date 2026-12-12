# host-trace {"section": "10.4", "model": {"with": [{}, {}], "body": "early"}}
tempdir dir {
  let caught = try {
    let outcome = with first = fs.lock(fp"{dir}/a")?, second = fs.lock(fp"{dir}/b")? {
      print body
      error.fail("the body gave up")
      print never
    }
    if outcome is Err(_) { print err } else { print ok }
  }
  if caught is Err(_) { print failed }
}
