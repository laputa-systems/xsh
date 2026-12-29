type Three = {a: Int, b: Str, c: Map[Any]}
type Defaulted = {a: Int, b: Str, c: Map[Any], d: Map[Any] = {}, e: Int = 0}

pure mapped(m: Map[Any]) -> Int { m.len() }

type IntTask = proc(n: Int) [error] -> Result[Int, Error]
proc fallible(n: Int) -> Result[Int] { Ok(n + 1) }
proc forward(n: Int) -> Result[Int] { Ok(n) }
pure select_task(task: IntTask) -> IntTask { task }

proc main() [env, error, io] {
  let form = env.get_or("XSH_CALL_FORM", "idle")?
  let count = env.int("XSH_CALL_COUNT", 0)?
  let map: Map[Any] = {a: 1}
  let held = fallible
  let word = b"\x01\x00\x00\x00"
  var total = 0
  if form == "unpacked" {
    for _ in range(count) { total += bytes.unpack_signed(word, 0, 4, "little")? }
    print $total
    return
  }
  for index in range(count) {
    total += match form {
      "mapped" => mapped(map)
      "fallible" => fallible(index)?
      "held" => held(index)?
      "computed-callee" => select_task(held)(index)?
      "computed-argument" => held(forward(index)?)?
      "computed-both" => select_task(held)(forward(index)?)?
      "record" => Three(a: index, b: "x", c: map).a
      "defaulted" => Defaulted(a: index, b: "x", c: map).a
      else => 0
    }
  }
  print $total
}
