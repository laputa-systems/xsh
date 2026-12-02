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
