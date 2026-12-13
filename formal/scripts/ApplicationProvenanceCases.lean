import Xsh.Calls.ApplicationProvenance

open Xsh.Calls.ApplicationProvenance
open Xsh.Calls.OrdinaryInvocation (Ty Datum)

private def integer : Ty := .primitive .integer
private def text : Ty := .primitive .string
private def errorTy : Ty := .primitive .error

private def showType : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | .primitive .error => some "Error"
  | .result ok error => do
    some s!"Result[{← showType ok}, {← showType error}]"
  | _ => none

private def showDatum : Datum → String
  | .int value => toString value
  | .str value => reprStr value
  | .null => "null"
  | .ok value => s!"Ok({showDatum value})"
  | .err value => s!"Err({reprStr value})"

private def hasBranch : Body → Bool
  | .branch .. => true
  | .bind value tail => hasBranch value || hasBranch tail
  | _ => false

private def showBody (locals : List String) : Body → Option String
  | .formal => some "value"
  | .local index => locals[index]?
  | .apply none => some "action(value)"
  | .apply (some label) => some s!"action({label}: value)"
  | .bind value tail => do
    let name := match tail with
      | .formal => "_"
      | _ => s!"binding_{locals.length}"
    some s!"let {name} = {← showBody locals value}; {← showBody (name :: locals) tail}"
  | .branch yes no => do
    some ("if flag { " ++ (← showBody locals yes) ++ " } else { " ++ (← showBody locals no) ++ " }")

structure Fixture where
  name : String
  signature : Callback
  declaration : String
  run : Datum → Datum

private def fixture (name label : String) (input result : Ty) (source : String)
    (run : Datum → Datum) : Fixture :=
  ⟨name, ⟨label, input, result⟩, source, run⟩

private def increment (label : String := "payload") : Fixture :=
  fixture "increment" label integer integer
    ("pure increment(" ++ label ++ ": Int) -> Int { " ++ label ++ " + 1 }")
    (fun
      | .int value => .int (value + 1)
      | value => value)

private def punctuate : Fixture :=
  fixture "punctuate" "payload" text text
    "pure punctuate(payload: Str) -> Str { payload + \"!\" }"
    (fun
      | .str value => .str (value ++ "!")
      | value => value)

private def checkedSuccess : Fixture :=
  fixture "success" "payload" text (.result text errorTy)
    "pure success(payload: Str) -> Result[Str] { Ok(payload) }" .ok

private def checkedFailure : Fixture :=
  fixture "failure" "payload" integer (.result integer text)
    "pure failure(payload: Int) -> Result[Int, Str] { let _ = payload; Err(\"stored\") }"
    (fun _ => .err "stored")

private def resultIdentity : Fixture :=
  let type : Ty := .result integer text
  fixture "identity" "payload" type type
    "pure identity(payload: Result[Int, Str]) -> Result[Int, Str] { payload }" id

structure Client where
  inputType : Ty
  inputValue : Datum
  callback : Option Fixture := none
  flag : Bool := false
  inputSource : Option String := none

structure Case where
  name : String
  kind : Kind
  body : Body
  clients : List Client
  prelude : String := ""

private def num : Client := ⟨integer, .int 8, some (increment), false, none⟩
private def word : Client := ⟨text, .str "word", some punctuate, false, none⟩
private def wrappedWord : Client := { word with callback := some checkedSuccess }
private def failedNum : Client := { num with callback := some checkedFailure, flag := true }
private def saved : Client := ⟨.result integer text, .err "stored", some resultIdentity, false, some "stored"⟩
private def typedStored : String := "\nlet stored: Result[Int, Str] = Err(\"stored\")"
private def aliased : Body := .bind (.apply none) (.local 0)
private def pairedBranches : Body := .branch (.apply none) aliased
private def namedApply : Body := .apply (some "payload")

