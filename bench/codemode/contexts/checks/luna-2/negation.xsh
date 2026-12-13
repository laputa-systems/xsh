let done = false
let line = "# note"
if !done {
  print "pending"
}
let keep = !line.starts_with("#") and line != ""
print f"{keep}"
let seen = ["a"]
if "b" not in seen {
  print "b is new"
}
