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