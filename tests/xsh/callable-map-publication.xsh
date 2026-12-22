type MapExecutionStats = {alloc_bytes: Int}
type MapRuntimeReport = {execution: MapExecutionStats}

const CALLBACK_FACTORY = r"""##! A module-private callback whose result reveals its owner.
type Adder = pure(value: Int) -> Int
let offset = "OFFSET".parse_int()?
pure add(value: Int) -> Int { value + offset }
## Return the callback along with its module capture.
export pure make() -> Adder { return add }
"""

const MAP_PRELUDE = r"""type Adder = pure(value: Int) -> Int
type Plugin = module { export pure make() -> Adder }
pure local(value: Int) -> Int { value + 7 }
proc load_callback(path: Path) -> Adder {
  module.load(path)?.require(Plugin)?.make()
}
"""

const MAP_REPORT = r"""let first = handlers.get("0") ?? local
let saved = snapshot.get("0") ?? local
let last = handlers.get(f"{n - 1}") ?? local
let first_value = first(5)
let last_value = last(10)
let saved_value = saved(20)
print f"{handlers.len()} {snapshot.len()} {first_value} {last_value} {saved_value}"
"""

const ROOT_GROWTH = r"""let n = args[0] as Int
let callback: Adder = load_callback(Path(args[1]))
var handlers: Map[Str, Adder] = {}
var snapshot: Map[Str, Adder] = {}
for i in range(n) {
  handlers[f"{i}"] = callback
  if i + 1 == n / 2 { snapshot = handlers }
}
"""

const SEEDED_GROWTH = r"""let n = args[0] as Int
var handlers: Map[Str, Adder] = {}
handlers["seed"] = load_callback(Path(args[1]))
var snapshot: Map[Str, Adder] = {}
let callback = local
for i in range(n) {
  handlers[f"{i}"] = callback
  if i + 1 == n / 2 { snapshot = handlers }
}
let seed = snapshot.get("seed") ?? local
let retained = seed(30)
assert retained == 131
"""

const PROCEDURE_GROWTH = r"""proc measure(n: Int, callback: Adder) {
  var handlers: Map[Str, Adder] = {}
  var snapshot: Map[Str, Adder] = {}
  for i in range(n) {
    handlers[f"{i}"] = callback
    if i + 1 == n / 2 { snapshot = handlers }
  }
MEASURE_REPORT
}
measure(args[0] as Int, load_callback(Path(args[1])))
"""

proc map_growth_profile(ctx: TestContext, name: Str, source: Str, expected: Str, extra = 0) {
  let dir = test.temp_dir(ctx, name: f"callable-map-{name}")?
  let factory = fp"{dir}/factory.xsh"
  factory.write(CALLBACK_FACTORY.replace("OFFSET", with: "101"))
  let script = fp"{dir}/main.xsh"
  script.write(MAP_PRELUDE + source)
  let report = fp"{dir}/report.json"
  let traffic = collect {
    for n in [64, 128, 256] {
      let output = run.capture --text "xsht" "runtime-stats" "--json" $report $script -- ${n} $factory
      assert output.status.exited_with(0), f"{name} {n}: {output.stderr}"
      assert output.stderr == "", f"{name} {n}: {output.stderr}"
      assert output.stdout == f"{n + extra} {n / 2 + extra} {expected}\n", f"{name} {n}: {output.stdout}"
      let stats = json.decode(report.read_text()?)?.require(MapRuntimeReport)?
      yield stats.execution.alloc_bytes
    }
  }
  let first_growth = traffic[1] - traffic[0]
  let second_growth = traffic[2] - traffic[1]
  assert first_growth > 0, f"{name}: missing allocation growth {traffic[0]}/{traffic[1]}/{traffic[2]}"
  assert second_growth * 2 < first_growth * 5, f"{name}: 64/128/256 writes allocated {traffic[0]}/{traffic[1]}/{traffic[2]} bytes"
}

test test_callable_map_growth_is_linear_with_inserted_module_callbacks { |ctx|
  map_growth_profile(ctx, "loaded-root", ROOT_GROWTH + MAP_REPORT, "106 111 121")
}

test test_callable_map_growth_is_linear_with_one_retained_module_callback { |ctx|
  map_growth_profile(ctx, "seeded-root", SEEDED_GROWTH + MAP_REPORT, "12 17 27", extra: 1)
}

test test_callable_map_procedure_growth_control_is_linear { |ctx|
  let source = PROCEDURE_GROWTH.replace("MEASURE_REPORT", with: MAP_REPORT)
  map_growth_profile(ctx, "procedure", source, "106 111 121")
}

test test_callable_map_replacement_preserves_selected_owner_and_true_snapshot { |ctx|
  let dir = test.temp_dir(ctx, name: "callable-map-snapshot")?
  let original = fp"{dir}/original.xsh"
  let replacement = fp"{dir}/replacement.xsh"
  original.write(CALLBACK_FACTORY.replace("OFFSET", with: "101"))
  replacement.write(CALLBACK_FACTORY.replace("OFFSET", with: "401"))
  let source = MAP_PRELUDE + r"""var handlers: Map[Str, Adder] = {}
handlers["left"] = load_callback(p"ORIGINAL")
handlers["right"] = handlers.get("left") ?? local
let saved = handlers.get("left") ?? local
let snapshot = handlers
proc replace_left(path: Path) -> Adder {
  handlers["during-rhs"] = local
  load_callback(path)
}
handlers["left"] = replace_left(p"REPLACEMENT")
let left = handlers.get("left") ?? local
let right = handlers.get("right") ?? local
let during_rhs = handlers.get("during-rhs") ?? left
let before = snapshot.get("left") ?? local
assert handlers.len() == 3
assert snapshot.len() == 2
assert left(1) == 402
assert right(2) == 103
assert during_rhs(3) == 10
assert before(4) == 105
let eager = handlers["left"]
let key = "right"
let keyed = handlers[key]
assert eager(8) == 409
assert keyed(9) == 110
assert "left" in handlers
assert !("missing" in handlers)
assert "left" in snapshot
assert "during-rhs" in handlers
assert !("during-rhs" in snapshot)
proc select_key() -> Str {
  handlers["left"] = local
  "left"
}
let selected = handlers[select_key()]
let current = handlers.get("left") ?? left
assert selected(8) == 409
assert current(9) == 16
handlers["right"] = local
handlers = {}
assert handlers.len() == 0
assert saved(5) == 106
assert before(6) == 107
assert left(7) == 408
""".replace("ORIGINAL", with: original.display()).replace("REPLACEMENT", with: replacement.display())
  test.expect(ctx, source, status: 0)?
}
