import Xsh.Semantics.ListAccess

open Xsh.Semantics.ListAccess

/-! Native replay of finite List read, assignment-index, and slice-bound
observations from the existing integer-index model. The same Index and bound
values render the source and feed the model. Runtime error kind and the
unreachable sentinel only distinguish failure from a returned value. -/

private inductive Operation where
  | read (index : Index)
  | assign (index : Index) (replacement : Int)
  | slice (start stop : Option Int)

private structure Scenario where
  name : String
  items : List Int
  operation : Operation

private def items : List Int := [10, 20, 30]

private def cases : List Scenario := [
  ⟨"literal_positive", items, .read (.literal 1)⟩,
  ⟨"literal_negative", items, .read (.literal (-1))⟩,
  ⟨"literal_negative_length", items, .read (.literal (-3))⟩,
  ⟨"literal_zero", items, .read (.literal 0)⟩,
  ⟨"computed_positive", items, .read (.computed 1)⟩,
  ⟨"computed_negative", items, .read (.computed (-1))⟩,
  ⟨"literal_too_negative", items, .read (.literal (-4))⟩,
  ⟨"computed_too_large", items, .read (.computed 3)⟩,
  ⟨"assignment_positive", items, .assign (.literal 1) 99⟩,
  ⟨"assignment_computed", items, .assign (.computed 2) 98⟩,
  ⟨"assignment_negative_literal", items, .assign (.literal (-1)) 97⟩,
  ⟨"assignment_negative_computed", items, .assign (.computed (-1)) 96⟩,
  ⟨"assignment_too_large", items, .assign (.computed 3) 95⟩,
  ⟨"slice_clamped", items, .slice (some (-8)) (some 12)⟩,
  ⟨"slice_negative", [10,20,30,40], .slice (some (-3)) (some (-1))⟩,
  ⟨"slice_reversed", items, .slice (some 2) (some 1)⟩,
  ⟨"slice_omitted_start", items, .slice none (some (-1))⟩,
  ⟨"slice_omitted_stop", items, .slice (some 1) none⟩,
  ⟨"slice_empty", [], .slice (some (-2)) (some 4)⟩]

private def showList (values : List Int) : String :=
  "[" ++ String.intercalate ", " (values.map toString) ++ "]"

private def jsonList (values : List Int) : String :=
  "[" ++ String.intercalate "," (values.map toString) ++ "]"

private def sourceList (values : List Int) : String :=
  match values.getLast? with
  | none => "[]"
  | some last => showList (values.take (values.length - 1)) ++ ".push(" ++ toString last ++ ")"

private def indexSource : Index → String × String
  | .literal n => ("", toString n)
  | .computed n => ("let offset = " ++ toString n ++ "\n", "offset")

private def renderChild (source : String) (expected : Option String) : String :=
  match expected with
  | some text => "  let output = test.expect(ctx, " ++ reprStr source ++ ", status: 0)?\n" ++
      "  assert output.stdout == " ++ reprStr ("before\n" ++ text ++ "\nafter\n") ++ ", output.stdout"
  | none => "  let output = test.expect(ctx, " ++ reprStr source ++ ", status: 3)?\n" ++
      "  assert output.stdout == \"before\\n\", output.stdout\n" ++
      "  assert \"index-out-of-range\" in output.stderr, output.stderr"

private def render (scenario : Scenario) (mutated : Bool) : String :=
  let name := "test test_lean_list_access_" ++ scenario.name
  let list := showList scenario.items
  match scenario.operation with
  | .read index =>
      let expected := match index with
        | .computed n =>
          if mutated then (computedNegativeFromEndMutation scenario.items.length n).bind
            (fun position => scenario.items[position]?) else readList? scenario.items index
        | _ => readList? scenario.items index
      let (binding, positionSource) := indexSource index
      let source := "let values: List[Int] = " ++ sourceList scenario.items ++ "\n" ++ binding ++
        "print \"before\"\nprint (values[" ++ positionSource ++ "])\nprint \"after\"\n"
      String.intercalate "\n" [name ++ " { |ctx|", renderChild source (expected.map toString), "}", ""]
  | .assign index replacement =>
      let expected := (normalizeAssignmentIndex scenario.items.length index).map
        (fun position => scenario.items.set position replacement)
      let (binding, positionSource) := indexSource index
      let source := "var values: List[Int] = " ++ sourceList scenario.items ++ "\n" ++ binding ++
        "print \"before\"\nvalues[" ++ positionSource ++ "] = " ++ toString replacement ++
        "\nprint (json.encode(values)?)\nprint \"after\"\n"
      String.intercalate "\n" [name ++ " { |ctx|", renderChild source (expected.map jsonList), "}", ""]
  | .slice start stop =>
      let bounds := (start.map toString).getD "" ++ ".." ++ (stop.map toString).getD ""
      String.intercalate "\n" [name ++ " {",
        "  let values" ++ (if scenario.items.isEmpty then ": List[Int]" else "") ++ " = " ++ list,
        "  let expected" ++ (if (sliceList scenario.items start stop).isEmpty then ": List[Int]" else "") ++ " = " ++ showList (sliceList scenario.items start stop),
        "  assert values[" ++ bounds ++ "] == expected", "}", ""]

def main (args : List String) : IO Unit := do
  IO.println "# Generated from Xsh.Semantics.ListAccess; do not edit the observations by hand."
  IO.print (String.intercalate "\n" (cases.map fun scenario => render scenario (args == ["--computed-from-end"])))
