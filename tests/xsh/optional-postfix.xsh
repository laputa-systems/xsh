error OptionalPostfixError = Failed : InvalidData

type OptionalPostfixServer = {host: Str?}

type OptionalPostfixConfig = {server: OptionalPostfixServer?}

type OptionalPostfixObservation = {target: Path?, state: Str}

proc optional_postfix_observation(present: Bool) [] -> OptionalPostfixObservation {
  return {target: p"/dev/example", state: "observed"} when present

  {target: null, state: "observed"}
}

test test_optional_record_return_field_alias_preserves_receiver_type {
  for present in [true, false] {
    let source = optional_postfix_observation(present)
    let target = source.target
    let displayed = target?.display() ?? ""
    assert displayed == (if present { "/dev/example" } else { "" })
  }
}

test test_optional_method_skips_arguments_and_preserves_fallback {
  let absent: Str? = null
  assert (absent?.trim() ?? "default") == "default"
  assert (absent?.replace("x", with: "y") ?? "default") == "default"
  let present: Str? = "  label  "
  assert (present?.trim() ?? "default") == "label"
}

test test_optional_index_and_slice {
  let absent: List[Int]? = null
  assert (absent?[0] ?? -1) == -1
  assert (absent?[0..2] ?? []) == []
  let present: List[Int]? = [1, 2, 3]
  assert (present?[1] ?? -1) == 2
  assert (present?[1..] ?? []) == [2, 3]
  let text: Str? = "αβγ"
  assert (text?[1..2] ?? "") == "β"
}

