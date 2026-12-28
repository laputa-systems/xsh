test test_posix_nested_counted_repetition_keeps_terminal_positions_distinct {
  let captures = regex.captures_bytes("((b{2})?.){2}.", b"abbb", extended: true)?
  assert captures[0] == {start: 0, end: 3}
  assert captures[1] == {start: 1, end: 2}
  assert captures[2] == null

  let nested = regex.captures_bytes("((a{2})?b){2}c", b"aabaabc", extended: true)?
  assert nested[0] == {start: 0, end: 7}
  assert nested[1] == {start: 3, end: 6}
  assert nested[2] == {start: 3, end: 5}
}

test test_posix_nested_repetitions_respect_each_count {
  for {pattern, accepts, rejects} in [
    {pattern: "((a{2}b{2}){2}c){2}", accepts: b"aabbaabbcaabbaabbc", rejects: b"aabbaabbcaabbaacbc"},
    {pattern: "((a{2}b){2}c){2}d", accepts: b"aabaabcaabaabcd", rejects: b"aabaabcaabaacd"},
    {pattern: "((ab{2})*x){2}.", accepts: b"abbxabbxy", rejects: b"abbxabxy"},
    {pattern: "((a{2})+b){2}c", accepts: b"aaaabaaaabc", rejects: b"aaaabaaabc"},
  ] {
    let accepted = regex.captures_bytes(pattern, accepts, extended: true)?
    assert accepted[0] == {start: 0, end: accepts.len()}, pattern
    assert (regex.captures_bytes(pattern, rejects, extended: true)?).is_empty(), pattern
  }
}

test test_posix_basic_nested_counted_repetitions_keep_terminal_positions_distinct {
  let captures = regex.captures_bytes(r"\(\(b\{2\}\)\{0,1\}.\)\{2\}.", b"abbb")?
  assert captures[0] == {start: 0, end: 3}
  assert (regex.captures_bytes(r"\(\(ab\{2\}\)\{0,1\}x\)\{2\}.", b"abbxabxy")?).is_empty()
}

test test_posix_nested_repetitions_preserve_sparse_copy_boundaries {
  let suffix = regex.captures_bytes("((a{2}){0}(b{2})?c){2}d", b"bccd", extended: true)?
  assert suffix[0] == {start: 1, end: 4}

  let pattern = "((a{2}b{0})?c){2}d"
  assert (regex.captures_bytes(pattern, b"aacd", extended: true)?).is_empty()
  let accepted = regex.captures_bytes(pattern, b"aaccd", extended: true)?
  assert accepted[0] == {start: 0, end: 5}
}
