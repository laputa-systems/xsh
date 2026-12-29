stream first_rows() [] -> Stream[Int] {
  yield 1
}

test test_checker_accepts_top_level_producers_beside_tests {
  assert first_rows().collect() == [1]
  assert later_rows().collect() == [2]
}

test test_a_file_may_declare_a_type_named_like_a_standard_record { |ctx|
  test.expect(
    ctx,
    r"""type Group = {name: Str, size: Int = 3}
type Team = {lead: Group, members: List[Group]}
pure label(member: Group) -> Str { f"{member.name}/{member.size}" }
let team = Team(lead: Group(name: "a"), members: [Group(name: "b", size: 1)])
print (label(team.lead)) ([label(member) for member in team.members].join(","))
let decoded = json.decode("{\"name\": \"c\", \"size\": 9}")?.require(Group)?
print (label(decoded))
let entry: FsStat = fs.stat(p".")?
print (entry.kind)
""",
    status: 0,
    stdout: ["a/3 b/1", "c/9", "dir"],
  )?
}

test test_a_module_may_export_a_type_named_like_a_standard_record { |ctx|
  let root = test.temp_dir(ctx, name: "exported-user")?
  fp"{root}/people.xsh".write(
    r"""##! People.
## One person.
export type User = {login: Str, admin: Bool = false}
## Names a person.
export pure title(user: User) -> Str { if user.admin { f"{user.login}*" } else { user.login } }
""",
  )
  fp"{root}/entry.xsh".write(
    r"""use people
type User = {name: Str, uid: Int}
pure own(user: User) -> Str { f"{user.name}:{user.uid}" }
let kim: people.User = people.User(login: "kim", admin: true)
print (people.title(kim)) (own(User(name: "lee", uid: 7)))
""",
  )
  cd (root) {
    let result = run.capture --text "xsh" entry.xsh
    assert result.status.exited_with(0), result.stderr
    assert result.stdout == "kim* lee:7\n", result.stdout
  }
}

test test_checker_reports_the_conflicting_builtin_type_name_once { |ctx|
  let rejected = test.expect(
    ctx,
    r"""type Command = {name: Str, size: Int}
pure label(member: Command) -> Str { member.name }
let member = Command(name: "a", size: 1)
print (label(member))
""",
    status: 2,
    stderr: ["err[check.duplicate-name]", "type name `Command` conflicts with a built-in type"],
  )?
  assert rejected.stderr.split("err[").len() == 2, rejected.stderr
}

stream later_rows() [] -> Stream[Int] {
  yield 2
}

test test_checker_test_files_keep_rejecting_top_level_execution { |ctx|
  let root = test.temp_dir(ctx, name: "top-level")?
  let directory = fp"{root}/tests"
  directory.mkdir()
  let fixture = fp"{directory}/rejected.xsh"
  for source in ["print \"executed\"", "var count = 0\ncount = 1", "for item in [1] {}"] {
    fixture.write(f"{source}\ntest test_case {{ assert true }}\n")
    cd (root) {
      let rejected = run.capture --text "xsht" test
      assert rejected.status.exited_with(1), rejected.stderr
      assert "err[check.test-top-level]" in rejected.stdout, rejected.stdout
      assert "executed\n" not in rejected.stdout, rejected.stdout
    }
  }
}

test test_checker_stage_yields_do_not_suspend_an_enclosing_producer { |ctx|
  for body in [
    "let _ = [1] |> map { |item| yield item; item }",
    "let _ = [1] |> each { |item| yield item }",
    "let _ = [1] |> fold(0) { |sum, item| yield item; sum + item }",
    "let _ = [1] |> map { |item| yield @[item]; item }",
    "let _ = [1] |> map { |item| let _ = [item] |> map { |inner| yield inner; inner }; item }",
  ] {
    let source = f"stream rows() [] -> Stream[Int] {{\n  {body}\n  yield 2\n}}\n"
    let rejected = test.expect(ctx, source, status: 2, stderr: ["err[check.yield]"])?
    assert "stream producers" in rejected.stderr, rejected.stderr
  }
}

test test_checker_stage_yields_do_not_append_to_an_enclosing_collect { |ctx|
  test.expect(
    ctx,
    "let values = collect { let _ = [1] |> map { |item| yield item; item }; yield 2 }\n",
    status: 2,
    stderr: ["err[check.yield]"],
  )?
}

