pure cached_label(name: Str) -> Str {
  f"cached {name}"
}

test test_utils_cache {
  assert utils.cache(cached_label, ["value"]) == "cached value"
  assert utils.cache(cached_label, ["value"]) == "cached value"
}

test test_utils_cache_runs_a_proc_once_for_a_miss_and_hit { |ctx|
  let output = test.expect(
    ctx,
    """
var calls = 0
proc counted(value: Int) -> Str {
  calls += 1
  f"cached {value}"
}
let first = utils.cache(counted, [7]).require(Str)?
let second = utils.cache(counted, [7]).require(Str)?
assert first == "cached 7"
assert second == first
assert calls == 1
print f"{first} {second} {calls}"
""",
    status: 0,
  )?
  assert output.stdout == "cached 7 cached 7 1\n"
}

test test_utils_cache_memoizes_a_result_error { |ctx|
  let output = test.expect(
    ctx,
    """
var calls = 0
proc rejected(value: Int) -> Result[Int, Str] {
  calls += 1
  Err("rejected")
}
let first = utils.cache(rejected, [7]).require(Result[Int, Str])?
let second = utils.cache(rejected, [7]).require(Result[Int, Str])?
assert first == Err("rejected")
assert second == first
assert calls == 1
print $calls
""",
    status: 0,
  )?
  assert output.stdout == "1\n"
}

test test_utils_cache_recurses_on_the_calling_frame_machine { |ctx|
  let output = test.expect(
    ctx,
    """
proc cached_depth(value: Int) -> Int {
  if value == 0 { 0 } else { utils.cache(cached_depth, [value - 1]).require(Int)? + 1 }
}
assert utils.cache(cached_depth, [160]).require(Int)? == 160
print "completed"
""",
    status: 0,
  )?
  assert output.stdout == "completed\n"
}

test test_utils_cache_preserves_trace_events_for_hits_and_misses { |ctx|
  let traced = test.run_xsht_trace(
    ctx,
    """
pure identity(value: Str) -> Str { value }
let first = utils.cache(identity, ["same"]).require(Str)?
let second = utils.cache(identity, ["same"]).require(Str)?
assert first == second
""",
    ["--raw", "--trace-format", "jsonl"],
  )?
  {
    let {success: succeeded, stderr: details, ..} = traced
    assert succeeded, details
  }
  assert traced.stderr.split("\"kind\":\"module.call\"").len() == 3, traced.stderr
  assert traced.stderr.split("\"kind\":\"module.result\"").len() == 3, traced.stderr
  assert traced.stderr.split("\"kind\":\"pure.enter\"").len() == 2, traced.stderr
  assert traced.stderr.split("\"kind\":\"pure.exit\"").len() == 2, traced.stderr
}

test test_utils_cache_closes_trace_events_when_the_callback_fails { |ctx|
  let traced = test.run_xsht_trace(
    ctx,
    """
proc failing(value: Int) -> Int { 1 / (value - value) }
let _ = utils.cache(failing, [1])
""",
    ["--raw", "--trace-format", "jsonl"],
  )?
  assert ! traced.success, traced.stderr
  assert traced.stderr.split("\"kind\":\"module.call\"").len() == 2, traced.stderr
  assert traced.stderr.split("\"kind\":\"module.result\"").len() == 2, traced.stderr
}

test test_utils_cache_keeps_a_returned_resource_root_live { |ctx|
  let output = test.expect(
    ctx,
    """
var calls = 0
proc create_root(label: Str) [fs, error] -> FsRoot {
  calls += 1
  fs.tempdir()?
}
let first_root = utils.cache(create_root, ["root"]).require(FsRoot)?
let second_root = utils.cache(create_root, ["root"]).require(FsRoot)?
first_root.write(p"cached", "value")?
assert second_root.read_text(p"cached")? == "value"
assert calls == 1
first_root.close()?
""",
    status: 0,
  )?
  assert output.success, output.stderr
}

test test_utils_cache_rejects_uncacheable_arguments_before_calling { |ctx|
  test.expect(
    ctx,
    """
proc callback(value: Result[Int]) [io] -> Int {
  print "called"
  1
}
let _ = utils.cache(callback, [Ok(1)])
""",
    status: 3,
    stdout: [],
    stderr: ["cache-key-error", "Result"],
  )?
}

