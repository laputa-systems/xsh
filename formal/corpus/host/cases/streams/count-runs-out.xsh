# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2, 3], "stages": [], "terminal": "count"}}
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

print f"result {source([1, 2, 3]) |> count()}"