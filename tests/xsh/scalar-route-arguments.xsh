proc compare_routes(xsh: Path, script: Path, source: Str) {
  script.write(source)
  let frames = run.capture --bytes XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  let direct = run.capture --bytes XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  assert frames.status.ok, frames.stderr as Str
  assert direct.status.shell_code()? == frames.status.shell_code()?, direct.stderr as Str
  assert direct.stdout == frames.stdout, script.display()
  assert direct.stderr == frames.stderr, script.display()
}

test string_and_callable_argument_positions { |ctx|
  let root = test.temp_dir(ctx)?
  compare_routes(ctx.xsh_bin, fp"{root}/positions.xsh", r"""
type F = pure(n: Int) -> Int
pure inc(n: Int) -> Int { n + 1 }
pure dec(n: Int) -> Int { n - 1 }
pure double(n: Int) -> Int { n * 2 }

pure label(first: Str, _other: Str) -> Str { first.trim() }
pure last(_first: Str, other: Str) -> Str { other.trim() }
pure left(a: Str, _b: Str, _c: Str) -> Str { a.trim() }
pure middle(_a: Str, b: Str, _c: Str) -> Str { b.trim() }
pure right(_a: Str, _b: Str, c: Str) -> Str { c.trim() }
assert label(" first ", " second ") == "first"
assert last(" first ", " second ") == "second"
let a = " a "
let b = " b "
let c = " c "
assert left(a, b, c) == "a"
assert middle(a, b, c) == "b"
assert right(a, b, c) == "c"

pure apply_first(f: F, _g: F, n: Int) -> Int { f(n) }
pure apply_last(_f: F, g: F, n: Int) -> Int { g(n) }
pure call_left(f: F, _g: F, _h: F, n: Int) -> Int { f(n) }
pure call_middle(_f: F, g: F, _h: F, n: Int) -> Int { let x = n + 1; return g(x) }
pure call_right(_f: F, _g: F, h: F, n: Int) -> Int { h(n) }
assert apply_first(inc, dec, 8) == 9
assert apply_last(inc, dec, 8) == 7
let f: F = inc
let g: F = dec
let h: F = double
assert call_left(f, g, h, 8) == 9
assert call_middle(f, g, h, 8) == 8
assert call_right(f, g, h, 8) == 16

pure compose(f: F, g: F, n: Int) -> Int { f(g(n)) }
pure lengths(a: Str, b: Str) -> Int { a.trim().byte_len() + b.trim().byte_len() }
assert compose(double, inc, 8) == 18
assert lengths(" a ", " bc ") == 3
type Pair = {x: Int, y: Int}
pure record_then_trim(_r: Pair, s: Str, _t: Str) -> Str { s.trim() }
assert record_then_trim({x: 1, y: 2}, " used ", " unused ") == "used"
""")
}

test generated_scalar_argument_grid { |ctx|
  let root = test.temp_dir(ctx)?
  let kinds = ["Int", "Bool", "Str", "F"]
  for count in [1, 2, 3, 4, 5, 6, 7, 8, 9] {
    for mixed in [false, true] {
      var source = "type F = pure(n: Int) -> Int\npure twice(n: Int) -> Int { n * 2 }\n"
      for i in range(count) {
        source += f"pure add{i}(n: Int) -> Int {{ n + {i} }}\n"
      }
      for used in range(count) {
        for shape in ["arithmetic", "comparison", "boolean", "trim", "forward", "nested"] {
          let kind = match shape {
            "boolean" => 1
            "trim" => 2
            "forward" => 3
            else => 0
          }
          var params: List[Str] = []
          var args_text: List[Str] = []
          for i in range(count) {
            let ty = if mixed { kinds[(kind + i + count * 4 - used) % 4] } else { kinds[kind] }
            params += [f"p{i}: {ty}"]
            args_text += [match ty {
              "Int" => f"{i + 3}"
              "Bool" => if i % 2 == 0 { "true" } else { "false" }
              "Str" => f"\" value{i} \""
              else => f"add{i}"
            }]
          }
          let p = f"p{used}"
          let body = match shape {
            "arithmetic" => f"{p} * 3 - 1"
            "comparison" => f"{p} == {used + 3}"
            "boolean" => f"!{p}"
            "trim" => f"{p}.trim()"
            "forward" => f"{p}(10)"
            else => f"twice({p}) + 1"
          }
          let result = match shape {
            "comparison" | "boolean" => "Bool"
            "trim" => "Str"
            else => "Int"
          }
          let name = f"{shape}_{used}"
          source += f"pure {name}({params.join(", ")}) -> {result} {{ {body} }}\n"
          source += f"print ({name}({args_text.join(", ")}))\n"
        }
      }
      compare_routes(ctx.xsh_bin, fp"{root}/grid-{count}-{mixed}.xsh", source)
    }
  }
}

test forwarded_argument_capacity { |ctx|
  let root = test.temp_dir(ctx)?
  for count in [1, 8, 9, 16, 17] {
    let params = [f"p{i}: Int" for i in range(count)].join(", ")
    let args_text = [f"{i}" for i in range(count)].join(", ")
    let last = count - 1
    let source = f"type F = pure({params}) -> Int\n" +
      f"pure target({params}) -> Int {{ p{last} }}\n" +
      f"pure forward(f: F) -> Int {{ f({args_text}) }}\n" +
      f"assert forward(target) == {last}\nprint (forward(target))\n"
    compare_routes(ctx.xsh_bin, fp"{root}/forward-{count}.xsh", source)
  }
}

test indexed_status_conditions { |ctx|
  let root = test.temp_dir(ctx)?
  compare_routes(ctx.xsh_bin, fp"{root}/status.xsh", r"""
let good = run.status true
let bad = run.status false
let statuses = [good, bad]
var count = 0
if statuses[0] { count += 1 }
if statuses[1] { count += 100 }
assert count == 1
var index = 0
while statuses[index] { index += 1 }
assert index == 1
let a = if statuses[0] { 3 } else { 4 }
let b = if statuses[1] { 3 } else { 4 }
assert a == 3 and b == 4
count += 2 when statuses[0]
count += 4 unless statuses[1]
assert count == 7
""")
}