test test_checker_stage_loop_control_cannot_target_an_enclosing_loop { |ctx|
  for transfer in ["break", "continue"] {
    let source = f"for item in [1] {{\n  let _ = [item] |> each {{ {transfer} }}\n}}\n"
    test.expect(ctx, source, status: 2, stderr: ["err[check.loop-control]"])?
  }
}

test test_checker_restores_producer_collect_and_loop_contexts_after_callbacks { |ctx|
  let accepted = test.expect(
    ctx,
    r"""stream rows() [] -> Stream[Int] {
  for item in [1, 2] {
    let doubled = [item] |> map { |value| value * 2 }
    let nested = collect {
      let tripled = [item] |> map { |value| value * 3 }
      yield tripled[0]
    }
    yield doubled[0]
    yield @nested
    break
  }
  yield 9
}

assert rows().collect() == [2, 3, 9]
let outer = collect {
  for item in [4, 5] {
    let nested = [item] |> map { |value| collect { yield value; yield value + 1 } }
    yield @nested[0]
    continue
  }
}
assert outer == [4, 5, 5, 6]
""",
    status: 0,
  )?
  assert accepted.stdout == "", accepted.stdout
}

test test_checker_deferred_context_keeps_its_item_and_restores_the_producer { |ctx|
  let accepted = test.expect(
    ctx,
    r"""stream rows() [] -> Stream[Int] {
  defer {
    for item in [1] {
      let _ = [item] |> each { defer { print f"{.}" }; print f"{.}" }
      break
    }
  }
  yield 2
}
assert rows().collect() == [2]
""",
    status: 0,
  )?
  assert accepted.stdout == "1\n1\n", accepted.stdout
}

test test_checker_callback_errors_keep_the_lexical_error_boundary { |ctx|
  test.expect(
    ctx,
    r"""error RowError = Missing(row: Int)
pure row(item: Int) -> Result[Int, RowError] {
  Err(.Missing(row: item))
}
let result: Result[List[Int], RowError] = try {
  [1] |> map { |item| row(item)? }
}
assert result is Err(_)
""",
    status: 0,
  )?
}

test test_checker_producer_callbacks_keep_inferred_error_propagation { |ctx|
  test.expect(
    ctx,
    r"""pure row(item: Int) -> Result[Int] {
  Ok(item)
}
stream rows() -> Stream[Int] {
  let values = [1] |> map { |item| row(item)? }
  yield values[0]
}
assert rows().collect() == [1]
""",
    status: 0,
  )?
}

test test_checker_callbacks_keep_enclosing_negative_effect_bounds { |ctx|
  test.expect(
    ctx,
    r"""without process {
  let _ = [1] |> each { let _ = run.status true }
}
""",
    status: 2,
    stderr: ["err[check.effect-violation]"],
  )?
}

test test_checker_too_deep_inferred_type_is_reported_as_nesting_depth { |ctx|
  var source = "pure wrap(x) { [x] }\nlet v0 = 1\n"
  for index in range(1, 258) {
    source += f"let v{index} = wrap(v{index - 1})\n"
  }
  let ran = test.expect(ctx, source, status: 2, stderr: ["exceeds the supported nesting depth"])?
  assert "stream return provenance" not in ran.stderr, ran.stderr
}

test wide_shared_types_obey_the_type_size_limit { |ctx|
  test.expect(
    ctx,
    r"""type Leaf = {f0: Int, f1: Int, f2: Int, f3: Int, f4: Int, f5: Int, f6: Int, f7: Int, f8: Int, f9: Int, f10: Int, f11: Int, f12: Int, f13: Int, f14: Int, f15: Int}
type L1 = {a0: Leaf, a1: Leaf, a2: Leaf, a3: Leaf}
type L2 = {a0: L1, a1: L1, a2: L1, a3: L1}
type L3 = {a0: L2, a1: L2, a2: L2, a3: L2}
type L4 = {a0: L3, a1: L3, a2: L3, a3: L3}
pure id(x: List[L4]) -> Int { x.len() }
let xs: List[L4] = []
print (id(xs))
""",
    status: 0,
    stdout: ["0\n"],
  )?
  test.expect(
    ctx,
    r"""type Leaf = {f0: Int, f1: Int, f2: Int, f3: Int, f4: Int, f5: Int, f6: Int, f7: Int, f8: Int, f9: Int, f10: Int, f11: Int, f12: Int, f13: Int, f14: Int, f15: Int}
type L1 = {a0: Leaf, a1: Leaf, a2: Leaf, a3: Leaf}
type L2 = {a0: L1, a1: L1, a2: L1, a3: L1}
type L3 = {a0: L2, a1: L2, a2: L2, a3: L2}
type L4 = {a0: L3, a1: L3, a2: L3, a3: L3}
type L5 = {a0: L4, a1: L4, a2: L4, a3: L4}
type L6 = {a0: L5, a1: L5, a2: L5, a3: L5}
pure id(x: List[L6]) -> Int { x.len() }
let xs: List[L6] = []
print (id(xs))
""",
    status: 2,
    stderr: ["check.type-size"],
  )?
}

