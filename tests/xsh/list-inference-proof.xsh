test test_inferred_lists_preserve_opaque_rows_before_projection { |ctx|
  let source = p"tests/fixtures/runtime/list-inference-opaque-rows.xsh".read_text()?
  let output = test.expect(ctx, source, status: 0)?
  assert output.stdout == "3 3\n"
}

test test_inferred_lists_do_not_invent_unvalidated_any_fields { |ctx|
  let prefix = p"tests/fixtures/runtime/list-inference-opaque-rows.xsh".read_text()?
  for body in [
    r"""proc invalid(input: Any) [] -> Int {
  var tasks = []
  tasks = tasks.push(input)
  let named = names([task.name for task in tasks])
  count(tasks)
}
""",
    r"""proc invalid(input: Any) [] -> Int {
  var tasks = []
  tasks = tasks.push({name: "unvalidated", argv: input})
  let named = names([task.name for task in tasks])
  count(tasks)
}
""",
  ] {
    let output = test.expect(ctx, prefix + body, status: 2)?
    assert output.stdout == ""
  }
}

test test_fresh_empty_list_push_takes_element_type_from_context { |ctx|
  for source in [
    r"""pure count(tasks: List[Int]) -> Int { tasks.len() }
let input: Any = 1
print ${count([].push(input))}
""",
    r"""let input: Any = 1
let tasks: List[Int] = [].push(input)
print ${tasks.len()}
""",
    r"""pure count(input: Any) -> Int { let tasks: List[Int] = [].push(input); tasks.len() }
print ${count(1)}
""",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["[check.dynamic-boundary]"])?
  }
  let accepted = test.expect(ctx, r"""pure count(tasks: List[Int]) -> Int { tasks.len() }
let input: Any = 1
let opaque: List[Any] = [].push(input)
print ${count([].push(3)) + opaque.len()}
""", status: 0)?
  assert accepted.stdout == "2\n", accepted.stdout
}

test test_unannotated_fresh_collection_methods_carry_their_argument_types { |ctx|
  let output = test.expect(ctx, r"""pure local() -> Int { let tasks = [].push(1); tasks.len() }
pure annotated() -> Int { let tasks: List[Int] = [].push(2); tasks.len() }
let tasks = [].push(3)
let names = map.empty().set("a", 1)
print ${tasks.len() + names.len() + local() + annotated()}
print ${tasks[0] + (names.get("a") ?? 0)}
""", status: 0)?
  assert output.stdout == "4\n4\n", output.stdout
}

test test_inferred_dynamic_list_record_fields_have_a_storage_contract { |ctx|
  let output = test.expect(ctx, r"""type Skipped = {tool: Str}
type Turn = {actions: List[Any]}

pure named() -> Turn {
  var rows = []
  let skipped: Any = Skipped(tool: "a")
  rows += [skipped]
  let turn = Turn(actions: rows)
  turn
}

pure positional() -> Turn {
  var rows = []
  let skipped: Any = "a"
  rows = [skipped]
  Turn(rows)
}

pure empty() -> Turn {
  var rows = []
  Turn(actions: rows)
}

print named().actions.len() positional().actions.len() empty().actions.len()
""", status: 0)?
  assert output.stdout == "1 1 0\n", output.stdout
}

test test_a_collected_list_of_dynamic_records_is_a_record_field { |ctx|
  let output = test.expect(ctx, r"""type Task = {name: Str, argv: List[Any]}
type Plan = {tasks: List[Task], count: Int}

pure task(index: Int) -> Result[Task, Error] {
  {name: f"{index}", argv: ["cc", p"/dev/null"]}
}

pure plan(indexes: List[Int]) -> Result[Plan, Error] {
  let tasks = collect {
    for index in indexes {
      yield task(index)?
    }
  }
  let same = tasks
  Plan(tasks: same, count: tasks.len())
}

let made = plan([1, 2])?
print ${made.tasks[1].name} ${made.tasks[0].argv.len()} ${made.count}
""", status: 0)?
  assert output.stdout == "2 2 2\n", output.stdout
}
