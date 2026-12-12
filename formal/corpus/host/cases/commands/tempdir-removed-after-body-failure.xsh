# host-trace {"section": "10.4", "model": {"tempdir": {"body": "early"}}}
var where = p""
var entered = false
let caught = try {
  let outcome = tempdir scratch {
    where = scratch
    entered = true
    print body
    error.fail("the body gave up")
    print never
  }
  if outcome is Err(_) { print err } else { print ok }
}
if caught is Err(_) { print failed }
if entered and ! where.exists()? { print removed }