# `fn: Any` gives a generic function no instance, so the checker refuses it
# directly, through an alias, or read back from a record, a list, or a local
# bound to either, and names the type parameter.
test test_cache_refuses_a_generic_function_value { |ctx|
  for call in [
    "utils.cache(render, [null])",
    "utils.cache(alias, [1])",
    "utils.cache(fn: alias)",
    "utils.cache(r.f, [1])",
    "utils.cache(gs[0], [1])",
    "utils.cache(g, [1])",
    "render |> utils.cache(_, [1])",
    "alias |> utils.cache(_, [1])",
  ] {
    test.expect(
      ctx,
      f"pure render(x) {{\n  x\n}}\nlet alias = render\nlet r = {{f: render}}\nlet gs = [render]\nlet g = r.f\nlet out = {call}\nprint \"ran\"\n",
      status: 2,
      stderr: ["check.callable-mismatch", "type parameter T0 of generic `render`"],
    )?
  }
  test.expect(
    ctx,
    "pure render(x: Int) -> Int {\n  x\n}\nlet alias = render\nlet out = utils.cache(alias, [1]).require(Int)?\nprint $out\n",
    status: 0,
    stdout: ["1"],
  )?
}

# Concrete piped callbacks still have a checked invocation instance.
test test_cache_accepts_a_concrete_piped_function { |ctx|
  test.expect(
    ctx,
    "pure render(x: Int) -> Int {\n  x + 1\n}\nlet out = (render |> utils.cache(_, [1])).require(Int)?\nprint $out\n",
    status: 0,
    stdout: ["2"],
  )?
}

test test_cache_wrapper_refuses_a_generic_function_at_its_caller { |ctx|
  let wrappers = [
    "proc cached(f) -> Int { utils.cache(f, [1]).require(Int)? }",
    "proc cached(f) -> Int { utils.cache(args: [1], fn: f).require(Int)? }",
    "proc cached(f) -> Int { (f |> utils.cache(_, [1])).require(Int)? }",
    "proc cached(f) -> Int { let alias = f; utils.cache(alias, [1]).require(Int)? }",
  ]
  for wrapper in wrappers {
    test.expect(
      ctx,
      f"pure render(value) {{ value }}\n{wrapper}\nlet out = cached(render)\nprint $out\n",
      status: 2,
      stdout: [],
      stderr: ["check.callable-mismatch", "utils.cache", "cached(render)"],
    )?
  }
}

test test_cache_wrapper_accepts_concrete_and_specialized_callbacks { |ctx|
  test.expect(
    ctx,
    """
pure render(value) { value }
pure bump(value: Int) -> Int { value + 1 }
type IntegerRender = pure(value: Int) -> Int
proc cached(f) -> Int { utils.cache(f, [1]).require(Int)? }
proc next(f) -> Int { cached(f) }
let typed: IntegerRender = render
let concrete = next(bump)
let specialized = cached(typed)
print $concrete
print $specialized
""",
    status: 0,
    stdout: ["2", "1"],
    stderr: [],
  )?
}

test test_cache_wrapper_rejects_uninstantiated_callback_through_forwarding { |ctx|
  let result = test.expect(
    ctx,
    """
pure render(value) { value }
proc cached(f) -> Int { utils.cache(f, [1]).require(Int)? }
proc next(f) -> Int { cached(f) }
let out = next(render)
print $out
""",
    status: 2,
    stderr: ["err[check.callable-mismatch]", "utils.cache", "let out = next(render)"],
  )?
  assert result.stdout == "", result.stdout
  assert "check.local-inference" not in result.stderr, result.stderr
}

test test_cache_wrapper_keeps_a_written_dynamic_boundary { |ctx|
  test.expect(
    ctx,
    """
pure bump(value: Int) -> Int { value + 1 }
proc cached(f: Any) -> Int { utils.cache(f, [1]).require(Int)? }
let out = cached(bump)
print $out
""",
    status: 0,
    stdout: ["2"],
    stderr: [],
  )?
  test.expect(
    ctx,
    """
pure render(value) { value }
proc cached(f: Any) -> Int { utils.cache(f, [1]).require(Int)? }
let out = cached(render)
print $out
""",
    status: 3,
    stdout: [],
    stderr: ["generic callable has no checked invocation instance"],
  )?
}
