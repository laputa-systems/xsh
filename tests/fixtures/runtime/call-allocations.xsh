type Three = {a: Int, b: Str, c: Map[Any]}
type Defaulted = {a: Int, b: Str, c: Map[Any], d: Map[Any] = {}, e: Int = 0}

pure mapped(m: Map[Any]) -> Int { m.len() }

proc fallible(n: Int) -> Result[Int] { Ok(n + 1) }

proc main() [env, error, io] {
  let form = env.get_or("XSH_CALL_FORM", "idle")?
  let count = env.int("XSH_CALL_COUNT", 0)?
  let map: Map[Any] = {a: 1}
  let held = fallible
  var total = 0
  for index in range(count) {
    total += match form {
      "mapped" => mapped(map)
      "fallible" => fallible(index)?
      "held" => held(index)?
      "record" => Three(a: index, b: "x", c: map).a
      "defaulted" => Defaulted(a: index, b: "x", c: map).a
      else => 0
    }
  }
  print $total
}