test test_optional_postfix_evaluation_order { |ctx|
  let output = test.run_script(
    ctx,
    """
proc absent() [io] -> Str? { print "receiver"; return null }
proc present() [io] -> Str? { print "present"; return "x" }
proc argument() [io] -> Str { print "argument"; return "x" }
proc bound(value: Int) [io] -> Int { print $value; return value }
proc values() [io] -> List[Int]? { print "list"; return [1, 2, 3] }
print (absent()?.replace(from: argument(), with: argument()) ?? "absent")
print (present()?.replace(from: argument(), with: argument()) ?? "absent")
let empty: List[Int]? = null
print (empty?[bound(0)] ?? -1)
let skipped = (empty?[bound(0)..bound(2)] ?? []).len()
print $skipped
let reached = (values()?[bound(1)..bound(3)] ?? []).len()
print $reached
""",
    [],
    {},
    b"",
    "optional-order.xsh",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """receiver
absent
present
argument
argument
x
-1
0
list
1
3
2
"""
}

test test_optional_erased_callable_hops_execute_the_receiver { |ctx|
  let output = test.expect(ctx, r"""
pure first() -> Int { 7 }
proc effectful() [] -> Int { 9 }
pure selected(handles: List[Pure]) -> Result[Any] { Ok(handles.get(0)?.call()) }
proc selected_proc(handles: List[Proc]) -> Result[Any] { Ok(handles.get(0)?.call()?) }
pure nullable(handle: Pure?) -> Any? { handle?.call() }
var calls = 0
proc produce() [] -> Result[Pure] { calls += 1; return first }
print (selected([first])?.require(Int)?)
print (selected_proc([effectful])?.require(Int)?)
print ((nullable(first) ?? 0).require(Int)?)
assert selected([]) is Err(_)
assert nullable(null) == null
assert produce()?.call() == 7
assert calls == 1
""", status: 0)?
  assert output.stdout == "7\n9\n7\n"
}

test test_optional_result_layers_and_outer_propagation {
  let present: Str? = "42"
  let absent: Str? = null
  assert (present?.parse_int() ?? Ok(0))? == 42
  assert (absent?.parse_int() ?? Ok(0))? == 0
  let bad: Str? = "bad"
  test.error_kind(bad?.parse_int() ?? Ok(0), "parse-int")
  let wrapped = Ok([3, 4, 5])
  assert wrapped?[1] == 4
  assert wrapped?[1..] == [4, 5]
  let nested: Result[Str?] = Ok(" label ")
  assert ((nested?)?.trim() ?? "default") == "label"
}

test test_optional_non_null_errors_and_explicit_hops { |ctx|
  let empty = test.run_script(
    ctx,
    """let values: List[Int]? = []
let item = values?[0] ?? 0
print $item
""",
    [],
    {},
    b"",
    "optional-empty.xsh",
  )?
  assert ! empty.success
  {
    let assertion_condition = "index" in empty.stderr
    let assertion_message = empty.stderr
    assert assertion_condition, assertion_message
  }
  let any = test.run_script(
    ctx,
    """let value: Any = null
print value?.trim()
""",
    [],
    {},
    b"",
    "optional-any.xsh",
  )?
  assert ! any.success
  {
    let assertion_condition = "check.dynamic-boundary" in any.stderr
    let assertion_message = any.stderr
    assert assertion_condition, assertion_message
  }
  let mixed = test.run_script(
    ctx,
    """let value: Str? = null
let wrapped = value?.parse_int()
print wrapped?
""",
    [],
    {},
    b"",
    "optional-mixed.xsh",
  )?
  assert ! mixed.success
  {
    let assertion_condition = "check.try-result" in mixed.stderr
    let assertion_message = mixed.stderr
    assert assertion_condition, assertion_message
  }
}

test test_optional_postfix_requires_explicit_hops_error_effects_and_bool_values { |ctx|
  let ordinary_hop = test.run_script(
    ctx,
    r"""type Server = {host: Str?}
type Config = {server: Server?}
let config: Config? = {server: {host: "label"}}
print (config?.server.host ?? "default")
""",
  )?
  assert ! ordinary_hop.success, ordinary_hop.stderr
  assert "check.field-access" in ordinary_hop.stderr
  let restricted = test.run_script(
    ctx,
    r"""proc first(values: Result[List[Int]]) [] -> Int {
  return values?[0]
}
""",
  )?
  assert ! restricted.success, restricted.stderr
  assert "check.effect-violation" in restricted.stderr
  let statement = test.expect(
    ctx,
    r"""let name: Str? = "abc"
name?.starts_with("x")
print "after"
""",
    status: 2,
  )?
  assert statement.stdout == ""
  assert "check.ignored-result" in statement.stderr, statement.stderr
  assert "check.bool-statement" not in statement.stderr, statement.stderr
}

test test_result_postfix_propagation_skips_index_on_failure { |ctx|
  let output = test.run_script(
    ctx,
    """
error InputError = Failed(message: Str) : InvalidData
proc argument() [io] -> Int { print "index"; return 0 }
proc read() [io, error] -> Result[Int] {
  let input: Result[List[Int]] = Err(InputError.Failed("failed"))
  return input?[argument()]
}
match read() {
  Ok(_) => print "unexpected"
  Err(_) => print "failed"
}
""",
    [],
    {},
    b"",
    "result-index-failure.xsh",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """failed
"""
}

test test_optional_fields_guard_each_hop_and_flatten_null_layers {
  let absent: OptionalPostfixConfig? = null
  let missing_server: OptionalPostfixConfig? = {server: null}
  let missing_host: OptionalPostfixConfig? = {server: {host: null}}
  let present: OptionalPostfixConfig? = {server: {host: " label "}}
  assert (absent?.server?.host?.trim() ?? "default") == "default"
  assert (missing_server?.server?.host?.trim() ?? "default") == "default"
  assert (missing_host?.server?.host?.trim() ?? "default") == "default"
  assert (present?.server?.host?.trim() ?? "default") == "label"
  let name: Str? = null
  let selected: Bool? = name?.starts_with("x")
  assert (selected ?? false) == false
}

test test_optional_postfix_null_branch_differential_witness { |ctx|
  let before = test.run_script(
    ctx,
    """
proc fallback() [io] -> Str { print "fallback"; return "default" }
proc argument() [io] -> Str { print "argument"; return "x" }
proc label(name: Str?) [io] -> Str {
  return if name == null { fallback() } else { name.replace(argument(), with: "y") }
}
print label(null)
print label("x")
""",
    [],
    {},
    b"",
    "optional-before.xsh",
  )?
  let after = test.run_script(
    ctx,
    """
proc fallback() [io] -> Str { print "fallback"; return "default" }
proc argument() [io] -> Str { print "argument"; return "x" }
proc label(name: Str?) [io] -> Str {
  return name?.replace(argument(), with: "y") ?? fallback()
}
print label(null)
print label("x")
""",
    [],
    {},
    b"",
    "optional-after.xsh",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = before
    assert assertion_condition, assertion_message
  }
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = after
    assert assertion_condition, assertion_message
  }
  assert after.stdout == before.stdout
  assert after.stdout == """fallback
default
argument
y
"""
}

test test_optional_runtime_record_fields_preserve_result_layers {
  let failure: Error? = OptionalPostfixError.Failed("42")
  assert (failure?.message?.parse_int() ?? Ok(0))? == 42
  let absent: Error? = null
  assert (absent?.message?.parse_int() ?? Ok(0))? == 0
  let handle: ProcessHandle? = null
  assert (handle?.command?.parse_int() ?? Ok(0))? == 0
}

test test_optional_method_retains_validated_local_receiver_type {
  let rows = json.decode("""[{"sched":"  noop  "},{"sched":null}]""")?
  let labels = collect {
    for row in rows.require(List[Record])? {
      let scheduler = json.get(row, ["sched"])?.require(Str?)?
      yield scheduler?.trim() ?? "absent"
    }
  }

  assert labels == ["noop", "absent"]
}

test test_optional_postfix_preserves_outer_result_effect_checks { |ctx|
  for source in [
    "proc value(input: Result[List[Int]]) [io] -> Int {\n  return input?[0]\n}\n",
    "proc value(input: Result[Str]) [io] -> Str {\n  return input?.trim()\n}\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["[check.effect-violation]"])?
  }
}

test test_optional_postfix_rejects_guessed_wrappers_and_unguarded_nullable_hops { |ctx|
  for source in [
    "let value: Any = null\nlet item = value?[0]\n",
    "let value: Any? = null\nlet item = value?.trim()\n",
    "let value: Str? = null\nlet item = value?.trim().trim()\n",
    "let value: Result[Str?] = Ok(null)\nlet item = value?.trim()\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["[check."])?
  }
}

test test_guarded_result_named_method_receiver_precedes_arguments { |ctx|
  let prefix = r"""
var trace=0
error Local=Bad(message:Str)
proc mark(v:Int) -> Int { trace=trace*10+v; v }
proc textArg(v:Int) -> Str { let _=mark(v); if v==2 { "x" } else { "y" } }
proc textResult(present:Bool) -> Result[Str,Local] {
  let _=mark(1)
  if !present { return Err(Local.Bad("base failed")) }
  "x"
}
proc textOptional(present:Bool) -> Str? {
  let _=mark(1)
  if present { "x" } else { null }
}
proc listResult(present:Bool) -> Result[List[Int],Local] {
  let _=mark(1)
  if !present { return Err(Local.Bad("base failed")) }
  [7,8,9,10]
}
proc listOptional(present:Bool) -> List[Int]? {
  let _=mark(1)
  if present { [7,8,9,10] } else { null }
}
proc failArg() -> Result[Str,Local] { let _=mark(2); Err(Local.Bad("argument failed")) }
"""
  let cases = [
    {name: "method-result-success", trace: "1234\n", body: r"""
proc selected(flag:Bool)->Result[Str,Local] {
  let value=textResult(flag)?.replace(from:textArg(2),with:textArg(3))
  let _=mark(4)
  value
}
let outcome=selected(true)
assert outcome==Ok("y")
print $trace
"""},
    {name: "method-result-error", trace: "1\n", body: r"""
proc selected(flag:Bool)->Result[Str,Local] {
  let value=textResult(flag)?.replace(from:textArg(2),with:textArg(3))
  let _=mark(4)
  value
}
let outcome=selected(false)
assert outcome is Err(Local.Bad)
print $trace
"""},
    {name: "method-result-auto-error", trace: "1\n", body: r"""
proc selected(flag:Bool)->Result[Str,Local] {
  let value=textResult(flag).replace(from:textArg(2),with:textArg(3))
  let _=mark(4)
  value
}
let outcome=selected(false)
assert outcome is Err(Local.Bad)
print $trace
"""},
    {name: "method-optional-null", trace: "14\n", body: r"""
let observed=textOptional(false)?.replace(from:textArg(2),with:textArg(3))
let _=mark(4)
assert observed==null
print $trace
"""},
    {name: "method-optional-present", trace: "1234\n", body: r"""
let observed=textOptional(true)?.replace(from:textArg(2),with:textArg(3))
let _=mark(4)
assert observed=="y"
print $trace
"""},
    {name: "method-argument-fails", trace: "12\n", body: r"""
proc selected()->Result[Str,Local] {
 let value=textResult(true)?.replace(from:failArg()?,with:textArg(3))
 let _=mark(4)
 value
}
let outcome=selected()
assert outcome is Err(Local.Bad)
if let Err(problem)=outcome { assert problem.message=="argument failed" } else { assert false }
print $trace
"""},
    {name: "owned-method-on-error", trace: "124\n", body: r"""
let input=textResult(false)
let selected=input.context(textArg(2))
let _=mark(4)
assert selected is Err(Local.Bad)
print $trace
"""},
    {name: "nearest-try", trace: "15\n", body: r"""
proc selected()->Result[Str] {
 let captured=try {
   let value=textResult(false)?.replace(from:textArg(2),with:textArg(3))
   let _=mark(4)
   value
 }
 assert captured is Err(Local.Bad)
 let _=mark(5)
 "after"
}
assert selected()==Ok("after")
print $trace
"""},
    {name: "plain-call-unwinds-through-result", trace: "1\n", body: r"""
proc plain()->Str {
 textResult(false)?.replace(from:textArg(2),with:textArg(3))
}
proc caller()->Result[Str] { plain() }
let captured=try {
 let value=caller()
 let _=mark(4)
 value
}
assert captured is Err(Local.Bad)
print $trace
"""},
    {name: "result-return-data-in-capture", trace: "14\n", body: r"""
proc selected()->Result[Str,Local] {
 textResult(false)?.replace(from:textArg(2),with:textArg(3))
}
let captured=try {
 let value=selected()
 let _=mark(4)
 value
}
assert captured is Ok(Err(Local.Bad))
print $trace
"""},
    {name: "nearest-retry", trace: "15\n", body: r"""
proc selected()->Result[Str] {
 let captured=retry [] {
  let value=textResult(false)?.replace(from:textArg(2),with:textArg(3))
  let _=mark(4)
  value
 }
 assert captured is Err(Local.Bad)
 let _=mark(5)
 "after"
}
assert selected()==Ok("after")
print $trace
"""},
    {name: "named-reordered-success", trace: "1324\n", body: r"""
proc selected(flag:Bool)->Result[Str,Local] {
  let value=textResult(flag)?.replace(with:textArg(3),from:textArg(2))
  let _=mark(4)
  value
}
let outcome=selected(true)
assert outcome==Ok("y")
print $trace
"""},
    {name: "named-reordered-error", trace: "1\n", body: r"""
proc selected(flag:Bool)->Result[Str,Local] {
  let value=textResult(flag)?.replace(with:textArg(3),from:textArg(2))
  let _=mark(4)
  value
}
let outcome=selected(false)
assert outcome is Err(Local.Bad)
print $trace
"""},
    {name: "positional-success", trace: "124\n", body: r"""
proc selected(flag:Bool)->Result[Bool,Local] {
  let value=textResult(flag)?.starts_with(textArg(2))
  let _=mark(4)
  value
}
let outcome=selected(true)
assert outcome ==Ok(true)
print $trace
"""},
    {name: "positional-error", trace: "1\n", body: r"""
proc selected(flag:Bool)->Result[Bool,Local] {
  let value=textResult(flag)?.starts_with(textArg(2))
  let _=mark(4)
  value
}
let outcome=selected(false)
assert outcome is Err(Local.Bad)
print $trace
"""},
    {name: "receiver-error-before-failing-argument", trace: "1\n", body: r"""
proc selected()->Result[Str,Local] {
 let value=textResult(false)?.replace(from:failArg()?,with:textArg(3))
 let _=mark(4)
 value
}
let outcome=selected()
assert outcome is Err(Local.Bad)
if let Err(problem)=outcome { assert problem.message=="base failed" } else { assert false }
print $trace
"""},
    {name: "path-named", trace: "124\n1\n", body: r"""
proc pathResult(flag:Bool)->Result[Path,Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; p"." }
proc arg()->Bool { let _=mark(2); false }
proc selected(flag:Bool)->Result[Bool] { let v=pathResult(flag)?.exists(follow_symlinks:arg())?; let _=mark(4); v }
assert selected(true)==Ok(true)
print $trace
trace=0
assert selected(false) is Err(Local.Bad)
print $trace
"""},
    {name: "bytes-named", trace: "1204\n1\n", body: r"""
proc bytesResult(flag:Bool)->Result[Bytes,Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; b"xyz" }
proc selected(flag:Bool)->Result[Bytes,Local] { let v=bytesResult(flag)?.slice(length:mark(2),offset:mark(0)); let _=mark(4); v }
assert selected(true)==Ok(b"xy")
print $trace
trace=0
assert selected(false) is Err(Local.Bad)
print $trace
"""},
    {name: "int-named", trace: "124\n1\n", body: r"""
proc intResult(flag:Bool)->Result[Int,Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; 7 }
proc selected(flag:Bool)->Result[Int,Local] { let v=intResult(flag)?.bit_and(mask:mark(2)); let _=mark(4); v }
assert selected(true)==Ok(2)
print $trace
trace=0
assert selected(false) is Err(Local.Bad)
print $trace
"""},
    {name: "list-named-read", trace: "124\n1\n", body: r"""
proc strs(flag:Bool)->Result[List[Str],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; ["x","y"] }
proc sepArg()->Str { let _=mark(2); "," }
proc selected(flag:Bool)->Result[Str,Local] { let v=strs(flag)?.join(separator:sepArg()); let _=mark(4); v }
assert selected(true)==Ok("x,y")
print $trace
trace=0
assert selected(false) is Err(Local.Bad)
print $trace
"""},
    {name: "map-named-read", trace: "124\n1\n", body: r"""
proc maps(flag:Bool)->Result[Map[Str,Int],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; {x:7} }
proc selected(flag:Bool)->Result[Int,Local] { let v=maps(flag)?.get(key:textArg(2)) ?? -1; let _=mark(4); v }
assert selected(true)==Ok(7)
print $trace
trace=0
assert selected(false) is Err(Local.Bad)
print $trace
"""},
    {name: "list-named-failing-arg", trace: "12\n1\n", body: r"""
proc strs(flag:Bool)->Result[List[Str],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; ["x","y"] }
proc sepArg()->Str { let _=mark(2); "," }
proc selected(flag:Bool)->Result[Str,Local] { let v=strs(flag)?.join(separator:failArg()?); let _=mark(4); v }
let good=selected(true)
if let Err(problem)=good { assert problem.message=="argument failed" } else { assert false }
print $trace
trace=0
let bad=selected(false)
if let Err(problem)=bad { assert problem.message=="base failed" } else { assert false }
print $trace
"""},
    {name: "map-named-failing-arg", trace: "12\n1\n", body: r"""
proc maps(flag:Bool)->Result[Map[Str,Int],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; {x:7} }
proc selected(flag:Bool)->Result[Int,Local] { let v=maps(flag)?.get(key:failArg()?) ?? -1; let _=mark(4); v }
let good=selected(true)
if let Err(problem)=good { assert problem.message=="argument failed" } else { assert false }
print $trace
trace=0
let bad=selected(false)
if let Err(problem)=bad { assert problem.message=="base failed" } else { assert false }
print $trace
"""},
    {name: "list-named-receiver-snapshot", trace: "124\n", body: r"""
var words:List[Str]=["x","y"]
proc wordsResult()->Result[List[Str],Local] { let _=mark(1); words }
proc sepArg()->Str { let _=mark(2); words=words.push("new"); "," }
proc selected()->Result[Str,Local] { let v=wordsResult()?.join(separator:sepArg()); let _=mark(4); v }
assert selected()==Ok("x,y")
assert words==["x","y","new"]
print $trace
"""},
    {name: "map-named-receiver-snapshot", trace: "124\n", body: r"""
var table:Map[Str,Int]={x:1}
proc tableResult()->Result[Map[Str,Int],Local] { let _=mark(1); table }
proc keyArg()->Str { let _=mark(2); table=table.set("x",2); "x" }
proc selected()->Result[Int,Local] { let v=tableResult()?.get(key:keyArg()) ?? -1; let _=mark(4); v }
assert selected()==Ok(1)
assert (table.get("x") ?? -1)==2
print $trace
"""},
    {name: "list-read-positional-direct-optional", trace: "124\n1\n124\n1\n124\n14\n", body: r"""
proc strs(flag:Bool)->Result[List[Str],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; ["x","y"] }
proc sepArg()->Str { let _=mark(2); "," }
proc opt(flag:Bool)->List[Str]? { let _=mark(1); if flag { ["x","y"] } else { null } }
proc positional(flag:Bool)->Result[Str,Local] { let v=strs(flag)?.join(sepArg()); let _=mark(4); v }
proc direct(flag:Bool)->Result[Str,Local] { let v=strs(flag).join(separator:sepArg()); let _=mark(4); v }
assert positional(true)==Ok("x,y")
print $trace
trace=0
assert positional(false) is Err(Local.Bad)
print $trace
trace=0
assert direct(true)==Ok("x,y")
print $trace
trace=0
assert direct(false) is Err(Local.Bad)
print $trace
trace=0
assert opt(true)?.join(separator:sepArg())=="x,y"
let _=mark(4)
print $trace
trace=0
assert opt(false)?.join(separator:sepArg())==null
let _=mark(4)
print $trace
"""},
    {name: "map-read-positional-direct-optional", trace: "124\n1\n124\n1\n124\n14\n", body: r"""
proc maps(flag:Bool)->Result[Map[Str,Int],Local] { let _=mark(1); if !flag { return Err(Local.Bad("base failed")) }; {x:7} }
proc opt(flag:Bool)->Map[Str,Int]? { let _=mark(1); let m:Map[Str,Int]={x:7}; if flag { m } else { null } }
proc positional(flag:Bool)->Result[Int,Local] { let v=maps(flag)?.get(textArg(2)) ?? -1; let _=mark(4); v }
proc direct(flag:Bool)->Result[Int,Local] { let v=maps(flag).get(key:textArg(2)) ?? -1; let _=mark(4); v }
assert positional(true)==Ok(7)
print $trace
trace=0
assert positional(false) is Err(Local.Bad)
print $trace
trace=0
assert direct(true)==Ok(7)
print $trace
trace=0
assert direct(false) is Err(Local.Bad)
print $trace
trace=0
assert opt(true)?.get(key:textArg(2))==Ok(7)
let _=mark(4)
print $trace
trace=0
assert opt(false)?.get(key:textArg(2))==null
let _=mark(4)
print $trace
"""},
  ]
  for row in cases {
    let output = test.expect(ctx, prefix + row.body, status: 0)?
    assert output.stdout == row.trace, row.name
  }
}

test test_guarded_result_method_named_spread_requires_checked_signature { |ctx|
  let output = test.expect(ctx, r"""
type Options = {from: Str, with: Str}
proc receiver() -> Result[Str] { Ok("x") }
proc options() -> Options { {from: "x", with: "y"} }
let observed = receiver()?.replace(...options())
""", status: 2)?
  assert "check.named-spread" in output.stderr
}


test test_guarded_aggregate_read_named_spread_requires_checked_signature { |ctx|
  let list = test.expect(ctx, r"""
proc receiver() -> Result[List[Str]] { Ok(["x"]) }
let observed = receiver()?.join(...{separator: ","})
""", status: 2)?
  assert "check.named-spread" in list.stderr
  let map = test.expect(ctx, r"""
proc receiver() -> Result[Map[Str,Int]] { {x:1} }
let observed = receiver()?.get(...{key: "x"})
""", status: 2)?
  assert "check.named-spread" in map.stderr
}

test test_guarded_result_receiver_of_every_kind_precedes_named_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "guarded-receiver-kinds")?
  fp"{root}/plug.xsh".write("""##! Plugin.
## Unary callable.
export type Run = pure(value: Int) -> Int
## Returns its argument.
export pure keep(value: Int) -> Int { value }
## Holds a callable value.
export let hold: Run = keep
""")
  let template = r"""use plug
type Row = {name: Str}
type Run = pure(value: Int) -> Int
type Pair = pure(value: Int, extra: Int) -> Int
type Actions = {run: Run, pair: Pair}
type Plugin = module { export pure keep(value: Int) -> Int }
type Valued = module { export let hold: Run }
error Local = Bad(message: Str)
var trace = ""
pure twice(value: Int) -> Int { value * 2 }
pure both(value: Int, extra: Int) -> Int { value + extra }
proc arg() -> ARGUMENT { trace = trace + "a"; VALUE }
proc source(ok: Bool) -> Result[PAYLOAD] {
  trace = trace + "r"
  if !ok { return Err(Local.Bad("base failed")) }
  PRESENT
}
proc selected(ok: Bool) -> Result[Str] { let _ = source(ok)?.CALL; "done" }
let _ = selected(true)
print $trace
trace = ""
assert selected(false) is Err(Local.Bad)
print $trace
"""
  let cases = [
    {name: "list-join", payload: "List[Str]", present: "[\"x\", \"y\"]", call: "join(separator: arg())", argument: "Str", value: "\"-\"", trace: "ra"},
    {name: "list-push", payload: "List[Str]", present: "[\"x\", \"y\"]", call: "push(item: arg())", argument: "Str", value: "\"-\"", trace: "ra"},
    {name: "nonempty", payload: "NonEmpty[Str]", present: "let some: NonEmpty[Str] = [\"x\"]\n  some", call: "push(item: arg())", argument: "Str", value: "\"-\"", trace: "ra"},
    {name: "map-get", payload: "Map[Str, Int]", present: "{[\"k\"]: 1}", call: "get(key: arg())", argument: "Str", value: "\"k\"", trace: "ra"},
    {name: "map-remove", payload: "Map[Str, Int]", present: "{[\"k\"]: 1}", call: "remove(key: arg())", argument: "Str", value: "\"k\"", trace: "ra"},
    {name: "set-add", payload: "Set[Str]", present: "[\"x\"].to_set()", call: "add(item: arg())", argument: "Str", value: "\"k\"", trace: "ra"},
    {name: "record-get", payload: "Row", present: "{name: \"x\"}", call: "get(field: arg())", argument: "Str", value: "\"name\"", trace: "ra"},
    {name: "record-callable", payload: "Actions", present: "{run: twice, pair: both}", call: "run(value: arg())", argument: "Int", value: "4", trace: "ra"},
    {name: "callable-field-typed", payload: "Actions", present: "{run: twice, pair: both}", call: "pair(value: arg(), extra: 1)", argument: "Int", value: "4", trace: "ra"},
    {name: "fs-root", payload: "FsRoot", present: "fs.tempdir()?", call: "exists(path: arg())", argument: "RelPath", value: "p\"data\"", trace: "ra"},
    {name: "fs-tree", payload: "FsTree", present: "fs.scan(p\"ROOT\")?", call: "children(id: 0, by: arg())", argument: "Str", value: "\"name\"", trace: "ra"},
    {name: "sqlite", payload: "SqliteDb", present: "sqlite.open(p\"ROOT/rows.db\")?", call: "query(sql: arg())", argument: "Str", value: "\"select 1\"", trace: "ra"},
    {name: "udp", payload: "UdpSocket", present: "net.udp_bind(\"127.0.0.1\", 0)?", call: "recv_from(timeout: arg())", argument: "Duration", value: "1ms", trace: "ra"},
    {name: "tcp-listener", payload: "TcpListener", present: "net.listen(\"127.0.0.1\", 0)?", call: "accept(timeout: arg())", argument: "Duration", value: "1ms", trace: "ra"},
    {name: "tcp", payload: "TcpConnection", present: "Err(Local.Bad(\"not reachable here\"))", call: "recv(max_bytes: arg())", argument: "Int", value: "1", trace: "r"},
    {name: "http", payload: "HttpStream", present: "Err(Local.Bad(\"not reachable here\"))", call: "read(max_bytes: arg())", argument: "Int", value: "1", trace: "r"},
    {name: "process", payload: "ProcessHandle", present: "spawn run \"sleep\" \"5\"", call: "cancel(kill_after: arg())", argument: "Duration", value: "1ms", trace: "ra"},
    {name: "status", payload: "Status", present: "run.status \"true\"", call: "exited_with(code: arg())", argument: "Int", value: "0", trace: "ra"},
    {name: "module", payload: "Plugin", present: "plug", call: "keep(value: arg())", argument: "Int", value: "4", trace: "ra"},
    {name: "module-value", payload: "Valued", present: "plug", call: "hold(value: arg())", argument: "Int", value: "4", trace: "ra"},
  ]
  for {name, payload, present, call, argument, value, trace} in cases {
    let source = template.replace(from: "PAYLOAD", with: payload).replace(from: "PRESENT", with: present).replace(from: "CALL", with: call).replace(from: "ARGUMENT", with: argument).replace(from: "VALUE", with: value).replace(from: "ROOT", with: f"{root}")
    let output = test.expect(ctx, source, status: 0, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
    assert output.stdout == f"{trace}\nr\n", f"{name}: {output.stdout}"
  }
}
