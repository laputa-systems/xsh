import Xsh.Results.OrdinaryJoins

open Xsh.Results.OrdinaryJoins
open Xsh.Calls.OrdinaryInvocation (Ty)

private def int : Ty := .primitive .integer
private def str : Ty := .primitive .string

private def showType : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | .primitive .error => some "Error"
  | .errorFamily family => some family
  | .errorVariant family variant => some s!"{family}.{variant}"
  | .result success failure => do
    some s!"Result[{← showType success}, {← showType failure}]"
  | _ => none

private def showError (value : NominalError) : String :=
  s!"{value.family}.{value.variant}({reprStr value.message})"

private def nominalDomain (value : NominalError) : Domain :=
  .variant value.family value.variant

private def showValue : Value → String
  | .int value => toString value
  | .str value => reprStr value
  | .success value => s!"Ok({showValue value})"
  | .failure _ => "Err(expected_error)"

private def errorIn : Value → Option NominalError
  | .int _ | .str _ => none
  | .success value => errorIn value
  | .failure value => some value

private def observed (ty : Option Ty) (value : Option Value) : Except String (Ty × Value) :=
  match ty, value with
  | some ty, some value => .ok (ty, value)
  | _, _ => .error "outside model"

structure Case where
  label : String
  declarations : String
  call : String
  expected : Except String (Ty × Value)

private def localDeclarations := "error Local = First | Second\n"
private def bothDeclarations := localDeclarations ++ "error Other = First\n"
private def first : NominalError := ⟨"Local", "First", "first"⟩
private def second : NominalError := ⟨"Local", "Second", "second"⟩
private def same : NominalError := ⟨"Local", "First", "another"⟩
private def other : NominalError := ⟨"Other", "First", "other"⟩

private def capture (label : String) (right : NominalError) (flag : Bool) : Case :=
  let definitions := (if right.family == "Other" then bothDeclarations else localDeclarations) ++ "pure choose(flag: Bool) { try { " ++
    "if flag { let value: Int = Err(" ++ showError first ++ ")?; value } else { let value: Int = Err(" ++
      showError right ++ ")?; value } } }"
  let type := captureType int [nominalDomain first, nominalDomain right]
  ⟨label, definitions, s!"choose({flag})", .ok (type, completeCapture (.error (if flag then first else right)))⟩

private def procPair (label : String) (right : NominalError) (flag fails : Bool) : Case :=
  let definitions := (if right.family == "Other" then bothDeclarations else localDeclarations) ++ "proc choose(flag: Bool, fails: Bool) { " ++
    "return Err(" ++ showError first ++ ") when fails and flag; return Err(" ++ showError right ++ ") when fails; 7 }"
  let failed : Source := .failureOnly (errorType [nominalDomain first, nominalDomain right])
  let normal : Source := .data int
  let value := if fails then completeProc failed (.failure (if flag then first else right))
    else completeProc normal (.int 7)
  ⟨label, definitions, s!"choose({flag}, {fails})", observed (procType failed normal) value⟩

private def ground (label : String) (flag : Bool) : Case :=
  let definitions := localDeclarations ++
    "pure failure(payload: Int) -> Result[Int, Local] { let _ = payload; Err(.Second(\"second\")) }\n" ++
    "proc choose(flag: Bool, value: Int) { if flag { failure(value) } else { value } }"
  let stored : Source := .applicationResult int (.family "Local")
  let plain : Source := .data int
  let value := if flag then completeProc stored (.failure second) else completeProc plain (.int 7)
  ⟨label, definitions, s!"choose({flag}, 7)", observed (procType stored plain) value⟩

