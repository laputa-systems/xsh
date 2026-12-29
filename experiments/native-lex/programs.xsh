type Name = {text: Str, ty: Str, writable: Bool}

type Block = {code: Str, scope: List[Name]}

const types = ["Int", "Str", "List[Int]", "List[Str]", "Map[Int, Int]", "Point", "Result[Int]", "Int?"]

const helpers = """error Case = Failed(message: Str, code: Int)

type Point = {a: Int, b: Str}

type Out = {i: Int, s: Str, xs: List[Int], ss: List[Str], m: Map[Int, Int], p: Point, r: Result[Int], o: Int?}

pure half(n: Int) -> Result[Int] {
  return Err(Case.Failed(message: "low", code: n)) when n < 1
  fail f"large {n}" when n > 6
  Ok(n - 1)
}

pure passed(n: Int) -> Result[Int] { Ok(half(n)? + half(n - 2)?) }

pure returned(n: Int) -> Result[Int] { passed(n) }

pure kept(n: Int) -> Result[Int] {
  let result = returned(n)
  result
}

pure stated(n: Int) -> Result[Int] {
  let found = returned(n)?
  Ok(found - n)
}

pure retried(n: Int) -> Result[Int] { Ok(passed(n) ?? returned(n + 1)?) }

pure twice(n: Int) -> Int { n * 2 }

pure point(n: Int, text: Str) -> Point { {a: n, b: text} }

pure rest(xs: List[Int]) -> List[Int] { [x for x in xs if x > 0] }

pure maybe(n: Int) -> Int? { if n < 2 { null } else { n } }

"""

var seed = 1
var names = 0

proc below(limit: Int) [] -> Int {
  seed = seed * 48271 % 2147483647
  seed / 7 % limit
}

proc fresh() [] -> Str {
  names += 1
  f"v{names}"
}

proc one(options: List[Str]) [] -> Str { options[below(options.len())] }

proc failing() [] -> Str { one(["half", "passed", "returned", "kept", "stated", "retried"]) }

proc known(scope: List[Name], ty: Str) [] -> Str { one([name.text for name in scope if name.ty == ty]) }

# Mostly in range, so that few programs end before their last statement.
proc place(scope: List[Name]) [] -> Str { if below(6) == 0 { known(scope, "Int") } else { one(["0", "0", "1"]) } }

proc int(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "Int") when depth < 1 or below(4) == 0
  let next = depth - 1
  match below(if fails and below(3) == 0 { 18 } else { 16 }) {
    0 => one(["0", "1", "2", "3", "5", "7", if below(8) == 0 { "9223372036854775807" } else { "4" }])
    1 => f"({int(scope, next, fails)} + {int(scope, next, fails)})"
    2 => f"({int(scope, next, fails)} - {int(scope, next, fails)})"
    3 => f"({int(scope, next, fails)} * {int(scope, next, fails)})"
    4 => f"{ints(scope, next, fails)}.len()"
    5 => f"{text(scope, next, fails)}.byte_len()"
    6 => f"({known(scope, "List[Int]")}.get({int(scope, next, fails)}) ?? {int(scope, next, fails)})"
    7 => f"{known(scope, "List[Int]")}[{place(scope)}]"
    8 => f"({known(scope, "Map[Int, Int]")}.get({int(scope, next, fails)}) ?? {int(scope, next, fails)})"
    9 => f"(if {bool(scope, next, fails)} {{ {int(scope, next, fails)} }} else {{ {int(scope, next, fails)} }})"
    10 => f"{known(scope, "Point")}.a"
    11 => f"({result(scope, next, fails)} ?? {int(scope, next, fails)})"
    12 => f"({known(scope, "Int?")} ?? {int(scope, next, fails)})"
    13 => f"twice({int(scope, next, fails)})"
    14 => f"{texts(scope, next, fails)}.len()"
    15 => {
      let found = fresh()
      let inner = scope + [Name(text: found, ty: "Int?", writable: false)]
      f"(match {known(scope, "Int?")} {{\nnull => {int(scope, next, fails)}\n{found} => {int(inner, next, fails)}\n}})"
    }
    16 => f"{failing()}({int(scope, next, fails)})?"
    else => f"{known(scope, "Result[Int]")}?"
  }
}

