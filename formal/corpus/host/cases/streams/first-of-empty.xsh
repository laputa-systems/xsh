# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [], "stages": [], "terminal": "first"}}
stream source(items: List[Int]) [io] -> Stream[Int] {
  defer {
    print "close"
  }
  for item in items {
    print f"pull {item}"
    yield item
  }
  print "end"
}

let none: List[Int] = []
match source(none) |> first() {
  Ok(item) => {
    print f"result {item}"
  },
  Err(_) => {
    print "result none"
  },
}