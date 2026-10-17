proc choose() -> Path? {
  var selected = null
  for destination in [p"release"] {
    selected = destination
  }

  selected
}

pure unique(words: List[Str]) {
  var seen = set.empty()
  for word in words { seen = seen.add(word) }
  seen
}

print ${choose()?.display() ?? ""}
