# Native value-semantics and prepared-cache tests for dense scalar lists.
# Dense storage sits behind the ordinary List[Int] / List[Int?] types, so every
# observer must behave exactly as it does for a plain list.

const ALIASING = r"""var a = [i for i in range(32)]
let b = a
assert a == b
a += [100]
assert b.len() == 32 and a.len() == 33 and a[32] == 100
assert b[31] == 31 and a[31] == 31
a[0] = -1
assert b[0] == 0 and a[0] == -1
var c = b
c[2] = -2
assert b[2] == 2 and c[2] == -2
var d = b.push(7)
d[1] = -3
assert b[1] == 1 and d[1] == -3 and d[32] == 7 and d.len() == 33
var e = [i for i in range(20)]
let snapshot = e
e = [0]
assert snapshot.len() == 20 and snapshot[19] == 19 and e == [0]
var opts: List[Int?] = [if i % 3 == 0 { null } else { i } for i in range(30)]
let opts_copy = opts
opts[0] = 5
assert opts_copy[0] == null and opts[0] == 5
opts += [null]
assert opts_copy.len() == 30 and opts.len() == 31 and opts[30] == null
var grown = [i for i in range(16)]
grown = grown.push(16)
grown = grown.extend([17, 18])
assert grown.len() == 19 and grown[18] == 18
print ${b.len() + c[2] + d.len() + snapshot.len() + opts.len() + grown.len()}
"""

const EQUALITY_JSON = r"""let ints = [i for i in range(32)]
let plain = json.decode("[0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31]")?.require(List[Int])?
assert ints == plain
assert plain == ints
assert [i for i in range(16)] != [i + 1 for i in range(16)]
let expect_opts: List[Int?] = [null, 1, null, 3, null, 5, null, 7, null, 9, null, 11, null, 13, null, 15]
assert [if i % 2 == 0 { null } else { i } for i in range(16)] == expect_opts
let opts: List[Int?] = [if i % 3 == 0 { null } else { i } for i in range(30)]
let text = json.encode(opts)?
let want = "[" + [if i % 3 == 0 { "null" } else { f"{i}" } for i in range(30)].join(",") + "]"
assert text == want
assert json.decode(text)?.require(List[Int?])? == opts
assert json.decode(json.encode(ints)?)?.require(List[Int])? == ints
print ${ints.len() + opts.len() + ints[31]}
"""

const REQUIRE_PATTERNS = r"""let ints = [i for i in range(32)]
let raw: Any = ints
assert raw.require(List[Int])? == ints
assert raw.require(List[Str]) is Err(_)
let opts: List[Int?] = [if i % 2 == 0 { null } else { i } for i in range(32)]
let opt_raw: Any = opts
assert opt_raw.require(List[Int?])? == opts
assert opt_raw.require(List[Int]) is Err(_)
let summary = if let [first, ..rest] = ints { f"{first}:{rest.len()}" } else { "none" }
assert summary == "0:31"
let nested = match [[i for i in range(16)], [i + 50 for i in range(16)]] {
  [[head, ..tail], [second, ..]] => head + tail.len() + second,
  else => -1,
}
assert nested == 65
let single = match ints { [one] => one, else => -1 }
assert single == -1
let binding = match ints { [head, second, ..tail] => head + second + tail.len(), else => -1 }
assert binding == 31
print ${ints.len() + opts.len() + nested + single + binding}
"""

const SLICES_NESTED = r"""let pat = [i for i in range(32)]
var part = pat[4..20]
part[0] = -9
assert part.len() == 16 and part[0] == -9 and pat[4] == 4
assert pat[-1] == 31 and pat[-32] == 0 and pat.get(5)? == 5
assert pat.require(NonEmpty[Int])?.first() == 0 and pat.require(NonEmpty[Int])?.last() == 31
let whole = pat[0..32]
assert whole == pat
var rows: List[List[Int?]] = [[if (i + j) % 3 == 0 { null } else { j } for j in range(40)] for i in range(4)]
let rows_copy = rows
rows[1][2] = 99
assert rows_copy[1][2] != 99 and rows[1][2] == 99
rows[1] += [7]
assert rows[1].len() == 41 and rows_copy[1].len() == 40
var local = rows[2]
local[0] = -5
assert rows[2][0] != -5 and local[0] == -5
var total = 0
for value in pat { total += value }
assert total == 496
let doubled = [value * 2 for value in pat]
assert doubled[31] == 62
var holder = {items: pat, n: 0}
var copy = holder
copy.items[0] = -7
assert holder.items[0] == 0
holder = {...holder, n: 1}
assert holder.items.len() == 32 and pat.len() == 32
print ${part.len() + total + doubled[31] + rows[1].len()}
"""

