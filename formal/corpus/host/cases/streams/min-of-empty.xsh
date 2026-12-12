# host-trace {"section": "13.3", "model": {"kind": "extrema", "pick": "min", "items": [], "shows": []}}
let none: List[Int] = []
match none |> min() {
  Ok(item) => {
    print f"{item}"
  },
  Err(_) => {
    print "none"
  },
}
