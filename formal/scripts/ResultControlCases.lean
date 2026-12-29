import Xsh.Typing.ResultControl

open Xsh.Typing.ResultControl

inductive Check where
  | assertion (context : Context) (condition : Ty) (message : Option Ty := none)
  | question (context : Context) (operand : Ty)
  | fallback (left : Ty) (tail : FallbackTail)
  | retryCompletion (attemptError tail : Ty)
  | captureCompletion (boundaryError tail : Ty)
  | retrySelection (selector : Xsh.Syntax.Pattern)
  | implicitCondition (context : Context) (root : ConditionPosition) (path : List ConditionChild) (operand : Ty)

def Check.judgment : Check → Judgment
  | .assertion context condition message => checkAssert context condition message
  | .question context operand => checkQuestion context operand
  | .fallback left tail => checkFallback left tail
  | .retryCompletion attemptError tail => ⟨some (retryResultType attemptError tail), []⟩
  | .captureCompletion boundaryError tail => ⟨some (captureResultType boundaryError tail), []⟩
  | .retrySelection selector => ⟨none, retrySelectionDiagnostics selector⟩
  | .implicitCondition context root path operand => checkImplicitCondition context (root.descend path) operand

inductive Observation where
  | expression (text : String)
  | handlerParameter (text : String)
  | conditionUse (text : String)

structure Case where
  label : String
  check : Check
  source : String
  observe : Option Observation := none

