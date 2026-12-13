import Xsh.Typing.OrdinaryIteration

open Xsh.Typing.OrdinaryIteration
open Xsh.Typing.ResultControl (Context Ty)

structure Case where
  label : String
  source : String
  verdict : Verdict
  item : Option String := none
  rangeCall : Option String := none

def sourceCase (label source : String) (context : Context) (ty : Ty)
    (item : Option String := none) (writesItem : Bool := false) : Case :=
  let verdict := checkSource context (.checked ty)
  { label, source, verdict := { verdict with errors := verdict.errors ++
      (if writesItem then checkItemWrite else []) }, item }

def rangeCase (label source expression : String) (bounds : List Bound)
    (item : Option String := none) : Case :=
  { label, source, verdict := checkSource .script (.builtinRange bounds), item,
    rangeCall := some expression }

def cases : List Case :=
  let int : Ty := .primitive .integer
  let str : Ty := .primitive .string
  let error : Ty := .primitive .error
  let localError : Ty := .errorFamily "LocalError"
  let otherError : Ty := .errorFamily "OtherError"
  let ints : Ty := .list int
  let result (type : Ty) : Ty := .result type error
  let families := "error LocalError = Bad(message: Str)\nerror OtherError = Wrong(message: Str)\n"
  [
    sourceCase "list-int-item"
      "for item in [1, 2] { let observed = item; let _ = observed }"
      .script ints (some "item"),
    sourceCase "list-str-item"
      "for item in [\"a\", \"b\"] { let observed = item; let _ = observed }"
      .script (.list str) (some "item"),
    sourceCase "list-item-immutable"
      "for item in [1, 2] { item = 3 }" .script ints none true,
    sourceCase "result-list-item"
      "proc inspect(input: Result[List[Int]]) [error] -> Unit { for item in input { let observed = item; let _ = observed } }"
      (.procedure true none) (result ints) (some "item"),
    sourceCase "result-list-pure-capture"
      "pure inspect(input: Result[List[Int]]) -> Result[Unit] { let caught: Result[Unit] = try { for item in input { let _ = item } }; caught }"
      .capture (result ints),
    sourceCase "result-list-pure-result"
      "pure inspect(input: Result[List[Int]]) -> Result[Unit] { for item in input { let _ = item }; Ok() }"
      (.pureFunction (some error)) (result ints),
    sourceCase "result-list-pure-value"
      "pure inspect(input: Result[List[Int]]) -> Unit { for item in input { let _ = item } }"
      (.pureFunction none) (result ints),
    sourceCase "result-list-missing-effect"
      "proc inspect(input: Result[List[Int]]) [] -> Result[Unit] { for item in input { let _ = item }; Ok() }"
      (.procedure false (some error)) (result ints),
    sourceCase "result-list-error-widens"
      (families ++ "pure inspect(input: Result[List[Int], LocalError]) -> Result[Unit] { for item in input { let _ = item }; Ok() }")
      (.pureFunction (some error)) (.result ints localError),
    sourceCase "result-list-error-incompatible"
      (families ++ "pure inspect(input: Result[List[Int], LocalError]) -> Result[Unit, OtherError] { for item in input { let _ = item }; Ok() }")
      (.pureFunction (some otherError)) (.result ints localError),
    sourceCase "invalid-int"
      "for item in 1 { let _ = item }" .script int,
    sourceCase "invalid-any"
      "proc inspect(input: Any) -> Unit { for item in input { let _ = item } }"
      (.procedure true none) (.primitive .any),
    sourceCase "invalid-result-int"
      "for item in Ok(1) { let _ = item }" .script (result int),
    sourceCase "invalid-nested-result"
      "for item in Ok(Ok([1, 2])) { let _ = item }" .script (result (result ints)),
    sourceCase "invalid-optional-list"
      "pure inspect(input: List[Int]?) -> Unit { for item in input { let _ = item } }"
      (.pureFunction none) (.optional ints),
    rangeCase "range-count"
      "for item in range(4) { let observed = item; let _ = observed }"
      "range(4)" [.positional int] (some "item"),
    rangeCase "range-bounds"
      "for item in range(3, -1) { let observed = item; let _ = observed }"
      "range(3, -1)" [.positional int, .positional int] (some "item"),
    rangeCase "range-arity"
      "for item in range() { let _ = item }" "range()" [],
    rangeCase "range-named"
      "for item in range(end: 4) { let _ = item }" "range(end: 4)" [.named int],
    rangeCase "range-bound-type"
      "for item in range(1, \"4\") { let _ = item }" "range(1, \"4\")" [.positional int, .positional str],
    { (sourceCase "shadowed-range"
      "pure range(count: Int) -> List[Str] { if count > 0 { [\"item\"] } else { [] } }\nfor item in range(4) { let observed = item; let _ = observed }"
      .script (.list str) (some "item")) with rangeCall := some "range(4)" }
  ]

private def spelling : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | _ => none

def main : IO Unit := do
  IO.println "# case, checker errors, item expression, item type, checked range call"
  for c in cases do
    let (expression, type) ← match c.item with
      | none => pure ("-", "-")
      | some text =>
        match c.verdict.item.bind spelling with
        | some type => pure (text, type)
        | none => throw (IO.userError s!"{c.label}: missing observed item type")
    let codes := if c.verdict.errors.isEmpty then "-" else String.intercalate "," c.verdict.errors
    let checkedRange := c.rangeCall.map (fun call => (if c.verdict.builtinRange then "+" else "-") ++ call) |>.getD "-"
    IO.println s!"\n{c.label}\t{codes}\t{expression}\t{type}\t{checkedRange}"
    IO.println c.source
