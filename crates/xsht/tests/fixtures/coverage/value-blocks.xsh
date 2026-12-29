test test_choose {
  var total = 0
  for i in range(3) {
    let word = if i < 2 {
      i
    } else {
      7
    }
    total += word
  }

  assert total == 8
}
