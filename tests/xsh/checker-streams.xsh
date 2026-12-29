# What `xsht check` reported for one program.
type Checked = {status: Status, stderr: Str}

# Runs only the checker over `source`.
proc check(ctx: TestContext, source: Str) [fs, process, error] -> Result[Checked] {
  let file = test.temp_file(ctx, name: "checked.xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  {status: checked.status, stderr: checked.stderr}
}

# Requires the checker to reject `source` with every diagnostic in `codes`.
proc expect_rejected(ctx: TestContext, source: Str, codes: List[Str]) [fs, process, error] {
  let checked = check(ctx, source)?
  assert checked.status.exited_with(2), f"{source}: {checked.stderr}"
  for code in codes {
    assert f"[{code}]" in checked.stderr, f"expected {code} for {source}: {checked.stderr}"
  }
}

# Requires the checker to accept `source` without any diagnostic.
proc expect_clean(ctx: TestContext, source: Str) [fs, process, error] {
  let checked = check(ctx, source)?
  assert checked.status.exited_with(0), f"{source}: {checked.stderr}"
  assert "[check." not in checked.stderr, f"{source}: {checked.stderr}"
}

# Requires the checker to report none of `codes` for `source`, which other
# diagnostics may still reject.
proc expect_free_of(ctx: TestContext, source: Str, codes: List[Str]) [fs, process, error] {
  let checked = check(ctx, source)?
  for code in codes {
    assert f"[{code}]" not in checked.stderr, f"unexpected {code} for {source}: {checked.stderr}"
  }
}

test test_checker_handles_batch_stream_stage { |ctx|
  expect_free_of(
    ctx,
    "\nlet chunks = [Path(\"a\"), Path(\"b\")] |> batch(count: 1, max_argv: true)\n",
    ["check.stream-batch", "check.arity"],
  )
  expect_rejected(ctx, "[1, 2] |> batch\n", ["check.stream-batch"])
  expect_rejected(ctx, "[{ name: \"a\" }] |> batch(max_argv: true)\n", ["check.stream-batch"])
}

test test_checker_handles_adapter_stream_stages { |ctx|
  expect_free_of(
    ctx,
    r"""
let paths = "a.txt\nb.log\n" |> text.lines() |> map { |line| Path(line) }
let chunks = b"abcd" |> bytes.chunks(2)
let rows = "{\"name\":\"a\"}\n" |> json.lines()
let streamed = "{\"name\":\"b\"}\n" |> json.stream()
let words = "one two".words()
let split = "a,b".split(",")
let fields = "a::b".fields(delimiter: ":")
let joined = fields.join(separator: "|")
let replaced = joined.replace("|", with: ",")
let reversed = replaced.reverse()
let wrapped = "alpha beta".wrap(8)
let slug = "alpha beta".translate(" ", "-")
let deleted = "a-b".delete("-")
let squeezed = "nooo".squeeze(chars: "o")
let line_count = "a\nb\n".count_lines()
let word_count = "a b".count_words()
let char_count = "hé".count_chars()
let byte_count = "hé".byte_len()
""",
    ["check.stream-input", "check.type-mismatch"],
  )

  for case in [
    {source: "b\"abc\" |> text.lines()\n", code: "check.type-mismatch"},
    {source: "[\"a\"] |> map { . } |> text.lines()\n", code: "check.stream-adapter"},
    {source: "b\"abc\" |> bytes.chunks()\n", code: "check.named-arg"},
    {source: "1 |> json.stream()\n", code: "check.type-mismatch"},
  ] {
    expect_rejected(ctx, case.source, [case.code])
  }
}

test test_checker_handles_fold_accumulator_plus_item_blocks { |ctx|
  # The two-parameter accumulator form types the first param as the
  # accumulator (initial value) and the second as the stream item; the tail
  # must return the accumulator type.
  expect_free_of(
    ctx,
    r"""
let total = [1, 2, 3] |> fold(0) { |acc, it| acc + it }
let counted = ["a", "b", "a"] |> fold(map.empty()) { |acc, it| acc.set(it, (acc.get(it) ?? 0) + 1) }
""",
    ["check.stream-block-params", "check.type-mismatch", "check.arity"],
  )

  # A bare accumulator tail compiles and is no longer an IR-blocked form.
  expect_free_of(
    ctx,
    "let x = [1, 2] |> fold(0) { |acc| acc }\n",
    ["check.stream-block-params", "check.unresolved-name"],
  )

  # A three-parameter fold block is rejected with a fold-specific diagnostic.
  expect_rejected(
    ctx,
    "let x = [1, 2] |> fold(0) { |acc, it, extra| acc + it }\n",
    ["check.stream-block-params"],
  )

  # Non-fold stream stages still accept at most one parameter.
  expect_rejected(ctx, "let x = [1, 2] |> map { |a, b| a }\n", ["check.stream-block-params"])
}

test test_checker_names_the_untyped_empty_list_fold_seed { |ctx|
  let prefix = """let lists = [["a"], ["b"]]
"""
  for seed in ["[]", "init: []"] {
    let invalid = prefix + f"let joined = lists |> fold({seed}) {{ |all, mine| all + mine }}\nprint (joined.join(\",\"))\n"
    let checked = check(ctx, invalid)?
    assert checked.status.exited_with(2), checked.stderr
    assert "[check.fold-seed]" in checked.stderr
    assert "an empty list fold seed needs an element type" in checked.stderr
    assert "let seed: List[Str] = []" in checked.stderr
    assert "[compact.indexed-build]" not in checked.stderr
  }

  let valid = prefix + r"""let seed: List[Str] = []
let joined = lists |> fold(seed) { |all, mine| all + mine }
let _unused = lists |> fold(seed) { |all, mine| all + mine }
let prefixed = lists |> fold(["z"]) { |all, mine| all + mine }
print (joined.join(","))
print (prefixed.join(","))
"""
  expect_clean(ctx, valid)
  test.expect(ctx, valid, status: 0, stdout: ["a,b", "z,a,b"])?
}

test test_checker_accepts_pipeline_collect_terminal { |ctx|
  expect_free_of(
    ctx,
    "\nlet xs: List[Int] = [1, 2, 3] |> collect()\n",
    ["check.unresolved-call", "check.type-mismatch", "check.stream-terminal-stage"],
  )
}

test test_checker_rejects_table_and_sort_contract_errors { |ctx|
  for case in [
    {source: "[1] |> table.print()\n", code: "check.table-print"},
    {source: "[{ name: \"a\" }] |> table.print(columns: [1])\n", code: "check.type-mismatch"},
    {source: "[{ name: \"a\" }] |> sort-by { |r| [r.name] }\n", code: "check.stream-sort"},
    {source: "[{ name: \"a\" }] |> sort-by { |r| { scores: [r.name] } }\n", code: "check.stream-sort"},
  ] {
    expect_rejected(ctx, case.source, [case.code])
  }
}

test test_checker_accepts_sort_by_record_keys_and_record_sort_items { |ctx|
  for source in [
    "let _ = [{name: \"a\", count: 1}] |> sort-by { |r| {c: r.count, n: r.name} }\n",
    "let _ = [{id: 1}] |> sort-by { |r| {outer: {inner: r.id}} }\n",
    "let _ = [{name: \"b\", count: 2}, {name: \"a\", count: 1}] |> sort\n",
  ] {
    expect_clean(ctx, source)
  }
}

test test_checker_accepts_group_by_key_sort_by_for_scalar_keys { |ctx|
  for source in [
    "let _ = [3, 1, 2, 1] |> group-by { |x| x } |> sort-by { |g| g.key }\n",
    "let _ = [\"b\", \"a\"] |> group-by { |x| x } |> sort-by { |g| g.key }\n",
    "let _ = [true, false] |> group-by { |x| x } |> sort-by { |g| g.key }\n",
    "let _ = [Path(\"b\"), Path(\"a\")] |> group-by { |x| x } |> sort-by { |g| g.key }\n",
  ] {
    expect_clean(ctx, source)
  }
}

test test_checker_accepts_sort_by_desc_named_argument { |ctx|
  expect_clean(ctx, "let _ = [1, 2, 3] |> sort-by(desc: true) .\n")
  expect_rejected(ctx, "let _ = [1, 2, 3] |> sort-by(unknown: true) .\n", ["check.named-arg"])
}

# Integer writes let inference specialize map.empty() to a concrete value type.
test test_checker_accepts_sort_by_inferred_int_record_fields_from_map_get { |ctx|
  expect_clean(
    ctx,
    r"""
let counts = map.empty()
let keys = ["b", "a"]
let acc = counts.set("a", 2).set("b", 1)
let by_count = keys
  |> map { |k| {count: acc.get(k) ?? 0, ext: k} }
  |> sort-by .count
  |> collect()
let by_count_comp = [
  {count: acc.get(k) ?? 0, ext: k}
  for k in keys
] |> sort-by .count |> collect()
""",
  )
}

# Values read from Map[Str, Any] stay opaque even when their runtime value is
# orderable. Validate the key before sorting.
test test_checker_rejects_sort_by_any_typed_record_fields_from_map_and_comprehension { |ctx|
  let sources = [
    r"""
let counts: Map[Str, Any] = {}
let keys = ["b", "a"]
let acc = counts.set("a", 2).set("b", 1)
let _ = keys
  |> map { |k| {count: acc.get(k) ?? 0, ext: k} }
  |> sort-by .count
  |> collect()
""",
    r"""
let counts: Map[Str, Any] = {}
let keys = ["b", "a"]
let acc = counts.set("a", 2).set("b", 1)
let _ = [
  {count: acc.get(k) ?? 0, ext: k}
  for k in keys
] |> sort-by .count |> collect()
""",
  ]
  for source in sources {
    expect_rejected(ctx, source, ["check.dynamic-boundary"])
  }
}

test test_checker_accepts_sort_by_validated_map_any_typed_record_fields { |ctx|
  expect_clean(
    ctx,
    r"""
let counts: Map[Str, Any] = {}
let keys = ["b", "a"]
let acc = counts.set("a", 2).set("b", 1)
let by_count = keys
  |> map { |k| {count: acc.get(k) ?? 0, ext: k} }
  |> sort-by .count.require(Int)?
  |> collect()
""",
  )
}

test test_checker_accepts_list_comprehensions { |ctx|
  expect_free_of(
    ctx,
    r"""
let nums: List[Int] = [1, 2, 3]
let doubled = [x * 2 for x in nums]
let filtered = [x for x in nums if x > 1]
let strs = [f"{{x}}" for x in nums]
""",
    ["check.type-mismatch", "check.listcomp-iterator", "check.listcomp-condition"],
  )
  expect_free_of(
    ctx,
    r"""
type Entry = {name: Str, score: Int}
let entries: List[Entry] = []
let names = [name for {name, score} in entries]
let passing = [name for {name, score} in entries if score >= 60]
""",
    [
      "check.type-mismatch",
      "check.destructure-type",
      "check.destructure-field",
      "check.listcomp-iterator",
      "check.listcomp-condition",
    ],
  )
}

test test_checker_explains_empty_stage_call_before_head_block_params { |ctx|
  let hint = "drop the empty stage parentheses"
  for source in [
    r"""for item in [1, 2] |> count() { |c| c > 1 } { print $item }""",
    r"""while [1, 2] |> all() { |n| n > 0 } { print "yes" }""",
    r"""if [1, 2] |> all( ) { |n| n > 0 } { print "yes" }""",
    r"""let selected = if [1, 2] |> all() { |n| n > 0 } else { false }""",
  ] {
    let checked = check(ctx, source)?
    assert checked.status.exited_with(2), checked.stderr
    assert "[check.block-params]" in checked.stderr, checked.stderr
    assert hint in checked.stderr, checked.stderr
  }
  for source in [
    r"""if true { |n| print $n }""",
    r"""if ([1, 2] |> count()) == 2 { |n| print $n }""",
    r"""for item in [1, 2] |> enumerate() { |n| print $n }""",
  ] {
    let checked = check(ctx, source)?
    assert checked.status.exited_with(2), checked.stderr
    assert "[check.block-params]" in checked.stderr, checked.stderr
    assert hint not in checked.stderr, checked.stderr
  }
  expect_clean(ctx, r"""for item in [1, 2] |> map { |n| n + 1 } { print $item }""")
  expect_clean(ctx, r"""if [1, 2] |> all { |n| n > 0 } { print "yes" }""")
}

test test_checker_rejects_list_comprehension_domains_and_conditions { |ctx|
  expect_rejected(ctx, "let x = [v for v in 42]\n", ["check.listcomp-iterator"])
  expect_rejected(
    ctx,
    "let nums: List[Int] = [1, 2]\nlet x = [v for v in nums if v]\n",
    ["check.listcomp-condition"],
  )
}

test test_checker_multi_clause_comprehensions_retain_nested_item_types { |ctx|
  expect_clean(
    ctx,
    r"""type Entry = {key: Str, values: List[Int]}
let entries: List[Entry] = []
let values: List[Int] = [number for entry in entries if entry.key != "" for number in entry.values if number > 0]
let by_key: Map[Int] = {entry.key: number for entry in entries for number in entry.values if number > 0}
""",
  )
}

test test_checker_multi_clause_comprehensions_reject_invalid_inner_domains_and_filters { |ctx|
  for case in [
    {
      source: "let values = [inner for outer in [1] for inner in outer]\n",
      code: "check.listcomp-iterator",
    },
    {
      source: "let values = [inner for outer in [1] for inner in [outer] if inner]\n",
      code: "check.listcomp-condition",
    },
    {
      source: "let by_key = {entry.key: inner for entry in [{key: \"a\"}] for inner in 1}\n",
      code: "check.mapcomp-iterator",
    },
  ] {
    expect_rejected(ctx, case.source, [case.code])
  }
}

test test_checker_result_iteration_sources_propagate_errors { |ctx|
  for case in [
    {
      source: "pure wrong(values: Map[Int]) -> Unit { for entry in values { let bad: Int = entry.key } }\n",
      code: "check.type-mismatch",
    },
    {
      source: "pure wrong(values: Map[Int]) -> Unit { for entry in values { let bad: Str = entry.value } }\n",
      code: "check.type-mismatch",
    },
    {
      source: "pure wrong(values: Map[Int]) -> Unit { for {missing} in values {} }\n",
      code: "check.destructure-field",
    },
    {
      source: "proc wrong(values: Result[Map[Int]]) [] { for entry in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[Str]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[Bytes]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[List[Int]]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[Set[Int]]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[Stream[Int]]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "proc wrong(values: Result[NonEmpty[Int]]) [] { for item in values {} }\n",
      code: "check.effect-violation",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[Map[Int], MapError]) -> Result[List[Str], OtherError] { [entry.key for entry in values] }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[Str, MapError]) -> Result[List[Str], OtherError] { [item for item in values] }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[Bytes, MapError]) -> Result[List[Int], OtherError] { [item for item in values] }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[List[Int], MapError]) -> Result[List[Int], OtherError] { [item for item in values] }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[Set[Int], MapError]) -> Result[Set[Int], OtherError] { set.from([item for item in values]) }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[Stream[Int], MapError]) -> Result[List[Int], OtherError] { [item for item in values] }\n",
      code: "check.try-error",
    },
    {
      source: "error MapError = Missing(code: Int)\nerror OtherError = Failed(code: Int)\npure wrong(values: Result[NonEmpty[Int], MapError]) -> Result[List[Int], OtherError] { [item for item in values] }\n",
      code: "check.try-error",
    },
  ] {
    expect_rejected(ctx, case.source, [case.code])
  }
}

