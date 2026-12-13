import Xsh.Calls.VariadicLayout

open Xsh.Calls.VariadicLayout
open Xsh.Calls.OrdinaryInvocation (Datum Ty)

private def int : Ty := .primitive .integer

private def datumText : Datum → String
  | .int value => toString value
  | .str value => reprStr value
  | .null => "null"
  | .ok value => s!"Ok({datumText value})"
  | .err value => s!"Err({reprStr value})"

private def integer (value : Int) : Item := ⟨int, .int value⟩
private def integerList (values : List Int) : String :=
  "[" ++ String.intercalate ", " (values.map toString) ++ "]"

structure Written where
  entry : Entry
  text : String

private def pos (value : Int) : Written := ⟨⟨0, .positional (integer value)⟩, toString value⟩

private def named (label : String) (value : Int) : Written :=
  ⟨⟨0, .named label (integer value)⟩, s!"{label}: {value}"⟩

private def literal (values : List Int) : Written :=
  ⟨⟨0, .literal (values.map integer)⟩, "@" ++ integerList values⟩

private def list (name : String) (values : List Int) : Written :=
  ⟨⟨0, .splice int (values.map Datum.int)⟩, "@" ++ name⟩

private def spread (fields : List (String × Int)) : Written :=
  ⟨⟨0, .spread (fields.map fun (label, value) => (label, integer value))⟩,
    "...{" ++ String.intercalate ", " (fields.map fun (label, value) => s!"{label}: {value}") ++ "}"⟩

private def ordinary := "pure collect(head: Int, label = 8, ...items: List[Int]) -> List[Int] { [head, label, @items] }"
private def nullable := "pure collect(head: Int? = 4, ...items: List[Int]) -> List[Int] { [head ?? 0, @items] }"
private def marker := "var trace = 0\nproc stamp(digit: Int, number: Int) [] -> Int { trace = trace * 10 + digit; number }\n"

structure Case where
  name : String
  arguments : List Written
  parameters : List Fixed := [⟨"head", int, none⟩, ⟨"label", int, some (0, .int 8)⟩]
  declarations : String := ordinary
  prelude : String := ""
  call : Option String := none
  trace : Bool := false
  /-- Projection performed by the nullable case's function body. -/
  nullableHead : Bool := false