proc bool(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return f"({known(scope, "Int")} < {below(4)})" when depth < 1
  let next = depth - 1
  match below(8) {
    0 => f"({bool(scope, next, fails)} and {bool(scope, next, fails)})"
    1 => f"({bool(scope, next, fails)} or {bool(scope, next, fails)})"
    2 => f"(!{bool(scope, next, fails)})"
    3 => f"({text(scope, next, fails)} == {text(scope, next, fails)})"
    4 => f"({int(scope, next, fails)} in {known(scope, "List[Int]")})"
    5 => f"({text(scope, next, fails)} not in {known(scope, "List[Str]")})"
    6 => f"{text(scope, next, fails)}.{one(["starts_with", "ends_with"])}({text(scope, next, fails)})"
    else => f"({int(scope, next, fails)} {one(["<", "<=", ">", ">=", "==", "!="])} {int(scope, next, fails)})"
  }
}

proc text(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "Str") when depth < 1 or below(4) == 0
  let next = depth - 1
  match below(7) {
    0 => one(["\"\"", "\"a\"", "\",\"", "\"É\""])
    1 => f"f\"<{{{known(scope, "Int")}}}-{{{known(scope, "Str")}}}>\""
    2 => f"{text(scope, next, fails)}.lower()"
    3 => f"{known(scope, "Str")}.byte_slice({place(scope)}, {below(3)})"
    4 => f"{known(scope, "Point")}.b"
    5 => f"(if {bool(scope, next, fails)} {{ {text(scope, next, fails)} }} else {{ {text(scope, next, fails)} }})"
    else => f"({known(scope, "List[Str]")}.get({int(scope, next, fails)}) ?? {text(scope, next, fails)})"
  }
}

proc ints(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "List[Int]") when depth < 1 or below(3) == 0
  let next = depth - 1
  match below(4) {
    0 => f"[{int(scope, next, fails)}, {int(scope, next, fails)}]"
    1 => f"rest({ints(scope, next, fails)})"
    2 => {
      let item = fresh()
      let source = ints(scope, next, fails)
      let inner = scope + [Name(text: item, ty: "Int", writable: false)]
      f"[{int(inner, next, fails)} for {item} in {source} if {bool(inner, next, fails)}]"
    }
    else => f"(if {bool(scope, next, fails)} {{ {ints(scope, next, fails)} }} else {{ {ints(scope, next, fails)} }})"
  }
}

proc texts(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "List[Str]") when depth < 1 or below(3) == 0
  let next = depth - 1
  match below(2) {
    0 => f"[{text(scope, next, fails)}, {text(scope, next, fails)}]"
    else => f"{text(scope, next, fails)}.split({one(["\"\"", "\",\"", "\"a\""])})"
  }
}

proc points(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "Point") when depth < 1 or below(3) == 0
  f"point({int(scope, depth - 1, fails)}, {text(scope, depth - 1, fails)})"
}

proc result(scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  return known(scope, "Result[Int]") when depth < 1 or below(3) == 0
  let next = depth - 1
  match below(3) {
    0 => f"(if {bool(scope, next, fails)} {{ {known(scope, "Result[Int]")} }} else {{ {failing()}({int(scope, next, fails)}) }})"
    else => f"{failing()}({int(scope, next, fails)})"
  }
}

proc value(ty: Str, scope: List[Name], depth: Int, fails: Bool) [] -> Str {
  match ty {
    "Int" => int(scope, depth, fails)
    "Str" => text(scope, depth, fails)
    "List[Int]" => ints(scope, depth, fails)
    "List[Str]" => texts(scope, depth, fails)
    "Point" => points(scope, depth, fails)
    "Result[Int]" => result(scope, depth, fails)
    "Int?" => one([f"maybe({int(scope, depth, fails)})", known(scope, "Int?")])
    else => known(scope, ty)
  }
}

proc writable(scope: List[Name], ty: Str) [] -> Str {
  one([name.text for name in scope if name.ty == ty and name.writable])
}

