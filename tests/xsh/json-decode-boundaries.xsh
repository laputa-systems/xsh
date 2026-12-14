type DecodedRow = {index: Int, value: Int, label: Str}

type MetricRow = {peak: Float, count: Int}

pure decode_message(text: Str) -> Str {
  if let Err(error) = json.decode(text) {
    error.message
  } else {
    "ok"
  }
}

pure decode_encoded(text: Str) -> Str {
  match json.decode(text) {
    Err(error) => f"error: {error.message}"
    Ok(value) => json.encode(value) ?? "unencodable"
  }
}

test test_json_decode_scalars_keep_integer_and_float_semantics {
  let cases = [
    {text: "0", expected: "0"},
    {text: "-0", expected: "0"},
    {text: "-0.0", expected: "-0.0"},
    {text: "1.0", expected: "1.0"},
    {text: "1e2", expected: "100.0"},
    {text: "1E+2", expected: "100.0"},
    {text: "-1.5e1", expected: "-15.0"},
    {text: "0.1", expected: "0.1"},
    {text: "2.5", expected: "2.5"},
    {text: "1e-2", expected: "0.01"},
    {text: "9223372036854775807", expected: "9223372036854775807"},
    {text: "-9223372036854775808", expected: "-9223372036854775808"},
    {text: "9007199254740993", expected: "9007199254740993"},
    {text: "9223372036854775808.0", expected: "9.223372036854776e+18"},
    {text: "1e18", expected: "1e+18"},
    {text: "  7  ", expected: "7"},
  ]
  for case in cases {
    let actual = decode_encoded(case.text)
    assert actual == case.expected, f"{case.text}: {actual}"
  }
}

# The kind of a decoded number follows how it is written, not its value, and
# survives an encode and decode.
test test_json_decode_keeps_whole_floats_apart_from_integers {
  for text in ["2.0", "2147483648.0", "1e2", "-0.0"] {
    let decoded = json.decode(text)?
    assert decoded.require(Float) is Ok(_), f"{text} is not a Float"
    assert decoded.require(Int) is Err(_), f"{text} is an Int"
    let encoded = json.encode(decoded)?
    let again = json.decode(encoded)?
    assert again.require(Float) is Ok(_), f"{text} does not round-trip"
  }

  for text in ["2", "2147483648", "-0"] {
    let decoded = json.decode(text)?
    assert decoded.require(Int) is Ok(_), f"{text} is not an Int"
    assert json.encode(decoded)? == f"{text as Int}", text
  }

  let row = json.decode(r"""{"peak": 2147483648.0, "count": 3}""")?.require(MetricRow)?
  assert row.peak == 2147483648.0 and row.count == 3
}

test test_json_decode_number_failures_name_the_cause {
  let cases = [
    {text: "9223372036854775808", expected: "integer exceeds i64"},
    {text: "-9223372036854775809", expected: "integer exceeds i64"},
    {text: "18446744073709551616", expected: "integer exceeds i64"},
    {text: "1e999", expected: "number out of range"},
    {text: "01", expected: "only a single leading 0 is allowed"},
    {text: "1.", expected: "expected a digit"},
    {text: "1e", expected: "expected digit after exponent"},
    {text: "-", expected: "invalid integer"},
    {text: ".5", expected: "unexpected character"},
  ]
  for case in cases {
    let actual = decode_message(case.text)
    assert actual == case.expected, f"{case.text}: {actual}"
  }
}

test test_json_decode_strings_and_escapes_round_trip {
  let cases = [
    {text: "\"\"", expected: "\"\""},
    {text: "\"plain\"", expected: "\"plain\""},
    {text: "\"\\u00e9\\u00E9\"", expected: "\"éé\""},
    {text: "\"\\ud83d\\ude42\"", expected: "\"🙂\""},
    {text: "\"a\\nb\\t\\\"c\\\\d\\/\"", expected: "\"a\\nb\\t\\\"c\\\\d/\""},
    {text: "\"\\u0000\"", expected: "\"\\u0000\""},
  ]
  for case in cases {
    let actual = decode_encoded(case.text)
    assert actual == case.expected, f"{case.text}: {actual}"
  }
}