private def polymorphic (label : String) (flag textInput : Bool) : Case :=
  let callback := if textInput then "pure decorate(payload: Str) -> Str { payload + \"!\" }"
    else "pure increment(payload: Int) -> Int { payload + 1 }"
  let definitions := callback ++
    "\nproc choose(action, value, flag: Bool) { if flag { action(value) } else { value } }"
  let type := if textInput then str else int
  let original := if textInput then Value.str "word" else Value.int 7
  let applied := if textInput then Value.str "word!" else Value.int 8
  let value := if flag then completeProc (.applicationData type) applied else completeProc (.data type) original
  let arguments := if textInput then "decorate, \"word\"" else "increment, 7"
  ⟨label, definitions, s!"choose({arguments}, {flag})", observed (mixedScalarType type type) value⟩

private def polymorphicBaseResult (label : String) (flag fails textInput : Bool) : Case :=
  let callback := if textInput then
      "pure apply(payload: Str) -> Result[Str, Error] { Ok(payload + \"!\") }"
    else if fails then
      "pure apply(payload: Int) -> Result[Int, Error] { let _ = payload; Err(" ++ showError second ++ ") }"
    else "pure apply(payload: Int) -> Result[Int, Error] { Ok(payload + 1) }"
  let declarations := localDeclarations ++ callback ++
    "\nproc choose(action, value, flag: Bool) { if flag { action(value) } else { value } }"
  let type := if textInput then str else int
  let plain := if textInput then Value.str "word" else Value.int 7
  let applied := if textInput then Value.success (.str "word!")
    else if fails then Value.failure second else Value.success (.int 8)
  let value := if flag then completeProc (.applicationResult type .base) applied
    else completeProc (.data type) plain
  let arguments := if textInput then "apply, \"word\"" else "apply, 7"
  ⟨label, declarations, s!"choose({arguments}, {flag})", observed (mixedBaseResultType type type) value⟩

private def nominalCallback (name : String) (domain : String) (failure : Option NominalError) : String :=
  let result := match failure with
    | none => "Ok(payload + 1)"
    | some failure => "let _ = payload; Err(" ++ showError failure ++ ")"
  s!"pure {name}(payload: Int) -> Result[Int, {domain}] " ++ "{ " ++ result ++ " }"

private def mixedChoose :=
  "proc choose(action, value, flag: Bool) { if flag { action(value) } else { value } }"

private def polymorphicNominalResult (label : String) (flag fails : Bool) : Case :=
  let domain : Domain := .family "Local"
  let source : Source := .applicationResult int domain
  let declarations := localDeclarations ++
    nominalCallback "apply" "Local" (if fails then some second else none) ++ "\n" ++ mixedChoose
  let applied := if fails then Value.failure second else Value.success (.int 8)
  let value := if flag then completeProc source applied else completeProc (.data int) (.int 7)
  ⟨label, declarations, s!"choose(apply, 7, {flag})", observed (procType (.data int) source) value⟩

private def independentNominalResult (label : String) (observeLocal : Bool) : Case :=
  let (prior, selected) := if observeLocal then (other, second) else (second, other)
  let (priorName, selectedName) := if observeLocal then ("applyOther", "applyLocal") else ("applyLocal", "applyOther")
  let declarations := bothDeclarations ++ nominalCallback "applyLocal" "Local" (some second) ++ "\n" ++
    nominalCallback "applyOther" "Other" (some other) ++ "\n" ++ mixedChoose ++
    s!"\nlet previous = choose({priorName}, 7, true)\nassert previous == Err({showError prior})"
  let source : Source := .applicationResult int (.family selected.family)
  ⟨label, declarations, s!"choose({selectedName}, 7, true)", observed (procType (.data int) source)
    (completeProc source (.failure selected))⟩

private def scalarMismatch : Case :=
  let expected := match mixedScalarType int str with
    | none => .error "check.callable-mismatch"
    | some _ => .error "outside model"
  ⟨"mixed-scalar-mismatch",
    "pure word(payload: Int) -> Str { let _ = payload; \"word\" }\n" ++
      "proc choose(action, value, flag: Bool) { if flag { action(value) } else { value } }",
    "choose(word, 7, true)", expected⟩