def cases : List Case :=
  let int : Ty := .primitive .integer
  let uint : Ty := .primitive .unsignedInteger
  let bool : Ty := .primitive .boolean
  let str : Ty := .primitive .string
  let any : Ty := .primitive .any
  let error : Ty := .primitive .error
  let localError : Ty := .errorFamily "LocalError"
  let otherError : Ty := .errorFamily "OtherError"
  let result (ty : Ty) := .result ty error
  let errorTypes := "error LocalError = Bad(message: Str)\nerror OtherError = Wrong(message: Str)\n"
  [
    ⟨"assert-bool", .assertion .script bool, "assert true", none⟩,
    ⟨"assert-message", .assertion .script bool (some str), "assert false, \"example\"", none⟩,
    ⟨"assert-int", .assertion .script int, "assert 1", none⟩,
    ⟨"assert-optional", .assertion (.procedure true none) (.optional bool),
      "proc inspect(value: Bool?) [error] -> Unit { assert value }", none⟩,
    ⟨"assert-any", .assertion (.procedure true none) any,
      "proc inspect(value: Any) [error] -> Unit { assert value }", none⟩,
    ⟨"assert-result", .assertion .script (result bool),
      "pure data() -> Result[Bool] { Ok(true) }\nassert data()", none⟩,
    ⟨"assert-bad-message", .assertion .script bool (some int), "assert true, 1", none⟩,
    ⟨"assert-both-invalid", .assertion .script int (some int), "assert 1, 2", none⟩,
    ⟨"assert-pure-result", .assertion (.pureFunction (some error)) bool,
      "pure inspect() -> Result[Unit] { assert true; Ok() }", none⟩,
    ⟨"assert-pure-value", .assertion (.pureFunction none) bool,
      "pure inspect() -> Int { assert true; 2 }", none⟩,
    ⟨"assert-captured", .assertion .capture bool,
      "pure inspect() -> Bool { let outcome: Result[Unit] = try { assert false }; outcome is Err(_) }", none⟩,
    ⟨"assert-proc-missing-effect", .assertion (.procedure false (some error)) bool,
      "proc inspect() [] -> Result[Unit] { assert true; Ok() }", none⟩,
    ⟨"assert-error-incompatible", .assertion (.pureFunction (some otherError)) bool,
      errorTypes ++ "pure inspect() -> Result[Unit, OtherError] { assert true; Ok() }", none⟩,
    ⟨"fallback-result", .fallback (result int) (.expression int),
      "pure data() -> Result[Int] { Ok(1) }\nlet selected = data() ?? 2",
      some (.expression "data() ?? 2")⟩,
    ⟨"fallback-optional", .fallback (.optional int) (.expression int),
      "pure retrieve(data: Int?) -> Int { data ?? 2 }", some (.expression "data ?? 2")⟩,
    ⟨"fallback-fitting-right", .fallback (result int) (.expression uint),
      "pure retrieve(data: Result[Int], default: UInt) -> Int { data ?? default }",
      some (.expression "data ?? default")⟩,
    ⟨"fallback-null-result", .fallback (result int) (.expression (.primitive .null)),
      "pure data() -> Result[Int] { Ok(1) }\nlet selected = data() ?? null",
      some (.expression "data() ?? null")⟩,
    ⟨"fallback-null-result-optional", .fallback (result (.optional int)) (.expression (.primitive .null)),
      "pure data() -> Result[Int?] { Ok(1) }\nlet selected = data() ?? null",
      some (.expression "data() ?? null")⟩,
    ⟨"fallback-null-result-unit", .fallback (result (.primitive .unit)) (.expression (.primitive .null)),
      "pure data() -> Result[Unit] { Ok() }\nlet selected = data() ?? null", none⟩,
    ⟨"fallback-null-bare", .fallback int (.expression (.primitive .null)), "let selected = 1 ?? null", none⟩,
    ⟨"fallback-bare", .fallback int (.expression int), "let selected = 1 ?? 2", some (.expression "1 ?? 2")⟩,
    ⟨"fallback-bare-mismatch", .fallback int (.expression str), "let selected = 1 ?? \"bad\"", none⟩,
    ⟨"handler-plain", .fallback int (.handler (.explicit 1) int),
      "let selected = 1 ?? { |failure| failure.message.byte_len() }", some (.handlerParameter "failure")⟩,
    ⟨"fallback-mismatch", .fallback (result int) (.expression str),
      "pure data() -> Result[Int] { Ok(1) }\nlet selected = data() ?? \"bad\"", none⟩,
    ⟨"handler-named", .fallback (.result str localError) (.handler (.explicit 1) str),
      errorTypes ++ "pure data() -> Result[Str, LocalError] { Ok(\"ok\") }\nlet selected = data() ?? { |failure| failure.message }",
      some (.handlerParameter "failure")⟩,
    ⟨"handler-implicit", .fallback (.result str localError) (.handler (.implicit true) str),
      errorTypes ++ "pure data() -> Result[Str, LocalError] { Ok(\"ok\") }\nlet selected = data() ?? { .message }",
      some (.expression "data() ?? { .message }")⟩,
    ⟨"handler-discarded-error", .fallback (result bool) (.handler (.explicit 1) bool),
      "pure data() -> Result[Bool] { Ok(true) }\nlet selected = data() ?? { |_| false }",
      some (.expression "data() ?? { |_| false }")⟩,
    ⟨"handler-missing-parameter", .fallback (result int) (.handler (.implicit false) int),
      "let selected = Ok(1) ?? { 2 }", none⟩,
    ⟨"handler-extra-parameter", .fallback (result int) (.handler (.explicit 2) int),
      "let selected = Ok(1) ?? { |a, b| 2 }", none⟩,
    ⟨"handler-optional", .fallback (.optional str) (.handler (.explicit 1) str),
      "let data: Str? = null\nlet selected = data ?? { |_| \"empty\" }", none⟩,
    ⟨"handler-mismatched-tail", .fallback (result int) (.handler (.explicit 1) str),
      "let selected = Ok(1) ?? { |_| \"bad\" }", none⟩,
    ⟨"question-script-result", .question .script (result int),
      "pure data() -> Result[Int] { Ok(1) }\nlet selected = data()?", some (.expression "data()?")⟩,
    ⟨"question-plain-value", .question .script int, "let selected = 1?", some (.expression "1?")⟩,
    ⟨"question-pure-plain-value", .question (.pureFunction none) int,
      "pure retrieve(data: Int) -> Int { data? }", some (.expression "data?")⟩,
    ⟨"question-optional", .question .script (.optional int),
      "let data: Int? = null\nlet selected = data?", none⟩,
    ⟨"question-any", .question .script any, "let data: Any = 1\nlet selected = data?", none⟩,
    ⟨"question-pure-value", .question (.pureFunction none) (result int),
      "pure retrieve(data: Result[Int]) -> Int { data? }", none⟩,
    ⟨"question-pure-result", .question (.pureFunction (some error)) (result int),
      "pure retrieve(data: Result[Int]) -> Result[Int] { let selected = data?; Ok(selected) }",
      some (.expression "data?")⟩,
    ⟨"question-error-widens", .question (.pureFunction (some error)) (.result int localError),
      errorTypes ++ "pure retrieve(data: Result[Int, LocalError]) -> Result[Int, Error] { let selected = data?; Ok(selected) }",
      some (.expression "data?")⟩,
    ⟨"question-error-incompatible", .question (.pureFunction (some otherError)) (.result int localError),
      errorTypes ++ "pure retrieve(data: Result[Int, LocalError]) -> Result[Int, OtherError] { let selected = data?; Ok(selected) }", none⟩,
    ⟨"question-proc-error", .question (.procedure true none) (result int),
      "proc retrieve(data: Result[Int]) [error] -> Int { data? }", some (.expression "data?")⟩,
    ⟨"question-proc-missing-effect", .question (.procedure false (some error)) (result int),
      "proc retrieve(data: Result[Int]) [] -> Result[Int] { let selected = data?; Ok(selected) }", none⟩,
    ⟨"question-proc-missing-context-and-effect", .question (.procedure false none) (result int),
      "proc retrieve(data: Result[Int]) [] -> Int { data? }", none⟩,
    ⟨"question-capture", .question .capture (result int),
      "pure retrieve(data: Result[Int]) -> Int { let outcome = try { data? }; outcome ?? 0 }",
      some (.expression "data?")⟩,
    ⟨"question-handler-no-capture", .question (.pureFunction none) (result int),
      "pure retrieve(data: Result[Int], other: Result[Int]) -> Int { data ?? { |_| other? } }", none⟩
  ]