# The diagnostic covers the whole splice, `@"wrong"`, not only its operand.
test test_checker_list_splice_errors_cover_the_original_splice_span { |ctx|
  let checked = check(ctx, "let values = [@\"wrong\"]\n")?
  assert "err[check.list-splice-type]" in checked.stderr, checked.stderr
  assert ":1:15\n" in checked.stderr, checked.stderr
  assert "\n                ^^^^^^^^ " in checked.stderr, checked.stderr
}

test test_checker_rejects_par_map_writes_to_captured_bindings { |ctx|
  expect_rejected(
    ctx,
    "let y = [1] |> par-map { |item| e\"XSH_PAR_MAP_WRITE\" = \"outside\"; item }\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "var shared = 0\nlet y = [1, 2] |> par-map { |item|\n  proc local() { shared += 1 }\n  item\n}\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "var b = 0\nlet y = [1, 2, 7] |> par-map { b += 1; . } |> collect()\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "var rec = {n: 0}\nlet y = [1, 2] |> par-map { rec.n += 1; . } |> collect()\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "var lst = [0]\nlet y = [1, 2] |> par-map(jobs: 1) { lst[0] += 1; . } |> collect()\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "proc count(xs) {\n  var n = 0\n  let ys = xs |> par-map { n += 1; . } |> collect()\n  n\n}\nlet c = count([1, 2])\n",
    ["check.par-map-captured-write"],
  )
  expect_rejected(
    ctx,
    "let y = [1, 2] |> par-map { |x|\n  var inner = 0\n  let zs = [x] |> par-map { inner += 1; . } |> collect()\n  inner\n} |> collect()\n",
    ["check.par-map-captured-write"],
  )
}

