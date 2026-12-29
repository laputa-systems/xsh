import Xsh.Lists.Splice

open Xsh.Lists.Splice

/-! A small homogeneous subset of the existing literal model, with native
source and expected observations rendered from each shared list of parts. -/
private structure Scenario where
  name : String
  parts : List ListPart
  nested : Bool := false

private def elt (event value : Nat) : ListPart := .element ⟨event, .ok (.atom value)⟩
private def spl (event : Nat) (values : List Nat) : ListPart :=
  .splice ⟨event, .ok (values.map LiteralValue.atom)⟩

private def cases : List Scenario := [
  ⟨"written_order", [elt 10 1, spl 20 [2, 3], elt 30 4], false⟩,
  ⟨"empty_splice", [elt 1 7, spl 2 [], elt 3 8], false⟩,
  ⟨"duplicates", [elt 11 4, spl 12 [4, 9, 4]], false⟩,
  ⟨"nested_element", [.element ⟨4, .ok (.list [.atom 5, .atom 6])⟩,
      .splice ⟨5, .ok [.list [.atom 7], .list [.atom 8, .atom 9]]⟩], true⟩,
  ⟨"element_failure", [elt 31 1, .element ⟨32, .error 90⟩, spl 33 [3]], false⟩,
  ⟨"splice_failure", [spl 41 [1, 2], .splice ⟨42, .error 91⟩, elt 43 3], false⟩,
  ⟨"failed_after_splice", [spl 51 [1, 2], .element ⟨52, .error 92⟩, elt 53 3], false⟩,
  ⟨"hoisting_witness", [elt 61 1, spl 62 [2]], false⟩]

private def listLiteral (showItem : α → String) (items : List α) : String :=
  "[" ++ String.intercalate ", " (items.map showItem) ++ "]"

private def renderValue : Nat → LiteralValue → String
  | _, .atom value => toString value
  | 0, .list _ => "[]"
  | depth + 1, .list values => listLiteral (renderValue depth) values

private def failureMessage (failure : Nat) : String := s!"splice witness failure {failure}"

private def renderExpression (expression : Expression α) (showValue : α → String)
    (fallback : String) : String :=
  let result := match expression.answer with
    | .ok value => showValue value
    | .error failure => "assert false, " ++ reprStr (failureMessage failure) ++ "; " ++ fallback
  "{ trace += [" ++ toString expression.event ++ "]; " ++ result ++ " }"

private def renderPart (part : ListPart) (nested : Bool) : String :=
  let fallback := if nested then "[0]" else "0"
  match part with
  | .element expression => renderExpression expression (renderValue 2) fallback
  | .splice expression => "@" ++ renderExpression expression
      (fun values => if values.isEmpty then "let items = []; items" else listLiteral (renderValue 2) values)
      ("[" ++ fallback ++ "]")

private def observed (c : Scenario) (mutated : Bool) : Evaluation (List LiteralValue) :=
  if mutated then
    match c.parts with
    | [.element element, .splice splice] => evaluateHoistedSplice element splice
    | _ => evaluateListLiteral c.parts
  else evaluateListLiteral c.parts

private def render (c : Scenario) (mutated : Bool) : String := Id.run do
  let sentinel := if c.nested then "[[999]]" else "[999]"
  let outcome := match observed c mutated with
    | .published values _ => "  assert outcome == Ok(())\n  assert held == " ++ listLiteral (renderValue 2) values
    | .failed failure _ =>
      "  if let Err(failure) = outcome {\n    assert " ++ reprStr (failureMessage failure) ++
      " in failure.message\n  } else { assert false, \"expected list construction failure\" }\n  assert held == " ++ sentinel
  return String.intercalate "\n" [
    "test test_lean_list_splice_" ++ c.name ++ " {",
    "  var trace = []",
    "  var held = " ++ sentinel,
    "  let outcome: Result[Unit] = try {",
    "    held = [",
    String.intercalate ",\n" (c.parts.map fun part => "      " ++ renderPart part c.nested),
    "    ]",
    "  }",
    outcome,
    "  assert trace == " ++ listLiteral toString (eventsOf (observed c mutated)),
    "}", ""]

def main (args : List String) : IO Unit := do
  IO.println "# Generated from Xsh.Lists.Splice; do not edit the observations by hand."
  IO.print (String.intercalate "\n" (cases.map fun c => render c (args == ["--hoisted"])))