proc statement(scope: List[Name], depth: Int, fails: Bool, loops: Bool) [] -> Block {
  let choice = below(if fails { 14 } else { 12 })
  let ty = one(types)
  match choice {
    0 | 1 => {
      let name = fresh()
      let keyword = one(["let", "var"])
      let code = f"{keyword} {name}: {ty} = {value(ty, scope, 2, fails)}\n"
      {code, scope: scope + [Name(text: name, ty:, writable: keyword == "var")]}
    }
    2 | 3 => {code: f"{writable(scope, ty)} = {value(ty, scope, 2, fails)}\n", scope}
    4 => {code: f"{writable(scope, "Int")} {one(["+=", "-="])} {int(scope, 2, fails)}\n", scope}
    5 => {code: f"{writable(scope, "List[Int]")} += [{int(scope, 2, fails)}]\n", scope}
    6 => {code: f"{writable(scope, "List[Int]")}[{place(scope)}] = {int(scope, 2, fails)}\n", scope}
    7 => {code: f"{writable(scope, "Map[Int, Int]")}[{int(scope, 1, fails)}] = {int(scope, 2, fails)}\n", scope}
    8 => {
      return {code: "", scope} when depth < 1
      let condition = bool(scope, 2, fails)
      let body = block(scope, 2, depth - 1, fails, loops)
      {code: f"if {condition} {{\n{body}}} else {{\n{block(scope, 1, depth - 1, fails, loops)}}}\n", scope}
    }
    9 => {
      return {code: "", scope} when depth < 1
      let item = fresh()
      let source = ints(scope, 1, fails)
      let inner = scope + [Name(text: item, ty: "Int", writable: false)]
      {code: f"for {item} in {source} {{\n{block(inner, 2, depth - 1, fails, true)}}}\n", scope}
    }
    10 => {
      return {code: "", scope} when depth < 1
      let count = fresh()
      let body = block(scope, 2, depth - 1, fails, false)
      {code: f"var {count} = 0\nwhile {count} < 3 {{\n{body}{count} += 1\n}}\n", scope}
    }
    11 => {code: if loops { f"{one(["break", "continue"])} when {bool(scope, 1, fails)}\n" } else { "" }, scope}
    12 => {
      let name = fresh()
      let code = f"guard let {name} = {result(scope, 1, fails)} else {{ fail {text(scope, 1, fails)} }}\n"
      {code, scope: scope + [Name(text: name, ty: "Int", writable: false)]}
    }
    else => {code: f"return Err(Case.Failed(message: {text(scope, 1, fails)}, code: {int(scope, 1, fails)})) when {bool(scope, 1, fails)}\n", scope}
  }
}

proc block(scope: List[Name], count: Int, depth: Int, fails: Bool, loops: Bool) [] -> Str {
  var inner = scope
  var code = ""
  for _ in range(count) {
    let next = statement(inner, depth, fails, loops)
    code += next.code
    inner = next.scope
  }
  code + f"{writable(inner, "Int")} = {int(inner, 1, fails)}\n"
}

proc case(index: Int, fails: Bool) [] -> Str {
  var scope = [
    Name(text: "n", ty: "Int", writable: false),
    Name(text: "text", ty: "Str", writable: false),
    Name(text: "i", ty: "Int", writable: true),
    Name(text: "s", ty: "Str", writable: true),
    Name(text: "xs", ty: "List[Int]", writable: true),
    Name(text: "ss", ty: "List[Str]", writable: true),
    Name(text: "m", ty: "Map[Int, Int]", writable: true),
    Name(text: "p", ty: "Point", writable: true),
    Name(text: "r", ty: "Result[Int]", writable: true),
    Name(text: "o", ty: "Int?", writable: true),
  ]
  var code = f"""pure case_{index}(n: Int, text: Str) -> {if fails { "Result[Out]" } else { "Out" }} {{
var i: Int = n
var s: Str = text
var xs: List[Int] = [1, n]
var ss: List[Str] = text.split(",")
var m: Map[Int, Int] = {{}}
var p: Point = point(n, text)
var r: Result[Int] = half(n)
var o: Int? = maybe(n)
"""
  for _ in range(3 + below(5)) {
    let next = statement(scope, 2, fails, false)
    code += next.code
    scope = next.scope
  }
  let fields = ["i: " + int(scope, 1, fails), "s: " + text(scope, 1, fails), "xs", "ss", "m", "p", "r", "o"].join(", ")
  let out = f"{{{fields}}}"
  code + (if fails { f"Ok({out})" } else { out }) + "\n}\n\n"
}

cli main(start: Int, count: Int) {
  seed = start
  var code = helpers
  for index in range(count) { code += case(index, index % 4 != 0) }
  print $code
}