test test_checker_accepts_par_map_writes_to_callback_locals { |ctx|
  expect_clean(
    ctx,
    "var a = 0\nlet x = [1, 2] |> map { a += 1; . } |> collect()\nlet y = [1, 2] |> par-map { |item|\n  var mine = item\n  mine += 1\n  let zs = [item] |> map { mine += 1; . } |> collect()\n  mine\n} |> collect()\n",
  )
}

test test_checker_requires_every_stream_pull_to_fit_the_error_boundary { |ctx|
  let prelude = r"""error Narrow = Bad

stream numbers() [error] -> Stream[Int] {
  yield "x".parse_int()?
}

stream chunks() [error] -> Stream[Bytes] {
  let n = "x".parse_int()?
  yield b"x"
}

stream steady() [] -> Stream[Int] {
  yield 1
}

"""
  let pulls = [
    "Ok(numbers() |> collect() |> len())",
    "Ok(numbers().collect().len())",
    "Ok(numbers() |> count())",
    "Ok(numbers() |> map { |v| v + 1 } |> sum())",
    "Ok((numbers() |> first()) ?? 0)",
    "numbers() |> each { |v| print $v }\n  Ok(0)",
    "let source: Result[Stream[Int], Error] = Ok(numbers())\n  Ok(source |> count())",
    "Ok([1] |> zip(numbers()) |> count())",
    "Ok([1] |> flat-map { |v| numbers() } |> count())",
    "var n = 0\n  for v in numbers() { n += v }\n  Ok(n)",
    "Ok([v for v in numbers()].len())",
    "let listed = archive.list(chunks(), .Tar) is Ok(_)\n  Ok(0)",
    "let extracted = archive.extract(chunks(), p\"/nonexistent\", .Tar) is Ok(_)\n  Ok(0)",
  ]
  for pull in pulls {
    expect_rejected(ctx, prelude + f"proc total() -> Result[Int, Narrow] {{\n  {pull}\n}}\n", ["check.try-error"])
    expect_clean(ctx, prelude + f"proc total() -> Result[Int, Error] {{\n  {pull}\n}}\n")
  }
  for pull in [
    "Ok(steady() |> count())",
    "Ok(steady().collect().len())",
    "Ok([1] |> zip(steady()) |> count())",
    "Ok([1, 2] |> flat-map { |v| steady() } |> count())",
    "let digested = hash.digest_stream(chunks(), \"sha256\") is Ok(_)\n  Ok(0)",
  ] {
    expect_clean(ctx, prelude + f"proc total() -> Result[Int, Narrow] {{\n  {pull}\n}}\n")
  }
}

