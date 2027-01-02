test test_text_fields_replacement_and_counts {
  let row = " alpha::beta::gamma "
  let fields = row.trim().fields(delimiter: "::")
  let joined = fields.join(separator: "/")
  let replaced = joined.replace("beta", with: "B")
  let scalars = "hé".split("")
  let wrapped = "alpha beta gamma".wrap(10)
  let slug = "alpha beta_gamma".translate(" _", "--")
  let deleted = "a-b_c".delete("-_")
  let squeezed = "nooo   way".squeeze(chars: " o")

  assert fields[0] == "alpha"
  assert fields[2] == "gamma"
  assert joined == "alpha/beta/gamma"
  assert replaced == "alpha/B/gamma"
  assert "desserts".reverse() == "stressed"
  assert """one
two
""".count_lines() == 2
  assert "one two".count_words() == 2
  assert "hé".count_chars() == 2
  assert "hé".byte_len() == 3
  assert scalars[1] == "é"
  assert "a,b,c".split(",", maxsplit: 1) == ["a", "b,c"]
  assert "a,b,c".split(",", 1) == ["a", "b,c"]
  assert "a,b,c".split(",", maxsplit: 0) == ["a,b,c"]
  assert "a,b,c".split(",", maxsplit: -1) == ["a", "b", "c"]
  assert "abc".split("", maxsplit: 1) == ["a", "bc"]
  assert "é🌍z".split("", maxsplit: 1) == ["é", "🌍z"]
  assert "é🌍z".split("", maxsplit: 3) == ["é", "🌍", "z"]
  assert "é🌍z".split("", maxsplit: 9223372036854775807) == ["é", "🌍", "z"]
  assert "".split("", maxsplit: 0) == [""]
  assert "".split("", maxsplit: 1) == []
  assert "é::🌍::".split("::", maxsplit: 1) == ["é", "🌍::"]
  assert "é::🌍::".split("::", maxsplit: -1) == ["é", "🌍", ""]
  assert wrapped[0] == "alpha beta"
  assert wrapped[1] == "gamma"
  assert slug == "alpha-beta-gamma"
  assert deleted == "abc"
  assert squeezed == "no way"
}

test test_bytes_split_matches_text_split_and_keeps_every_byte {
  for case in ["a,b,c", ",a,,b,", "", ",", "é::🌍::", "abab", "aaa"] {
    for separator in [",", "::", "a", "aa", "ab", "missing", ",a,,b,,"] {
      let pieces = bytes.from_text(case).split(bytes.from_text(separator))
      assert [piece.utf8()? for piece in pieces] == case.split(separator), f"{case} {separator}"
    }
  }
  assert b"abc".split(b"") == [b"a", b"b", b"c"]
  assert bytes.from_text("é").split(b"") == [b"\xc3", b"\xa9"]
  assert b"".split(b"") == []
  assert b"".split(b",") == [b""]
  assert b"\xff,\xfe\0,".split(b",") == [b"\xff", b"\xfe\0", b""]
  assert b"a\0b\0".split(b"\0") == [b"a", b"b", b""]
  assert b"\xc3\xa9\xc3".split(b"\xc3") == [b"", b"\xa9", b""]
  assert b"x,y,z"[2..].split(b",") == [b"y", b"z"]
  let rows = b"k\tv\n".split(b"\t")
  assert rows.len() == 2
}

test test_percent_decode_preserves_url_and_form_semantics {
  assert "".percent_decode()? == ""
  assert "plain/é+".percent_decode()? == "plain/é+"
  assert "x+caf%C3%a9%2B%2f%00".percent_decode(plus_as_space: true)? == "x café+/\0"
  assert "x+%2B".percent_decode(plus_as_space: false)? == "x++"
  assert "%25%32%46".percent_decode()? == "%2F"
  assert "%q1%%41%é%2".percent_decode()? == "%q1%A%é%2"
  let wrapped = "prefix%41suffix"
  assert wrapped[6..9].percent_decode()? == "A"
  test.error_kind("%ff".percent_decode(), "invalid-utf8")
  test.error_kind("%c3".percent_decode(), "invalid-utf8")
}

test test_percent_encode_escapes_all_but_unreserved_and_kept_characters {
  assert "".percent_encode() == ""
  assert "aZ09-._~".percent_encode() == "aZ09-._~"
  assert "a b+c/é🌍%2F\0".percent_encode() == "a%20b%2Bc%2F%C3%A9%F0%9F%8C%8D%252F%00"
  assert "a/b(é)".percent_encode(keep: "/é") == "a/b%28é%29"
  let wrapped = "prefix&=suffix"
  assert wrapped[6..8].percent_encode() == "%26%3D"
  let text = "x + café %q1/\n"
  assert text.percent_encode().percent_decode()? == text
}

