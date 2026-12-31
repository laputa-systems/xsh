use stdlib.fuzzy

test test_fuzzy_byte_eligibility_and_case_asymmetry {
  assert fuzzy.has_match(b"", b"")
  assert fuzzy.has_match(b"f", b"Foo")
  assert !fuzzy.has_match(b"F", b"foo")
  assert fuzzy.has_match(b"\xff\x80", b"\xff-\x80")
  assert !fuzzy.has_match(b"\xc3\xa9", b"\xc3\x89")
  assert fuzzy.has_match(b"a\0b", b"a-\0-b")
  assert fuzzy.score(b"a\0b", b"a\0b") == 1.0 / 0.0
}

test test_fuzzy_scores_and_stable_ranking {
  assert fuzzy.score(b"abc", b"abc") == 1.0 / 0.0
  assert fuzzy.score(b"aBc", b"abC") == 1.0 / 0.0
  assert fuzzy.score(b"", b"abc") == -1.0 / 0.0
  assert fuzzy.score(b"abc", b"def") == -1.0 / 0.0
  assert (fuzzy.score(b"a", b"/a") - 0.895).abs() < 0.000001
  assert (fuzzy.score(b"ab", b"abz") - 1.895).abs() < 0.000001
  let ranked = fuzzy.rank(b"a", [b"ab", b"aB", b"a", b"no", b"a/b"])
  assert [item.index for item in ranked] == [2, 0, 1, 4]
  assert [item.index for item in fuzzy.rank(b"", [b"z", b"a", b""])] == [0, 1, 2]
}

test test_fuzzy_candidate_length_boundary {
  let max = bytes.from_text("a".repeat(1024)?)
  let long = bytes.from_text("a".repeat(1025)?)
  assert fuzzy.score(max, max) == 1.0 / 0.0
  assert fuzzy.has_match(b"a", long)
  assert fuzzy.score(b"a", long) == -1.0 / 0.0
  assert [item.index for item in fuzzy.rank(b"a", [long, b"ab", long])] == [1, 0, 2]
}

pure oracle_score(value: Float) -> Str {
  return "-inf" when value == -1.0 / 0.0
  return "inf" when value == 1.0 / 0.0
  value.format(precision: 6)
}

test test_fuzzy_differential_fz {
  let oracle = env.get("FZ_ORACLE") ?? { |_| test.skip("set FZ_ORACLE to the pinned fz executable"); return }
  let long = bytes.from_text("a".repeat(1025)?)
  let max = bytes.from_text("a".repeat(1024)?)
  let candidates = [b"ab", b"aB", b"AB", b"a/b", b"A_b", b"cab", b"a.b", b"fooBar", b"foobar", b"FooBar", b"\xff-a", bytes.from_text("café"), bytes.from_text("CAFÉ"), b"ab", max, long]
  let input = bytes.concat([bytes.concat([candidate, b"\n"]) for candidate in candidates])
  for query in ["", "a", "A", "ab", "AB", "fb", "FB", "é", "É", "aa", "missing", "a".repeat(1024)?] {
    let expected = run.capture --bytes --timeout=20s $oracle f"--show-matches={query}" --show-scores < $input
    assert expected.status.exited_with(0)
    let ranked = fuzzy.rank(bytes.from_text(query), candidates)
    let actual = bytes.concat([bytes.concat([bytes.from_text(oracle_score(item.score)), b"\t", candidates[item.index], b"\n"]) for item in ranked])
    assert actual == expected.stdout, f"query={query}: actual={actual.decode_lossy()} expected={expected.stdout.decode_lossy()}"
  }
}

test test_fuzzy_differential_combinations {
  let oracle = env.get("FZ_ORACLE") ?? { |_| test.skip("set FZ_ORACLE to the pinned fz executable"); return }
  let candidates = [
    bytes.from_text(a + b + c + "b")
    for a in ["a", "A", "b", "/", "_", "."]
    for b in ["a", "A", "b", "/", "_", "."]
    for c in ["a", "A", "b", "/", "_", "."]
  ]
  let input = bytes.concat([bytes.concat([candidate, b"\n"]) for candidate in candidates])
  for query in ["a", "A", "b", "ab", "AB", "aa", "aB", "/b"] {
    let expected = run.capture --bytes --timeout=20s $oracle f"--show-matches={query}" --show-scores < $input
    assert expected.status.exited_with(0)
    let ranked = fuzzy.rank(bytes.from_text(query), candidates)
    let actual = bytes.concat([bytes.concat([bytes.from_text(oracle_score(item.score)), b"\t", candidates[item.index], b"\n"]) for item in ranked])
    assert actual == expected.stdout, f"query={query}"
  }
}
