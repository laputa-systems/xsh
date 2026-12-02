test test_propagated_callback_error_keeps_owner_after_reload { |ctx|
  let root = test.temp_dir(ctx, name: "callback-error-owner")?
  fp"{root}/shared.xsh".write(r"""##! Shared failure.
## Carries a callback.
export error Failure = Broken(callback: Pure)
""")
  let plugin = fp"{root}/plugin.xsh"
  let source = r"""##! Propagates a callback in an error.
use shared
let suffix = "-old"
pure report(value: Str) -> Str { value + suffix }
## Raises a typed error.
export proc fail() -> Str { Err(shared.Failure.Broken(callback: report))? }
"""
  plugin.write(source)
  let output = test.expect(ctx, r"""use shared
type Plugin = module { export proc fail() -> Str }
pure report(value: Str) -> Str { value + "-wrong" }
let plugin_path = Path(args[0])
let old_result = try { module.load(plugin_path)?.require(Plugin)?.fail() }
let old = match old_result {
  Err(shared.Failure.Broken {callback}) => callback
  else => report
}
plugin_path.write(args[1])?
let new_result = try { module.load(plugin_path)?.require(Plugin)?.fail() }
let new = match new_result {
  Err(shared.Failure.Broken {callback}) => callback
  else => report
}
assert old != new
print ${old.call("first").require(Str)?} ${new.call("second").require(Str)?}
""", status: 0, args: [plugin, source.replace("-old", with: "-new")], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "first-old second-new\n", output.stdout
}

test test_stage_pulls_callback_with_consumer_owner { |ctx|
  let root = test.temp_dir(ctx, name: "stage-callback-owner")?
  let plugin = fp"{root}/consumer.xsh"
  plugin.write(r"""##! Stream callback consumer.
pure report(value: Str) -> Str { value + "-wrong" }
## Pulls a callback via a stage.
export proc consume(callbacks: Stream[Pure]) -> Str {
  let items = callbacks |> map { |callback| callback.call("stage").require(Str)? } |> collect()
  return items[0]
}
""")
  let output = test.expect(ctx, r"""type Plugin = module { export proc consume(callbacks: Stream[Pure]) -> Str }
pure report(value: Str) -> Str { value + "-caller" }
stream callbacks() -> Stream[Pure] { yield report }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
print ${plugin.consume(callbacks())}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "stage-caller\n", output.stdout
}

test test_producer_error_callback_keeps_producer_owner { |ctx|
  let root = test.temp_dir(ctx, name: "producer-error-callback")?
  fp"{root}/shared.xsh".write(r"""##! Shared failure.
## Carries a callback.
export error Failure = Broken(callback: Pure)
""")
  let plugin = fp"{root}/consumer.xsh"
  plugin.write(r"""##! Catches a stream failure.
use shared
pure report(value: Str) -> Str { value + "-wrong" }
## Consumes a failing stream.
export proc consume(items: Stream[Str]) -> Str {
  let result = try { for item in items { print $item } }
  match result {
    Err(shared.Failure.Broken {callback}) => callback.call("caught").require(Str)?
    else => "missing"
  }
}
""")
  let output = test.expect(ctx, r"""use shared
type Plugin = module { export proc consume(items: Stream[Str]) -> Str }
pure report(value: Str) -> Str { value + "-caller" }
stream items() -> Stream[Str] { Err(shared.Failure.Broken(callback: report))?; yield "never" }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
print ${plugin.consume(items())}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "caught-caller\n", output.stdout
}

test test_propagated_callback_error_rejects_wrong_argument { |ctx|
  let root = test.temp_dir(ctx, name: "callback-error-argument")?
  fp"{root}/shared.xsh".write(r"""##! Shared failure.
## Carries a callback.
export error Failure = Broken(callback: Pure)
""")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Propagates a callback in an error.
use shared
pure report(value: Str) -> Str { value }
## Raises a typed error.
export proc fail() -> Str { Err(shared.Failure.Broken(callback: report))? }
""")
  let output = test.expect(ctx, r"""use shared
type Plugin = module { export proc fail() -> Str }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let result = try { plugin.fail() }
match result {
  Err(shared.Failure.Broken {callback}) => print ${callback.call(3).require(Str)?}
  else => print "missing"
}
""", status: 3, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert "type-error" in output.stderr, output.stderr
}

test test_cancelled_producer_error_callback_keeps_producer_owner { |ctx|
  let root = test.temp_dir(ctx, name: "cancelled-producer-error")?
  fp"{root}/shared.xsh".write(r"""##! Shared failure.
## Carries a callback.
export error Failure = Broken(callback: Pure)
""")
  let plugin = fp"{root}/consumer.xsh"
  plugin.write(r"""##! Catches stream cancellation failures.
use shared
pure report(value: Str) -> Str { value + "-wrong" }
## Consumes one item.
export proc consume(items: Stream[Str]) -> Str {
  let result = try { let ignored = items |> take(1) |> collect() }
  match result {
    Err(shared.Failure.Broken {callback}) => callback.call("caught").require(Str)?
    else => "missing"
  }
}
""")
  let output = test.expect(ctx, r"""use shared
type Plugin = module { export proc consume(items: Stream[Str]) -> Str }
pure report(value: Str) -> Str { value + "-caller" }
proc cleanup() -> Result[Unit, Error] { Err(shared.Failure.Broken(callback: report)) }
stream items() -> Stream[Str] { defer cleanup()?; yield "one"; yield "two" }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
print ${plugin.consume(items())}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "caught-caller\n", output.stdout
}

test test_same_program_cancelled_error_callback_keeps_identity { |ctx|
  let output = test.expect(ctx, r"""error Failure = Broken(callback: Pure)
pure report(value: Str) -> Str { value + "-local" }
proc cleanup() -> Result[Unit, Error] { Err(Failure.Broken(callback: report)) }
stream items() -> Stream[Str] { defer cleanup()?; yield "one"; yield "two" }
let result = try { let ignored = items() |> take(1) |> collect() }
match result {
  Err(Failure.Broken {callback}) => {
    assert callback == report
    print ${callback.call("same").require(Str)?}
  }
  else => print "missing"
}
""", status: 0)?
  assert output.stdout == "same-local\n", output.stdout
}
