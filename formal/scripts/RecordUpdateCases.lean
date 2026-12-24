import Xsh.Records.Update

open Xsh.Records.Update
open Xsh.Values

/-! Finite checked updates over the model's existing nested record. Each
written replacement provides the same path, event, and value or failure to
native source rendering and the independent executable update model. -/

private inductive Action where
  | literal (value : CompositeValue)
  | failure (code : Nat)
  | changeSource (source value : CompositeValue)
  | readSource (path : FieldPath)

private structure Written where
  path : FieldPath
  tag : Nat
  action : Action

private structure Scenario where
  name : String
  updates : List Written
  baseFailure : Option Nat := none

private def cases : List Scenario := [
  ⟨"nested_sibling", [⟨["build","jobs"], 41, .literal intOneValue⟩], none⟩,
  ⟨"ordered_disjoint", [⟨["build","jobs"], 41, .literal intOneValue⟩,
      ⟨["build","flags","debug"], 73, .literal (.boolean true)⟩], none⟩,
  ⟨"reverse_disjoint", [⟨["build","flags","debug"], 73, .literal (.boolean true)⟩,
      ⟨["build","jobs"], 41, .literal intOneValue⟩], none⟩,
  ⟨"nested_disjoint", [⟨["build","flags","debug"], 11, .literal (.boolean true)⟩,
      ⟨["build","flags","optimize"], 22, .literal (.boolean false)⟩,
      ⟨["name"], 33, .literal (.string "renamed")⟩], none⟩,
  ⟨"replacement_failure", [⟨["build","jobs"], 41, .literal intOneValue⟩,
      ⟨["build","flags","debug"], 73, .failure 7⟩,
      ⟨["name"], 99, .literal (.string "later")⟩], none⟩,
  ⟨"base_failure", [⟨["build","jobs"], 41, .literal intOneValue⟩], some 8⟩,
  ⟨"snapshot_and_live_source", [
      ⟨["name"], 11, .changeSource changedExternalSource (.string "renamed")⟩,
      ⟨["build","flags","optimize"], 22, .readSource ["build","flags","debug"]⟩], none⟩]

private def evaluate (item : Written) : Replacement Nat CompositeValue :=
  ⟨item.path, fun _ world => match item.action with
    | .literal value => ⟨.ok value, world, [.replacement item.tag]⟩
    | .failure code => ⟨.error code, world, [.replacement item.tag]⟩
    | .changeSource source value => ⟨.ok value, source, [.replacement item.tag]⟩
    | .readSource path => match valueAtPath? world path with
      | some value => ⟨.ok value, world, [.replacement item.tag]⟩
      | none => ⟨.error 999, world, [.replacement item.tag]⟩⟩

private def observe (scenario : Scenario) (mutated : Bool) : UpdateResult Nat CompositeValue :=
  let result := evaluateRecordUpdate
    (fun world => ⟨match scenario.baseFailure with
      | some code => .error code
      | none => .ok world, world, [.base 90]⟩)
    nestedBase (scenario.updates.map evaluate)
  if mutated && scenario.name == "nested_sibling" then
    match shallowUpdateMutation nestedBase "build" "jobs" intOneValue with
    | some value => {result with outcome := .ok value}
    | none => result
  else result

-- The finite values above contain only named records, Int, Bool and Str.
-- Source syntax keeps authored field order; JSON observations sort field
-- names as the ordinary runtime encoder does for these records.
private def showValue (json : Bool) : Nat → CompositeValue → String
  | _, .integer value => toString value.val
  | _, .boolean value => if value then "true" else "false"
  | _, .string value => reprStr value
  | depth + 1, .record fields =>
    let fields := if json then fields.mergeSort (fun left right => left.1 ≤ right.1) else fields
    let separator := if json then "," else ", "
    "{" ++ String.intercalate separator (fields.map fun (name,value) =>
      (if json then reprStr name ++ ":" else name ++ ": ") ++ showValue json depth value) ++ "}"
  | _, _ => "null"

private def sourceText := showValue false 4
private def jsonText := showValue true 4
private def message (code : Nat) : String := s!"record update witness failure {code}"

private def renderStep (item : Written) : String :=
  let expression := match item.action with
    | .literal value => sourceText value
    | .failure code => "assert false, " ++ reprStr (message code) ++ "; " ++
      sourceText ((valueAtPath? nestedBase item.path).getD .null)
    | .changeSource source value => "source = " ++ sourceText source ++ "; " ++ sourceText value
    | .readSource path => "source." ++ String.intercalate "." path
  String.intercalate "." item.path ++ ": { trace += [" ++ toString item.tag ++ "]; " ++ expression ++ " }"

private def traceText (trace : List UpdateEvent) : String :=
  "[" ++ String.intercalate ", " (trace.map fun event => toString (match event with
    | .base tag | .replacement tag => tag)) ++ "]"

private def render (scenario : Scenario) (mutated : Bool) : String :=
  let result := observe scenario mutated
  let baseExpr := "{ trace += [90]; " ++
    (match scenario.baseFailure with
      | some code => "if trace.len() == 1 { assert false, " ++ reprStr (message code) ++ " }; source"
      | none => "source") ++ " }"
  let outcome := match result.outcome with
    | .ok value =>
      "  assert outcome == Ok(())\n  assert json.encode(held)? == " ++ reprStr (jsonText value)
    | .error (.expression code) =>
      "  if let Err(failure) = outcome {\n    assert " ++ reprStr (message code) ++
      " in failure.message\n  } else { assert false, \"expected record update failure\" }\n  assert json.encode(held)? == " ++
      reprStr (jsonText nestedBase)
    | .error _ => "  assert false, \"unexpected model target failure\""
  String.intercalate "\n" [
    "test test_lean_record_update_" ++ scenario.name ++ " {",
    "  var trace = []",
    "  var source = " ++ sourceText nestedBase,
    "  let alias = source",
    "  var held = source",
    "  let outcome: Result[Unit] = try {",
    "    held = {",
    "      ..." ++ baseExpr ++ ",",
    String.intercalate ",\n" (scenario.updates.map fun step => "      " ++ renderStep step),
    "    }",
    "  }",
    outcome,
    "  assert trace == " ++ traceText result.trace,
    "  assert json.encode(alias)? == " ++ reprStr (jsonText nestedBase),
    "  assert json.encode(source)? == " ++ reprStr (jsonText result.state),
    "}", ""]

def main (args : List String) : IO Unit := do
  IO.println "# Generated from Xsh.Records.Update; do not edit the observations by hand."
  IO.print (String.intercalate "\n" (cases.map fun scenario => render scenario (args == ["--shallow"])))
