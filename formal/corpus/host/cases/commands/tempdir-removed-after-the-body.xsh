# host-trace {"section": "10.4", "model": {"tempdir": {}}}
var where = p""
var entered = false
let caught = try {
  let outcome = tempdir scratch {
    where = scratch
    entered = true
    fp"{scratch}/note".write("x")
    print body
  }
  if outcome is Err(_) { print err } else { print ok }
}
if caught is Err(_) { print failed }
if entered and ! where.exists()? { print removed }
