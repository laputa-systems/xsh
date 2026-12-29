import Xsh.Maps.Literal

open Xsh.Maps.Literal
open Xsh.Values.MapPresence (EntryValue FiniteMap lookup empty set nullAsAbsenceLookup)

/-! Replay a finite, already checked string-key domain with nullable integer
payloads. Source expressions and oracle inputs share each written item;
the existing map model alone derives order, presence, and outcomes. -/

private def keyAt (key : Fin 3) : String :=
  if key.val = 0 then "a" else if key.val = 1 then "z" else "é"

private abbrev space : CheckedKeySpace where
  domain := .string
  size := 3
  keyAt := keyAt
  keyAt_injective := by
    show ∀ (a b : Fin 3), keyAt a = keyAt b → a = b
    decide +kernel
  keyAt_ordered := by
    show ∀ (a b : Fin 3), a.val < b.val → keyAt a ≤ keyAt b
    decide +kernel

private inductive Written where
  | entry (id : Nat) (key : Option (Fin 3)) (value : Option (EntryValue Nat))
  | spread (id : Nat) (entries : Option (List (Fin 3 × EntryValue Nat)))
  deriving Inhabited

private def Written.id : Written → Nat
  | .entry id .. => id
  | .spread id .. => id

private def Written.item : Written → Item 3
  | .entry id .. => .entry id
  | .spread id .. => .spread id

private def mapOf (entries : List (Fin 3 × EntryValue Nat)) : FiniteMap 3 Nat :=
  entries.foldl (fun map (key, value) => set map key value) (empty 3 Nat)

private def evaluators (items : List Written) : Evaluators 3 Nat where
  key := fun id => match items.find? (fun item => item.id == id) with
    | some (.entry _ result _) => result
    | _ => none
  value := fun id => match items.find? (fun item => item.id == id) with
    | some (.entry _ _ result) => result
    | _ => none
  spread := fun id => match items.find? (fun item => item.id == id) with
    | some (.spread _ result) => result.map mapOf
    | _ => none

private def entry (id : Nat) (key : Fin 3) (value : Nat) : Written :=
  .entry id (some key) (some (.payload value))

private def sp (id : Nat) (entries : List (Fin 3 × EntryValue Nat)) : Written :=
  .spread id (some entries)

private structure Scenario where
  name : String
  items : List Written
  overwrittenHead : Bool := false

private def cases : List Scenario := [
  ⟨"key_value_order", [entry 1 2 90, entry 2 0 12, entry 3 1 13], false⟩,
  ⟨"duplicate_entry", [entry 4 0 10, entry 5 0 11], true⟩,
  ⟨"spread_replaces_entry", [entry 6 0 10, entry 7 2 12,
      sp 8 [(0, .payload 20), (1, .payload 21)]], false⟩,
  ⟨"entry_replaces_spread", [sp 9 [(0, .payload 31), (2, .payload 32)],
      entry 10 0 33], false⟩,
  ⟨"null_is_present", [entry 11 0 40, sp 12 [(0, .null)], entry 13 1 41], false⟩,
  ⟨"key_failure", [entry 14 0 50, .entry 15 none (some (.payload 51)),
      entry 16 2 52], false⟩,
  ⟨"value_failure", [entry 17 0 60, .entry 18 (some 1) none,
      sp 19 [(2, .payload 61)]], false⟩,
  ⟨"spread_failure", [entry 20 0 70, .spread 21 none, entry 22 1 71], false⟩]

private def listText (items : List String) : String :=
  "[" ++ String.intercalate ", " items ++ "]"

private def valueText : EntryValue Nat → String
  | .null => "null"
  | .payload value => toString value

private def keyText (key : Fin 3) : String := reprStr (keyAt key)

private def mapText (entries : List (Fin 3 × EntryValue Nat)) : String :=
  "{" ++ String.intercalate ", " (entries.map fun (key, value) =>
    "[" ++ keyText key ++ "]: " ++ valueText value) ++ "}"

private def mark (event : EvalEvent) : String :=
  match event with
  | .key id => s!"k{id}"
  | .value id => s!"v{id}"
  | .spread id => s!"s{id}"

private def errorText (event : EvalEvent) : String := "map literal failure " ++ mark event

private def expression (event : EvalEvent) (value : Option String) (fallback : String) : String :=
  "{ trace += [" ++ reprStr (mark event) ++ "]; " ++
    (value.getD ("assert false, " ++ reprStr (errorText event) ++ "; " ++ fallback)) ++ " }"

private def renderItem : Written → String
  | .entry id key value =>
    "[" ++ expression (.key id) (key.map keyText) "\"a\"" ++ "]: " ++
      expression (.value id) (value.map valueText) "0"
  | .spread id entries =>
    "..." ++ expression (.spread id) (entries.map mapText) "{a: 0}"

private def message : EvalError → String
  | .keyFailure id => errorText (.key id)
  | .valueFailure id => errorText (.value id)
  | .spreadFailure id => errorText (.spread id)

private def observed (c : Scenario) (mutation : String) : EvalResult (FiniteMap 3 Nat) :=
  let items := c.items.map Written.item
  let result := evaluate space (evaluators c.items)
    (if mutation == "skip-overwritten" && c.overwrittenHead
      then skipEarlierOverwrittenEntry items else items)
  if mutation == "null-as-absence" then
    {result with outcome := result.outcome.map fun map => ⟨nullAsAbsenceLookup map⟩}
  else result

private def render (c : Scenario) (mutation : String) : String :=
  let result := observed c mutation
  let outcome := match result.outcome with
    | .ok map =>
      let keys := orderedPresentKeys space map
      let values := keys.filterMap (lookup map)
      "  assert outcome == Ok(())\n" ++
      "  assert held.keys() == " ++ listText (keys.map keyText) ++ "\n" ++
      "  let expected: List[Int?] = " ++ listText (values.map valueText) ++ "\n" ++
      "  assert held.values() == expected"
    | .error error =>
      "  if let Err(failure) = outcome {\n    assert " ++ reprStr (message error) ++
      " in failure.message\n  } else { assert false, \"expected map construction failure\" }\n" ++
      "  assert held == sentinel"
  String.intercalate "\n" [
    "test test_lean_map_literal_" ++ c.name ++ " {",
    "  var trace = []",
    "  let sentinel: Map[Int?] = {z: 999}",
    "  var held = sentinel",
    "  let outcome: Result[Unit] = try {",
    "    held = {",
    String.intercalate ",\n" (c.items.map fun item => "      " ++ renderItem item),
    "    }",
    "  }",
    outcome,
    "  assert trace == " ++ listText (result.trace.map (reprStr ∘ mark)),
    "}", ""]

def main (args : List String) : IO Unit := do
  IO.println "# Generated from Xsh.Maps.Literal; do not edit the observations by hand."
  let mutation := match args with
    | ["--skip-overwritten"] => "skip-overwritten"
    | ["--null-as-absence"] => "null-as-absence"
    | _ => ""
  IO.print (String.intercalate "\n" (cases.map fun c => render c mutation))
