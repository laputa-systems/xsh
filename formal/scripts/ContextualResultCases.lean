import Xsh.Results.ContextualConstruction

open Xsh.Results.ContextualConstruction
open Xsh.Results.OrdinaryJoins (NominalError)
open Xsh.Calls.OrdinaryInvocation (Ty)

private def int : Ty := .primitive .integer
private def unit : Ty := .primitive .unit
private def str : Ty := .primitive .string
private def genericError : Ty := .primitive .error
private def localError : Ty := .errorFamily "Local"
private def localDecl := "error Local = Lost\n"

private def showType : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .unit => some "Unit"
  | .primitive .string => some "Str"
  | .primitive .error => some "Error"
  | .errorFamily family => some family
  | .errorVariant family name => some s!"{family}.{name}"
  | .result success failure => do
    some s!"Result[{← showType success}, {← showType failure}]"
  | _ => none

private def nominal : NominalError := ⟨"Local", "Lost", "stored"⟩

private def showValue : Value → String
  | .integer value => toString value
  | .unit => "()"
  | .ok .unit => "Ok()"
  | .ok value => s!"Ok({showValue value})"
  | .err (.text message) => s!"Err({reprStr message})"
  | .err (.integer value) => s!"Err({value})"
  | .err (.boolean value) => s!"Err({value})"
  | .err (.nominal _) => "Err(expected_error)"
  | .err _ => "<not a literal>"

private def assertions (value : Value) (optional : Bool) : String :=
  match value, optional with
  | .err (.diagnostic _ message), false =>
    "assert if let Err(problem) = observed { problem.message == " ++ reprStr message ++ " } else { false }"
  | .err (.nominal nominal), true =>
    s!"let expected_error = {nominal.family}.{nominal.variant}({reprStr nominal.message})\n" ++
      "assert if let held = observed { if let Err(problem) = held { problem == expected_error } else { false } } else { false }"
  | .ok (.integer value), true =>
    "assert if let held = observed { if let Ok(payload) = held { payload == " ++
      toString value ++ " } else { false } } else { false }"
  | .err (.nominal nominal), false =>
    "assert if let Err(" ++ nominal.family ++ "." ++ nominal.variant ++
      " {message}) = observed { message == " ++ reprStr nominal.message ++ " } else { false }"
  | value, _ => s!"assert observed == {showValue value}"

structure Case where
  label : String
  declarations : String
  initial : String
  observed : String
  type : Option Ty
  value : Value
  annotation : Option String := none
  optional : Bool := false
  diagnostic : Option String := none

private def bare (label expression : String) (type : Ty) (value : Value) : Case :=
  { label, declarations := "", initial := expression, observed := expression,
    type := okType type none, value }

private def contextualOk (label : String) (optional : Bool) : Case :=
  let context := if optional then .optional (.result int localError) else .result int localError
  { label, declarations := localDecl, initial := "Ok(7)", observed := "Ok(7)",
    type := okType int (some context), value := .ok (.integer 7),
    annotation := some (if optional then "Result[Int, Local]?" else "Result[Int, Local]"), optional }

private def contextualErr (label : String) (optionalCall : Bool) : Case :=
  let context : Ty := .optional (.result int localError)
  let constructor := "Err(.Lost(\"stored\"))"
  let declarations := if optionalCall then
    localDecl ++ "pure read(value: Result[Int, Local]?) -> Result[Int, Local]? { value }\n"
    else localDecl
  { label, declarations, initial := if optionalCall then s!"read({constructor})" else constructor,
    observed := constructor,
    type := (contextualVariant context ["Lost"] "Lost").bind (fun payload => errType payload context),
    value := .err (.nominal nominal),
    annotation := if optionalCall then none else some "Result[Int, Local]?", optional := true }

private def deferredOk (label : String) (nominalError reversed : Bool) : Case :=
  let definitions := if nominalError then
    localDecl ++ "pure failure() -> Result[Int, Local] { Err(.Lost(\"stored\")) }\n"
    else ""
  let definitions := definitions ++ "pure select(first, second, flag: Bool) { if flag { first } else { second } }\n"
  let second := if nominalError then "failure()" else "Ok(8)"
  let call := if reversed then s!"select(second: {second}, first: Ok(7), flag: true)"
    else s!"select(first: Ok(7), second: {second}, flag: true)"
  { label, declarations := definitions, initial := call, observed := "Ok(7)",
    type := okType int none (if nominalError then some localError else none),
    value := .ok (.integer 7) }