test test_checker_holds_every_pull_to_the_effect_clause { |ctx|
  let prelude = r"""stream numbers() [error] -> Stream[Int] {
  yield "x".parse_int()?
}

stream steady() [] -> Stream[Int] {
  yield 1
}

"""
  let pulls = [
    "numbers() |> count()",
    "numbers().collect().len()",
    "[1] |> zip(numbers()) |> count()",
    "[1] |> flat-map { |v| numbers() } |> count()",
    "[v for v in numbers()].len()",
    "let source: Result[List[Int], Error] = Ok([1])\n  source |> count()",
  ]
  for pull in pulls {
    let source = prelude + f"proc total() [] -> Int {{\n  {pull}\n}}\n"
    expect_rejected(ctx, source, ["check.effect-violation"])
    expect_clean(ctx, source.replace("total() []", with: "total() [error]"))
  }
  for pull in ["steady() |> count()", "steady().collect().len()", "[1] |> zip(steady()) |> count()"] {
    expect_clean(ctx, prelude + f"proc total() [] -> Int {{\n  {pull}\n}}\n")
  }
}

test test_checker_holds_an_inferred_pull_to_the_same_rule { |ctx|
  let prelude = r"""error Narrow = Bad

stream numbers() [error] -> Stream[Int] {
  yield "x".parse_int()?
}

"""
  for pull in [
    "xs |> count()",
    "[1] |> zip(xs) |> count()",
    "xs.collect().len()",
    "[x for x in xs].len()",
  ] {
    for callee in [
      f"proc total(xs) [] -> Int {{ {pull} }}\n",
      f"proc total(xs) -> Result[Int, Narrow] {{ Ok({pull}) }}\n",
    ] {
      expect_rejected(ctx, prelude + callee + "let n = total(numbers())\n", ["check.type-mismatch"])
      expect_clean(ctx, prelude + callee + "let n = total([1])\n")
    }
    for callee in [
      f"proc total(xs) [error] -> Int {{ {pull} }}\n",
      f"proc total(xs) -> Result[Int, Error] {{ Ok({pull}) }}\n",
      f"pure total(xs) -> Int {{ {pull} }}\n",
      f"pure total(xs) {{ {pull} }}\n",
    ] {
      expect_clean(ctx, prelude + callee + "let n = total(numbers())\n")
    }
  }
}