test test_text_replace_preserves_noops_and_applies_unicode_matches {
  let name = "café🌍"
  assert name.replace("éz", with: "") == name
  assert name.replace("é", with: "é") == name
  assert name.replace("", with: "") == name
  assert name.replace("", with: ":") == ":c:a:f:é:🌍:"
  assert "".replace("", with: ":") == ":"
  assert "aaaa".replace("aa", with: "b") == "bb"
  assert "aa".replace("a", with: "aa") == "aaaa"
  assert name.replace("éz", with: "").replace("🌍", with: "!") == "café!"
}

proc aggregate_field_rows(rows: List[Str]) [error] -> Result[Str] {
  var count = 0
  var total = 0
  var groups: Map[Int] = {}
  for row in rows {
    let fields = row.fields()
    let value = fields[1].parse_int()?
    let key = fields[2]
    count += 1
    total += value
    groups[key] = (groups.get(key) ?? 0) + 1
  }
  Ok(f"{count} {total} {groups.get("x") ?? 0} {groups.get("y") ?? 0} {groups.get("z") ?? 0}")
}

test test_text_fields_rows_aggregate_through_index_try_and_map_updates {
  let rows = ["a 1 x", "  b\t2  y ", "c 3 x"]
  assert aggregate_field_rows(rows) == Ok("3 6 2 1 0")
  assert (aggregate_field_rows(["a 1 x", "b nope y"]) ?? "failed") == "failed"
  assert aggregate_field_rows([]) == Ok("0 0 0 0 0")
}

test test_text_fields_outlive_their_source_and_share_no_state {
  var line = "alpha beta  gamma"
  let fields = line.fields()
  line = "changed"
  let again = "x::y::z".fields(delimiter: "::")
  assert fields == ["alpha", "beta", "gamma"]
  assert fields[1] == "beta"
  assert fields[2].upper() == "GAMMA"
  assert again == ["x", "y", "z"]
  assert "".fields() == []
  assert "  ".fields() == []
  assert "é 🌍".fields() == ["é", "🌍"]
  var seen: Map[Int] = {}
  seen[fields[0]] = 1
  seen[fields[1]] = 2
  assert seen["alpha"] == 1
  assert seen.len() == 2
}

test test_map_index_assignment_keeps_value_semantics_and_key_checks {
  var counts: Map[Int] = {}
  counts["a"] = 1
  let snapshot = counts
  counts["a"] = (counts.get("a") ?? 0) + 1
  counts["b"] = (counts.get("b") ?? 0) + 1
  assert counts.len() == 2
  assert counts["a"] == 2
  assert counts["b"] == 1
  assert snapshot.len() == 1
  assert snapshot["a"] == 1
  var numbers: Map[Int, Int] = {}
  numbers[1] = 10
  numbers[2] = numbers[1] + 1
  numbers[1] += 5
  assert numbers[1] == 15
  assert numbers[2] == 11
  var items = [1, 2, 3]
  let before = items
  items[1] = items[0] + items[2]
  assert items == [1, 4, 3]
  assert before == [1, 2, 3]
}

# Wrapping is per input line, greedy, and measured in Unicode scalar values.
test test_text_wrap_fills_lines_and_cuts_overlong_words {
  # Empty text wraps to no lines at all, while a blank input line is a line
  # like any other and a trailing newline contributes one more empty line.
  assert "".wrap(5) == []
  assert """a

b""".wrap(5) == ["a", "", "b"]
  assert """a
""".wrap(5) == ["a", ""]
  assert "\n".wrap(5) == ["", ""]

  # A word narrower than the width is one line, a word of exactly the width is
  # one line, and a wider word is cut into pieces of exactly the width.
  assert "abc".wrap(5) == ["abc"]
  assert "abcde".wrap(5) == ["abcde"]
  assert "abcdef".wrap(5) == ["abcde", "f"]
  assert "abcdefghij".wrap(3) == ["abc", "def", "ghi", "j"]

  # Runs of whitespace separate words and every line takes greedily the words
  # that fit, so leading, trailing, and repeated whitespace disappears with
  # them rather than becoming a line or a column of its own.
  assert "one two three four".wrap(7) == ["one two", "three", "four"]
  assert "one two three four".wrap(5) == ["one", "two", "three", "four"]
  assert "one two three four".wrap(100) == ["one two three four"]
  assert "a  b".wrap(5) == ["a b"]
  assert "  a   b  ".wrap(5) == ["a b"]
  assert "  one   two  ".wrap(3) == ["one", "two"]
  assert """tab	here  new
line""".wrap(4) == ["tab", "here", "new", "line"]

  # Each input line wraps on its own, and a carriage return before a newline
  # is part of the line break rather than a word.
  assert """a
b""".wrap(5) == ["a", "b"]
  assert """a\r
b""".wrap(5) == ["a", "b"]

  # Columns count Unicode scalar values rather than bytes, so a multi-byte
  # scalar is never cut in half.
  assert "héllo wörld".wrap(4) == ["héll", "o", "wörl", "d"]
  assert "日本語 test".wrap(2) == ["日本", "語", "te", "st"]
  assert "😀😀😀".wrap(2) == ["😀😀", "😀"]
  assert "😀😀".wrap(2) == ["😀😀"]
}

