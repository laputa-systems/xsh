# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2], "stages": [{"take": 2}], "terminal": "collect"}}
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

let got = source([1, 2]) |> take(2)
print f"result {json.encode(got)?}"