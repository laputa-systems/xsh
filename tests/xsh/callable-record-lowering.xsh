const prelude = r"""type Call = {name: Str}
type Handler = proc(call: Call) [io, error] -> Result[Str, Error]
type Watch = proc(uri: Str) [io, error] -> Result[Unit, Error]
type Complete = proc(value: Str) [io, error] -> Result[List[Str], Error]
type Tool = {name: Str, handler: Handler, complete: Complete? = null}
type Server = {tools: List[Tool] = [], watch: Watch? = null}
proc echo(call: Call) -> Result[Str, Error] { Ok(call.name) }
proc finish(value: Str) -> Result[List[Str], Error] { Ok([value]) }
proc see(uri: Str) -> Result[Unit, Error] { print f"saw {uri}" }
"""

proc expect_lines(ctx: TestContext, source: Str, lines: List[Str]) [fs, process, error] {
  let result = test.run_xsh(ctx, prelude + source)?
  assert result.status == 0, source + result.stderr
  assert result.stdout.lines() == lines, source
}

test test_omitted_callable_list_field_uses_its_default { |ctx|
  expect_lines(
    ctx,
    r"""proc count(server: Server) -> Int { server.tools.len() }
let server = Server()
print ${count(server)} ${server.watch == null}
""",
    ["0 true"],
  )
  expect_lines(
    ctx,
    r"""type Slots = {name: Str, handlers: List[Handler?] = [null, null], by_name: Map[Handler] = {}}
let name = "a" + "b"
let empty = Slots(name:)
let filled = Slots(name:, handlers: [echo, null, echo], by_name: {echo: echo})
print ${empty.handlers.len()} ${empty.by_name.len()}
print ${filled.handlers.len()} ${filled.by_name.len()}
""",
    ["2 0", "3 1"],
  )
}

test test_open_constant_fields_inside_list_records { |ctx|
  expect_lines(
    ctx,
    r"""type Plain = {name: Str, more: Map[Any], rest: List[Any]}
let first = Plain(name: "a", more: {size: 1}, rest: [])
let plain = [first, Plain(name: "b", more: {size: 1, kind: "x"}, rest: [1, "y"])]
print ${plain.len()} ${plain[1].more.len()} ${plain[1].rest.len()}
""",
    ["2 2 2"],
  )
}

test test_top_level_callable_record_with_open_data_keeps_its_type { |ctx|
  expect_lines(
    ctx,
    r"""type Open = {name: Str, handler: Handler, more: Map[Any]}
type Host = {tools: List[Open]}
proc call(host: Host, name: Str) [io, error] -> Result[Str, Error] {
  for tool in host.tools {
    if tool.name == name {
      let handler = tool.handler
      return handler(Call(name:))
    }
  }
  Ok("none")
}
let tool = Open(name: "a", handler: echo, more: {size: 1})
let host = Host(tools: [tool, Open(name: "b", handler: echo, more: {})])
print ${tool.name} ${host.tools.len()}
print (call(host, "a")?)
let called = ["a", "b", "c"] |> par-map(jobs: 2) { |name| call(host, name)? } |> collect
print ${called.join(",")}
""",
    ["a 2", "a", "a,b,none"],
  )
}

test test_null_callable_field_beside_evaluated_arguments { |ctx|
  expect_lines(
    ctx,
    r"""type Entry = {name: Str, handler: Handler, complete: Complete?, more: Map[Any]}
type Registry = {name: Str, entries: List[Entry], watch: Watch?}
proc answer(registry: Registry) [io, error] -> Result[Str, Error] {
  for entry in registry.entries {
    if entry.complete == null {
      let handler = entry.handler
      return handler(Call(name: entry.name))
    }
  }
  Ok("none")
}
let registry = Registry(name: "r", entries: [Entry(name: "a", handler: echo, complete: null, more: {})], watch: null)
print (answer(registry)?)
""",
    ["a"],
  )
}

test test_callable_record_fallback_may_return { |ctx|
  expect_lines(
    ctx,
    r"""proc find(tools: Map[Tool], name: Str) [io, error] -> Result[Str, Error] {
  let tool = tools.get(name) ?? { |_| return Ok("none") }
  let handler = tool.handler
  handler(Call(name:))
}
var tools: Map[Tool] = {}
tools["a"] = Tool(name: "a", handler: echo)
print (find(tools, "a")?)
print (find(tools, "b")?)
""",
    ["a", "none"],
  )
}

