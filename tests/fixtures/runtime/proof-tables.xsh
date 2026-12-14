proc pick(n: Int, word: Str) -> Int {
  var x = 0
  for i in range(n) {
    match word { "a" => x += 1, "b" => x += 2, else => x += 4 }
    let both = x > 1 and i < 3
    if both or x > 5 { x += 1 }
  }
  x
}

print (pick(3, "b"))
