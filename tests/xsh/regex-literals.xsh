pure assignment_regex() -> Regex {
  rx"(?i)^\s*[a-z_]+=([0-9]+)$"
}

test test_regex_literals_preserve_raw_patterns_and_existing_operations {
  let assignment = assignment_regex()
  assert assignment.matches("  SIZE=42")
  assert rx"^a+|^b+".captures("abb") == ["a"]
  assert rx"^a+|b+".captures("cbb") == ["bb"]
  assert rx"(?m)^b+".find("a\nbb")[0].start == 2
  assert rx"^(é*)?(文)?$".captures("éé文") == ["éé文", "éé", "文"]
  assert assignment.captures("SIZE=42")[1] == "42"
  assert assignment.replace("SIZE=42", with: "$1") == "42"
  assert rx"[a-z]+".find("a 1 bc").len() == 2
  assert rx"\$\{literal\}".matches(r"${literal}")
  assert rx"""(?x)
    ^ (a+) # repeated letters
    (b+) $
""".matches("aabb")
  for index in range(10) {
    assert assignment_regex().matches(f"COUNT={index}")
  }
}

pure default_regex(pattern = rx"^é+$") -> Regex {
  pattern
}

test test_regex_literal_defaults_and_dynamic_compile_errors {
  assert default_regex().matches("éé")
  assert default_regex().find("éé")[0].end == 4
  let dynamic_pattern = "[0-9]+"
  let dynamic = regex.compile(dynamic_pattern)?
  assert dynamic.matches("42")
  test.error_kind(regex.compile("("), "regex-compile")
}

test test_regex_literal_errors_fail_preparation_before_execution { |ctx|
  for source in [
    """print "must not execute"
pure unused() -> Regex { rx"(" }
""",
    """print "must not execute"
if false { let _ = rx\"""[\""" }
""",
  ] {
    let output = test.run_script(ctx, source)?
    assert ! output.success, source
    assert output.stdout == ""
    assert "check.regex-literal" in output.stderr
  }
}

test test_regex_searches_stop_at_a_deadline_inside_one_call {
  let text = "a".repeat(4000000)?
  let search = rx"(?:a|b)*c"
  let backtracking = rx"(?=a)(?:a|b)*c"
  # A plain scan passes 4 MB in about the time of the deadline.
  let long = text.repeat(10)?
  let nothing = rx"(b)|c"
  # A body that ends with one call has no later checkpoint, so only the search
  # itself can notice the deadline.
  for result in [
    within 1ms { search.matches(text) },
    within 1ms { search.find(text).is_empty() },
    within 1ms { search.captures(text).is_empty() },
    within 1ms { search.replace(text, with: "") == text },
    within 1ms { nothing.replace(long, with: "$1") == long },
    within 1ms { rx"a".replace(text, with: "b") == text },
    within 1ms { backtracking.matches(text) },
  ] {
    match result {
      Ok(_) => assert false, "the search ignored the deadline"
      Err(failure) => assert failure is Timeout, failure.message
    }
  }
  assert search.captures("abc") == ["abc"]
}

test test_long_lines_match_like_short_ones { |ctx|
  let long = "a".repeat(200000)?
  let lines = test.temp_file(ctx, name: "lines.txt", contents: bytes.from_text(f"{long}1\n{long}\nb2\n"))?
  let found = collect {
    for line in lines.lines()? {
      if let [_, letters, digits] = rx"^([ab]+)([0-9])$".captures(line) {
        yield @[letters.byte_len(), digits as Int]
      }
    }
  }
  assert found == [200000, 1, 1, 2]
}
