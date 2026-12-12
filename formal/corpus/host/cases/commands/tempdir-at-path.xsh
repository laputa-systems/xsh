# host-trace {"section": "10.4", "model": {"tempdir": {}}}
var where = p""
var entered = false
tempdir root {
  let caught = try {
    let outcome = tempdir scratch at fp"{root}/stage" {
      where = scratch
      entered = true
      print body
    }
    if outcome is Err(_) { print err } else { print ok }
  }
  if caught is Err(_) { print failed }
  if entered and ! where.exists()? { print removed }
}