private def retryCases : List Case :=
  let int : Ty := .primitive .integer
  let str : Ty := .primitive .string
  let error : Ty := .primitive .error
  let localError : Ty := .errorFamily "LocalError"
  [
    ⟨"retry-wraps-plain-tail", .retryCompletion error int,
      "let selected = retry [] { 7 }", some (.expression "retry [] { 7 }")⟩,
    ⟨"retry-retains-result-tail", .retryCompletion error (.result int str),
      "pure observe(input: Result[Int, Str]) -> Result[Int, Str] { let selected = retry [] { input }; selected }",
      some (.expression "retry [] { input }")⟩,
    ⟨"retry-wraps-tail-with-captured-error", .retryCompletion localError int,
      "error LocalError = Failed(message: Str)\npure observe(input: Result[Int, LocalError]) -> Result[Int, LocalError] { let selected = retry [] { input? }; selected }",
      some (.expression "retry [] { input? }")⟩
  ]

private def retrySelectionCases : List Case :=
  let busy : Xsh.Syntax.Pattern := .literal (.string "busy")
  let down : Xsh.Syntax.Pattern := .literal (.string "down")
  let busyVariant : Xsh.Syntax.Pattern := .errorVariant ⟨0⟩ ⟨1⟩ []
  let downVariant : Xsh.Syntax.Pattern := .errorVariant ⟨0⟩ ⟨2⟩ []
  let textAttempt := "proc attempt() -> Result[Str, Str] { Err(\"busy\") }\n"
  [
    ⟨"retry-selection-literal", .retrySelection (.group busy),
      textAttempt ++ "let result = retry [] on (\"busy\") { attempt()? }", none⟩,
    ⟨"retry-selection-nested-alternation",
      .retrySelection (.group (.alternation [.group busy, down])),
      textAttempt ++ "let result = retry [] on ((\"busy\") | \"down\") { attempt()? }", none⟩,
    ⟨"retry-selection-nominal-alternation",
      .retrySelection (.group (.alternation [.group busyVariant, downVariant])),
      "error FetchError = Busy(message: Str) | Down(message: Str)\n" ++
      "proc attempt() -> Result[Str, FetchError] { Err(FetchError.Busy(message: \"busy\")) }\n" ++
      "let result = retry [] on ((FetchError.Busy) | FetchError.Down) { attempt()? }", none⟩
  ]

private def captureCases : List Case :=
  let int : Ty := .primitive .integer
  let str : Ty := .primitive .string
  let error : Ty := .primitive .error
  let localError : Ty := .errorFamily "LocalError"
  [
    ⟨"capture-wraps-plain-tail", .captureCompletion error int,
      "let selected = try { 7 }", some (.expression "try { 7 }")⟩,
    ⟨"capture-wraps-result-tail", .captureCompletion error (.result int str),
      "let input: Result[Int, Str] = Err(\"held\")\nlet selected = try { input }",
      some (.expression "try { input }")⟩,
    ⟨"capture-wraps-tail-with-captured-error", .captureCompletion localError int,
      "error LocalError = Failed(message: Str)\npure observe(input: Result[Int, LocalError]) -> Result[Int, LocalError] { let selected = try { input? }; selected }",
      some (.expression "try { input? }")⟩
  ]

private def unitFallbackCases : List Case :=
  let unit : Ty := .primitive .unit
  let int : Ty := .primitive .integer
  let error : Ty := .primitive .error
  let result (value : Ty) := .result value error
  [
    ⟨"handler-unit-mismatched-tail", .fallback (result unit) (.handler (.explicit 1) int),
      "pure data() -> Result[Unit] { Ok() }\nlet selected = data() ?? { |_| 1 }", none⟩,
    ⟨"handler-unit-matching-tail", .fallback (result unit) (.handler (.explicit 1) unit),
      "pure data() -> Result[Unit] { Ok() }\nlet selected = data() ?? { |_| let _ = 1 }", none⟩,
    ⟨"handler-wrapped-unit-mismatched-tail", .fallback (result (result unit)) (.handler (.explicit 1) int),
      "pure data() -> Result[Result[Unit]] { Ok(Ok()) }\nlet selected = data() ?? { |_| 1 }", none⟩,
    ⟨"handler-wrapped-unit-matching-tail", .fallback (result (result unit)) (.handler (.explicit 1) (result unit)),
      "pure data() -> Result[Result[Unit]] { Ok(Ok()) }\nlet selected = data() ?? { |_| Ok() }", none⟩
  ]

