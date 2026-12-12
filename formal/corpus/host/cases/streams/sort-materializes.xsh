# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [3, 1, 2], "stages": [{"sort": true}, {"map": {"add": 0}}, {"take": 1}], "terminal": "collect"}}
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

let got = source([3, 1, 2]) |> sort() |> map { |x|
  print f"s1 {x}"
  x
} |> take(1)
print f"result {json.encode(got)?}"