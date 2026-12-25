##! Programs that passed the checker and were refused when they were loaded.

error Refused = Bad(message: Str)

proc positive(x: Int) -> Result[Unit, Refused] {
  fail .Bad("negative") when x < 0
}

proc handled(x: Int) -> Result[Unit, Refused] {
  positive(x) ?? { |lost| return Err(lost) }
}

test test_a_dropped_fallback_block_that_leaves_the_function_loads {
  assert handled(1) is Ok(_)
  assert handled(-1) is Err(_)
}

type Row = {id: Int, extra: Map[Any]}

test test_a_literal_argument_widens_to_the_any_of_its_parameter {
  let maps: Map[Map[Any]] = {}
  let stored = maps.set("a", {registry: "x", count: 1})
  assert stored.get("a")?.get("count")?.require(Int)? == 1
  let lists: List[List[Any]] = []
  assert lists.push(["x", 2])[0].len() == 2
  let rows: List[Row] = []
  assert rows.push({id: 3, extra: {name: "x"}})[0].id == 3
}

proc entries(root, wanted: Path) [fs, error] -> Result[List[List[Str]]] {
  let _ = root
  let files = collect {
    for entry in fs.files(wanted, hidden: true)? {
      yield entry.path.name
    }
  }
  let all = collect {
    for entry in fs.walk(wanted)? {
      yield entry.path.name
    }
  }
  Ok([files, all])
}

test test_a_function_with_an_inferred_parameter_lists_files { |ctx|
  let root = test.temp_dir(ctx, name: "generic-files")?
  fp"{root}/a.txt".write("a")
  fp"{root}/.hidden".write("h")
  let found = entries(1, root)?
  assert found[0].len() == 2 and ".hidden" in found[0]
  assert "a.txt" in found[1]
}

test test_a_root_guard_binds_a_container_of_any { |ctx|
  let script = fp"{test.temp_dir(ctx, name: "root-guard")?}/guard.xsh"
  script.write("""type Holder = {a: Int, rows: List[Any]}
guard let items = codec.decode("json", "[1, 2]")?.require(List[Any]) else { exit 2 }
guard let fields = codec.decode("json", "{\\"a\\": 1, \\"rows\\": [1]}")?.require(Map[Any]) else { exit 3 }
guard let holder = codec.decode("json", "{\\"a\\": 1, \\"rows\\": [1]}")?.require(Holder) else { exit 4 }
print f"{items.len()} {fields.len()} {holder.rows.len()}"
""")
  assert (run.text $ctx.xsh_bin $script) == "2 2 1\n"
}
