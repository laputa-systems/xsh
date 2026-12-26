use close_matches as candidate

cli main parity() {
  let words = ["", "ab", "abf", "abc", "abc", "abe", "abd", "文🙂", "🙂文", "\n", "é", "é", "aba", "bab", "abba", "baba"]
  for word in words {
    for cutoff in [0.0, 0.6, 1.0] {
      for limit in [1, 3, 20] {
        assert candidate.rank(word, words, limit, cutoff) == word.close_matches(words, limit, cutoff)
      }
    }
  }

  for size in [199, 200, 201] {
    let repeated = ["a" for _ in range(size - 4)].join("")
    let word = repeated + "bbbb"
    let choices = ["caaaa", "cbbbb", "bbbb", "bbaa", "aabb"]
    for cutoff in [0.0, 0.01] {
      assert candidate.rank(word, choices, 5, cutoff) == word.close_matches(choices, 5, cutoff)
    }
  }

  assert candidate.rank("lnit", ["lint", "test"]) == ["lint"]
}

proc measure(native: Bool) {
  let names = [f"install-{i}" for i in range(100)]
  for _ in range(20) {
    let result = if native { "instal-1".close_matches(names) } else { candidate.rank("instal-1", names) }
    print (result.join(","))
  }
}

cli main builtin() { measure(true) }
cli main candidate() { measure(false) }
