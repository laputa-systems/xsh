import Xsh.Results.ReturnDomain

open Xsh.Results.ReturnDomain
open Xsh.Calls.OrdinaryInvocation (Ty)
open Xsh.Results.OrdinaryJoins (Source Domain)

private def int : Ty := .primitive .integer
private def str : Ty := .primitive .string
private def nullTy : Ty := .primitive .null
private def unitTy : Ty := .primitive .unit
private def anyTy : Ty := .primitive .any
private def errorTy : Ty := .primitive .error
private def result (ty : Ty) : Ty := .result ty errorTy
private def emptyRecord : Ty := .record .rowEmpty
private def oneField (name : String) (value : Ty) : Ty := .record (.rowField name value .rowEmpty)

private def spelling : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | .primitive .null => some "Null"
  | .primitive .unit => some "Unit"
  | .primitive .any => some "Any"
  | .primitive .error => some "Error"
  | .primitive .erasedRecord | .record _ => some "Record"
  | .errorFamily name => some name
  | .errorVariant family name => some s!"{family}.{name}"
  | .list element => do some s!"List[{← spelling element}]"
  | .set element => do some s!"Set[{← spelling element}]"
  | .map key value => do
    let key ← spelling key
    let value ← spelling value
    some (if key == "Str" then s!"Map[{value}]" else s!"Map[{key}, {value}]")
  | .optional payload => do some s!"{← spelling payload}?"
  | .result success failure => do some s!"Result[{← spelling success}, {← spelling failure}]"
  | _ => none

private def emit (label source observation : String) (admission : Admission)
    (status : Nat := 0) (stderr : String := "-") : IO Unit := do
  match admission with
  | .unmodeled => throw (IO.userError s!"{label}: outside model")
  | .rejected diagnostic =>
    IO.println s!"\n{label}\t{diagnostic.code}\t-\t-\t2\t-"
    IO.println source
  | .accepted type =>
    let name ← if observation == "-" then pure "-" else
      match spelling type with
      | some name => pure name
      | none => throw (IO.userError s!"{label}: type has no spelling")
    IO.println s!"\n{label}\t-\t{observation}\t{name}\t{status}\t{stderr}"
    IO.println source

private def declared (kind name body : String) : String := kind ++ " " ++ name ++ "() { " ++ body ++ " }"

private def ground (label prelude body : String) (payload : Ty) (expected : String) : IO Unit := do
  emit ("pure-" ++ label) (prelude ++ declared "pure" "f" body ++
    "\nlet observed = f()\nassert observed==" ++ expected) "f()" (admit .pure false none (.selected payload))
  emit ("proc-" ++ label) (prelude ++ declared "proc" "f" body ++
    "\nlet observed = f()\nassert observed==Ok(" ++ expected ++ ")") "f()" (admit .procedure false none (procSelection [.data payload]))

private def unresolved (label prelude body : String) : IO Unit := do
  emit ("pure-" ++ label) (prelude ++ declared "pure" "f" body) "-" (admit .pure false none .unresolved)
  emit ("proc-" ++ label) (prelude ++ declared "proc" "f" body) "-" (admit .procedure false none .unresolved)

private def dynamic (label prelude body : String) (payload : Ty) : IO Unit := do
  emit ("pure-" ++ label) (prelude ++ declared "pure" "f" body) "-" (admit .pure false none (.selected payload))
  emit ("proc-" ++ label) (prelude ++ declared "proc" "f" body) "-" (admit .procedure false none (procSelection [.data payload]))

private def entryCase (label source : String) (valued : Bool) (annotation : Option Ty)
    (selection : Selection) (status : Nat := 0) (stderr : String := "-") : IO Unit :=
  emit label source "-" (admit .entry valued annotation selection) status stderr

