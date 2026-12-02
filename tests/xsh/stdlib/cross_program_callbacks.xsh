test test_module_callback_keeps_caller_owner { |ctx|
  let root = test.temp_dir(ctx, name: "cross-program-callback")?
  let plugin = fp"{root}/relay.xsh"
  fp"{root}/helper.xsh".write(r"""##! Imported callback.
## Reports its argument.
export proc report(value: Str) [io] -> Str { print "imported"; return value + "-imported" }
""")
  plugin.write(r"""##! Relay with a same-named local function.
type Report = proc(value: Str) [io] -> Str
type Callback = {run: Report}
proc report(value: Str) [io] -> Str { print "wrong owner"; return value }
proc relay(callback, value) [io] {
  if value == "unused" { report(value) } else { callback(value) }
}
proc nested(callback: Callback, value: Str) [io] { let handler = callback.run; handler(value) }
## Exposes the relay.
export let callbacks = {run: relay, nested: nested}
""")
  let output = test.expect(ctx, r"""use helper
type Report = proc(value: Str) [io] -> Str
type Callback = {run: Report}
type Callbacks = {run: proc(callback: Report, value: Str) [io] -> Result[Str, Error], nested: proc(callback: Callback, value: Str) [io] -> Result[Str, Error]}
type Plugin = module { export let callbacks: Callbacks }
let suffix = "-caller"
proc report(value: Str) [io] -> Str { print "caller"; return value + suffix }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let value = plugin.callbacks.run(report, "reported")?
print $value
let nested = plugin.callbacks.nested({run: report}, "nested")?
print $nested
let imported = plugin.callbacks.run(helper.report, "qualified")?
print $imported
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "caller\nreported-caller\ncaller\nnested-caller\nimported\nqualified-imported\n", output.stdout
}

test test_module_returned_callback_keeps_callee_owner { |ctx|
  let root = test.temp_dir(ctx, name: "returned-callback-owner")?
  let plugin = fp"{root}/factory.xsh"
  plugin.write(r"""##! Callback factory.
let suffix = "-module"
pure report(value: Str) -> Str { value + suffix }
## Returns a callback.
export pure make() -> Pure { return report }
## Checks the returned callback's declaration identity.
export pure same(callback: Pure) -> Bool { callback == report }
""")
  let output = test.expect(ctx, r"""type Plugin = module { export pure make() -> Pure; export pure same(callback: Pure) -> Bool }
pure report(value: Str) -> Str { value + "-wrong" }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let callback = plugin.make()
let cached = utils.cache(plugin.make, []).require(Pure)?
assert callback == cached
assert plugin.same(callback)
print ${callback.call("returned").require(Str)?}
Path(args[0]).write(args[1])?
let reloaded = module.load(Path(args[0]))?.require(Plugin)?
let new_callback = reloaded.make()
assert callback != new_callback
assert ! reloaded.same(callback)
assert reloaded.same(new_callback)
print ${callback.call("old").require(Str)?} ${new_callback.call("new").require(Str)?}
print ${cached.call("cached").require(Str)?}
""", status: 0, args: [plugin, r"""##! Reloaded callback factory.
let suffix = "-new"
pure report(value: Str) -> Str { value + suffix }
## Returns a callback.
export pure make() -> Pure { return report }
## Checks the returned callback's declaration identity.
export pure same(callback: Pure) -> Bool { callback == report }
"""], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "returned-module\nold-module new-new\ncached-module\n", output.stdout
}

test test_module_returned_callback_rejects_wrong_argument { |ctx|
  let root = test.temp_dir(ctx, name: "returned-callback-wrong-argument")?
  let plugin = fp"{root}/factory.xsh"
  plugin.write(r"""##! Callback factory.
pure report(value: Str) -> Str { value }
## Returns a callback.
export pure make() -> Pure { return report }
""")
  let output = test.expect(ctx, r"""type Plugin = module { export pure make() -> Pure }
let callback = module.load(Path(args[0]))?.require(Plugin)?.make()
print ${callback.call(3).require(Str)?}
""", status: 3, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert "type-error" in output.stderr, output.stderr
}

test test_stream_callback_keeps_producer_owner_lazily { |ctx|
  let root = test.temp_dir(ctx, name: "stream-callback-owner")?
  let plugin = fp"{root}/consumer.xsh"
  plugin.write(r"""##! Callback consumer.
pure report(value: Str) -> Str { value + "-wrong" }
## Consumes one callback.
export proc consume(callbacks: Stream[Pure]) -> Str {
  for callback in callbacks { return callback.call("stream").require(Str)? }
  return "empty"
}
""")
  let output = test.expect(ctx, r"""type Plugin = module { export proc consume(callbacks: Stream[Pure]) -> Str }
pure report(value: Str) -> Str { value + "-caller" }
stream callbacks() [io] -> Stream[Pure] { print "pulled"; yield report }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let source = callbacks()
print "before"
print ${plugin.consume(source)}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "before\npulled\nstream-caller\n", output.stdout
}

test test_same_program_stream_callbacks_keep_identity { |ctx|
  let output = test.expect(ctx, r"""pure report(value: Str) -> Str { value + "-local" }
stream callbacks() -> Stream[Pure] { yield report }
let values = callbacks().collect()
let callback = values[0]
assert callback == report
print ${callback.call("same").require(Str)?}
""", status: 0)?
  assert output.stdout == "same-local\n", output.stdout
}

test test_module_initializer_collects_own_callbacks { |ctx|
  let root = test.temp_dir(ctx, name: "module-local-stream")?
  let plugin = fp"{root}/local.xsh"
  plugin.write(r"""##! Local callback collection.
pure report(value: Str) -> Str { value + "-local" }
stream callbacks() -> Stream[Pure] { yield report }
let stored = callbacks().collect()
## Returns the stored callback.
export pure make() -> Pure { return stored[0] }
""")
  let output = test.expect(ctx, r"""type Plugin = module { export pure make() -> Pure }
let callback = module.load(Path(args[0]))?.require(Plugin)?.make()
print ${callback.call("same").require(Str)?}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "same-local\n", output.stdout
}

test test_stored_forwarded_callback_keeps_owner_after_reload { |ctx|
  let root = test.temp_dir(ctx, name: "stored-forwarded-callback")?
  let helper = fp"{root}/helper.xsh"
  let plugin = fp"{root}/plugin.xsh"
  helper.write(r"""##! Callback relay.
## Returns a callback.
export pure pass(callback: Pure) -> Pure { callback }
""")
  let source = r"""##! Stores its callback after forwarding it through another module.
type Helper = module { export pure pass(callback: Pure) -> Pure }
let suffix = "-old"
pure report(value: Str) -> Str { value + suffix }
let helper = module.load(p"HELPER_PATH")?.require(Helper)?
let stored = helper.pass(report)
## Returns the stored callback.
export pure make() -> Pure { return stored }
""".replace("HELPER_PATH", with: f"{helper}")
  plugin.write(source)
  let output = test.expect(ctx, r"""type Plugin = module { export pure make() -> Pure }
let plugin_path = Path(args[0])
let old = module.load(plugin_path)?.require(Plugin)?.make()
plugin_path.write(args[1])?
let new = module.load(plugin_path)?.require(Plugin)?.make()
assert old != new
print ${old.call("first").require(Str)?} ${new.call("second").require(Str)?}
""", status: 0, args: [plugin, source.replace("-old", with: "-new")], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "first-old second-new\n", output.stdout
}