# A list of sixteen or more nulls is dense storage with no integers in it, so
# it fits any `List[T?]`, including one whose T is not Int. A block-local
# constraint check against `List[Str?]` or an enum's optional list must accept it.
const ALL_NULL = r"""enum Verdict { Pass, Fail }
proc strings(n: Int) -> Int {
  let xs: List[Str?] = [null for _ in range(n)]
  let lit: List[Str?] = [null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null]
  let collected: List[Str?] = collect {
    for _ in range(n) { yield null }
  }
  let verdicts: List[Verdict?] = collect {
    for _ in range(n) { yield null }
  }
  let mixed: List[Str?] = [if i % 4 == 0 { null } else { "x" } for i in range(n)]
  if xs.len() != n or lit.len() != 16 or collected.len() != n or verdicts.len() != n or mixed.len() != n { return -1 }
  if xs[0] != null or xs[n - 1] != null or verdicts[0] != null or mixed[0] != null or mixed[1] != "x" { return -2 }
  n
}
proc guard_block(n: Int) -> Int {
  if n > 0 {
    let xs: List[Str?] = [null for _ in range(n)]
    return xs.len()
  }
  0
}
print ${strings(300) + guard_block(16)}
"""

const BOOL_VALUES = r"""var a = [i % 2 == 0 for i in range(40)]
let b = a
assert a == b and a.len() == 40
a += [true]
assert b.len() == 40 and a.len() == 41 and a[40] == true
assert b[39] == false and a[39] == false
a[0] = false
assert b[0] == true and a[0] == false
let text = json.encode(a)?
let want = "[" + [if i == 0 { "false" } else if i < 40 { if i % 2 == 0 { "true" } else { "false" } } else { "true" } for i in range(41)].join(",") + "]"
assert text == want
let plain: List[Bool] = json.decode(text)?.require(List[Bool])?
assert plain == a and a == plain
let raw: Any = a
assert raw.require(List[Int]) is Err(_)
assert raw.require(List[Bool])? == a
var c = [false for _ in range(65)]
c[64] = true
assert c[63] == false and c[64] == true and c.len() == 65
let slice: List[Bool] = c[60..65]
assert slice == [false, false, false, false, true]
let collected: List[Bool] = collect { for i in range(32) { yield i % 3 == 0 } }
assert collected.len() == 32 and collected[0] and !collected[1] and collected[3]
var total = 0
for flag in a { if flag { total += 1 } }
assert total == 20
let literal: List[Bool] = [true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false]
assert literal.len() == 16 and literal[0] and !literal[1] and literal[15] == false
var pushed = c.push(true)
assert pushed.len() == 66 and pushed[65] == true and c.len() == 65
var extended = literal.extend([true, false])
assert extended.len() == 18 and extended[16] == true and extended[17] == false
let nonempty = literal.require(NonEmpty[Bool])?
assert nonempty.first() == true and nonempty.last() == false
var mixed: List[Any] = [true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, 7]
assert mixed.len() == 17 and mixed[16] == 7 and mixed[0] == true
let choices = match literal { [head, ..tail] => tail.len(), else => -1 }
assert choices == 15
print ${total + b.len()}
"""

