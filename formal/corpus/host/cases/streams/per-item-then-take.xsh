# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2, 3, 4, 5], "stages": [{"where": {"mod": [2, 1]}}, {"map": {"mul": 10}}, {"take": 2}], "terminal": "collect"}}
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

let got = source([1, 2, 3, 4, 5]) |> where { |x|
  print f"s0 {x}"
  x % 2 == 1
} |> map { |x|
  print f"s1 {x}"
  x * 10
} |> take(2)
print f"result {json.encode(got)?}"