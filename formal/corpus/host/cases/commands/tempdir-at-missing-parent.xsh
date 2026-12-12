# host-trace {"section": "10.4", "model": {"tempdir": {"entered": false}}}
var where = p""
var entered = false
let caught = try {
  let outcome = tempdir scratch at p"/etc/passwd/stage" {
    where = scratch
    entered = true
    print body
  }
  if outcome is Err(_) { print err } else { print ok }
}
if caught is Err(_) { print failed }
if entered and ! where.exists()? { print removed }
