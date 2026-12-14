##! `Str.close_matches`. Expected values are what CPython
##! `difflib.get_close_matches` returns for the same word and candidates.

test test_close_matches_ranks_the_best_candidates_first {
  assert "appel".close_matches(["ape", "apple", "peach", "puppy"]) == ["apple", "ape"]
  let commands = ["installation", "install", "insta", "usage", "installing"]
  assert "instal".close_matches(commands, limit: 2) == ["install", "insta"]
  assert "instal".close_matches(commands, 2) == ["install", "insta"]
}

test test_close_matches_orders_ties_by_descending_text_and_keeps_duplicates {
  assert "abc".close_matches(["abd", "abe", "abc", "abf", "abc"], limit: 4) == ["abc", "abc", "abf", "abe"]
  assert "abc".close_matches(["abd", "abe", "abf"], limit: 2) == ["abf", "abe"]
}

test test_close_matches_applies_the_cutoff_with_and_without_a_limit {
  let anchors = ["quickstart", "quick-start-guide", "start-quick", "stack"]
  assert "quick-start".close_matches(anchors, cutoff: 0.8) == ["quickstart"]
  assert "quick-start".close_matches(anchors, limit: 1, cutoff: 0.5) == ["quickstart"]
  assert "quick-start".close_matches(anchors, cutoff: 0.5, limit: 1) == ["quickstart"]
  assert "quick-start".close_matches(anchors, 3, 0.8) == ["quickstart"]
  assert "quick-start".close_matches(anchors, 0.8) == ["quickstart"]
  assert "abc".close_matches(["xyz"], cutoff: 0.0) == ["xyz"]
}

test test_close_matches_of_empty_and_unrelated_text {
  assert "abc".close_matches(["xyz"]).is_empty()
  assert "a".close_matches([]).is_empty()
  assert "".close_matches([""]) == [""]
  assert "".close_matches(["a"]).is_empty()
}

test test_close_matches_compares_code_points {
  assert "\u{fc}n\u{ef}code".close_matches(["unicode", "\u{fc}nicode", "\u{fc}n\u{ef}cod", "code"]) == ["\u{fc}n\u{ef}cod", "\u{fc}nicode", "code"]
}

pure repeated(text: Str, count: Int) -> Str {
  [text for _ in range(count)].join("")
}

test test_close_matches_ignores_frequent_characters_of_a_long_word {
  # "a" and "b" are too frequent to start a match in a word this long, so a
  # candidate made only of them scores zero.
  let word = repeated("ab", 150) + "xyz"
  let candidates = [repeated("ab", 100), repeated("ab", 150), "xyz" + repeated("ab", 150), repeated("b", 300)]
  assert word.close_matches(candidates, limit: 4, cutoff: 0.0) == [candidates[1], candidates[0], candidates[2], candidates[3]]
  assert word.close_matches(candidates, limit: 4, cutoff: 0.01) == [candidates[1], candidates[0]]
}

test test_close_matches_rejects_a_bad_limit_or_cutoff { |ctx|
  for call in ["limit: 0", "limit: -1", "cutoff: 1.5", "cutoff: -0.1"] {
    let source = f"""
      let _ = "a".close_matches(["a"], {call})
      print "unreachable"
      """
    let output = test.run_script(ctx, source)?
    assert ! output.success, call
    assert output.stdout == ""
    assert "must be" in output.stderr, output.stderr
  }
}
