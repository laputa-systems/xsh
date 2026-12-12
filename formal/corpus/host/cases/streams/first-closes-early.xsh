# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [7, 8], "stages": [], "terminal": "first"}}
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

match source([7, 8]) |> first() {
  Ok(item) => {
    print f"result {item}"
  },
  Err(_) => {
    print "result none"
  },
}