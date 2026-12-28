test test_shlex_quote_and_join {
  assert shlex.quote("") == "''"
  assert shlex.quote("two words") == "'two words'"
  assert shlex.quote("can't") == "'can'\\''t'"
  assert shlex.join(["install", "-m", "0644", "two words"]) == "install -m 0644 'two words'"
}

# Every case the removed native helper tests covered, plus the byte-class edge
# cases for the ASCII safe set and non-ASCII input.
test test_shlex_quote_preserves_safe_set_and_escapes {
  assert shlex.quote("install") == "install"
  assert shlex.quote("-m") == "-m"
  assert shlex.quote("a/b_c-1.2") == "a/b_c-1.2"
  assert shlex.quote("_@%+=:,./-") == "_@%+=:,./-"
  assert shlex.quote("""a
b""") == """'a
b'"""
  assert shlex.quote("'") == "''\\'''"
  assert shlex.quote("a'b'c") == "'a'\\''b'\\''c'"
  assert shlex.quote("héllo") == "'héllo'"
  assert shlex.quote("\t") == "'\t'"
  assert shlex.quote("*") == "'*'"
  assert shlex.quote("!") == "'!'"
  assert shlex.quote("~") == "'~'"
}

test test_shlex_join_never_lets_an_argument_become_a_shell_assignment {
  assert shlex.join(["A=B", "run"]) == "'A=B' run"
  assert shlex.join(["run", "A=B", "--opt=1"]) == "run 'A=B' '--opt=1'"
  assert shlex.join(["A", "B"]) == "A B"
}

test test_shlex_join_quotes_each_argument_independently {
  assert shlex.join([]) == ""
  assert shlex.join([""]) == "''"
  assert shlex.join(["a", "b"]) == "a b"
  assert shlex.join(["install", "two words", "can't"]) == "install 'two words' 'can'\\''t'"
  assert shlex.join(
    [
  """a
b""",
  "c",
],
  ) == """'a
b' c"""
}

test test_shlex_join_preserves_empty_unicode_and_apostrophe_boundaries {
  let words = ["", "é'", "", "A=B", ""]
  let joined = shlex.join(words)
  assert joined == "'' 'é'\\''' '' 'A=B' ''"
  assert shlex.split(joined)? == words
}

test test_shlex_join_borrows_retained_words_and_trimmed_views {
  let padded = "  é'  "
  let words = ["", padded.trim(), "A=B", ""]
  let retained = [@words, @words, @words, @words, @words]
  let joined = shlex.join(retained)
  assert shlex.split(joined)? == retained
  assert shlex.join(retained) == joined
  assert shlex.join(["", padded.trim(), "A=B", ""]) == shlex.join(words)
}

test test_shlex_split_preserves_literal_syntax_and_quote_fragments {
  let no_words: List[Str] = []
  assert shlex.split(" \t\r\n")? == no_words
  assert shlex.split("a #note && b &&c")? == ["a", "#note", "&&", "b", "&&c"]
  assert shlex.split("a&&b echo $X")? == ["a&&b", "echo", "$X"]
  assert shlex.split("'a'b\"c\" \"\" ''")? == ["abc", "", ""]
  assert shlex.split("'a b'c escaped\\ space quote\\'inside")? == ["a bc", "escaped space", "quote'inside"]
  assert shlex.split("α\u{2003}β γ")? == ["α\u{2003}β", "γ"]
  assert shlex.split("a\\\nb")? == ["a\nb"]
}

test test_shlex_split_keeps_non_escaping_backslashes_inside_double_quotes {
  assert shlex.split("\"a\\q\" \"\\$X\" \"$X\"")? == ["a\\q", "\\$X", "$X"]
  assert shlex.split("\"a\\\"b\" \"a\\\\b\"")? == ["a\"b", "a\\b"]
  assert shlex.split("'a\\b'")? == ["a\\b"]
  assert process.argv_words("\"\\$HOME\"")? == ["$HOME"]
  test.error_kind(process.argv_words("a && b"), "argv-words")
}

test test_shlex_split_rejects_unfinished_quotes_or_escapes {
  for text in ["trailing\\", "\"trailing\\", "unterminated '", "unterminated \"", "a 'cross\""] {
    test.error_kind(shlex.split(text), "shlex-split")
  }
}

test test_shlex_split_inverts_join_for_ordinary_and_literal_words {
  let groups = [
    [],
    [""],
    ["A=B", "install", "two words", "can't", "", "#tag", "a&&b", "$X", "héllo", "a\nb", "a\\b"],
  ]
  for words in groups {
    assert shlex.split(shlex.join(words))? == words
  }
}

test test_shlex_split_preserves_unicode_nul_and_escape_failure_order {
  assert shlex.split("😀\\é 'a\0b' \"x\\😀y\"")? == ["😀é", "a\0b", "x\\😀y"]
  let long = "a".repeat(100000)?
  assert shlex.split(f"'{long}' tail")? == [long, "tail"]
  match shlex.split("\"unfinished\\") {
    Err(error) => assert error.message == "trailing escape"
    else => fail "expected trailing escape"
  }
  match shlex.split("'unfinished") {
    Err(error) => assert error.message == "unterminated quote"
    else => fail "expected unterminated quote"
  }
}
