# host-trace {"section": "13.4", "model": {"kind": "callbacks", "mode": "short-circuit", "items": [2, 4, 5, 6, 7], "fails": {"mod": [2, 1]}, "fn": {"mul": 10}}}
proc work(x: Int) [io, error] -> Result[Int] {
  print f"call {x}"
  if x % 2 == 1 {
    fail f"bad {x}"
  }
  Ok(x * 10)
}
proc attempt() [io, error] -> Result[List[Int]] {
  let xs = [2, 4, 5, 6, 7] |> map { |x| work(x)? }
  Ok(xs)
}
match attempt() {
  Ok(xs) => {
    print f"result {json.encode(xs)?}"
  },
  Err(e) => {
    print f"failed {e.message}"
  },
}
