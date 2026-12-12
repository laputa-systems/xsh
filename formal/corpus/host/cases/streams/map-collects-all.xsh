# host-trace {"section": "13.4", "model": {"kind": "callbacks", "mode": "collect-all", "items": [2, 3, 4, 5], "fails": {"mod": [2, 1]}, "fn": {"mul": 10}}}
proc work(x: Int) [io, error] -> Result[Int] {
  print f"call {x}"
  if x % 2 == 1 {
    fail f"bad {x}"
  }
  Ok(x * 10)
}
let results = [2, 3, 4, 5] |> map { |x| work(x) }
for r in results {
  match r {
    Ok(v) => {
      print f"ok {v}"
    },
    Err(e) => {
      print f"err {e.message}"
    },
  }
}
