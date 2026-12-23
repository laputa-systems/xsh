const PLUGIN = """##! Plugin.
## Doubles the input.
export proc value(n: Int) [] -> Result[Int, Error] { Ok(n * 2) }
## Increments the input.
export proc plain(n: Int) [] -> Int { n + 1 }
"""

const MAIN = """type M = module {
  export proc value(n: Int) [] -> Result[Int, Error]
  export proc plain(n: Int) [] -> Int
}
type Holder = {plugin: M?}

proc in_proc(plugin: M?) -> Result[Int, Error] {
  let r = plugin?.value(4) ?? Ok(-1)
  r
}

proc typed(plugin: M?) -> Int {
  let r: Result[Int, Error] = plugin?.value(5) ?? Ok(-2)
  r?
}

proc plain_value(plugin: M?) -> Int { plugin?.plain(4) ?? -3 }

proc bare(plugin: M?) -> Int {
  let r = plugin?.value(6)
  if r == null { -4 } else { r? }
}

proc nested(holder: Holder?) -> Int {
  let r = holder?.plugin?.value(7) ?? Ok(-5)
  r?
}

let loaded: M? = module.load(Path(args[0]))?.require(M)?
let absent: M? = null
var mutable: M? = module.load(Path(args[0]))?.require(M)?
let top = loaded?.value(4) ?? Ok(-1)
let top_absent = absent?.value(4) ?? Ok(-1)
let top_var = mutable?.value(4) ?? Ok(-1)
mutable = null
let top_cleared = mutable?.value(4) ?? Ok(-1)
print "\${top?} \${top_absent?} \${top_var?} \${top_cleared?}"
print "\${in_proc(loaded)?} \${in_proc(absent)?}"
print "\${typed(loaded)} \${typed(absent)}"
print "\${plain_value(loaded)} \${plain_value(absent)}"
print "\${bare(loaded)} \${bare(absent)}"
print "\${nested(Holder(plugin: loaded))} \${nested(Holder(plugin: absent))} \${nested(null)}"
"""

test test_optional_module_call_selects_the_present_or_fallback_result { |ctx|
  let root = test.temp_dir(ctx, name: "optional-module-call")?
  let plugin_path = fp"{root}/plugin.xsh"
  plugin_path.write(PLUGIN)
  let output = test.expect(ctx, MAIN, status: 0, args: [plugin_path], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "8 -1 8 -1\n8 -1\n10 -2\n5 -3\n12 -4\n14 -5 -5\n", output.stdout
}

test test_optional_module_field_keeps_mutations_and_snapshots_in_driver_blocks { |ctx|
  let root = test.temp_dir(ctx, name: "optional-module-field-mutations")?
  fp"{root}/plugin.xsh".write(PLUGIN)
  let output = test.expect(ctx, r"""use plugin
type M = module { export proc plain(n: Int) [] -> Int }
type Holder = {plugin: M?, note: Str}
let exact: M = plugin
if args.len() == 0 {
  var holder: Holder = {plugin: exact, note: "initial"}
  let before = holder
  holder.note = "changed"
  print ${holder.plugin?.plain(4) ?? -1}
  holder.plugin = null
  print ${before.plugin?.plain(4) ?? -1} ${holder.plugin?.plain(4) ?? -1}
  let cleared = holder
  holder.plugin = exact
  print ${cleared.plugin?.plain(4) ?? -1} ${holder.plugin?.plain(4) ?? -1}
}
""", status: 0, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "5\n5 -1\n-1 5\n", output.stdout
  assert output.stderr == "", output.stderr

  let wrong = test.expect(ctx, r"""use plugin
type M = module { export proc plain(n: Str) [] -> Int }
type Holder = {plugin: M?}
if args.len() == 0 {
  var holder: Holder = {plugin: null}
  holder.plugin = plugin
  print ${holder.plugin?.plain("4") ?? -1}
}
""", status: 2, stderr: ["[check.type-mismatch]", "expected Module?, found Module"], env: {XSH_MODULE_PATH: root})?
  assert wrong.stdout == "", wrong.stdout
  assert "compact.indexed-build" not in wrong.stderr, wrong.stderr
}