private def implicitConditionCases : List Case :=
  let bool : Ty := .primitive .boolean
  let int : Ty := .primitive .integer
  let error : Ty := .primitive .error
  let resultBool : Ty := .result bool error
  let denied := Context.procedure false none
  let allowed := Context.procedure true none
  [ ⟨"condition-implicit-result-bool", .implicitCondition allowed .control [] resultBool,
      "proc inspect(value: Result[Bool]) [error] -> Unit { if value { let _ = 1 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-implicit-missing-effect", .implicitCondition denied .control [] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { if value { let _ = 1 } }",
      none⟩,
    ⟨"condition-implicit-while-missing-effect", .implicitCondition denied .control [] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { while value { break } }",
      none⟩,
    ⟨"condition-implicit-logical-not", .implicitCondition denied .control [.logical] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { if !value { let _ = 1 } }",
      none⟩,
    ⟨"condition-implicit-logical-and", .implicitCondition denied .control [.logical] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { if false and value { let _ = 1 } }",
      none⟩,
    ⟨"condition-implicit-logical-or", .implicitCondition denied .control [.logical] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { if true or value { let _ = 1 } }",
      none⟩,
    ⟨"condition-implicit-logical-nested", .implicitCondition allowed .control [.logical, .logical] resultBool,
      "proc inspect(value: Result[Bool]) [error] -> Unit { if !value or !value { let _ = 1 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-implicit-capture", .implicitCondition .capture .control [] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Result[Int] { try { if value { let _ = 1 }; 7 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-value-bound-result", .implicitCondition denied .value [] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { let stored = value; let _ = stored }",
      some (.conditionUse "value")⟩,
    ⟨"condition-value-call-argument", .implicitCondition denied .control [.ordinary] resultBool,
      "pure examine(data: Result[Bool]) -> Bool { data is Ok(_) }\nproc inspect(value: Result[Bool]) [] -> Unit { if examine(value) { let _ = 1 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-value-nested-call-argument", .implicitCondition denied .control [.logical, .ordinary] resultBool,
      "pure examine(data: Result[Bool]) -> Bool { data is Ok(_) }\nproc inspect(value: Result[Bool]) [] -> Unit { if !examine(value) { let _ = 1 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-value-pattern-subject", .implicitCondition denied .control [.ordinary] resultBool,
      "proc inspect(value: Result[Bool]) [] -> Unit { if value is Err(_) { let _ = 1 } }",
      some (.conditionUse "value")⟩,
    ⟨"condition-value-result-int", .implicitCondition denied .value [] (.result int error),
      "proc inspect(value: Result[Int]) [] -> Unit { let stored = value; let _ = stored }",
      some (.conditionUse "value")⟩ ]

def spelling : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .boolean => some "Bool"
  | .primitive .string => some "Str"
  | .primitive .error => some "Error"
  | .errorFamily name => some name
  | .optional payload => do
    let payload ← spelling payload
    pure s!"{payload}?"
  | .result success failure => do
    let success ← spelling success
    let failure ← spelling failure
    pure s!"Result[{success}, {failure}]"
  | _ => none

def observed (c : Case) : Option (String × Option Ty) :=
  match c.observe, c.check with
  | none, _ => none
  | some (.expression text), check => some (text, check.judgment.value)
  | some (.handlerParameter text), .fallback left (.handler _ _) => some (text, handlerInput left)
  | some (.handlerParameter text), _ => some (text, none)
  | some (.conditionUse _), _ => none

def main : IO Unit := do
  IO.println "# case, checker errors, observed expression, checked type or condition use"
  for c in cases ++ retryCases ++ retrySelectionCases ++ captureCases ++ unitFallbackCases ++ implicitConditionCases do
    let errors := c.check.judgment.diagnostics.map Diagnostic.code
    let (expression, type) ← match c.observe, c.check with
      | some (.conditionUse text), .implicitCondition _ position path operand =>
        pure (text, if conditionPropagates (position.descend path) operand then "condition-propagates" else "condition-data")
      | _, _ =>
        match observed c with
        | none => pure ("-", "-")
        | some (text, ty) =>
          match ty.bind spelling with
          | some name => pure (text, name)
          | none => throw (IO.userError s!"{c.label}: no spelling for the observed type")
    let codes := if errors.isEmpty then "-" else String.intercalate "," errors
    IO.println s!"\n{c.label}\t{codes}\t{expression}\t{type}"
    IO.println c.source
