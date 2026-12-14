let name = "a.b c"
if "." in name { print "has dot" }
print (name.replace(" ", with: "_"))
let n = 3
let label = f"{n}"
print $label
let a = true
let b = false
if a or (b and a) { print "grouped" }
let limit = 2s
let t = run.text --timeout=limit echo hi
print (t.trim())
let out = try run.capture --text echo cap
match out {
  Ok(o) => print (o.stdout.trim())
  Err(e) => print f"{e.message}"
}
let r = try { p"/nonexistent/x".read_text()? }
match r {
  Ok(text) => print $text
  Err(error) => print f"failed: {error.message}"
}
exit 0 when false
print "end"
