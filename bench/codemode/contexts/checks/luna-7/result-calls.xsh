let n = "12".parse_int()
match n {
  Ok(v) => print (v)
  Err(e) => print f"{e.message}"
}
let out = run.capture --text echo hi
print (out.stdout.trim())
print (out.status.ok)
let m: Map[Int] = {a: 1, b: 2}
for {key: sku, value: count} in m { print f"{sku}={count}" }