test test_text_wrap_short_unicode_lines_keep_normalization_and_trailing_line {
  assert ("  café  日本 😀  " + """
short
""").wrap(72) == ["café 日本 😀", "short", ""]
}

# Field selection is either the whitespace policy or one literal delimiter.
test test_text_fields_selects_runs_or_literal_delimiters {
  # The default delimiter selects runs of Unicode whitespace, so leading,
  # trailing, and repeated whitespace contribute no fields.
  assert """  alpha 	 beta 
 gamma """.fields() == ["alpha", "beta", "gamma"]
  assert "alpha  beta".fields() == ["alpha", "beta"]
  assert "".fields() == []
  assert "   ".fields() == []

  # An explicit delimiter is taken literally and empty fields between adjacent
  # delimiters are dropped.
  assert "a:b::c".fields(delimiter: ":") == ["a", "b", "c"]
  assert " a b ".fields(delimiter: " ") == ["a", "b"]
  assert "a,,b".fields(delimiter: ",") == ["a", "b"]
  assert " alpha::beta::gamma ".fields(delimiter: "::") == [" alpha", "beta", "gamma "]

  # A delimiter that never occurs leaves the whole text as one field, and an
  # empty text has no fields to leave.
  assert "alpha beta".fields(delimiter: ",") == ["alpha beta"]
  assert "".fields(delimiter: ",") == []

  # An empty delimiter is the whitespace policy again, and a multi-byte
  # delimiter is matched as a whole.
  assert "a b".fields(delimiter: "") == ["a", "b"]
  assert "aéb".fields(delimiter: "é") == ["a", "b"]
  assert """a\r
b""".fields(delimiter: """\r
""") == ["a", "b"]
}

# A width of zero or less is a rejection rather than an empty wrap, so it is
# observed the way a user would: through a child run of the script.
test test_text_wrap_rejects_a_non_positive_width { |ctx|
  let zero = test.run_script(
    ctx,
    """let lines = "abc".wrap(0)
print $lines.len()
""",
  )?
  {
    let assertion_condition = ! zero.success
    let assertion_message = zero.stderr
    assert assertion_condition, assertion_message
  }
  assert zero.status == 3
  assert "text-wrap" in zero.stderr
  assert "width must be positive" in zero.stderr

  let negative = test.run_script(
    ctx,
    """let lines = "abc".wrap(-2)
print $lines.len()
""",
  )?
  {
    let assertion_condition = ! negative.success
    let assertion_message = negative.stderr
    assert assertion_condition, assertion_message
  }
  assert negative.status == 3
  assert "text-wrap" in negative.stderr
  assert "width must be positive" in negative.stderr
}

test test_text_number_conversion_rounding_and_errors {
  assert 12.375.format_number("f", precision: 2)? == "12.38"
  assert 12.375.format_number("g", precision: 3)? == "12.4"
  assert 12.0.format_number("e", precision: 1)? == "1.2e+01"
  assert (-12.9).format_number("d", precision: 1)? == "-12"
  assert 255.0.format_number("X", precision: 1)? == "FF"
  test.error_kind(1.0.format_number("%f"), "text-format-number")
  test.error_kind(1.0.format_number("f", precision: -1), "text-format-number")
}

test test_float_atan2_preserves_coordinate_order {
  assert 0.0.atan2(1.0) == 0.0
  assert 1.0.atan2(0.0) > 1.5
  assert 1.0.atan2(0.0) < 1.6
  assert (-1.0).atan2(0.0) < -1.5
}

