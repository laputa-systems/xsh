pure fallback_with_op(value, text: Str) { value ?? Ok(text.byte_len()) }
pure fallback_bare(value, other) { value ?? other }

pure fallbacks(present: Result[Int]?) -> List[Result[Int]] {
  [fallback_with_op(present, "abc"), fallback_bare(present, Ok(3))]
}

test test_optional_result_stays_present_in_inferred_fallbacks {
  let failure: Result[Int]? = "bad".parse_int()
  for value in fallbacks(failure) { assert value is Err(_) }
  assert fallbacks(Ok(7)) == [Ok(7), Ok(7)]
  assert fallbacks(null) == [Ok(3), Ok(3)]
}

test test_method_failure_in_enclosing_expressions { |ctx|
  let source = r"""proc read(xs: List[Int]) -> Result[Int] {
  BODY
}
let _ = read([])?
"""
  for item in [
    {body: "let x: Int? = null; Ok(x ?? xs.get(0)?)", span: ":2:31-2:41", context: ""},
    {body: "let x = try { xs.get(0)? + 1 }; Ok(x?)", span: ":2:38-2:40", context: ""},
    {body: "ctx \"reading item\" { Ok(xs.get(0)? + 1) }", span: ":2:27-2:37", context: " (ctx: reading item)"},
    {body: "Ok(match xs.get(0)? { 0 => 1, else => 2 })", span: ":2:12-2:22", context: ""},
    {body: "let text = f\"item {xs.get(0)?}\"; Ok(text.byte_len())", span: ":2:22-2:32", context: ""},
    {body: "let x = within 30s { xs.get(0)? + 1 }; Ok(x?)", span: ":2:24-2:34", context: ""},
  ] {
    let output = test.expect(ctx, source.replace("BODY", with: item.body), status: 3, stderr: [f"err: index-out-of-bounds: list index 0 is out of bounds{item.context}\n", f"{item.span}\ncall path:\n  1. proc read at ", ":4:9-4:17\n"])?
    assert output.stdout == ""
  }
  let result = test.expect(ctx, r"""proc read(item: Int = [1].get(2)?) -> Result[Int] { Ok(item) }
let _ = read()?
""", status: 3, stderr: ["err: index-out-of-bounds: list index 2 is out of bounds\n", ":1:23-1:34\ncall path:\n  1. proc read at ", ":2:9-2:15\n"])?
  assert result.stdout == ""
}

pure choose(maybe, fallback) { maybe ?? fallback }
pure wrap(maybe, fallback) { {value: maybe ?? fallback} }
pure choose_len(maybe, text: Str) { maybe ?? Ok(text.byte_len()) }
pure wrap_len(maybe, text: Str) { {value: maybe ?? Ok(text.byte_len())} }
pure choose_sum(maybe, left: Int, right: Int) { maybe ?? Ok(left + right) }
pure choose_slice(maybe, text: Str) { maybe ?? Ok(text[0..1]) }

test test_generic_fallback_keeps_present_optional_results {
  let present: Result[Int]? = Ok(1)
  let failed: Result[Int]? = "bad".parse_int()
  let missing: Result[Int]? = null
  assert choose(present, Ok(2)) == Ok(1) and wrap(present, Ok(2)).value == Ok(1)
  assert choose(failed, Ok(2)) is Err(_) and wrap(failed, Ok(2)).value is Err(_)
  assert choose(missing, Ok(2)) == Ok(2) and wrap(missing, Ok(2)).value == Ok(2)
  assert [choose_len(present, "abc"), wrap_len(present, "abc").value, choose_sum(present, 2, 3)] == [Ok(1), Ok(1), Ok(1)]
  for value in [choose_len(failed, "abc"), wrap_len(failed, "abc").value, choose_sum(failed, 2, 3)] { assert value is Err(_) }
  assert [choose_len(missing, "abc"), wrap_len(missing, "abc").value, choose_sum(missing, 2, 3)] == [Ok(3), Ok(3), Ok(5)]
  let text: Result[Str]? = Ok("x")
  let text_failed: Result[Str]? = Err(error.failure("bad"))
  let text_missing: Result[Str]? = null
  assert choose_slice(text, "abc") == Ok("x")
  assert choose_slice(text_failed, "abc") is Err(_)
  assert choose_slice(text_missing, "abc") == Ok("a")
}