test wide_type_size_boundary_checks_and_rejects { |ctx|
  let at_limit = [f"f{index}: Int" for index in range(0, 65535)].join(", ")
  let accepted = test.expect(
    ctx,
    f"type Wide = {{{at_limit}}}\npure id(a: Wide, b: Wide) -> Int {{ 0 }}\n",
    status: 0,
  )?
  assert accepted.stdout == "", accepted.stdout
  let over_limit = [f"f{index}: Int" for index in range(0, 65536)].join(", ")
  test.expect(
    ctx,
    f"type Wide = {{{over_limit}}}\npure id(x: Wide) -> Int {{ 0 }}\n",
    status: 2,
    stderr: ["check.type-size"],
  )?
}

test inferred_wide_record_types_obey_the_type_size_limit { |ctx|
  var definitions = "type L0 = {f0: Int, f1: Int, f2: Int, f3: Int, f4: Int, f5: Int, f6: Int, f7: Int, f8: Int, f9: Int, f10: Int, f11: Int, f12: Int, f13: Int, f14: Int, f15: Int}\n"
  for level in range(1, 6) {
    definitions += f"type L{level} = {{a0: L{level - 1}, a1: L{level - 1}, a2: L{level - 1}, a3: L{level - 1}}}\n"
  }
  let names = [f"v{index}" for index in range(0, 15)]
  let parameters = [f"{name}: L5" for name in names].join(", ")
  let fields = [f"{name}: {name}" for name in names].join(", ")
  test.expect(
    ctx,
    f"{definitions}pure wide({parameters}) -> Int {{ let _ = {{{fields}}}\n  0 }}\n",
    status: 2,
    stderr: ["check.type-size"],
  )?
}

test nested_phantom_applications_check_in_bounded_time { |ctx|
  test.timeout(ctx, 10s)
  var definitions = "type P0[T] = {n: Int}\n"
  for level in range(1, 31) {
    definitions += f"type P{level}[T] = P{level - 1}[P{level - 1}[T]]\n"
  }
  test.expect(ctx, f"{definitions}pure f(x: P30[Int]) -> Int {{ x.n }}\nprint f({{n: 1}})\n", status: 0, stdout: ["1\n"])?
}

test a_builtin_error_family_name_resolves_alike_inside_a_type_application { |ctx|
  let declarations = "type Box[T] = {item: T}\n"
  let direct = test.expect(ctx, f"{declarations}let n: NetError = {{code: 1}}\n", status: 2, stderr: ["check.type-mismatch"])?
  let applied = test.expect(ctx, f"{declarations}let b: Box[NetError] = {{item: {{code: 1}}}}\n", status: 2, stderr: ["check.type-mismatch"])?
  assert "expected NetError, found Record" in direct.stderr, direct.stderr
  assert "expected NetError, found Record" in applied.stderr, applied.stderr
}

test a_declaration_may_not_take_a_builtin_error_family_name { |ctx|
  for declaration in ["type NetError = {code: Int}", "type ProcessError = Int", "type CodecError[T] = {item: T}", "nominal type SqliteError = {code: Int}", "error NetError = Down(host: Str)"] {
    let output = test.expect(ctx, f"{declaration}\nprint 1\n", status: 2, stderr: ["check.duplicate-name"])?
    assert "is a builtin error family" in output.stderr, f"{declaration}: {output.stderr}"
  }
}
