test test_pass {
  assert 1 == 1
}

test test_guard_failure_controls_enclosing_loop {
  var numbers = []
  for source in ["1", "invalid", "2"] {
    guard let number = source.parse_int() else { |_|
      continue
    }

    numbers += [number]
  }

  assert numbers == [1, 2]

  numbers = []
  for source in ["1", "invalid", "2"] {
    guard let number = source.parse_int() else { |_|
      break
    }

    numbers += [number]
  }

  assert numbers == [1]
}

test test_typed_integer_augmented_assignment_keeps_results_and_errors { |ctx|
  var value: Int = 13
  value += 5
  value -= 2
  value *= 3
  value /= 6
  value %= 3
  assert value == 2

  let overflow = test.run_script(
    ctx,
    """var value: Int = 9223372036854775807
value += 1
""",
  )?
  assert ! overflow.success, overflow.stderr
  assert "integer-overflow" in overflow.stderr

  let division = test.run_script(
    ctx,
    """var value: Int = 8
value /= 0
""",
  )?
  assert ! division.success, division.stderr
  assert "division-by-zero" in division.stderr

  let remainder = test.run_script(
    ctx,
    """var value: Int = 0 - 9223372036854775807 - 1
value %= 0 - 1
""",
  )?
  assert ! remainder.success, remainder.stderr
  assert "integer-overflow" in remainder.stderr
}

pure negated_floats(values: List[Float]) -> List[Float] {
  var negated = [-value for value in values]
  negated
}

test test_float_negation_keeps_float_and_signed_zero {
  # Negation lowered as `0 - x`: a Float loop value took the Int path inside
  # a body, and the sign of a negated zero was lost.
  assert negated_floats([2.5, 0.5 - 0.5]) == [-2.5, -0.0]
  let zero = 0.5 - 0.5
  assert f"{-zero} {-negated_floats([1.25])[0]}" == "-0 1.25"
}

pure concatenations_ordered(left: Str, right: Str) -> Bool {
  left + left < right + right
}

test test_str_concatenation_comparison_in_a_body_compares_text {
  # The Int comparison fast path matched `a + b < c + d` by shape and
  # compared Str slots as Ints at runtime.
  assert concatenations_ordered("a", "b")
  assert ! concatenations_ordered("b", "a")
}

test test_unexpected_multibyte_character_is_reported_once { |ctx|
  # The lexer used to step one byte at a time, reporting each byte of `é`
  # with a span that split the character.
  let output = test.run_script(ctx, "let value = 1 é 2\n")?
  assert ! output.success
  assert output.stderr.split("lex.unexpected-character").len() == 2, output.stderr
  assert "é" in output.stderr, output.stderr
}

test test_path_division_assignment_is_rejected_before_running { |ctx|
  # `/` is numeric division only; the checker used to accept `/=` on a
  # Path, which then failed at runtime as a type error.
  let output = test.run_script(
    ctx,
    """var root = p"/opt"
root /= "bin"
print "ran"
""",
  )?
  assert ! output.success
  assert "check.operator-type" in output.stderr, output.stderr
  assert output.stdout == ""
}

pure sibling_branch_value(choice: Str) -> Int {
  if choice == "first" {
    let value = 0
    value
  } else if choice == "second" {
    let value = 10
    value
  } else {
    let value = 20
    value
  }
}

test test_sibling_if_branches_keep_their_own_local_bindings {
  assert sibling_branch_value("first") == 0
  assert sibling_branch_value("second") == 10
  assert sibling_branch_value("other") == 20
  let choice = "second"
  if choice == "first" {
    let value = 0
    assert value == 0
  } else if choice == "second" {
    let value = 10
    assert value == 10
  }
}

test test_repeated_if_branches_select_statement_and_expression_arms {
  var total = 0
  for value in [0, 1, 2, 3, 4, 5] {
    if value % 3 == 0 {
      total += 1
    } else if value % 3 == 1 {
      total += 10
    } else {
      total += 100
    }

    let label = if value % 3 == 0 { "first" } else if value % 3 == 1 { "second" } else { "third" }
    assert label == ["first", "second", "third"][value % 3]
  }

  assert total == 222
}

pure locally_selected_arguments(argv: List[Str]) -> List[Str] {
  if ! argv.is_empty() and argv[0] == "--" {
    []
  } else {
    argv
  }
}

test test_local_args_shadows_predeclared_script_arguments {
  assert locally_selected_arguments(["unknown"]) == ["unknown"]
  assert locally_selected_arguments([]) == []
  let argv = ["unknown"]
  let selected = if ! argv.is_empty() and argv[0] == "--" { [] } else { argv }
  assert selected == ["unknown"]
}

test test_skip {
  test.skip("later")
}

test test_temp { |ctx|
  let one = test.temp_path(ctx)
  let two = test.temp_path(ctx)
  assert one != two
  let file = test.temp_file(ctx, name: "data", contents: b"ok")?
  let data = file.read_text()?
  assert data == "ok"
}

