pure validate_unknown_map(value: Any) -> Result[Map[Any]] {
  let outcome = value.require(Map[Any])
  outcome
}

test test_require_rejects_a_concrete_result_for_a_map_schema { |ctx|
  test.expect(
    ctx,
    r"""let nested: Map[Any] = {name: "demo"}
let values: Map[Any] = {a: nested}
let _ = values.get("a").require(Map[Any])
""",
    status: 2,
    stderr: [
      "err[check.type-mismatch]",
      "cannot validate a Result directly as a Map",
      "use `?` to propagate the error",
      "`?? fallback`",
    ],
  )?
}

test test_require_accepts_unwrapped_map_or_a_result_schema {
  let nested: Map[Any] = {name: "demo"}
  let values: Map[Any] = {a: nested}
  assert values.get("a")?.require(Map[Any])? == nested
  assert (values.get("missing") ?? nested).require(Map[Any])? == nested

  assert validate_unknown_map(nested)? == nested
  assert validate_unknown_map(values.get("a")) is Err(_)

  let ok: Result[Any, Str] = Ok(7)
  let err: Result[Any, Str] = Err("bad")
  assert ok.require(Result[Int, Str])? is Ok(7)
  assert err.require(Result[Int, Str])? is Err("bad")
}
