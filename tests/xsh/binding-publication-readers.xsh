test test_stream_cleanup_observes_last_root_append { |ctx|
  for append in ["items = items.push(3)", "items = items.extend([3])", "items = items + [3]", "items += [3]"] {
    let output = test.expect(ctx, r"""var items: List[Int] = [1, 2]
stream gen() [io] -> Stream[Int] {
  defer { print f"cleanup {items.len()}" }
  yield 10
  yield 20
}
if true {
  let s = gen()
  for n in s {
    """ + append + "\n    break\n  }\n}\n", status: 0)?
    assert output.stdout == "cleanup 3\n", output.stdout
  }
}

test test_deferred_archive_pull_reads_and_writes_root { |ctx|
  let output = test.expect(ctx, r"""var items: List[Int] = [1, 2]
let zeros = bytes.from_ints([0 for _ in range(512)])?
stream chunks() [io] -> Stream[Bytes] {
  print f"pull {items.len()}"
  items += [4]
  for n in range(2) { yield zeros }
}
let s = chunks()
let root = fs.tempdir()?
if true {
  defer root.extract(s, p"out", .Tar)
  items += [3]
}
print f"final {items.len()}"
""", status: 0)?
  assert output.stdout == "pull 3\nfinal 4\n", output.stdout
}

test test_record_keys_survive_dynamic_import_reload { |ctx|
  let root = test.temp_dir(ctx, name: "record-owner")?
  let shared = fp"{root}/shared.xsh"
  let plugin = fp"{root}/plugin.xsh"
  let dependency = "##! Fixture.\n## Module record.\nexport pure make(n: Int) -> Any { "
  shared.write(dependency + "{foreign_dynamic_key: n} }\n")
  plugin.write("##! Fixture.\nuse shared\n## Build a record.\nexport pure make(n: Int) -> Any { shared.make(n) }\n")
  let output = test.expect(ctx, r"""type Plugin = module { export pure make(n: Int) -> Any }
proc read_record(n: Int) -> Any { module.load(Path(args[0]))?.require(Plugin)?.make(n) }
let old = read_record(1)
Path(args[1]).write(args[2])
let fresh = read_record(2)
print ${json.encode(old)?}
print ${json.encode(fresh)?}
""", status: 0, args: [plugin, shared, dependency + "{replacement_key: n} }\n"])?
  assert output.stdout == "{\"foreign_dynamic_key\":1}\n{\"replacement_key\":2}\n", output.stdout
}

test test_failed_extend_retains_bound_list { |ctx|
  test.expect(ctx, "var items: List[Int] = [1, 2]\nlet bad: Any = 7\nitems = items.extend(bad)\n",
    status: 2, stderr: ["check.dynamic-boundary"])?
  let output = test.expect(ctx, r"""var items: List[Int] = [1, 2]
let bad: Any = 7
let result = try {
  items = items.extend(bad.require(List[Int])?)
}
assert result is Err(_)
print f"retained {items.len()} {items[0]} {items[1]}"
""", status: 0)?
  assert output.stdout == "retained 2 1 2\n", output.stdout
}

test test_loop_condition_pulls_producer_before_compound_append { |ctx|
  let output = test.expect(ctx, r"""var items: List[Int] = [1]
let zeros = bytes.from_ints([0 for _ in range(1024)])?
stream chunks() [io] -> Stream[Bytes] {
  items += [44]
  yield zeros
}
let s = chunks()
var i = 0
while i == 0 or (i == 1 and archive.list(s, .Tar) is Ok(_)) {
  items += [i]
  i += 1
}
print ${json.encode(items)?}
""", status: 0)?
  assert output.stdout == "[1,0,44,1]\n", output.stdout
}

test test_deadline_unwind_cancels_a_started_producer_after_append { |ctx|
  let root = test.temp_dir(ctx, name: "deadline-unwind")?
  let ignore_term = r"""trap '' TERM; : > "$1"; exec sleep 5"""
  let output = test.expect(ctx, r"""var items: List[Int] = [1, 2]
stream rows() [io] -> Stream[Int] {
  defer { print f"cleanup {items.len()}" }
  yield 3
  yield 4
}
let ready_a = Path(args[0])
let ready_b = Path(args[1])
let script = args[2]
let result = within 200ms {
  let s = rows()
  for item in s {
    let a = spawn run sh -c $script sh $ready_a ?
    let b = spawn run sh -c $script sh $ready_b ?
    while ! (ready_a.exists()? and ready_b.exists()?) { time.sleep(1ms) }
    items += [item]
  }
}
assert result is Err(_)
print f"final {items.len()}"
""", status: 0, args: [fp"{root}/a", fp"{root}/b", ignore_term])?
  assert output.stdout == "cleanup 3\nfinal 3\n", output.stdout
}