private def cases : List Case :=
  [ ⟨"direct-quantified-identity", .pureFunction, .formal,
      [{ num with callback := none }, { word with callback := none }], ""⟩,
    ⟨"direct-identity-alias", .pureFunction, .bind .formal (.local 0),
      [{ word with callback := none }, { num with callback := none }], ""⟩,
    ⟨"named-clients-text-first", .pureFunction, namedApply, [word, num], ""⟩,
    ⟨"named-clients-int-first", .pureFunction, namedApply, [num, word], ""⟩,
    ⟨"positional-application-alias", .pureFunction, aliased, [word, num], ""⟩,
    ⟨"proc-client-selects-envelope", .procedure, .apply none, [num, wrappedWord, failedNum], ""⟩,
    ⟨"proc-named-application", .procedure, namedApply, [failedNum, wrappedWord], ""⟩,
    ⟨"proc-result-alias", .procedure, aliased, [failedNum, wrappedWord], ""⟩,
    ⟨"proc-branch-agreement", .procedure, pairedBranches,
      [failedNum, { failedNum with flag := false }, wrappedWord, { wrappedWord with flag := true }], ""⟩,
    ⟨"proc-applied-result-keeps-envelope", .procedure, .apply none, [saved], typedStored⟩,
    ⟨"proc-formal-result-stays-data", .procedure, .bind (.apply none) .formal, [saved], typedStored⟩,
    ⟨"wrong-callback-label", .pureFunction, namedApply,
      [{ num with callback := some (increment "other") }], ""⟩,
    ⟨"wrong-callback-input", .pureFunction, .apply none,
      [{ word with callback := some (increment) }], ""⟩ ]

private def observe (case : Case) (scheme : Scheme) (client : Client) (index : Nat) :
    IO (String × Except String (String × String)) := do
  let args := client.callback.map (fun callback => [callback.name]) |>.getD []
  let args := args ++ [client.inputSource.getD (showDatum client.inputValue)] ++
    (if hasBranch case.body then [toString client.flag] else [])
  let binding := s!"observed_{index}"
  let call := s!"let {binding} = probe({String.intercalate ", " args})"
  let outcome ← match instantiate case.kind scheme client.inputType (client.callback.map Fixture.signature) with
    | .error .callbackRequirement => pure (.error "check.callable-mismatch")
    | .error .outsideFragment => throw (IO.userError s!"{case.name}: client outside fragment")
    | .ok selected =>
      let some result := showType selected.result
        | throw (IO.userError s!"{case.name}: no rendered result type")
      let some value := replay selected client.inputValue (client.callback.map Fixture.run) client.flag case.body
        | throw (IO.userError s!"{case.name}: no modeled completion")
      pure (.ok (result, s!"assert {binding} == {showDatum value}"))
  pure (call, outcome)

def main : IO Unit := do
  IO.println "# case, error, kind, return origin, invocation sites, observed types"
  for case in cases do
    let some scheme := infer case.body | throw (IO.userError s!"{case.name}: body outside fragment")
    let some body := showBody [] case.body | throw (IO.userError s!"{case.name}: unbound alias")
    let kind := if case.kind == .pureFunction then "pure" else "proc"
    let params := (if scheme.calls.isEmpty then "" else "action, ") ++ "value" ++
      (if hasBranch case.body then ", flag: Bool" else "")
    let origin := match scheme.resultSource with
      | .formal => "formal"
      | .application _ => "application"
    let resultSites := match case.kind, scheme.resultSource with
      | .procedure, .application sites => sites
      | _, _ => []
    let sites := scheme.calls.zipIdx.map fun (label, index) =>
      (label.getD "-") ++ (if resultSites.contains index then "+" else "")
    let clients ← case.clients.zipIdx.mapM fun (client, index) => observe case scheme client index
    let failures := clients.filterMap fun (_, outcome) => match outcome with
      | .error code => some code
      | .ok _ => none
    let successes := clients.filterMap fun (_, outcome) => outcome.toOption
    let fixtureSources := (case.clients.filterMap (fun client => client.callback.map Fixture.declaration)).eraseDups
    let declaration := kind ++ " probe(" ++ params ++ ") { " ++ body ++ " }"
    let sources := fixtureSources ++ [declaration ++ case.prelude] ++ clients.map Prod.fst
    match failures, successes with
    | [], values =>
      let types := String.intercalate ";" (values.map Prod.fst)
      IO.println s!"\n{case.name}\t-\t{kind}\t{origin}\t{String.intercalate "," sites}\t{types}"
      IO.println (String.intercalate "\n" (sources ++ values.map Prod.snd))
    | [failure], [] =>
      IO.println s!"\n{case.name}\t{failure}\t{kind}\t{origin}\t{String.intercalate "," sites}\t-"
      IO.println (String.intercalate "\n" (sources ++ ["let _ = observed_0"]))
    | _, _ => throw (IO.userError s!"{case.name}: expected one isolated diagnostic or accepted clients")
