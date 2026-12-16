pure validate_unknown_map(value: Any) -> Result[Map[Any]] {
  value.require(Map[Any])
}

test test_require_rejects_a_concrete_result_for_a_map_schema { |ctx|
  let output = test.run_script(ctx, r"""let nested: Map[Any] = {name: "demo"}
let values: Map[Any] = {a: nested}
let _ = values.get("a").require(Map[Any])
""")?
  assert output.status == 2, output.stderr
  assert "err[check.type-mismatch]" in output.stderr, output.stderr
  assert "cannot validate a Result directly as a Map" in output.stderr, output.stderr
  assert "use `?` to propagate the error" in output.stderr, output.stderr
  assert "`?? fallback`" in output.stderr, output.stderr
}

test test_require_accepts_unwrapped_map_or_a_result_schema {
  let nested: Map[Any] = {name: "demo"}
  let values: Map[Any] = {a: nested}
  assert values.get("a")?.require(Map[Any])? == nested
  assert (values.get("missing") ?? nested).require(Map[Any])? == nested

  assert validate_unknown_map(nested)? == nested
  assert validate_unknown_map(values.get("a")) is Err(_)

  let ok: Result[Int, Str] = Ok(7)
  let err: Result[Int, Str] = Err("bad")
  assert ok.require(Result[Int, Str])? is Ok(7)
  assert err.require(Result[Int, Str])? is Err("bad")
}