def main : IO Unit := do
  IO.println "# case, checker errors, expression, checked type, exit status, stderr substring"
  ground "null" "" "null" nullTy "null"
  ground "empty-record" "" "{}" emptyRecord "{}"
  ground "nested-empty-record" "" "{child:{}}" (oneField "child" emptyRecord) "{child:{}}"
  ground "list-null" "" "[null]" (.list nullTy) "[null]"
  ground "typed-empty-list" "pure known()->List[Int] { [] }\n" "known()" (.list int) "[]"
  emit "pure-typed-empty-map" "pure known()->Map[Str,Int] { map.empty() }\npure f(){ known() }\nlet observed=f()\nassert observed.len()==0" "f()" (admit .pure false none (.selected (.map str int)))
  emit "proc-typed-empty-map" "pure known()->Map[Str,Int] { map.empty() }\nproc f(){ known() }\nlet observed=f()\nassert observed?.len()==0" "f()" (admit .procedure false none (procSelection [.data (.map str int)]))
  ground "typed-empty-set" "pure known()->Set[Int] { set.from([]) }\n" "known()" (.set int) "set.from([])"
  ground "typed-optional-null" "pure known()->Int? { null }\n" "known()" (.optional int) "null"
  unresolved "empty-list" "" "[]"
  dynamic "any" "pure value()->Any { 1 }\n" "value()" anyTy
  dynamic "nested-any" "pure value()->Any { 1 }\n" "{x:value()}" (oneField "x" anyTy)
  dynamic "list-any" "pure value()->List[Any] { [1] }\n" "value()" (.list anyTy)
  emit "pure-explicit-record" "pure known()->Record { {x:1} }\npure f(){ known() }\nlet observed=f()\nlet _=observed" "f()" (admit .pure false none (.selected (.primitive .erasedRecord)))
  emit "proc-explicit-record" "pure known()->Record { {x:1} }\nproc f(){ known() }\nlet observed=f()\nlet _=observed" "f()" (admit .procedure false none (procSelection [.data (.primitive .erasedRecord)]))
  emit "pure-unit" "pure f(){ }\nlet observed=f()\nlet _=observed" "f()" (admit .pure false none (.selected unitTy))
  emit "proc-unit" "proc f(){ }\nlet observed=f()\nassert observed==Ok()" "f()" (admit .procedure false none (procSelection []))
  emit "pure-authored-any" "pure f()->Any { 1 }\nlet observed=f()\nlet _=observed" "f()" (admit .pure false (some anyTy) .unresolved)
  emit "proc-authored-any" "proc f()->Any { 1 }\nlet observed=f()\nlet _=observed" "f()" (admit .procedure false (some anyTy) .unresolved)
  emit "proc-inferred-result-data" "pure known()->Result[Int] { Ok(7) }\nproc f(){ known() }\nlet observed=f()\nassert observed==Ok(7)" "f()" (admit .procedure false none (procSelection [.returnedResult int .base]))
  let failure : Domain := .variant "TailError" "Bad"
  let family := "error TailError=Bad(message:Str)\n"
  emit "proc-nominal-failure-only" (family ++ "proc f(){ Err(TailError.Bad(\"bad\")) }\nlet observed=f()\nassert observed is Err(TailError.Bad)") "f()" (admit .procedure false none (procSelection [.failureOnly failure]))
  emit "proc-nominal-mixed" (family ++ "proc f(flag:Bool){ if flag { return Err(TailError.Bad(\"bad\")) }; 7 }\nlet observed=f(false)\nassert observed==Ok(7)\nassert f(true) is Err(TailError.Bad)") "f(false)" (admit .procedure false none (procSelection [.failureOnly failure,.data int]))
  emit "proc-authored-optional-result-data" (family ++ "proc f(flag:Bool)->Result[Int,TailError]? { if flag { Err(TailError.Bad(\"bad\")) } else { null } }\nlet observed=f(true)\nif let received=observed { assert received is Err(TailError.Bad) } else { assert false }\nassert f(false)==null") "f(true)" (admit .procedure false (some (.optional (.result int (.errorFamily "TailError")))) .unresolved)
  emit "pure-conflicting" "pure f(flag:Bool){ if flag { return 1 }; \"str\" }" "-" (admit .pure false none .conflicting)
  emit "proc-conflicting" "proc f(flag:Bool){ if flag { return 1 }; \"str\" }" "-" (admit .procedure false none (procSelection [.data int,.data str]))
  emit "proc-valued-and-unit-conflict" "proc f(flag:Bool){ if flag { return 1 } }" "-" (admit .procedure false none (procSelection [.data int,.data unitTy]))
  entryCase "main-value" "proc main(){ 1 }" true none (procSelection [.data int])
  entryCase "main-null" "proc main(){ null }" true none (procSelection [.data nullTy])
  entryCase "main-unresolved-value" "proc main(){ [] }" true none .unresolved
  entryCase "main-tail-branches" "proc main(){ if true { 1 } else { 2 } }" true none (procSelection [.data int,.data int])
  entryCase "main-statement" "proc main(){ let x=1 }" false none (procSelection [])
  entryCase "main-bare-return" "proc main(){ return }" false none (procSelection [])
  entryCase "main-if-no-else" "proc main(){ if true { let x=1 } }" false none (procSelection [])
  entryCase "main-failure-only" (family ++ "proc main(){ Err(TailError.Bad(\"bad\")) }") false none (procSelection [.failureOnly failure]) 3 "TailError.Bad: bad"
  entryCase "main-authored-value" "proc main()->Int { 7 }" true (some int) .unresolved 7
  entryCase "main-authored-list" "proc main()->Result[List[Int]] { [] }" true (some (result (.list int))) .unresolved
