# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2, 3], "stages": [], "terminal": {"any": {"eq": 2}}}}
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

let got = source([1, 2, 3]) |> any { |x| x == 2 }
print f"result {got}"