test test_process_command_builder {
  let command = process.command_argv("true", ["true"])

  let status = process.run(command)?
  assert status.exited_with(0), "command plan should run"
}

pure language_sugar_label(value: Str) -> Result[Str] {
  value
}

pure language_sugar_returned(value: Str) -> Result[Str] {
  return value when value != ""
  value
}

test test_language_sugar_edge_cases { |ctx|
  let root = test.temp_dir(ctx, name: "language-sugar")?
  let file = fp"{root}/note.txt"
  file.write("""alpha
beta
""")
  let content = file.read_text()?
  let raw = r"\n ${literal}"
  let nested = f"""{ {name: "demo"}.name }:{if true { "x}" } else { "y" }}:{f"{1}"}"""
  let escaped = f"${{not_interp}}:{"ok"}:ca"
  let names = fs.children(root) |> map .name

  assert language_sugar_label("ok")? == "ok"
  assert language_sugar_returned("return")? == "return"
  assert content == """alpha
beta
"""
  assert raw == r"\n ${literal}"
  assert nested == "demo:x}:1"
  assert escaped == "\${not_interp}:ok:ca"
  assert names[0] == "note.txt"
}

test test_dns_mock { |ctx|
  test.mock(
    ctx,
    "dns.lookup",
    {name: "example.test"},
    Ok([{name: "example.test", record: "A", value: "127.0.0.1", ttl: 60}]),
  )

  let records = dns.lookup("example.test")?
  assert records[0].value == "127.0.0.1"
  let calls = test.calls(ctx, "dns.lookup")
  assert calls.len() == 1
}

test test_net_mock { |ctx|
  test.mock(
    ctx,
    "net.request",
    {url: "https://example.test/"},
    Ok({
      status: 200,
      reason: "OK",
      bytes: 2,
      headers: [{name: "content-type", value: "text/plain"}],
      url: "https://example.test/",
      effective_url: "https://example.test/",
      redirect_count: 0,
      body: b"ok",
      truncated: false,
    }),
  )

  let response = net.request({method: "GET", url: "https://example.test/"})?
  assert response.body == b"ok"
  let calls = test.calls(ctx, "net.request")
  assert calls[0].args.get("method")?.require(Str)? == "GET"
}

test test_mock_refuses_operations_that_never_consult_mocks { |ctx|
  # A mock on an operation that no interception site asks would never answer,
  # so the call that set it up fails instead of the test passing on the host.
  test.error_kind(test.mock(ctx, "fs.read", {path: "x"}, Ok("")), "test-mock")?
  test.error_kind(test.mock(ctx, "dns.lookups", {name: "x"}, Ok([])), "test-mock")?
  test.error_kind(test.mock(ctx, "net.pool", {}, Ok({})), "test-mock")?
  assert test.calls(ctx, "fs.read").len() == 0
}

test test_invalid_escape_is_reported_once_by_one_code { |ctx|
  # The lexer validates a plain literal and the parser decodes the text of an
  # interpolating one. They used to name the same mistake with two codes, and
  # a plain literal was reported by both.
  let cases = [
    {name: "plain", source: "let text = \"a\\qb\"\n"},
    {name: "interpolated", source: "let n = 1\nlet text = f\"a\\qb{n}\"\n"},
    {name: "bytes", source: "let data = b\"a\\qb\"\n"},
    {name: "path", source: "let n = 1\nlet file = fp\"a\\q{n}\"\n"},
    {name: "command_word", source: "run printf \"a\\qb\"\n"},
  ]
  for item in cases {
    let name = item.name
    let output = test.run_script(ctx, item.source)?
    assert ! output.success, name
    assert output.stderr.split("err[lex.invalid-escape]").len() == 2, f"{name}: {output.stderr}"
    assert "err[parse." not in output.stderr, f"{name}: {output.stderr}"
  }

  let unicode_in_bytes = test.run_script(ctx, "let data = b\"\\u{41}\"\n")?
  assert ! unicode_in_bytes.success
  assert unicode_in_bytes.stderr.split("err[lex.invalid-bytes-escape]").len() == 2, unicode_in_bytes.stderr
  assert "err[parse." not in unicode_in_bytes.stderr, unicode_in_bytes.stderr
}

test test_invalid_utf8_string_is_reported_by_one_code { |ctx|
  let cases = [
    {name: "plain", source: "let text = \"a\\xffb\"\n"},
    {name: "interpolated", source: "let n = 1\nlet text = f\"a\\xffb{n}\"\n"},
  ]
  for item in cases {
    let name = item.name
    let output = test.run_script(ctx, item.source)?
    assert ! output.success, name
    assert output.stderr.split("err[lex.invalid-string]").len() == 2, f"{name}: {output.stderr}"
    assert "err[parse." not in output.stderr, f"{name}: {output.stderr}"
  }
}