private def checked (label : String) (domain : Domain) (captureFailure : Bool) : Case :=
  let actual := join (nominalDomain first) (nominalDomain second)
  let returnType := (.result int domain.type : Ty)
  let signature := (showType returnType).getD ""
  let names := (if domain == .family "Other" then bothDeclarations else localDeclarations) ++
    "pure failure(flag: Bool) -> Result[Int, Local] { if flag { Err(.First(\"first\")) } else { Err(.Second(\"second\")) } }\n" ++
    s!"type Selector = pure(flag: Bool) -> {signature}\n"
  let accepted := acceptsError domain actual
  let expression := if captureFailure then "try { selected(false)? }" else "selected(false)"
  let types := if captureFailure then captureType int [domain] else returnType
  let value := if captureFailure then completeCapture (.error second) else .failure second
  let tail := if accepted then "let selected: Selector = failure" else "let selected: Selector = failure\nlet _ = selected"
  ⟨label, names ++ tail, if accepted then expression else "",
    if accepted then .ok (types, value) else .error "check.callable-mismatch"⟩

private def nested : Case :=
  ⟨"capture-keeps-checked-result-as-data",
    localDeclarations ++ "pure failure() -> Result[Int, Local] { Err(.First(\"first\")) }",
    "try { failure() }", .ok (captureType (.result int (Domain.type (.family "Local"))) [],
      completeCapture (.ok (.failure first)))⟩

private def cases : List Case :=
  [ capture "capture-preserves-identical-variant" same false,
    capture "capture-joins-siblings-select-left" second true,
    capture "capture-joins-siblings-select-right" second false,
    capture "capture-joins-unrelated-families" other false,
    procPair "proc-preserves-identical-variant" same false true,
    procPair "proc-joins-siblings-select-left" second true true,
    procPair "proc-joins-siblings-select-right" second false true,
    procPair "proc-joins-siblings-keeps-success" second false false,
    procPair "proc-joins-unrelated-families" other false true,
    ground "ground-mixed-application" true,
    ground "ground-mixed-plain" false,
    polymorphic "quantified-int-application" true false,
    polymorphic "quantified-int-formal" false false,
    polymorphic "quantified-str-application" true true,
    polymorphic "quantified-str-formal" false true,
    polymorphicBaseResult "quantified-base-result-plain" false true false,
    polymorphicBaseResult "quantified-base-result-success" true false false,
    polymorphicBaseResult "quantified-base-result-error" true true false,
    polymorphicBaseResult "quantified-base-result-text" true false true,
    polymorphicNominalResult "quantified-nominal-result-plain" false true,
    polymorphicNominalResult "quantified-nominal-result-success" true false,
    polymorphicNominalResult "quantified-nominal-result-error" true true,
    independentNominalResult "quantified-nominal-independent-local" true,
    independentNominalResult "quantified-nominal-independent-other" false,
    scalarMismatch,
    checked "typed-callback-same-family" (.family "Local") false,
    checked "typed-callback-capture" (.family "Local") true,
    checked "typed-callback-widened-capture" .base true,
    checked "typed-callback-rejects-unrelated-error" (.family "Other") false,
    nested ]

def main : IO Unit := do
  IO.println "# case, checker errors, observed expression, observed type"
  for case in cases do
    match case.expected with
    | .error "outside model" => throw (IO.userError s!"{case.label}: no modeled result")
    | .error code =>
      IO.println s!"\n{case.label}\t{code}\t-\t-\n{case.declarations}"
      if !case.call.isEmpty then IO.println s!"let observed = {case.call}\nlet _ = observed"
    | .ok (type, outcome) =>
      let some rendered := showType type | throw (IO.userError s!"{case.label}: no rendered result type")
      IO.println s!"\n{case.label}\t-\t{case.call}\t{rendered}\n{case.declarations}\nlet observed = {case.call}"
      if let some value := errorIn outcome then
        IO.println s!"let expected_error = {showError value}"
      IO.println s!"assert observed == {showValue outcome}"
