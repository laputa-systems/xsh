type Item = {name: Str, size: Int}

pure eligibility_items() -> List[Item] {
  [{name: "a", size: 1}, {name: "b", size: 2}, {name: "c", size: 3}, {name: "d", size: 4}]
}

test test_record_branch_condition_runs_once_per_row { |ctx|
  let output = test.expect(
    ctx,
    """
type Item = {name: Str, size: Int}
proc noisy(item: Item) -> Bool {
  print f"cond {item.name}"
  item.size % 2 == 0
}
let items: List[Item] = [{name: "a", size: 1}, {name: "b", size: 2}, {name: "c", size: 3}]
let replacement: Item = {name: "z", size: 0}
let picked = collect {
  for item in items {
    yield if noisy(item) { replacement } else { item }
  }
}
let names = picked |> map .name |> collect()
print names.join(",")
""",
    status: 0,
  )?
  assert output.stdout == "cond a\ncond b\ncond c\na,z,c\n"
}

test test_record_branch_pure_condition_failure_matches_statement_form { |ctx|
  let script_name = rx"eligibility-form-[0-9]+"
  let helpers = """type Item = {name: Str, size: Int}
pure ratio(item: Item) -> Bool { 10 / (item.size - 2) > 1 }
let items: List[Item] = [{name: "a", size: 1}, {name: "b", size: 2}]
let replacement: Item = {name: "z", size: 0}
"""
  let inline = test.run_xsh(ctx, helpers + """let picked = collect {
  for item in items {
    yield if ratio(item) { replacement } else { item }
  }
}
print picked.len()
""", name: "eligibility-form")?
  let statement = test.run_xsh(ctx, helpers + """let picked = collect {
  for item in items {
    let chosen = ratio(item)
    yield if chosen { replacement } else { item }
  }
}
print picked.len()
""", name: "eligibility-form")?
  assert inline.status == 3 and statement.status == 3, f"{inline.status} {statement.status}"
  assert "division by zero" in inline.stderr, inline.stderr
  assert inline.stdout == "" and statement.stdout == ""
  let inline_stderr = script_name.replace(inline.stderr, with: "eligibility-form")
  let statement_stderr = script_name.replace(statement.stderr, with: "eligibility-form")
  assert inline_stderr == statement_stderr, f"{inline_stderr}\n---\n{statement_stderr}"
}

test test_site_alternates_between_completable_and_transfer_branches {
  let items = eligibility_items()
  let fresh = collect {
    for item in items {
      yield if item.size % 2 == 0 { {name: "even", size: item.size * 10} } else { item }
    }
  }
  let fresh_names = fresh |> map .name |> collect()
  let fresh_sizes = fresh |> map .size |> collect()
  assert fresh_names == ["a", "even", "c", "even"]
  assert fresh_sizes == [1, 20, 3, 40]

  var total = 0
  for item in items {
    let chosen = if item.size % 2 == 0 { {name: "even", size: item.size} } else { item }
    total += chosen.size
  }
  assert total == 10
}

test test_site_with_only_transfer_branches_selects_each_row {
  let items = eligibility_items()
  let fallback: Item = Item(name: "z", size: 0)
  let picked = collect {
    for item in items {
      yield if item.size == 2 or item.size == 3 { fallback } else { item }
    }
  }
  let picked_names = picked |> map .name |> collect()
  assert picked_names == ["a", "z", "z", "d"]
  let records = collect {
    for item in items {
      yield {name: item.name, size: if item.size > 2 { item.size } else { 0 }}
    }
  }
  let record_sizes = records |> map .size |> collect()
  assert record_sizes == [0, 0, 3, 4]
}
