use stdlib.search

test test_search_smart_case_distinguishes_syntax_and_literals {
  assert search.smart_fold([r"a\W", r"foo\D"])?
  assert search.smart_fold(["été"]) is Err(_)
  assert !search.smart_fold([r"(?:\W){2}"])?
  assert !search.smart_fold(["abc", "[Éé]"])?
  assert !search.smart_fold([r"a\W"], fixed: true)?
  assert search.smart_fold(["a.b"], fixed: true)?
  assert search.smart_fold([r"\x41"]) is Err(_)
}

stream chunks(parts: List[Bytes]) -> Stream[Bytes] {
  yield @parts
}

test test_search_word_matches_punctuation_at_pattern_edges {
  let rows = chunks([bytes.from_text("foo-\nxfoo-\nfoo-bar\néfoo-\n-foo\n-foox\n")])
  let trailing = search.matches(rows, search.compile(["foo-"], word: true)?, text: true).collect()
  assert [row.line for row in trailing] == [b"foo-\n"]
  let leading = search.matches(chunks([b"-foo\n-foox\nx-foo\n"]), search.compile(["-foo"], fixed: true, word: true)?, text: true).collect()
  assert [row.line for row in leading] == [b"-foo\n"]
}

test test_search_word_classes_respect_accented_letters {
  let rows = chunks([bytes.from_text("Été\n.\n")])
  let found = search.matches(rows, search.compile([r"\W"])?, text: true).collect()
  assert found.len() == 1
  assert found[0].line_number == 2
}

test test_search_stream_reports_byte_offsets_and_spans {
  let matcher = search.compile(["é", "needle"], fixed: true)?
  let found = search.matches(chunks([b"x\xc3", b"\xa9\r\nneedle", b" needle\ntail"]), matcher, text: true).collect()
  assert found.len() == 2
  assert found[0].line == b"x\xc3\xa9\r\n"
  assert found[0].line_number == 1
  assert found[0].absolute_offset == 0
  assert found[0].spans == [{start: 1, end: 3}]
  assert found[1].line == b"needle needle\n"
  assert found[1].line_number == 2
  assert found[1].absolute_offset == 5
  assert found[1].spans == [{start: 0, end: 6}, {start: 7, end: 13}]
}

test test_search_fixed_binary_and_empty_pattern {
  let binary = search.matches(chunks([b"a\0\xffb\n"]), search.compile(["b"], fixed: true)?, text: true).collect()
  assert binary[0].spans == [{start: 3, end: 4}]
  assert binary[0].first_nul == 1
  let split = search.matches(chunks([b"b\na", b"bc\0b\n"]), search.compile(["b"], fixed: true)?, text: true).collect()
  assert split[0].first_nul == null
  assert split[1].first_nul == 5
  let empty = search.matches(chunks([b"a\n\n"]), search.compile([""], fixed: true)?, text: true).collect()
  assert empty.len() == 2
}

test test_search_rejects_invalid_regex {
  assert search.compile(["("], fixed: false) is Err(_)
}

test test_search_regex_spans_use_byte_offsets {
  let found = search.matches(chunks([b"\xc3\xa9 xx\n"]), search.compile(["xx"], fixed: false)?, text: true).collect()
  assert found.len() == 1
  assert found[0].spans == [{start: 3, end: 5}]
}

test test_search_large_stream_and_terminators {
  let block = bytes.from_text("none\n".repeat(12000)?)
  let found = search.matches(chunks([block, block, b"hit\r", b"\nlast hit"]), search.compile(["hit"], fixed: true)?, text: true).collect()
  assert found.len() == 2
  assert found[0].line_number == 24001
  assert found[0].absolute_offset == 120000
  assert found[0].line == b"hit\r\n"
  assert found[1].absolute_offset == 120005
  assert found[1].line == b"last hit"
}

stream match_then_failure() [fs, error] -> Stream[Bytes] {
  yield b"hit\n"
  yield p"/this-path-must-not-exist-xsh-search-test".read_bytes()?
}

test test_search_short_circuit_does_not_read_ahead {
  let found = search.matches(match_then_failure(), search.compile(["hit"], fixed: true)?, text: true) |> take(1)
  assert found.len() == 1
  assert found[0].line == b"hit\n"
}

test test_search_can_return_only_first_span {
  let matcher = search.compile([""], fixed: true)?
  let found = search.matches(chunks([b"abc\n"]), matcher, text: true, first_only: true).collect()
  assert found[0].spans == [{start: 0, end: 0}]
  let all = search.matches(chunks([b"abc\n"]), matcher, text: true).collect()
  assert all[0].spans == [{start: 0, end: 0}, {start: 1, end: 1}, {start: 2, end: 2}, {start: 3, end: 3}]
}