test test_json_decode_rejects_bad_text_with_driver_messages {
  let truncated = decode_message("""[{"index":0,""")
  assert truncated == "unexpected end of file", truncated
  let trailing = decode_message("[1] x")
  assert trailing == "garbage after input", trailing
  let missing_comma = decode_message("[1 2]")
  assert missing_comma != "ok"
  let trailing_comma = decode_message("[1,]")
  assert trailing_comma != "ok"
  let lone_surrogate = decode_message("\"\\ud800\"")
  assert lone_surrogate != "ok"
  let control = decode_message("\"a\tb\"")
  assert control != "ok"
  let empty = decode_message("")
  assert empty != "ok"
}

test test_json_decode_duplicate_keys_fail_at_the_repeated_key {
  assert decode_message("""{"a":1,"a":2}""") == "duplicate key `a`"
  assert decode_message("""{"a":1,"b":2,"a":3}""") == "duplicate key `a`"
  assert decode_message("""{"outer":{"x":1,"x":2}}""") == "duplicate key `x`"
  assert decode_message("""[{"a":1},{"a":1,"a":2}]""") == "duplicate key `a`"
  assert decode_message("""{"k\\u0065y":1,"key":2}""") == "duplicate key `key`"
  assert decode_message("""{"a":1,"a":2 x""") != "duplicate key `a`"
}

test test_json_decode_nesting_limit_is_exact {
  var opened = ""
  var closed = ""
  for _ in range(128) {
    opened += "["
    closed += "]"
  }
  assert decode_message(opened + closed) == "ok"
  assert decode_message(opened + "[" + "]" + closed) == "recursion limit exceeded"
}

test test_json_decode_rows_keep_values_for_every_key_order {
  let text = """[{"index":0,"value":1,"label":"a"},{"label":"b","value":2,"index":1},{"value":3,"index":2,"label":"c","extra":[1,{"k":null}]},{"index":3,"value":4,"label":"d"}]"""
  let rows = json.decode(text)?.require(List[DecodedRow])?
  assert rows.len() == 4
  assert rows[0].label == "a" and rows[0].index == 0 and rows[0].value == 1
  assert rows[1].label == "b" and rows[1].index == 1 and rows[1].value == 2
  assert rows[2].label == "c" and rows[2].index == 2 and rows[2].value == 3
  assert rows[3].label == "d" and rows[3].index == 3 and rows[3].value == 4
  let again = json.encode(json.decode(text)?)?
  assert again == """[{"index":0,"label":"a","value":1},{"index":1,"label":"b","value":2},{"extra":[1,{"k":null}],"index":2,"label":"c","value":3},{"index":3,"label":"d","value":4}]"""
}

test test_json_decode_wide_and_unknown_field_objects {
  var fields = ""
  for index in range(20) {
    fields += f"\"wide_{index}\":{index},"
  }
  let wide = json.decode(f"[{{{fields}\"last\":true}}]")?
  let encoded = json.encode(wide)?
  assert encoded.starts_with("[{\"last\":true,\"wide_0\":0,\"wide_1\":1,\"wide_10\":10,")
  let unknown = json.decode("""[{"zzz_not_a_program_name_7q":1,"index":2},{"index":3,"zzz_not_a_program_name_7q":4}]""")?
  assert json.encode(unknown)? == """[{"index":2,"zzz_not_a_program_name_7q":1},{"index":3,"zzz_not_a_program_name_7q":4}]"""
  let empty = json.decode("""[{},{},{"a":1},{}]""")?
  assert json.encode(empty)? == """[{},{},{"a":1},{}]"""
}
