# host-trace {"section": "13.5", "model": {"kind": "par-map", "jobs": 4, "items": [6, 2, 8, 4, 10, 12], "fails": {"mod": [2, 1]}, "fn": {"mul": 10}}}
pure check(x: Int) -> Result[Int] {
  if x % 2 == 1 {
    fail f"bad {x}"
  }
  Ok(x * 10)
}
proc attempt() [error] -> Result[List[Int]] {
  let xs = [6, 2, 8, 4, 10, 12] |> par-map(jobs: 4) { |x| check(x)? }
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
