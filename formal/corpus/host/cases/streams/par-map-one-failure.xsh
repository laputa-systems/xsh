# host-trace {"section": "13.5", "model": {"kind": "par-map", "jobs": 3, "items": [2, 4, 6, 7, 8, 10], "fails": {"mod": [2, 1]}, "fn": {"mul": 10}}}
pure check(x: Int) -> Result[Int] {
  if x % 2 == 1 {
    fail f"bad {x}"
  }
  Ok(x * 10)
}
proc attempt() [error] -> Result[List[Int]] {
  let xs = [2, 4, 6, 7, 8, 10] |> par-map(jobs: 3) { |x| check(x)? }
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
