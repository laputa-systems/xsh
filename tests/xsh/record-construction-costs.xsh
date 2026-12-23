type State = {items: List[Int], n: Int, note: Str = "", tags: Map[Any] = {}}

type Pair = {b: Int, a: Str}

type Bounded = {low: UInt, high: Int = 9}

type Site = {name: Str, kind: Str, calls: Int, alloc_bytes: Int}

type Profile = {complete: Bool, sites: List[Site]}

pure step(s: State) -> State {
  State(s.items, s.n + s.items.len())
}

pure low(n: Int) -> Int {
  Bounded(n).low
}

test test_a_constructor_with_defaults_builds_its_record_in_loops {
  var s = State([1, 2, 3], 0)
  for _ in range(4) { s = step(s) }
  assert s == State([1, 2, 3], 12, "", {})
  var total = 0
  for i in range(5) { total += State([i], i, "x").n + Bounded(i).high }
  assert total == 55
}

test test_a_rebuilt_record_does_not_share_later_changes {
  var s = State([i for i in range(100)], 0)
  let first = s
  for i in range(3) {
    var items = s.items
    items += [i]
    s = State(items:, n: i)
  }

  assert first.items.len() == 100
  assert s.items.len() == 103
  assert s.items[100] == 0 and s.items[102] == 2
}

test test_a_constructor_still_checks_what_it_holds { |ctx|
  assert low(3) == 3
  let output = test.run_script(
    ctx,
    r"""
type Bounded = {low: UInt, high: Int = 9}
var total = 0
for i in range(3) {
  let n = 1 - i
  total += Bounded(low: n).high
  print $total
}
""",
  )?
  assert ! output.success
  assert output.stdout == "9\n18\n", output.stdout
  assert "UInt" in output.stderr, output.stderr
}

test test_fields_written_out_of_order_keep_their_types {
  let seen: List[Str] = collect {
    for i in range(3) {
      let pair = Pair(i, f"{i}")
      let swapped: Pair = Pair(a: pair.a + "!", b: pair.b + 1)
      yield f"{swapped.a}{swapped.b}"
    }
  }

  assert seen == ["0!1", "1!2", "2!3"]
}

proc rebuilt_alloc_bytes(ctx: TestContext, items: Int, body: Str) -> Result[Int] {
  let root = test.temp_dir(ctx, name: "record-construction")?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let script = fp"{root}/probe.xsh"
  let report = fp"{root}/profile.json"
  script.write(f"""type State = {{items: List[Int], n: Int, note: Str = "", tags: Map[Any] = {{}}}}
pure made(items: List[Int]) -> State {{ State(items: items + [1], n: 0) }}
proc rebuild(items: List[Int]) -> Int {{
  var s = made(items)
  var total = 0
  for i in range(200) {{ {body} }}
  s.n + total
}}
print (rebuild([i for i in range({items})]))
""")
  let clean: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
  let status = process.run(
    process.command_argv(
      xsht,
      [xsht, "profile", "--quiet", "--json", report, script],
      cwd: root,
      stdout: fp"{root}/stdout",
      env_clear: true,
      env: clean,
    ),
  )?
  assert status.exited_with(0)
  let profile = json.decode(report.read_text()?)?.require(Profile)?
  assert profile.complete
  let calls = [site for site in profile.sites if site.name == "rebuild" and site.kind == "proc"]
  assert calls.len() == 1
  Ok(calls[0].alloc_bytes)
}

test test_rebuilding_a_record_around_a_long_list_does_not_copy_the_list { |ctx|
  for body in ["s = State(items: s.items, n: i)", "let t = s; s = State(items: t.items, n: t.items.len()); total += 1"] {
    let short = rebuilt_alloc_bytes(ctx, 200, body)?
    let long = rebuilt_alloc_bytes(ctx, 4000, body)?
    assert long < short * 3, f"{body}: 200 items allocate {short} bytes, 4,000 allocate {long}"
  }
}
