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
