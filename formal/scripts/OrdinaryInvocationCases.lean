import Xsh.Calls.OrdinaryInvocation

open Xsh.Calls.OrdinaryInvocation

private def int : Ty := .primitive .integer
private def str : Ty := .primitive .string
private def errorTy : Ty := .primitive .error

private def typeText : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .error => some "Error"
  | .primitive .string => some "Str"
  | .result success failure => do
    let success ← typeText success
    let failure ← typeText failure
    some s!"Result[{success}, {failure}]"
  | _ => none

private def datumText : Datum → String
  | .int value => toString value
  | .str value => reprStr value
  | .null => "null"
  | .ok value => s!"Ok({datumText value})"
  | .err message => s!"Err({reprStr message})"

private def argumentText (argument : Argument) : String :=
  (argument.label.map (· ++ ": ") |>.getD "") ++ datumText argument.value

private def number (value : Int) (label : Option String := none) : Argument :=
  ⟨label, int, .int value⟩

structure Case where
  label : String
  declarations : String
  target : String
  arguments : List Argument
  parameters : List Parameter
  tailType : Ty
  mode : Completion
  tailValue : List Datum → Option Datum
  /-- Source expressions for arguments that need contextual typing. -/
  argumentSource : Option String := none

private def pair (label : String) (arguments : List Argument) : Case :=
  { label
    declarations := "pure pair(a: Int, b = 4) -> Int { a * 10 + b }"
    target := "pair"
    arguments
    parameters := [⟨"a", int, none⟩, ⟨"b", int, some (.int 4)⟩]
    tailType := int
    mode := .pureValue
    tailValue := fun
      | [.int a, .int b] => some (.int (a * 10 + b))
      | _ => none }

private def maybeValue (label : String) (arguments : List Argument) : Case :=
  { label
    declarations := "pure pick(value: Int? = 3) -> Int { value ?? 0 }"
    target := "pick"
    arguments
    parameters := [⟨"value", .optional int, some (.int 3)⟩]
    tailType := int
    mode := .pureValue
    tailValue := fun
      | [.null] => some (.int 0)
      | [.int value] => some (.int value)
      | _ => none }

private def echoValue (label declarations : String) (mode : Completion) (type : Ty)
    (value : Datum) (argumentSource : Option String := none) : Case :=
  { label, declarations, target := "echo", mode, tailType := type, argumentSource
    arguments := [⟨none, type, value⟩]
    parameters := [⟨"value", type, none⟩]
    tailValue := fun
      | [value] => some value
      | _ => none }

private def cases : List Case :=
  [ pair "positional" [number 2, number 9],
    pair "labels-reversed" [number 3 (some "b"), number 2 (some "a")],
    pair "label-before-positional" [number 3 (some "b"), number 2],
    pair "default-from-omission" [number 2],
    pair "named-default-from-omission" [number 2 (some "a")],
    pair "missing-positional" [],
    pair "missing-named" [number 3 (some "b")],
    pair "unknown-name" [number 2, number 3 (some "c")],
    pair "repeated-label" [number 2, number 3 (some "b"), number 4 (some "b")],
    pair "position-and-label" [number 2, number 3 (some "a")],
    pair "extra-positional" [number 2, number 3, number 4],
    pair "incompatible-argument" [number 2, ⟨some "b", str, .str "other"⟩],
    maybeValue "optional-default" [],
    maybeValue "explicit-null" [⟨some "value", .primitive .null, .null⟩],
    echoValue "inferred-proc-int" "proc echo(value) [] { value }" .procData int (.int 7),
    echoValue "inferred-proc-result-success-as-data" "proc echo(value) [] { value }"
      .procData (.result int errorTy) (.ok (.int 7)),
    echoValue "inferred-proc-result-error-as-data"
      "proc echo(value) [] { value }\nlet input: Result[Int, Str] = Err(\"held\")"
      .procData (.result int str) (.err "held") (some "input"),
    echoValue "declared-proc-preserves-error"
      "proc echo(value: Result[Int, Str]) [] -> Result[Int, Str] { value }\nlet input: Result[Int, Str] = Err(\"held\")"
      .procResult (.result int str) (.err "held") (some "input"),
    { echoValue "inferred-proc-preserves-success"
        "proc echo(value: Int) [] { Ok(value) }" .procResult (.result int errorTy) (.ok (.int 7)) with
        arguments := [number 7]
        parameters := [⟨"value", int, none⟩]
        tailValue := fun
          | [value] => some (.ok value)
          | _ => none },
    echoValue "pure-preserves-result" "pure echo(value: Result[Int]) -> Result[Int] { value }"
      .pureValue (.result int errorTy) (.ok (.int 7)) ]

def main : IO Unit := do
  IO.println "# case, checker error, call expression, call type"
  for case in cases do
    let arguments := case.argumentSource.getD (String.intercalate ", " (case.arguments.map argumentText))
    let expression := s!"{case.target}({arguments})"
    let program := s!"{case.declarations}\nlet observed = {expression}"
    match bind case.parameters case.arguments with
    | .error fault =>
      IO.println s!"\n{case.label}\t{fault.code}\t-\t-\n{program}\nlet _ = observed"
    | .ok slots =>
      let some type := (completionType case.mode case.tailType).bind typeText
        | throw (IO.userError s!"{case.label}: no rendered checked return type")
      let some expected := (case.tailValue slots).bind (complete case.mode)
        | throw (IO.userError s!"{case.label}: no modeled completion")
      IO.println s!"\n{case.label}\t-\t{expression}\t{type}\n{program}\nassert observed == {datumText expected}"