test test_imported_proc_with_fewer_effects_fills_a_callable_field { |ctx|
  let modules = test.temp_dir(ctx, name: "callable-record-effects")?
  fp"{modules}/contract.xsh".write("""##! Callable contract.
## Sizes text and may read the clock or environment.
export type Size = proc(text: Str) [env, time, error] -> Result[Int, Error]
""")
  fp"{modules}/sizes.xsh".write("""##! Implementations.
## Declares fewer effects than the contract.
export proc few(text: Str) [env, error] -> Result[Int, Error] { Ok(text.byte_len()) }
## Declares an effect the contract does not allow.
export proc many(text: Str) [env, net, error] -> Result[Int, Error] { Ok(text.byte_len()) }
""")
  let source = r"""use contract
use sizes
type World = {size: contract.Size}
let world = World(size: sizes.few)
print f"{world.size("abc")?}"
"""
  let accepted = test.run_xsh(ctx, source, env: {XSH_MODULE_PATH: modules})?
  assert accepted.status == 0, accepted.stderr
  assert accepted.stdout == "3\n"

  let rejected = test.run_xsh(ctx, source.replace("sizes.few", with: "sizes.many"), env: {XSH_MODULE_PATH: modules})?
  assert rejected.status == 2
  assert rejected.stdout == ""
  assert "err[check.callable-mismatch]" in rejected.stderr, rejected.stderr
}

test test_pipeline_item_compares_an_optional_callable_field { |ctx|
  expect_lines(
    ctx,
    r"""let server = Server(tools: [Tool(name: "a", handler: echo, complete: finish), Tool(name: "b", handler: echo)])
print ${server.tools |> any .complete != null} ${server.tools |> all .complete != null}
let chosen = server.tools |> where .complete != null |> collect
print ${chosen.len()} ${chosen[0].name}
proc completes(server: Server) -> Bool { server.tools |> any .complete != null }
print ${completes(server)} ${completes(Server())}
""",
    ["true false", "1 a", "true false"],
  )
}

test test_callable_records_are_used_from_top_level_statements { |ctx|
  expect_lines(
    ctx,
    r"""proc names(server: Server) -> List[Str] { [tool.name for tool in server.tools] }
let server = Server(tools: [Tool(name: "a", handler: echo), Tool(name: "b", handler: echo)], watch: see)
print ${server.tools.len()} ${names(server).join(",")}
for tool in server.tools {
  let handler = tool.handler
  print (handler(Call(name: tool.name))?)
}
let sizes = ["x", "y"] |> par-map(jobs: 2) { |_| names(server).len() } |> collect
print ${sizes.len()}
""",
    ["2 a,b", "a", "b", "2"],
  )
}

test test_optional_callable_fields_compare_and_bind_inline { |ctx|
  expect_lines(
    ctx,
    r"""type Gate = {name: Str, watch: Watch? = null}
type Holder = {gate: Gate}
proc notify(holder: Holder) [io, error] -> Result[Unit, Error] {
  if holder.gate.watch != null { print "watched" }
  if let watch = holder.gate.watch { watch("inner")? } else { print "unwatched" }
}
let watched = Gate(name: "g", watch: see)
if watched.watch != null { print "top" }
if let watch = watched.watch { watch("top")? }
notify(Holder(gate: watched))?
notify(Holder(gate: Gate(name: "g")))?
""",
    ["top", "saw top", "watched", "saw inner", "unwatched"],
  )
}

test test_optional_resource_fields_bind_inline { |ctx|
  expect_lines(
    ctx,
    r"""type Connection = {name: Str, child: ProcessHandle?, root: FsRoot?}
proc stop(connection: Connection) [process, fs, io, error] -> Result[Unit, Error] {
  if let child = connection.child {
    let status = wait child ?
    print ${status.exited_with(0)}
  } else { print "no child" }
  if let root = connection.root { print (root.read_text(p"marker")?) }
}
proc start() [process, fs, io, error] -> Result[Unit, Error] {
  let child = spawn run true ?
  stop(Connection(name: "child", child:, root: null))?
}
start()?
let root = fs.tempdir()?
root.write(p"marker", "kept")?
let held = Connection(name: "root", child: null, root:)
if held.child == null { print "top" }
if let found = held.root { print (found.read_text(p"marker")?) }
stop(held)?
root.close()?
""",
    ["true", "top", "kept", "no child", "kept"],
  )
}
