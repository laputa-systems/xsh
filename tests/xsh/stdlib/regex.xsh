test test_regex_module_and_methods {
  let re = rx"([A-Z]+)-(\d+)"
  assert re.matches("ERR-42")
  assert re.captures("ERR-42")[1] == "ERR"
  assert re.find("ERR-42 OK-7").len() == 2
  assert re.replace("ERR-42", with: "$1:$2") == "ERR:42"
  test.error_kind(regex.compile("("), "regex-compile")
}

test test_regex_bytes_capture_offsets_and_unmatched_groups {
  let captures = regex.captures_bytes("(a)?(b)", b"x\xffb", offset: 1, extended: true)?
  assert captures.len() == 10
  assert captures[0] == {start: 2, end: 3}
  assert captures[1] == null
  assert captures[2] == {start: 2, end: 3}
  assert captures[9] == null
  assert (regex.captures_bytes("z", b"abc")?).is_empty()
  assert (regex.captures_bytes("^b", b"ab", offset: 1)?).is_empty()
}

test test_regex_bytes_capture_finds_the_leftmost_match {
  for {pattern, text, end} in [
    {pattern: "(b|a+)(ab|.)", text: b"baab", end: 2},
    {pattern: "(a+|.)(.|ab)", text: b"baab", end: 2},
    {pattern: ".(b|a)[^a]+(.|a?)", text: b"abcacb", end: 4},
    {pattern: "b((aa?)+|.)", text: b"bbaaa", end: 2},
    {pattern: "(b.*)+|ab+", text: b"ababa", end: 2},
  ] {
    let captures = regex.captures_bytes(pattern, text, extended: true)?
    assert captures[0] == {start: 0, end: end}, pattern
  }
  let captures = regex.captures_bytes("(b|a+)(ab|.)", b"baab", extended: true)?
  assert captures[1] == {start: 0, end: 1}
  assert captures[2] == {start: 1, end: 2}
  assert (regex.captures_bytes("(b|a+)(ab|.)", b"BAAB", extended: true, ignore_case: true)?)[0] == {start: 0, end: 2}
}

test test_regex_bytes_capture_empty_matches_and_errors {
  let empty = regex.captures_bytes("$", b"ab", offset: 2)?
  assert empty[0] == {start: 2, end: 2}
  test.error_kind(regex.captures_bytes("[", b""), "regex-match")
  test.error_kind(regex.captures_bytes("a", b"ab", offset: -1), "regex-match")
  test.error_kind(regex.captures_bytes("a", b"ab", offset: 3), "regex-match")
}

test test_regex_word_boundaries_look_at_the_byte_before_the_offset {
  for extended in [false, true] {
    let captures = regex.captures_bytes(r"\bdev0\b", b"dev0", extended:)?
    assert captures.len() == 10
    assert captures[0] == {start: 0, end: 4}
    assert regex.captures_host_bytes(r"\bdev0\b", b"dev0", extended:)? == captures
  }

  assert regex.captures_bytes(r"\bv", b"dev v", offset: 2)?[0] == {start: 4, end: 5}
  assert regex.captures_bytes(r"\Bv", b"dev v", offset: 2)?[0] == {start: 2, end: 3}
  assert regex.captures_bytes(r"\<e", b"dev", offset: 1)?.is_empty()
  assert regex.captures_bytes(r"\>", b"dev v", offset: 1)?[0] == {start: 3, end: 3}
  assert regex.find_bytes(r"\b", b" a_b")? == [{start: 1, end: 1}, {start: 4, end: 4}]
}

test test_regex_find_bytes_preserves_match_progress_and_anchors {
  let matches = regex.find_bytes("^b|a*", b"baab", extended: true)?
  assert matches == [{start: 0, end: 1}, {start: 1, end: 3}, {start: 3, end: 3}, {start: 4, end: 4}]
  assert regex.find_bytes("x", b"xx")? == [{start: 0, end: 1}, {start: 1, end: 2}]
  test.error_kind(regex.find_bytes("x", b"x\x00"), "regex-match")
}

test test_regex_captures_keep_optional_groups_across_repeated_searches {
  let first = rx"^(é)?(文)(a)?$"
  let second = rx"^(文)(é)?$"
  assert first.captures("é文") == ["é文", "é", "文", ""]
  assert first.captures("nothing").is_empty()
  assert first.captures("文a") == ["文a", "", "文", "a"]
  assert second.captures("文é") == ["文é", "文", "é"]
  assert first.captures("文") == ["文", "", "文", ""]
  let large = rx"^(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)(a)$"
  let large_captures = large.captures("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
  assert large_captures.len() == 66
  assert large_captures[65] == "a"
  assert large.captures("a").is_empty()
  assert first.captures("文a") == ["文a", "", "文", "a"]
  let values = ["é文", "文a", "nothing", "文"] |> par-map(jobs: 4) { |text| first.captures(text) } |> collect()
  assert values == [["é文", "é", "文", ""], ["文a", "", "文", "a"], [], ["文", "", "文", ""]]
}

# The added alternative never matches, but it is empty, so its search has to visit every position.
test test_regex_search_that_skips_agrees_with_one_that_visits_every_position {
  let expressions = ["BEGIN (RSA )?KEY|PuTTY", "(?i)key", "[b-d]+x?", "é|z", "[α-ω]", "\\w+\\s", "[^\\w]z", "[\\d_]", "[^a]b", "\\bfoo", "foo\\b", "(?m)^> ", "(?m)end$", "x*", "(x|y*)z", "$", "a|", "\u{fffd}", "(^|/)b", "(?s:.)$"]
  let filler = "- é αβ /".repeat(1500)?
  let texts = ["", "a", "é", "z", "BEGIN KEY", "aéz\n> foo end\nfoox xyz", "key KEY Kel\u{212a}ey", "bcdx/b ab cb", filler, filler + "BEGIN RSA KEY PuTTY foo\n> zé\u{fffd}end\n", "x".repeat(8191)? + "z", "-".repeat(8192)? + "z", "-".repeat(8193)? + "zfoo"]
  for expression in expressions {
    let searched = regex.compile(expression)?
    let whole = regex.compile(f"(?:{expression})|\\b\\B")?
    for text in texts {
      assert searched.find(text) == whole.find(text), f"{expression} in {text.byte_len()} bytes"
      assert searched.matches(text) == whole.matches(text), f"{expression} in {text.byte_len()} bytes"
      assert searched.replace(text, with: "<$0>") == whole.replace(text, with: "<$0>"), f"{expression} in {text.byte_len()} bytes"
    }
  }
}
