import Xsh.Calls.QuantifiedRows

open Xsh.Calls.QuantifiedRows Xsh.Foundation Xsh.Typing.Connected

private def outer : NameId := ⟨⟨1, by decide⟩⟩
private def payload : NameId := ⟨⟨2, by decide⟩⟩
private def spare : NameId := ⟨⟨3, by decide⟩⟩

private inductive Scalar where
  | int (value : Int)
  | str (value : String)
  | bool (value : Bool)

private def Scalar.type : Scalar → MonoType
  | .int _ => .primitive .integer
  | .str _ => .primitive .string
  | .bool _ => .primitive .boolean

private def Scalar.source : Scalar → String
  | .int value => toString value
  | .str value => reprStr value
  | .bool value => toString value

private inductive Argument where
  | nested (value : Scalar) (extra : Bool := false)
  | absentOuter
  | absentPayload
  | scalarOuter

private def Argument.row : Argument → MonoType
  | .nested value false => .rowField outer (.record (.rowField payload value.type .rowEmpty)) .rowEmpty
  | .nested value true =>
      .rowField spare (.primitive .boolean)
        (.rowField outer (.record (.rowField spare (.primitive .integer)
          (.rowField payload value.type .rowEmpty))) .rowEmpty)
  | .absentOuter => .rowField spare (.primitive .integer) .rowEmpty
  | .absentPayload => .rowField outer (.record (.rowField spare (.primitive .integer) .rowEmpty)) .rowEmpty
  | .scalarOuter => .rowField outer (.primitive .integer) .rowEmpty

private def Argument.source : Argument → String
  | .nested value false => "{outer: {payload: " ++ value.source ++ "}}"
  | .nested value true => "{spare: false, outer: {spare: 6, payload: " ++ value.source ++ "}}"
  | .absentOuter => "{spare: 7}"
  | .absentPayload => "{outer: {spare: 7}}"
  | .scalarOuter => "{outer: 7}"

private def projection := "let {outer: {payload, ..}, ..} = row; "

private def declaration (kind : Callable) : String :=
  match kind with
  | .direct => "pure project(row) { " ++ projection ++ "payload }"
  | .self => "pure descend(row, count) { if count == 0 { " ++ projection ++
      "payload } else { descend(row, count - 1) } }"
  | .mutual => "pure left(row, count) { if count == 0 { " ++ projection ++
      "payload } else { right(row, count - 1) } }\n" ++
      "pure right(row, count) { if count == 0 { " ++ projection ++
      "payload } else { left(row, count - 1) } }"
  | .procSelf => "proc descend(row, count) { if count == 0 { " ++ projection ++
      "return payload }; descend(row, count - 1) }"

private structure Sample where
  name : String
  kind : Callable
  row : Argument
  steps : Nat := 0
  expected : Option MonoType := none
  named : Bool := false

private def Sample.entry (sample : Sample) : String × Peer :=
  match sample.kind with
  | .direct => (if sample.named then "alias" else "project", .first)
  | .mutual => (if sample.named then ("right", .second) else ("left", .first))
  | _ => ("descend", .first)

private def Sample.invocation (sample : Sample) : String :=
  let argument := (if sample.named then "row: " else "") ++ sample.row.source
  let args := if sample.kind == .direct then argument else
    argument ++ (if sample.named then ", count: " else ", ") ++ toString sample.steps
  sample.entry.1 ++ "(" ++ args ++ ")"

private def typeText : MonoType → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | .primitive .boolean => some "Bool"
  | .result ok (.primitive .error) => do
    some s!"Result[{← typeText ok}, Error]"
  | _ => none

private def verdict : Rejection → String
  | .unknownField => "check.unknown-field"
  | .typeMismatch => "check.type-mismatch"

private def samples : List Sample :=
  [ ⟨"direct_int", .direct, .nested (.int 7), 0, none, false⟩,
    ⟨"aliased_named_text", .direct, .nested (.str "row") true, 0, none, true⟩,
    ⟨"absent_outer", .direct, .absentOuter, 0, none, false⟩,
    ⟨"absent_nested_field", .direct, .absentPayload, 0, none, false⟩,
    ⟨"scalar_outer", .direct, .scalarOuter, 0, none, false⟩,
    ⟨"incompatible_result_context", .direct, .nested (.int 7), 0, some (.primitive .string), false⟩,
    ⟨"self_base", .self, .nested (.bool true), 0, none, false⟩,
    ⟨"self_countdown", .self, .nested (.str "same") true, 3, none, true⟩,
    ⟨"mutual_countdown", .mutual, .nested (.int 23), 2, none, false⟩,
    ⟨"mutual_named_peer", .mutual, .nested (.str "peer") true, 3, none, true⟩,
    ⟨"mutual_absent_nested_field", .mutual, .absentPayload, 2, none, false⟩,
    ⟨"recursive_proc_result", .procSelf, .nested (.int 11) true, 3, none, false⟩ ]