private def normalization (label errorSyntax inputSyntax : String) (input : Value)
    (prelude : String := "") : Case :=
  let declarations := prelude ++ ("proc normalize(value: Result[Int, " ++ errorSyntax ++ "], common = Ok()) { common?; value? }\n") ++
    s!"let raw: Result[Int, {errorSyntax}] = {inputSyntax}\n"
  -- The caller supplies a closed broad Error result as a second contribution.
  let declarations := declarations ++ "let broad = Ok()\n"
  let selected : Ty := .result int genericError
  { label, declarations, initial := "normalize(raw, broad)", observed := "normalize(raw, broad)",
    type := some selected, value := complete .inferredProc selected input }

private def rawCompletion (label : String) (authored : Bool) : Case :=
  let header := if authored then "proc keep(value: Result[Int, Str]) -> Result[Int, Str]"
    else "proc keep(value: Result[Int, Str])"
  let type : Ty := .result int str
  let value := complete (if authored then .authoredProc else .inferredProc) type (.err (.text "stored"))
  { label, declarations := header ++ " { value }\nlet input: Result[Int, Str] = Err(\"stored\")\n",
    initial := "keep(input)", observed := "keep(input)", type := some type, value }

private def preservedNominal : Case :=
  let declarations := localDecl ++
    "proc normalize(value: Result[Int, Str], common: Result[Unit, Error]) { common?; value? }\n" ++
    "let raw: Result[Int, Str] = Err(\"input\")\n" ++
    "let outer: Result[Unit, Error] = Err(Local.Lost(\"stored\"))\n"
  let type : Ty := .result int genericError
  { label := "structured-nominal-retains-identity", declarations, initial := "normalize(raw, outer)",
    observed := "normalize(raw, outer)", type := some type,
    value := complete .inferredProc type (.err (.nominal nominal)) }

private def nested : Case :=
  let type : Ty := .result (.result int str) genericError
  { label := "inner-error-is-success-data",
    declarations := "proc store(value) { value }\nlet input: Result[Int, Str] = Err(\"inner\")\n",
    initial := "store(input)", observed := "store(input)", type := some type,
    value := complete .inferredProc type (.ok (.err (.text "inner"))) }

private def cases : List Case :=
  [ bare "bare-ok-defaults-to-error" "Ok(7)" int (.ok (.integer 7)),
    bare "empty-ok-defaults-to-error" "Ok()" unit (.ok .unit),
    contextualOk "typed-local-ok" false,
    contextualOk "optional-local-ok" true,
    contextualErr "optional-local-selects-variant" false,
    contextualErr "optional-argument-selects-variant" true,
    { label := "typed-err-keeps-success", declarations := "", initial := "Err(12)", observed := "Err(12)",
      type := errType int (.result str int), value := .err (.integer 12), annotation := some "Result[Str, Int]" },
    deferredOk "later-named-argument-supplies-family" true false,
    deferredOk "earlier-named-argument-supplies-family" true true,
    deferredOk "unconstrained-generic-ok-default" false false,
    { label := "contextual-ok-rejects-wrong-payload", declarations := localDecl,
      initial := "Ok(\"wrong\")", observed := "Ok(\"wrong\")",
      type := okType str (some (.optional (.result int localError))), value := .unit,
      annotation := some "Result[Int, Local]?", diagnostic := some "check.type-mismatch" },
    normalization "text-becomes-propagated-error" "Str" "Err(\"stored\")" (.err (.text "stored")),
    normalization "integer-becomes-propagated-error" "Int" "Err(42)" (.err (.integer 42)),
    normalization "boolean-becomes-propagated-error" "Bool" "Err(false)" (.err (.boolean false)),
    normalization "record-becomes-type-description" "Problem" "Err({detail: \"stored\"})"
      (.err .record) "type Problem = {detail: Str}\n",
    normalization "broad-result-keeps-success" "Str" "Ok(7)" (.ok (.integer 7)),
    preservedNominal,
    rawCompletion "authored-error-stays-raw" true,
    rawCompletion "inferred-narrow-error-stays-raw" false,
    nested ]

def main : IO Unit := do
  IO.println "# case, checker errors, observed expression, observed type"
  for case in cases do
    let annotation := case.annotation.map (": " ++ ·) |>.getD ""
    let program := s!"{case.declarations}let observed{annotation} = {case.initial}"
    match case.diagnostic, case.type.bind showType with
    | some code, none =>
      IO.println s!"\n{case.label}\t{code}\t-\t-\n{program}\nlet _ = observed"
    | none, some type =>
      IO.println s!"\n{case.label}\t-\t{case.observed}\t{type}\n{program}\n{assertions case.value case.optional}"
    | _, _ => throw (IO.userError s!"{case.label}: inconsistent constructor judgment")