test test_float_inverse_trig_matches_libm_values_and_domain_edges {
  let pi = 3.141592653589793
  let half_pi = 1.5707963267948966
  let inf = 1.0 / 0.0
  let nan = 0.0 / 0.0

  assert 1.0.acos() == 0.0
  assert (-1.0).acos() == pi
  assert 0.0.acos() == half_pi
  assert 1.0.asin() == half_pi
  assert (-1.0).asin() == -half_pi
  assert 0.0.asin() == 0.0
  assert 0.0.atan() == 0.0
  assert 1.0.atan() == 0.7853981633974483
  assert inf.atan() == half_pi
  assert (-inf).atan() == -half_pi
  # Native libm implementations can round these non-exact values differently.
  assert (0.5.acos() - 1.0471975511965979).abs() <= 0.00000000000000023
  assert (0.5.asin() - 0.5235987755982989).abs() <= 0.00000000000000012

  assert 1.5.acos() != 1.5.acos()
  assert (-1.5).asin() != (-1.5).asin()
  assert inf.acos() != inf.acos()
  assert nan.atan() != nan.atan()

  assert 1.0 / (-0.0).asin() < 0.0
  assert 1.0 / (-0.0).atan() < 0.0
}

pure inverse_trig_sum(x: Float) -> Float {
  x.acos() + x.asin() + x.atan()
}

test test_float_inverse_trig_composes_through_typed_helpers {
  assert inverse_trig_sum(0.0) == 1.5707963267948966
  assert inverse_trig_sum(1.0) == 0.0 + 1.5707963267948966 + 0.7853981633974483
}

test test_text_case_concat_and_join_keep_unicode_and_empty_edges {
  let ascii = "Mixed_CASE 09"
  let unicode = "ÀÉ ß İ ǅ"
  let head = ""
  let tail = "é🌍"

  assert ascii.lower() == "mixed_case 09"
  assert ascii.upper() == "MIXED_CASE 09"
  assert "".lower() == ""
  assert "".upper() == ""
  assert unicode.lower() == "àé ß i̇ ǆ"
  assert unicode.upper() == "ÀÉ SS İ Ǆ"
  assert "a" + head == "a"
  assert head + head == ""
  assert head + tail + "{\"" + ascii.lower() + "\"," + "7" + "}," == "é🌍{\"mixed_case 09\",7},"
  assert ["a", "", "é"].join("-") == "a--é"
  assert ["a", "", "é"].join() == "aé"
  assert ["only"].join(",") == "only"
  let none = []
  assert none.join(",") == ""
  assert ["", ""].join("") == ""
}

test test_text_line_pipeline_matches_crlf_unicode_and_optional_captures { |ctx|
  let root = test.temp_dir(ctx, name: "text-line-pipeline")?
  let input = fp"{root}/capability.h"
  input.write("#define CAP_A 1\r\n#define\tCAP_NET_ADMIN\t0007 \t\n #define CAP_X 2\n#define CAP_é 3\n#define cap_b 4\n#define CAP_LAST 5 // note\n/* é */\n#define CAP_Q_X 8\n#define CAP_Z 9")
  const define = rx"^#define[ \t]+(CAP_[A-Z0-9_]+)[ \t]+([0-9]+)[ \t]*$"
  const optional = rx"^#define[ \t]+(CAP_[A-Z]+)(_X)?[ \t]+([0-9]+)$"
  let names = collect {
    for line in input.lines()? {
      if let [_, cap, value] = define.captures(line) {
        yield "{\"" + cap.lower() + "\"," + value + "},"
      }
    }
  }
  let extras = collect {
    for line in input.lines()? {
      if let [_, cap, extra, value] = optional.captures(line) {
        yield cap + "|" + extra + "|" + value
      }
    }
  }
  assert names.join("\n") == "{\"cap_a\",1},\n{\"cap_net_admin\",0007},\n{\"cap_q_x\",8},\n{\"cap_z\",9},"
  assert extras == ["CAP_A||1", "CAP_Q|_X|8", "CAP_Z||9"]
}

test test_split_cuts_at_each_leftmost_separator {
  assert "".split(",") == [""]
  assert ",".split(",") == ["", ""]
  assert "a,,b,".split(",") == ["a", "", "b", ""]
  assert "aaaaa".split("aa") == ["", "", "a"]
  assert "abab-ab".split("ab") == ["", "", "-", ""]
  assert "αβγβ".split("β") == ["α", "γ", ""]
  assert "éè".split("è") == ["é", ""]
  assert "a, b, c".split(", ", maxsplit: 1) == ["a", "b, c"]
  assert "a, b, c".split(", ", maxsplit: 0) == ["a, b, c"]
  assert "a, b, c".split(", ", maxsplit: 9) == ["a", "b", "c"]
  assert "a, b, c".split(", ", maxsplit: -1) == ["a", "b", "c"]
  assert "a::b::::c".fields("::") == ["a", "b", "c"]
  assert "::".fields("::") == []
  let text = "alpha beta ".repeat(4000)? + "beta"
  assert text.split("beta").len() == 4002
  assert text.split("beta").join("beta") == text
}
