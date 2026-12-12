# host-trace {"section": "13.2", "model": {"kind": "pull", "source": [1, 2, 3, 4], "stages": [{"map": {"mul": 2}}], "terminal": {"for-break": {"eq": 4}}}}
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

for item in source([1, 2, 3, 4]) |> map { |x|
  print f"s0 {x}"
  x * 2
} {
  print f"s1 {item}"
  if item == 4 {
    break
  }
}
print "result done"