private def firstField : NameId := ⟨⟨4, by decide⟩⟩
private def secondField : NameId := ⟨⟨5, by decide⟩⟩

private structure PeerSample where
  name : String
  first : Option Scalar
  second : Option Scalar
  count : Nat

private def peerSamples : List PeerSample :=
  [ ⟨"mutual_distinct_base", some (.int 7), some (.int 8), 0⟩,
    ⟨"mutual_distinct_peer", some (.int 7), some (.int 8), 1⟩,
    ⟨"mutual_distinct_str", some (.str "left"), some (.str "right"), 3⟩,
    ⟨"mutual_distinct_absent_left", none, some (.int 8), 0⟩,
    ⟨"mutual_distinct_absent_right", some (.int 7), none, 0⟩,
    ⟨"mutual_distinct_conflicting_types", some (.int 7), some (.str "right"), 0⟩ ]

private def renderPeerSample (sample : PeerSample) : IO Unit := do
  let fields := [(firstField, "first", sample.first), (secondField, "second", sample.second)]
  let inner := fields.foldr (fun (name, _, value) rest =>
    match value with
    | some value => .rowField name value.type rest
    | none => rest) MonoType.rowEmpty
  let row := MonoType.rowField outer (.record inner) .rowEmpty
  let fieldsSource := fields.filterMap fun (_, label, value) =>
    value.map fun n => s!"{label}: {n.source}"
  let rowSource := "{outer: {" ++ String.intercalate ", " fieldsSource ++ "}}"
  let invocation := s!"left({rowSource}, {sample.count})"
  let left := "pure left(row, count) { if count == 0 { let {outer: {first, ..}, ..} = row; first } else { right(row, count - 1) } }"
  let right := "pure right(row, count) { if count == 0 { let {outer: {second, ..}, ..} = row; second } else { left(row, count - 1) } }"
  let program := s!"{left}\n{right}\nlet observed = {invocation}"
  match inferPeerPayload outer firstField secondField row with
  | .error reason =>
    IO.println s!"\n{sample.name}\t{verdict reason}\t-\t-\n{program}\nlet _ = observed"
  | .ok ty =>
    let some rendered := typeText ty | throw (IO.userError s!"{sample.name}: unrendered type")
    let value := runFixed .mutual
      (fun peer => match peer with | .first => sample.first | .second => sample.second)
      .first sample.count
    let some observed := value | throw (IO.userError s!"{sample.name}: missing selected field")
    IO.println s!"\n{sample.name}\t-\t{invocation}\t{rendered}\n{program}\nassert observed == {observed.source}"

def main : IO Unit := do
  IO.println "# case, checker errors, observed expression, observed type"
  for sample in samples do
    let definitions := declaration sample.kind ++
      (if sample.kind == .direct && sample.named then "\nlet alias = project" else "")
    let annotation := (sample.expected.bind typeText).map (": " ++ ·) |>.getD ""
    let program := s!"{definitions}\nlet observed{annotation} = {sample.invocation}"
    let checked := (inferPayload outer payload sample.row.row).bind fun selected =>
      checkResult (resultType sample.kind selected) sample.expected
    match checked with
    | .error reason =>
      IO.println s!"\n{sample.name}\t{verdict reason}\t-\t-\n{program}\nlet _ = observed"
    | .ok ty =>
      let some rendered := typeText ty | throw (IO.userError s!"{sample.name}: unrendered type")
      let .nested value _ := sample.row | throw (IO.userError s!"{sample.name}: missing value")
      let observed := runFixed sample.kind (fun _ => value) sample.entry.2 sample.steps
      let expected := if sample.kind == .procSelf then s!"Ok({observed.source})" else observed.source
      IO.println s!"\n{sample.name}\t-\t{sample.invocation}\t{rendered}\n{program}\nassert observed == {expected}"
  for sample in peerSamples do
    renderPeerSample sample
