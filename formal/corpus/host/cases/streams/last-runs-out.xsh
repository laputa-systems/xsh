# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [4, 5], "stages": [], "terminal": "last"}}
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

match source([4, 5]) |> last() {
  Ok(item) => {
    print f"result {item}"
  },
  Err(_) => {
    print "result none"
  },
}