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

## Two archive producers expose stale reads on ab6584cab. Deferred extraction observed length 2
## and lost the producer append. The archive.list loop condition lost 44 and printed [1,0,1].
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

test test_append_suffix_observes_argument_writes_and_failure { |ctx|
  let result = test.expect(ctx, r"""var xs = [1]
proc grow() -> Int { xs += [2]; return 3 }
proc replace_list() -> Int { xs = [10]; return 4 }
proc failed() [error] -> Result[Int] { xs += [9]; error.fail("expected")?; return Ok(7) }
if true {
  xs = xs.push(grow())
  print ${json.encode(xs)?}
  xs = xs.push(replace_list())
  print ${json.encode(xs)?}
  let result = try { xs = xs.push(failed()?) }
  assert result is Err(_)
  print ${json.encode(xs)?}
}
""", status: 0)?
  assert result.stdout == "[1,3]\n[1,3,4]\n[1,3,4,9]\n", result.stdout
}

test test_self_extension_preserves_every_element_and_snapshot { |ctx|
  for update in ["xs += xs", "xs = xs.extend(xs)"] {
    test.expect(ctx, r"""var xs = [0, 1, 2, 3]
let before = xs
for i in range(12) {
""" + update + r"""
}
assert xs == [i % 4 for i in range(16384)]
assert before == [0, 1, 2, 3]
""", status: 0)?
  }
}

test test_worker_retains_root_list_while_parent_appends { |ctx|
  let dir = test.temp_dir(ctx, name: "overlap")?
  let plugin = fp"{dir}/factory.xsh"
  plugin.write(r"""##! A callback shared with a worker.
let secret = 17
pure read() -> Int { secret }
## Return the callback that reads the private binding.
export pure make() -> Pure { return read }
""")
  test.expect(ctx, r"""type Factory = module { export pure make() -> Pure }
var xs: List[Any] = []
xs += [module.load(Path(args[2]))?.require(Factory)?.make()]
for i in range(2) { xs += [i + 1] }
let before_worker = xs
let started = Path(args[0])
let release = Path(args[1])
proc wait_for(marker: Path) [fs, time, error] -> Result[Bool] {
  for i in range(500) {
    if marker.exists()? { return Ok(true) }
    time.sleep(10ms)
  }
  error.fail("worker handshake timed out")?
  Ok(false)
}
let work = [1, 2].to_queue()
var seen: List[Int] = []
for size in work |> par-map(jobs: 2) { |n|
  if n == 1 {
    started.write("started")
    assert wait_for(release)?
  } else {
    assert wait_for(started)?
  }
  assert xs.len() == 3
  assert xs[0].require(Pure)?.call().require(Int)? == 17
  assert xs[1].require(Int)? == 1 and xs[2].require(Int)? == 2
  xs.len()
} {
  if seen.len() == 0 {
    xs += [3]
    release.write("continue")
    assert xs.len() == 4
  }
  seen += [size]
}
assert before_worker.len() == 3
assert before_worker[0].require(Pure)?.call().require(Int)? == 17
assert xs.len() == 4 and xs[3].require(Int)? == 3
assert xs[0].require(Pure)?.call().require(Int)? == 17
assert seen == [3, 3]
""", status: 0, args: [fp"{dir}/started", fp"{dir}/release", plugin])?
}

test test_private_module_stream_preserves_suspended_root_namespace { |ctx|
  let dir = test.temp_dir(ctx, name: "private-stream")?
  let plugin = fp"{dir}/stream.xsh"
  plugin.write(r"""##! Stream and checked failure in a second program.
pure numbers(n: Int) -> List[Int] {
  var xs: List[Int] = []
  for i in range(n) { xs += [i] }
  xs
}
stream inner() -> Stream[Int] { yield numbers(3)[2] }
stream outer() -> Stream[Int] { for i in inner() { yield i } }
## Consume a private producer before a checked failure unwinds the caller.
export proc trigger() [error] -> Int {
  let rows = outer() |> collect()
  assert rows == [2]
  "bad".parse_int()?
}
""")
  let result = test.expect(ctx, r"""type Plugin = module { export proc trigger() [error] -> Int }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
var a = 1
var b = 2
pure captured() -> List[Int] { [a, b] }
if true {
  let r = try { plugin.trigger() }
  assert r is Err(_)
  assert captured() == [1, 2]
  a += 3
  assert [a, b] == [4, 2]
}
assert captured() == [4, 2]
""", args: [plugin], status: 0)?
  assert result.stderr == ""
}
