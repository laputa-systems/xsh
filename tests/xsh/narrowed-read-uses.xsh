# Every use of a value that a type test narrowed runs, wherever the value is
# stored and whichever form the test takes. A use that the checker accepts and
# the verifier cannot prove stops the whole program when it loads.

type Case = {body: Str, out: Str}

type Kind = {name: Str, value: Str, other: Str, uses: List[Case]}

const PRELUDE = """type Rec = {n: Int}
pure same(x) { x }
"""

pure kinds() -> List[Kind] {
  [
    Kind(name: "Int", value: "3", other: "Str", uses: [
      Case(body: "let r@id = w + @v\nout = f\"{r@id}\"", out: "8"),
      Case(body: "w += @v\nw = @v * w\nout = f\"{w}\"", out: "24"),
      Case(body: "for i in range(@v) { out = f\"{out}{i}\" }", out: "012"),
      Case(body: "if @v < w and w > @v { out = \"less\" }", out: "less"),
      Case(body: "out = f\"{[0, 1, 2, 7][@v]}\"", out: "7"),
      Case(body: "out = f\"{same(@v)}{same({a: @v}).a}{same({a: [@v]}).a[0]}\"", out: "333"),
      Case(body: "let r@id = [1] |> map { |x| x + @v }\nout = f\"{r@id[0]}\"", out: "4"),
      Case(body: "let r@id = [1] |> map { |_| @v }\nout = f\"{r@id[0]}\"", out: "3"),
    ]),
    Kind(name: "Str", value: "\"a\"", other: "Int", uses: [
      Case(body: "let r@id = @v + \"x\"\nout = r@id + @v", out: "axa"),
      Case(body: "let m@id: Map[Int] = {a: 1}\nif @v in m@id { out = f\"{m@id[@v]}\" }", out: "1"),
      Case(body: "if \"a\" in @v { out = \"in\" }", out: "in"),
      Case(body: "if @v.starts_with(\"a\") { out = f\"{w + @v.byte_len()}\" }", out: "6"),
      Case(body: "if @v.trim() == \"\" { out = \"empty\" } else { out = same(@v) }", out: "a"),
    ]),
    Kind(name: "Bool", value: "true", other: "Int", uses: [
      Case(body: "if @v { out = \"yes\" }", out: "yes"),
      Case(body: "if !@v or w == 0 { out = \"no\" } else { out = \"yes\" }", out: "yes"),
      Case(body: "while @v {\nout = \"once\"\nbreak\n}", out: "once"),
    ]),
    Kind(name: "List[Int]", value: "[4]", other: "Int", uses: [
      Case(body: "w = w + @v[0]\nout = f\"{w}\"", out: "9"),
      Case(body: "if 4 in @v { out = \"in\" }", out: "in"),
      Case(body: "for x in @v + [5] { out = f\"{out}{x}\" }", out: "45"),
    ]),
    Kind(name: "Rec", value: "Rec(n: 6)", other: "Int", uses: [
      Case(body: "w = w + @v.n\nout = f\"{w}\"", out: "11"),
      Case(body: "let r@id = @v\nout = f\"{r@id.n}{same(@v).n}\"", out: "66"),
    ]),
  ]
}

pure narrowed(id: Int, form: Int, read: Str, kind: Str, body: Str, leave: Str) -> Str {
  let tested = f"{read} is {kind}"
  let used = body.replace("@v", with: read).replace("@id", with: f"{id}")
  match (form + id) % 4 {
    0 => f"if {tested} {{\n{used}\n}}",
    1 => f"if !({tested}) {{ {leave} }}\n{used}",
    2 => f"if w == 5 and {tested} {{\n{used}\n}}",
    else => f"let ok{id} = {tested}\nif ok{id} {{\n{used}\n}}",
  }
}

type Program = {source: Str, out: List[Str]}

pure in_functions(form: Int) -> Program {
  var source = PRELUDE
  var calls = ""
  var out = []
  for kind in kinds() {
    for case in kind.uses {
      for stored in ["Any", f"Union[{kind.other}, {kind.name}]"] {
        for place in ["parameter", "variable", "field"] {
          # The checker does not narrow what a stage reads from a variable.
          continue if place == "variable" and "|>" in case.body
          let id = out.len()
          let read = if place == "field" { "h.v" } else { "v" }
          let parameter = if place == "field" { f"h: Holder{id}" } else if place == "variable" { f"p: {stored}" } else { f"v: {stored}" }
          let declared = if place == "variable" { "var v = p\n" } else { "" }
          let written = if place == "variable" { "v = p\n" } else { "" }
          let body = narrowed(id, form, read, kind.name, case.body, "return \"left\"")
          source += f"type Holder{id} = {{v: {stored}, z: Int}}\npure f{id}({parameter}) -> Str {{\n{declared}var w = 5\nvar out = \"\"\n{body}\n{written}w = 0\nout\n}}\n"
          let value = if place == "field" { f"{{v: {kind.value}, z: 1}}" } else { kind.value }
          calls += f"print (f{id}({value}))\n"
          out += [case.out]
        }
      }
    }
  }

  Program(source + calls, out)
}

pure at_top_level(form: Int) -> Program {
  var source = PRELUDE + "var w = 5\nvar out = \"\"\n"
  var out = []
  for kind in kinds() {
    for case in kind.uses {
      for stored in ["Any", f"Union[{kind.other}, {kind.name}]"] {
        for binding in ["let", "var"] {
          continue if binding == "var" and "|>" in case.body
          let id = out.len()
          let body = narrowed(id, form, f"v{id}", kind.name, case.body, "exit 4")
          let written = if binding == "var" { f"v{id} = {kind.value}\n" } else { "" }
          source += f"{binding} v{id}: {stored} = {kind.value}\n{body}\nprint (out)\n{written}w = 5\nout = \"\"\n"
          out += [case.out]
        }
      }
    }
  }

  Program(source, out)
}

test test_every_use_of_a_type_tested_value_runs_in_a_function { |ctx|
  for form in range(4) {
    let program = in_functions(form)
    let ran = test.expect(ctx, program.source, status: 0)?
    assert ran.stdout == program.out.join("\n") + "\n", ran.stdout
  }
}

test test_every_use_of_a_type_tested_value_runs_at_the_top_level { |ctx|
  for form in range(4) {
    let program = at_top_level(form)
    let ran = test.expect(ctx, program.source, status: 0)?
    assert ran.stdout == program.out.join("\n") + "\n", ran.stdout
  }
}
