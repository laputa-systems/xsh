# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2, 3, 4], "stages": [{"drop": 2}], "terminal": "sum"}}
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

print f"result {source([1, 2, 3, 4]) |> drop(2) |> sum()}"