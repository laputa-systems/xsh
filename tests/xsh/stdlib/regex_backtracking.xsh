##! Look-around, backreferences and the `u` flag. Expected values are what
##! CPython `re` returns for the same pattern and text.

# The fenced-code pattern: a fence closes only on a line of the same fence.
const fenced_block = rx"(?m)^(`{3,}|~{3,})[^\n]*\n(?s:.*?)^\1[ \t]*$"

test test_regex_backreference_closes_a_fence_of_the_same_length {
  let doc = "before\n````md\n```\ninner\n```\n````\n~~~\nx\n~~~~\n~~~\nafter\n"
  let blocks = fenced_block.find(doc)
  assert [block.text for block in blocks] == ["````md\n```\ninner\n```\n````", "~~~\nx\n~~~~\n~~~"]
  assert [block.start for block in blocks] == [7, 33]
  assert fenced_block.captures(doc) == ["````md\n```\ninner\n```\n````", "````"]
  assert ! fenced_block.matches("````\n~~~\n")
  # The group gives back a backtick to the info string to find a closing line.
  assert fenced_block.captures("````\n```\n") == ["````\n```", "```"]
}

test test_regex_lookbehind_and_lookahead_find_markdown_spans {
  let anchors = rx"(?<![\w`])_`([^`]+)`"
  assert [found.text for found in anchors.find("a _`x` b_`y` `_`z` _`ok`")] == ["_`x`", "_`ok`"]
  let inline = rx"(?<!`)(`+)(?!`)((?:(?!\n[ \t]*\n)[\s\S])+?)(?<!`)\1(?!`)"
  assert inline.captures("a `b` c") == ["`b`", "`", "b"]
  assert [found.text for found in inline.find("a `b` c ``d ` e`` f ` g\n\nh` i")] == ["`b`", "``d ` e``"]
  assert rx"[`*|]|_+$|(?<=\w)__?(?=\s|$)".replace("see_ the__ *x*_", with: "") == "see the x"
}

test test_regex_assertions_consume_nothing_and_respect_unicode_widths {
  let ahead = rx"foo(?=bar)".find("foobar foobaz")
  assert ahead == [{start: 0, end: 3, text: "foo"}]
  assert rx"foo(?!bar)".find("foobar foobaz") == [{start: 7, end: 10, text: "foo"}]
  assert rx"(?<=é)x".replace("éxex éx", with: "-") == "é-ex é-"
  assert rx"(?<!é)x".replace("éxex éx", with: "-") == "éxe- éx"
}

test test_regex_positive_lookahead_keeps_captures_and_negative_discards_them {
  assert rx"(?=(\d+))a?\d".captures("a12").is_empty() == false
  assert rx"(?=(\d+))\d".captures("a12") == ["1", "12"]
  assert rx"(?!(z))(a)".captures("a") == ["a", "", "a"]
}

test test_regex_backreferences_follow_python_group_rules {
  assert rx"(?i)(ab)-\1".captures("Ab-aB") == ["Ab-aB", "Ab"]
  assert ! rx"(a)?b\1".matches("b")
  assert rx"(a)?b\1".matches("aba")
  assert rx"""(?P<q>['"])x(?P=q)""".find("""'x" "x" """)[0].start == 4
  assert rx"^(a*)*\1b".captures("aab") == ["aab", ""]
  assert rx"(.)\1".replace("aabbc dd", with: "$1") == "abc d"
}

test test_regex_rejects_variable_lookbehind_and_bad_group_references {
  for pattern in [
    r"(?<=a+)b",
    r"(?<!a|bc)d",
    r"\2(a)",
    r"(a\1)",
    r"(?P=n)(?P<n>x)",
  ] {
    test.error_kind(regex.compile(pattern), "regex-compile")
  }
}

test test_regex_unicode_flag_selects_python_classes {
  assert [found.text for found in rx"(?u)\w+".find("Ünï_c0de ½ ४२ 文字 é")] == ["Ünï_c0de", "½", "४२", "文字", "é"]
  assert [found.text for found in rx"(?u)\d+".find("a42 ४२ ½ ²")] == ["42", "४२"]
  assert [found.text for found in rx"(?u)\S+".find("a b\u{3000}c\u{1F}d\u{200B}e")] == ["a", "b", "c", "d\u{200B}e"]
  assert [found.text for found in rx"(?u)\b\w+\b".find("naïve café")] == ["naïve", "café"]
  assert [found.text for found in rx"(?u)[^\w\s-]".find("Héllo, wörld-1! é\u{301}")] == [",", "!", "\u{301}"]
  assert [found.text for found in rx"(?u)[\W\d]+".find("ab12 cd")] == ["12 "]
  assert [found.text for found in rx"(?u)[^\W\d]+".find("é1_b2")] == ["é", "_b"]
  assert rx"(?u)(?<!\w)é".find("aé é")[0].start == 4
  assert rx"(?u)(\w+) \1".captures("été été") == ["été été", "été"]
}

test test_regex_classes_stay_ascii_without_the_unicode_flag {
  assert [found.text for found in rx"\w+".find("café")] == ["caf"]
  assert ! rx"\d".matches("४")
  assert ! rx"\s".matches("\u{3000}")
  assert [found.text for found in rx"\b\w+\b".find("naïve")] == ["na", "ve"]
  assert [found.text for found in rx"(?u)\w(?-u)\w+".find("éab écd é")] == ["éab", "écd"]
}

test test_regex_linear_patterns_keep_their_linear_engine {
  let long = ["a" for _ in range(20000)].join("")
  assert ! rx"(a+)+b".matches(long)
  assert rx"(a+)+$".matches(long)
}

test test_regex_backtracking_gives_up_with_an_error { |ctx|
  for call in ["matches(long)", "find(long)", "captures(long)", """replace(long, with: "x")"""] {
    let source = f"""
      let long = ["a" for _ in range(60)].join("")
      let _ = rx"(a+)+\\1b".{call}
      print "unreachable"
      """
    let output = test.run_script(ctx, source)?
    assert ! output.success, call
    assert output.stdout == ""
    assert "backtracking limit" in output.stderr, output.stderr
  }
}