private def cases : List Case :=
  let values := "const values = [6, 7]\n"
  let defaults := marker ++ "proc collect(head: Int, first = stamp(3, 8), second = stamp(4, 9), ...items: List[Int]) [] -> List[Int] { [head, first, second, @items] }"
  let defaultParameters : List Fixed :=
    [⟨"head", int, none⟩, ⟨"first", int, some (3, .int 8)⟩, ⟨"second", int, some (4, .int 9)⟩]
  [ { name := "empty-rest", arguments := [pos 4] },
    { name := "ordinary-rest-items", arguments := [pos 4, pos 5, pos 6, pos 7] },
    { name := "literal-fills-fixed-and-rest", arguments := [literal [4, 5, 6, 7]] },
    { name := "empty-literal-consumes-no-slot", arguments := [literal [], pos 4] },
    { name := "bound-splices-and-trailing-items",
      arguments := [pos 4, pos 5, list "values" [6, 7], pos 8, list "values" [6, 7]], prelude := values },
    { name := "bound-empty-rest-splice",
      arguments := [pos 4, pos 5, list "empty" []], prelude := "const empty: List[Int] = []\n" },
    { name := "bound-splice-cannot-fill-default", arguments := [pos 4, list "values" [6, 7]], prelude := values },
    { name := "bound-splice-cannot-fill-required", arguments := [list "values" [6, 7]], prelude := values },
    { name := "bound-splice-requires-list",
      arguments := [pos 4, pos 5, ⟨⟨0, .nonList⟩, "@scalar"⟩], prelude := "const scalar = 6\n" },
    { name := "bound-splice-element-mismatch",
      arguments := [pos 4, pos 5, ⟨⟨0, .splice (.primitive .string) [.str "six"]⟩, "@words"⟩],
      prelude := "const words = [\"six\"]\n" },
    { name := "spread-and-default", arguments := [spread [("head", 4)]] },
    { name := "spread-and-bound-rest", arguments := [spread [("label", 5), ("head", 4)], list "values" [6, 7], pos 8],
      prelude := values },
    { name := "spread-and-literal-rest", arguments := [spread [("label", 5), ("head", 4)], literal [6, 7]] },
    { name := "spread-route-splice-cannot-fill-fixed", arguments := [spread [("head", 4)], literal [5, 6, 7]] },
    { name := "spread-projects-visible-fields", arguments := [spread [("head", 4)]],
      declarations := ordinary ++ "\ntype Visible = {head: Int}\npure narrow(opts: Visible) -> List[Int] { collect(...opts) }",
      prelude := "const wider = {head: 4, hidden: 9}\n", call := some "narrow(wider)" },
    { name := "spread-unknown-slot", arguments := [spread [("head", 4), ("other", 7)]] },
    { name := "spread-cannot-name-rest", arguments := [spread [("head", 4), ("items", 7)]] },
    { name := "spread-duplicates-explicit-label", arguments := [spread [("head", 4)], named "head" 7] },
    { name := "spread-duplicates-position", arguments := [pos 4, spread [("head", 7)]] },
    { name := "spread-missing-required", arguments := [spread [("label", 5)]] },
    { name := "spread-requires-record", arguments := [⟨⟨0, .nonRecord⟩, "...values"⟩], prelude := values },
    { name := "spread-null-suppresses-default", declarations := nullable,
      arguments := [⟨⟨0, .spread [("head", ⟨.primitive .null, .null⟩)]⟩, "...{head: null}"⟩],
      parameters := [⟨"head", .optional int, some (0, .int 4)⟩], nullableHead := true },
    { name := "written-spread-and-splice-order", trace := true,
      declarations := marker ++ "pure collect(head: Int, label: Int, ...items: List[Int]) -> List[Int] { [head, label, @items] }",
      parameters := [⟨"head", int, none⟩, ⟨"label", int, none⟩],
      arguments := [⟨⟨1, .spread [("label", integer 5), ("head", integer 4)]⟩, "...{label: stamp(1, 5), head: 4}"⟩,
        ⟨⟨2, .splice int [.int 6, .int 7]⟩, "@{ let _ = stamp(2, 0); [6, 7] }"⟩,
        ⟨⟨3, .positional (integer 8)⟩, "stamp(3, 8)"⟩] },
    { name := "defaults-follow-spread-in-declaration-order", trace := true,
      declarations := defaults, parameters := defaultParameters,
      arguments := [⟨⟨1, .spread [("head", integer 4)]⟩, "...{head: stamp(1, 4)}"⟩] },
    { name := "supplied-default-slot-skips-its-event", trace := true,
      declarations := defaults, parameters := defaultParameters,
      arguments := [⟨⟨1, .spread [("head", integer 4)]⟩, "...{head: stamp(1, 4)}"⟩,
        ⟨⟨2, .named "first" (integer 5)⟩, "first: stamp(2, 5)"⟩] } ]

def main : IO Unit := do
  IO.println "# case, checker errors, call expression, call type"
  for case in cases do
    let args := String.intercalate ", " (case.arguments.map Written.text)
    let expression := case.call.getD s!"collect({args})"
    let program := s!"{case.prelude}{case.declarations}\nlet observed = {expression}"
    match bind case.parameters int (case.arguments.map Written.entry) with
    | .error fault =>
      IO.println s!"\n{case.name}\t{String.intercalate "," fault.codes}\t-\t-\n{program}\nlet _ = observed"
    | .ok bound =>
      let expected := (bound.fixed ++ bound.rest).map fun value =>
        match value with
        | .null => if case.nullableHead then "0" else "null"
        | value => datumText value
      let expected := "[" ++ String.intercalate ", " expected ++ "]"
      IO.println s!"\n{case.name}\t-\t{expression}\tList[Int]\n{program}\nassert observed == {expected}"
      if case.trace then
        let trace := (bound.events.filter (· != 0)).foldl (fun result digit => result * 10 + digit) 0
        IO.println s!"assert trace == {trace}"
