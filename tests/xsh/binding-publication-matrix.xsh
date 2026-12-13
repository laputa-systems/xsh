const UPDATES = ["items = items.push(30)", "items = items.extend([30])", "items = items + [30]", "items += [30]"]

const PRELUDE = r"""var items: List[Int] = [10, 20]
pure read_items() -> Str { f"{items.len()}:{items[items.len() - 1]}" }
proc show() [io] { print ${read_items()} }
stream rows() [io, error] -> Stream[Int] {
  defer { show() }
  yield 1
  yield 2
}
"""

type Observation = {name: Str, source: Str}
const READERS: List[Observation] = [
  {name: "procedure", source: r"""if true {
UPDATE
show()
}"""},
  {name: "closure", source: r"""if true {
UPDATE
let labels = [0] |> map { |n| f"{items.len() + n}:{items[2]}" }
print ${labels[0]}
}"""},
  {name: "callback", source: r"""let callback = read_items
if true {
UPDATE
print ${callback()}
}"""},
  {name: "pull", source: r"""stream labels() [] -> Stream[Str] { yield read_items() }
if true {
let s = labels()
UPDATE
for label in s { print $label }
}"""},
  {name: "cancel", source: r"""if true {
let s = rows()
for item in s {
UPDATE
break
}
}"""},
  {name: "unwind", source: r"""let caught = try {
for item in rows() {
UPDATE
error.fail("expected")?
}
}
assert caught is Err(_)"""},
  {name: "defer-block", source: r"""if true {
defer { show() }
UPDATE
}"""},
  {name: "defer-expression", source: r"""if true {
defer show()
UPDATE
}"""},
  {name: "errdefer-block", source: r"""let caught = try {
errdefer { show() }
UPDATE
error.fail("expected")?
}
assert caught is Err(_)"""},
  {name: "errdefer-expression", source: r"""let caught = try {
errdefer show()
UPDATE
error.fail("expected")?
}
assert caught is Err(_)"""},
  {name: "deadline", source: r"""let result = within 100ms {
defer show()
UPDATE
time.sleep(5s)
1
}
assert result is Err(_)"""},
  {name: "worker", source: r"""if true {
UPDATE
let labels = [1, 2] |> par-map(jobs: 2) { |n| f"{items.len()}:{items[2]}" }
assert labels[0] == labels[1]
print ${labels[0]}
}"""},
  {name: "module", source: r"""type Plugin = module { export pure inspect(f: pure() -> Str) -> Str }
if true {
UPDATE
let plug = module.load(p"PLUGIN")?.require(Plugin)?
print ${plug.inspect(read_items)}
}"""},
  {name: "archive", source: r"""stream chunks() [io, error] -> Stream[Bytes] {
  show()
  yield bytes.from_ints([0 for _ in range(1024)])? }
if true {
let s = chunks()
UPDATE
let result = archive.list(s, .Tar)
assert result is Ok(_)
}"""},
  {name: "digest-stream", source: r"""stream chunks() [io] -> Stream[Bytes] {
  let label = read_items()
  items += [40]
  print $label
  yield bytes.from_text(label)
}
if true {
let input = chunks()
UPDATE
let digest = hash.digest_stream(input, "sha256")?
assert digest.hex() == hash.sha256(b"3:30").hex()
assert items == [10, 20, 30, 40]
}"""},
  {name: "root-read-chunks", source: r"""pure filename() -> Path { fp"row-{items.len()}-{items[items.len() - 1]}" }
let root = fs.tempdir()?
root.write(p"row-3-30", b"3:30")?
if true {
UPDATE
let input = root.read_chunks(filename().require(RelPath)?)?
for chunk in input {
  let label = read_items()
  assert chunk == bytes.from_text(label)
  print $label
}
}"""},
  {name: "extract", source: r"""stream chunks() [io, error] -> Stream[Bytes] {
  show()
  yield bytes.from_ints([0 for _ in range(1024)])? }
let root = fs.tempdir()?
let s = chunks()
if true {
UPDATE
root.extract(s, p"out", .Tar)
}"""},
  {name: "formatted", source: r"""if true {
UPDATE
print f"{items.len()}:{items[2]}"
}"""},
  {name: "signal", source: r"""if true {
UPDATE
}
on USR1 [process, io, error] {
show()
exit 0
}
items += [40]
run sh -c r"kill -USR1 $PPID; sleep 1"
"""},
]

test test_published_list_readers_in_plain_profile_and_trace { |ctx|
  test.timeout(ctx, 600s)
  let root = test.temp_dir(ctx, name: "readers")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("##! Reader fixture.\n## Invoke the caller's reader.\nexport pure inspect(f: pure() -> Str) -> Str { f() }\n")
  for reader in READERS {
    for update in UPDATES {
      let script = fp"{root}/{reader.name}.xsh"
      script.write(PRELUDE + reader.source.replace("UPDATE", with: update).replace("PLUGIN", with: plugin.display()) + "\n")
      let plain = run.capture --text "xsh" $script
      assert plain.status.exited_with(0), f"{reader.name}, {update}: {plain.stderr}"
      assert plain.stdout == "3:30\n", f"{reader.name}, {update}: {plain.stdout}"
      let profile = run.capture --text "xsht" "profile" "--quiet" $script
      assert profile.status.exited_with(0), f"profile {reader.name}, {update}: {profile.stderr}"
      assert profile.stdout == plain.stdout, f"profile {reader.name}, {update}: {profile.stdout}"
      assert profile.stderr == plain.stderr, f"profile {reader.name}, {update}: {profile.stderr}"
      let trace = run.capture --text "xsht" "trace" "--raw" "--trace-file" fp"{root}/trace" $script
      assert trace.status.exited_with(0), f"trace {reader.name}, {update}: {trace.stderr}"
      assert trace.stdout == plain.stdout, f"trace {reader.name}, {update}: {trace.stdout}"
      assert trace.stderr == plain.stderr, f"trace {reader.name}, {update}: {trace.stderr}"
    }
  }
}