const CACHE_SCRIPT = r"""const FIXED: List[Int] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31]
const MAYBE: List[Int?] = [null, 1, null, 3, null, 5, null, 7, null, 9, null, 11, null, 13, null, 15, 17, null]
const FLAGS: List[Bool] = [false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true, false, true]
let built = [i for i in range(32)]
assert built == FIXED
assert json.decode(json.encode(built)?)?.require(List[Int])? == FIXED
let built_flags = [i % 2 == 1 for i in range(32)]
assert built_flags == FLAGS
assert json.decode(json.encode(FLAGS)?)?.require(List[Bool])? == FLAGS
var flag_copy = FLAGS
flag_copy[0] = true
assert FLAGS[0] == false and flag_copy[0] == true
let opts: List[Int?] = [if i % 3 == 0 { null } else { i } for i in range(32)]
let filled = [value ?? -1 for value in opts]
assert filled.len() == 32 and filled[0] == -1 and filled[31] == 31
assert MAYBE.len() == 18 and MAYBE[0] == null and MAYBE[1] == 1 and MAYBE[15] == 15 and MAYBE[16] == 17 and MAYBE[17] == null
let want: List[Int?] = [null, 1, null, 3, null, 5, null, 7, null, 9, null, 11, null, 13, null, 15, 17, null]
assert MAYBE == want
assert json.decode(json.encode(MAYBE)?)?.require(List[Int?])? == MAYBE
var copy = MAYBE
copy[1] = -1
assert copy[1] == -1 and MAYBE[1] == 1
var grown = built
grown += [32]
assert grown.len() == 33 and FIXED.len() == 32 and grown[0] == 0
print ${built.len() + filled[31] + FIXED[0]}
"""

type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}

proc in_procedure(source: Str) -> Str {
  let lines = source.trim().split("\n")
  let types = [line for line in lines if line.starts_with("type ")]
  let body = [line for line in lines[0..lines.len() - 1] if !line.starts_with("type ")]
  let result = lines[-1].replace(r"print ${", with: "").replace("}", with: "")
  let header = if types.is_empty() { "" } else { types.join("\n") + "\n" }
  header + "proc body() -> Int {\n  " + body.join("\n  ") + "\n  " + result + "\n}\n" + r"print ${body()}" + "\n"
}

proc run_cached(ctx: TestContext, script: Path, cache: Path, receipt: Path, stdout: Path, stderr: Path) -> Result[Int] {
  let settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: cache.bytes(),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: receipt.bytes(),
    XSH_PREPARED_CACHE_ORACLE: b"",
  }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script],
    cwd: script.parent(), env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s)
  let status = process.run(command)?
  Ok(status.exit_code()?)
}

test test_dense_list_aliasing_and_writes_keep_value_semantics { |ctx|
  for source in [ALIASING, in_procedure(ALIASING)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "133\n", output.stdout
  }
}

test test_dense_list_equality_and_json_round_trip { |ctx|
  for source in [EQUALITY_JSON, in_procedure(EQUALITY_JSON)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "93\n", output.stdout
  }
}

test test_dense_list_require_and_pattern_destructuring { |ctx|
  for source in [REQUIRE_PATTERNS, in_procedure(REQUIRE_PATTERNS)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "159\n", output.stdout
  }
}

test test_dense_list_slices_negative_indices_and_nested_rows { |ctx|
  for source in [SLICES_NESTED, in_procedure(SLICES_NESTED)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "615\n", output.stdout
  }
}

test test_dense_list_bool_value_semantics_and_json_round_trip { |ctx|
  for source in [BOOL_VALUES, in_procedure(BOOL_VALUES)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "60\n", output.stdout
  }
}

test test_dense_list_all_null_fits_optional_heap_items { |ctx|
  for source in [ALL_NULL] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "316\n", output.stdout
  }
}

test test_dense_list_prepared_cache_round_trip { |ctx|
  let root = test.temp_dir(ctx, name: "dense-list-cache")?.resolve()?
  let script = fp"{root}/script.xsh"
  script.write(CACHE_SCRIPT)
  let cache = fp"{root}/cache"
  let receipt = fp"{root}/receipt.jsonl"
  let cold_out = test.temp_path(ctx, name: "dense-cold-out")
  let cold_err = test.temp_path(ctx, name: "dense-cold-err")
  let warm_out = test.temp_path(ctx, name: "dense-warm-out")
  let warm_err = test.temp_path(ctx, name: "dense-warm-err")
  assert run_cached(ctx, script, cache, receipt, cold_out, cold_err)? == 0, cold_err.read_text()?
  assert cold_out.read_text()? == "63\n"
  assert cold_err.read_text()? == ""
  assert run_cached(ctx, script, cache, receipt, warm_out, warm_err)? == 0, warm_err.read_text()?
  assert warm_out.read_text()? == "63\n"
  assert warm_err.read_text()? == ""
  let lines = receipt.read_lines()?
  assert lines.len() == 2
  assert json.decode(lines[0])?.require(Receipt)?.entry.lookup == "miss"
  assert json.decode(lines[1])?.require(Receipt)?.entry.lookup == "hit"
}
