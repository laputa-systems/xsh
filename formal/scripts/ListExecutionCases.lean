import Xsh.Semantics.ListExecution

open Xsh.Semantics.ListExecution

/-! Finite two-source list comprehension observations derived from the existing
ListExecution model. A scenario supplies the same parameters to the source
builder and to the executable model; only the latter derives outcomes. -/
private structure Scenario where
  name : String
  outer : List Nat := [1, 2, 3]
  outerFails : Bool := false
  innerFailsAt : Option Nat := none
  filterFailsAt : Option Nat := none
  projectionFailsAt : Option Nat := none
  rejectAll : Bool := false

private def scenarios : List Scenario := [
  {name := "dependent_inner_order"},
  {name := "empty_outer", outer := [], innerFailsAt := some 1},
  {name := "reject_all", rejectAll := true, filterFailsAt := some 1},
  {name := "outer_failure", outerFails := true},
  {name := "inner_failure", innerFailsAt := some 2},
  {name := "filter_failure", filterFailsAt := some 2},
  {name := "projection_failure", projectionFailsAt := some 2}]

private def program (c : Scenario) : Program Nat Nat Nat String where
  outerSource := fun _ => if c.outerFails then .error "outer failed" else .ok c.outer
  innerSource := fun a => if c.innerFailsAt == some a then .error "inner failed"
    else .ok [a, a + 10]
  filters := [fun a b => .ok (!c.rejectAll && a == b),
    fun a _ => if c.filterFailsAt == some a then .error "filter failed" else .ok true]
  projection := fun a b => if c.projectionFailsAt == some a then .error "projection failed"
    else .ok (a * 10 + b)

private def event : Event Nat Nat Nat String → String
  | .outerSource _ => "o"
  | .innerSource a _ => s!"i:{a}"
  | .filter k a b _ => s!"f{k}:{a}:{b}"
  | .projection a b _ => s!"p:{a}:{b}"

private def failureMessage : Failure Nat Nat String → String
  | .outerSource msg | .innerSource _ msg | .filter _ _ _ msg | .projection _ _ msg => msg

private def listLiteral (showItem : α → String) (items : List α) : String :=
  "[" ++ String.intercalate ", " (items.map showItem) ++ "]"

private def allows (stop : Option Nat) : String :=
  match stop with | some a => s!"a != {a}" | none => "true"

private def render (c : Scenario) (mutated : Bool) : String := Id.run do
  let observations := if mutated && c.name == "dependent_inner_order" then
    hoistedInnerSourceMutation (program c) else evaluate (program c)
  let outerGuard := if c.outerFails then "false" else "true"
  let firstFilter := if c.rejectAll then "false" else "a == b"
  let result := match observations.outcome with
    | .ok values => "  assert outcome == Ok(())\n  assert held == " ++ listLiteral toString values
    | .error failure =>
      "  if let Err(failure) = outcome {\n    assert " ++ reprStr (failureMessage failure) ++
      " in failure.message\n  } else { assert false, \"expected comprehension failure\" }\n  assert held == [999]"
  return String.intercalate "\n" [
    "test test_lean_list_comprehension_" ++ c.name ++ " {",
    "  var trace = []",
    "  var held = [999]",
    "  let outcome: Result[Unit] = try {",
    "    held = [",
    "      { trace += [f\"p:{a}:{b}\"]; assert " ++ allows c.projectionFailsAt ++ ", \"projection failed\"; a * 10 + b }",
    "      for a in { trace += [\"o\"]; assert " ++ outerGuard ++ ", \"outer failed\"; " ++ "let selected = " ++ listLiteral toString c.outer ++ "; selected }",
    "      for b in { trace += [f\"i:{a}\"]; assert " ++ allows c.innerFailsAt ++ ", \"inner failed\"; [a, a + 10] }",
    "      if { trace += [f\"f0:{a}:{b}\"]; " ++ firstFilter ++ " }",
    "      if { trace += [f\"f1:{a}:{b}\"]; assert " ++ allows c.filterFailsAt ++ ", \"filter failed\"; true }",
    "    ]",
    "  }",
    result,
    "  assert trace == " ++ listLiteral reprStr (observations.trace.map event),
    "}", ""]

def main (args : List String) : IO Unit := do
  IO.println "# Generated from Xsh.Semantics.ListExecution; do not edit the observations by hand."
  IO.print (String.intercalate "\n" (scenarios.map fun c => render c (args == ["--hoisted"])))