test test_checker_holds_an_inferred_pull_to_an_inferred_result { |ctx|
  let wrapped = "let source: Result[List[Int], Str] = Ok([1])\nlet n = total(source)\n"
  for body in ["xs |> first()", "for x in xs { return Ok(x) }\n  \"x\".parse_int()"] {
    let callee = f"pure total(xs) {{\n  {body}\n}}\n"
    expect_rejected(ctx, callee + wrapped, ["check.type-mismatch"])
    expect_clean(ctx, callee + wrapped.replace("Str]", with: "Error]"))
  }
  expect_clean(ctx, "pure total(xs) { xs |> count() }\n" + wrapped)
}

test test_excluded_pull_failure_names_the_effect_and_the_clause { |ctx|
  let root = test.temp_dir(ctx, name: "excluded-pull")?
  let script = fp"{root}/pull.xsh"
  script.write(r"""stream numbers() [error] -> Stream[Int] { yield "x".parse_int()? }
proc known() [fs] -> Int { numbers() |> count() }
proc inferred(xs) [fs] -> Int { xs |> count() }
let n = inferred(numbers())
""")
  let checked = run.capture --text "xsht" check $script
  assert !checked.status.exited_with(0), checked.stdout
  assert "pulling a stream that can fail requires the `error` effect" in checked.stderr, checked.stderr
  assert "write the effect clause as `[fs, error]`" in checked.stderr, checked.stderr
  assert "pulling from this value requires the `error` effect of the function that iterates it" in checked.stderr, checked.stderr
}

test test_stream_pull_failures_fit_the_function_that_returns_them { |ctx|
  test.expect(
    ctx,
    r"""error Narrow = Bad

stream numbers() [error] -> Stream[Int] {
  yield "x".parse_int()?
}

proc total() -> Result[Int, Error] {
  Ok(numbers() |> collect() |> len())
}

match total() {
  Ok(n) => print f"ok {n}"
  Err(Narrow.Bad) => print "narrow"
  Err(e) => print f"pull {e.message}"
}
""",
    status: 0,
    stdout: ["pull invalid integer `x`"],
  )?
}
