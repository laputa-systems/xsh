pure count(text: Str, needle: Str) -> Int {
  text.split(needle).len() - 1
}

test test_enum_test_chain_reports_repeated_pattern_tests { |ctx|
  let source = """enum Token { Word(Int), Punct, Eof }

pure rank(token: Token) -> Int {
  if let Word(value) = token { return value }
  if token is Punct { return 1 }
  return 2
}

pure grouped(token: Token) -> Int {
  match token {
    Word(value) => value
    Punct => 1
    Eof => 2
  }
}

print f"{rank(Punct)} {grouped(Eof)}"
"""
  let before = test.expect(ctx, source, status: 0)?
  assert before.stdout == "1 2\n"

  let candidate = test.temp_file(ctx, name: "enum-test-chain.xsh", contents: bytes.from_text(source))?
  let linted = run.capture --text --accept=[0, 1] "xsht" lint --only lint.enum-test-chain $candidate
  let report = linted.stdout + linted.stderr
  assert count(report, "warn[lint.enum-test-chain]") == 1, report
  assert "test `token` with one `match`" in report, report
  assert "use `match token { ... }`" in report, report
}

test test_enum_test_chain_accepts_tests_of_different_values { |ctx|
  let source = """enum Token { Word(Int), Punct }
pure classify(token: Token, other: Token) -> Int {
  if let Word(value) = token { return value }
  if let Word(other_value) = other { return other_value }
  return 0
}
print classify(Punct, Punct)
"""
  let before = test.expect(ctx, source, status: 0)?
  assert before.stdout == "0\n"
  let candidate = test.temp_file(ctx, name: "enum-test-chain-two-values.xsh", contents: bytes.from_text(source))?
  let linted = run.capture --text --accept=[0, 1] "xsht" lint --only lint.enum-test-chain $candidate
  let report = linted.stdout + linted.stderr
  assert count(report, "warn[lint.enum-test-chain]") == 0, report
}
