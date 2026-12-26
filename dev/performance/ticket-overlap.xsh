##! Compare the existence check in Stuff's campaign matcher on identical, already parsed ticket lists.
pure collected(items: List[Str], wanted: List[Str]) -> Bool {
  ! [id for id in items if id in wanted].is_empty()
}

pure overlaps(items: List[Str], wanted: List[Str]) -> Bool {
  for id in items {
    return true when id in wanted
  }
  false
}

cli main(size = 64, rounds = 1, early = false, position = 0) {
  guard size > 0 and rounds > 0 and position >= 0 and position <= size else {
    fail "use positive size and rounds and a position between zero and size (absent)"
  }
  let items = [f"LAP-{i}" for i in range(size)]
  let wanted = ["KACH-127", "STUF-225", f"LAP-{position}"]
  let expected = position < size
  assert collected(items, wanted) == expected and overlaps(items, wanted) == expected
  var hits = 0
  for _ in range(rounds) {
    let hit = if early { overlaps(items, wanted) } else { collected(items, wanted) }
    if hit { hits += 1 }
  }
  assert hits == (if expected { rounds } else { 0 })
  print $hits
}
