test test_posix_nullable_anchors_keep_their_guards {
  let taken = regex.captures_bytes("(^)?a", b"a", extended: true)?
  assert taken[0] == {start: 0, end: 1}
  assert taken[1] == {start: 0, end: 0}

  let skipped = regex.captures_bytes("(^)?a", b"ba", extended: true)?
  assert skipped[0] == {start: 1, end: 2}
  assert skipped[1] == null

  let offset = regex.captures_bytes("(^)?a", b"ba", offset: 1, extended: true)?
  assert offset[0] == {start: 1, end: 2}
  assert offset[1] == null

  let end_taken = regex.captures_bytes("a($)?", b"a", extended: true)?
  assert end_taken[0] == {start: 0, end: 1}
  assert end_taken[1] == {start: 1, end: 1}

  let end_skipped = regex.captures_bytes("a($)?", b"ab", extended: true)?
  assert end_skipped[0] == {start: 0, end: 1}
  assert end_skipped[1] == null

  assert (regex.captures_bytes("a(^)+", b"a", extended: true)?).is_empty()
}

test test_posix_nullable_anchor_alternatives_and_repeats {
  assert (regex.captures_bytes("x(^)*", b"x", extended: true)?)[0] == {start: 0, end: 1}
  assert (regex.captures_bytes("($|.*)^", b"ba", extended: true)?)[0] == {start: 0, end: 0}

  let alternative = regex.captures_bytes("(^$|b*)a", b"a", extended: true)?
  assert alternative[0] == {start: 0, end: 1}
  assert alternative[1] == {start: 0, end: 0}

  for pattern in ["((^)?a)+", "((^)?a){2}"] {
    let captures = regex.captures_bytes(pattern, b"aa", extended: true)?
    assert captures[0] == {start: 0, end: 2}
    assert captures[1] == {start: 1, end: 2}
    assert captures[2] == null
  }
}

test test_posix_nullable_anchor_participation_with_bre_backreferences {
  let pattern = r"\(^\)\{0,1\}\(a\)b\2"
  let taken = regex.captures_bytes(pattern, b"aba")?
  assert taken[0] == {start: 0, end: 3}
  assert taken[1] == {start: 0, end: 0}
  assert taken[2] == {start: 0, end: 1}

  let skipped = regex.captures_bytes(pattern, b"xaba")?
  assert skipped[0] == {start: 1, end: 4}
  assert skipped[1] == null
  assert skipped[2] == {start: 1, end: 2}
}

# A nested capture is local to its parent's reported last repetition,
# not an earlier parent occurrence.
test test_posix_nested_capture_is_local_to_its_reported_parent {
  let captures = regex.captures_bytes("(([ab]{2})?.){2}.", b"abcbaa", extended: true)?
  assert captures[0] == {start: 0, end: 5}
  assert captures[1] == {start: 3, end: 4}
  assert captures[2] == null
}

test test_posix_offset_word_guard_absent_backref_is_not_empty {
  let pattern = r"\(\b\)\{0,1\}a\1"
  let taken = regex.captures_bytes(pattern, b" a", offset: 1)?
  assert taken[0] == {start: 1, end: 2}
  assert taken[1] == {start: 1, end: 1}
  assert regex.captures_bytes(pattern, b"xa", offset: 1)?.is_empty()

  assert regex.captures_bytes(r"\(a\)\{0,1\}b\1", b"b")?.is_empty()
  let empty = regex.captures_bytes(r"\(a*\)b\1", b"b")?
  assert empty[0] == {start: 0, end: 1}
  assert empty[1] == {start: 0, end: 0}
  let nonempty = regex.captures_bytes(r"\(a\)\{0,1\}b\1", b"aba")?
  assert nonempty[0] == {start: 0, end: 3}
  assert nonempty[1] == {start: 0, end: 1}
}
