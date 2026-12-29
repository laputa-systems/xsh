import Xsh.Typing.GuardControl
import Xsh.Semantics.SpecMachine

open Xsh.Typing.GuardControl
open Xsh.Core Xsh.Values
open Xsh.Semantics.CoreControl Xsh.Semantics.SpecMachine

structure Case where
  label : String
  source : String
  errors : List Diagnostic := []
  observed : Option (String × Ty) := none
  status : Option Nat := none

def condition (label source : String) (ty : Ty) (failure : Flow)
    (scopes : List Scope := [.callable]) : Case :=
  { label, source, errors := checkGuard scopes ty 0 failure }

def binding (label source : String) (ty : Ty) (failure : Flow) (parameters : Nat := 0)
    (annotation : Option Ty := none) (expression : Option String := none) : Case :=
  { label, source, errors := checkGuardLet [.callable] ty annotation parameters failure,
    observed := expression.bind fun text => (annotation.orElse fun _ => bindingPayload ty).map (text, ·) }

def pattern (label source : String) (ty : Ty) (irrefutable : Bool)
    (expression : Option String := none) : Case :=
  { label, source, errors := checkPattern ty irrefutable,
    observed := expression.map fun text => (text, patternSubject ty irrefutable) }

def transfer (label source : String) (scopes : List Scope) (kind : Transfer)
    (isGuard : Bool := false) : Case :=
  { label, source, errors := checkTransfer scopes kind ++
      (if isGuard then checkFallthrough scopes (.transfer kind) else []) }

def cases : List Case :=
  let int : Ty := .primitive .integer
  let bool : Ty := .primitive .boolean
  let str : Ty := .primitive .string
  let result (value : Ty) : Ty := .result value (.primitive .error)
  let returns : Flow := .transfer .returnValue
  [
    condition "guard-bool"
      "pure choose(flag: Bool) -> Int { guard flag else { return 2 }; 7 }" bool returns,
    condition "guard-status"
      "pure choose(flag: Status) -> Int { guard flag else { return 2 }; 7 }" (.primitive .status) returns,
    condition "guard-int"
      "pure choose(flag: Int) -> Int { guard flag else { return 2 }; 7 }" int returns,
    condition "guard-any"
      "pure choose(flag: Any) -> Int { guard flag else { return 2 }; 7 }" (.primitive .any) returns,
    condition "guard-fallthrough"
      "pure choose(flag: Bool) -> Int { guard flag else { let _ = 2 }; 7 }" bool .ordinary,
    condition "guard-fallible-call-falls-through"
      "pure note() -> Result[Unit] { Ok() }\npure choose(flag: Bool) -> Result[Int] { guard flag else { note() }; Ok(7) }"
      bool .ordinary,
    condition "guard-sequence-exits"
      "pure choose(flag: Bool) -> Int { guard flag else { let _ = 2; return 3 }; 7 }"
      bool (.seq .ordinary returns),
    condition "guard-both-paths-exit"
      "pure choose(flag: Bool, other: Bool) -> Int { guard flag else { if other { return 1 } else { return 2 } }; 7 }"
      bool (.branch none returns returns),
    condition "guard-one-path-falls-through"
      "pure choose(flag: Bool, other: Bool) -> Int { guard flag else { if other { return 1 } }; 7 }"
      bool (.branch none returns .ordinary),
    condition "guard-literal-exit"
      "pure choose(flag: Bool) -> Int { guard flag else { if true { return 1 } }; 7 }"
      bool (.branch (some true) returns .ordinary),
    condition "guard-literal-unreachable-exit"
      "pure choose(flag: Bool) -> Int { guard flag else { if false { return 1 } }; 7 }"
      bool (.branch (some false) returns .ordinary),
    binding "guard-let-result"
      "pure choose(input: Result[Int]) -> Int { guard let item = input else { return 2 }; let answer = item; answer }"
      (result int) returns 0 none (some "item"),
    binding "guard-let-optional"
      "pure choose(input: Int?) -> Int { guard let item = input else { return 2 }; let answer = item; answer }"
      (.optional int) returns 0 none (some "item"),
    binding "guard-let-result-of-optional"
      "pure choose(input: Result[Int?]) -> Int? { guard let item = input else { return null }; let answer = item; answer }"
      (result (.optional int)) returns 0 none (some "item"),
    binding "guard-let-optional-of-result"
      "pure choose(input: Result[Int]?) -> Int { guard let item = input else { return 2 }; item ?? 7 }"
      (.optional (result int)) returns 0 none (some "item"),
    binding "guard-let-wrong-wrapper"
      "pure choose(input: Int) -> Int { guard let item = input else { return 2 }; item }" int returns,
    binding "guard-let-annotation"
      "pure choose(input: Int?) -> Str { guard let item: Str = input else { return \"none\" }; item }"
      (.optional int) returns 0 (some str),
    binding "guard-let-result-fallthrough"
      "pure choose(input: Result[Int]) -> Int { guard let item = input else { let _ = 2 }; item }"
      (result int) .ordinary,
    binding "guard-let-optional-fallthrough"
      "pure choose(input: Int?) -> Int { guard let item = input else { let _ = 2 }; item }"
      (.optional int) .ordinary,
    binding "guard-let-result-handler"
      "pure choose(input: Result[Int]) -> Int { guard let item = input else { |failure| return 2 }; item }"
      (result int) returns 1,
    binding "guard-let-extra-handler-params"
      "pure choose(input: Result[Int]) -> Int { guard let item = input else { |a, b| return 2 }; item }"
      (result int) returns 2,
    binding "guard-let-null-no-handler-parameter"
      "pure choose(input: Int?) -> Int { guard let item = input else { |failure| return 2 }; item }"
      (.optional int) returns 1,
    { label := "guard-success-name-outside-failure",
      source := "pure choose(input: Int?) -> Int { guard let item = input else { return item }; item }",
      errors := checkBindingAccess .continuation .failure },
    { label := "guard-handler-name-outside-continuation",
      source := "pure choose(input: Result[Int]) -> Int { guard let item = input else { |reason| return 2 }; let _ = reason; item }",
      errors := checkBindingAccess .failure .continuation },
    pattern "pattern-catch-all-optional"
      "pure choose(input: Int?) -> Int { if let item = input { let answer = item; return answer }; 0 }"
      (.optional int) true (some "item"),
    pattern "pattern-catch-all-int"
      "pure choose(input: Int) -> Int { if let item = input { return item }; 0 }"
      int true,
    pattern "pattern-result-is-refutable"
      "pure choose(input: Result[Int]) -> Int { if let Ok(item) = input { return item }; 0 }"
      (result int) false,
    transfer "break-no-loop" "break" [] .breakLoop,
    transfer "continue-no-loop" "continue" [] .continueLoop,
    transfer "guard-continue-no-loop"
      "pure choose(flag: Bool) -> Int { guard flag else { continue }; 7 }" [.callable] .continueLoop true,
    transfer "guard-break-target"
      "pure choose(flag: Bool) -> Unit { for item in [1, 2] { guard flag else { break }; let _ = item } }"
      [.block, .loop, .callable] .breakLoop true,
    transfer "guard-continue-target"
      "pure choose(flag: Bool) -> Unit { for item in [1, 2] { guard flag else { continue }; let _ = item } }"
      [.block, .loop, .callable] .continueLoop true
  ]

private def patternLoopCases : List Case :=
  let int : Ty := .primitive .integer
  [
    pattern "pattern-catch-all-while-int"
      "while let _ = 1 { break }" int true,
    pattern "pattern-catch-all-list-rest"
      "if let [..tail] = [1] { let _ = tail }" (.list int) true,
    pattern "pattern-catch-all-while-optional"
      "pure choose(input: Int?) -> Int { while let item = input { return item }; 0 }"
      (.optional int) true (some "item")
  ]

private def optionalSource := "pure choose(input: Int?) -> Int { guard let item = input else { return 31 }; item }\n"

private def optionalOutcome (subject : SpecValue) : Option Nat :=
  match guardValue false subject with
  | some (.scalar (.integer value)) => some value.val.toNat
  | none => some 31
  | _ => none

private def nestedSource :=
  "pure refused() -> Result[Int] { assert false; Ok(0) }\n" ++
  "pure choose(input: Result[Int]?) -> Int { guard let item = input else { return 31 }; item ?? 19 }\n"

private def nestedOutcome (subject : SpecValue) : Option Nat :=
  match guardValue false subject with
  | some (.ok (.scalar (.integer value))) => some value.val.toNat
  | some (.err _) => some 19
  | none => some 31
  | _ => none

private def optionalCases : List Case := [
  { label := "optional-runtime-present", source := optionalSource ++ "choose(7)",
    status := optionalOutcome (.scalar (.integer ⟨7, by decide⟩)) },
  { label := "optional-runtime-null", source := optionalSource ++ "choose(null)",
    status := optionalOutcome (.scalar .null) },
  { label := "optional-runtime-retains-err", source := nestedSource ++ "choose(refused())",
    status := nestedOutcome (.err (.scalar (.string "guard witness"))) },
  { label := "optional-runtime-null-result", source := nestedSource ++ "choose(null)",
    status := nestedOutcome (.scalar .null) }]

private def spelling : Ty → Option String
  | .primitive .integer => some "Int"
  | .optional (.primitive .integer) => some "Int?"
  | .result (.primitive .integer) (.primitive .error) => some "Result[Int, Error]"
  | _ => none

private def cleanupLoopCases : List Case := [
  transfer "defer-break-cannot-target-outer-loop"
    "proc bad() [] { while true { defer { break }; break } }"
    [.block, .cleanup, .block, .loop, .callable] .breakLoop,
  transfer "defer-continue-cannot-target-outer-loop"
    "proc bad() [] { while true { defer { continue }; break } }"
    [.block, .cleanup, .block, .loop, .callable] .continueLoop,
  transfer "defer-break-targets-inner-loop"
    "proc fine() [] { defer { while true { break } } }"
    [.block, .loop, .block, .cleanup, .callable] .breakLoop]

private def cleanupReturnCases : List Case := [
  transfer "defer-return-cannot-leave-cleanup"
    "proc bad() [] { defer { return } }" [.block, .cleanup, .callable] .returnValue,
  transfer "defer-return-at-script-scope"
    "defer { return }" [.block, .cleanup] .returnValue,
  transfer "return-stays-in-callable"
    "proc fine() [] { return }" [.block, .callable] .returnValue]

private def explicitExitCases : List Case :=
  let bool : Ty := .primitive .boolean
  let int : Ty := .primitive .integer
  [
    { (condition "guard-script-explicit-exit" "guard false else { exit 17 }\n19" bool .exitScript []) with status := some 17 },
    { (condition "guard-script-skip-explicit-exit" "guard true else { exit 17 }\n19" bool .exitScript []) with status := some 19 },
    condition "guard-script-fallthrough" "guard false else { let _ = 17 }\n19" bool .ordinary [],
    { label := "guard-let-script-explicit-exit",
      source := "let value: Int? = null\nguard let found = value else { exit 23 }\nfound + 0",
      errors := checkGuardLet [] (.optional int) none 0 .exitScript, status := some 23 },
    { label := "guard-let-script-skip-explicit-exit",
      source := "let value: Int? = 7\nguard let found = value else { exit 23 }\nfound + 0",
      errors := checkGuardLet [] (.optional int) none 0 .exitScript, status := some 7 }
  ]

private def exitCase (label source : String) (context : ExitContext)
    (excluded : List Xsh.Syntax.Effect) (statusType : Ty) (status : Option Nat := none) : Case :=
  { label, source, errors := checkExplicitExit context excluded statusType, status }

private def exitTypingCases : List Case :=
  let int : Ty := .primitive .integer
  let uint : Ty := .primitive .unsignedInteger
  let str : Ty := .primitive .string
  let bool : Ty := .primitive .boolean
  [
    exitCase "exit-checked-script" "exit 17" .script [] int (some 17),
    exitCase "exit-checked-inferred-proc" "proc finish() { exit 19 }\nfinish()"
      .inferredProcedure [] int (some 19),
    exitCase "exit-checked-declared-process" "proc finish() [process] { exit 23 }\nfinish()"
      (.declaredProcedure [.process]) [] int (some 23),
    exitCase "exit-checked-io-clause" "proc finish() [io] { exit 33 }\nfinish()"
      (.declaredProcedure [.io]) [] int (some 33),
    exitCase "exit-wrong-clause" "proc finish() [fs] { exit 37 }"
      (.declaredProcedure [.fs]) [] int,
    exitCase "exit-missing-process" "proc finish() [] { exit 23 }"
      (.declaredProcedure []) [] int,
    exitCase "exit-pure-function" "pure finish() -> Int { exit 23 }"
      .pureFunction [] int,
    exitCase "exit-without-process" "proc finish() [process] { without process { exit 23 } }"
      (.declaredProcedure [.process]) [.process] int,
    exitCase "exit-without-process-at-script" "without process { exit 23 }"
      .script [.process] int,
    exitCase "exit-without-process-inferred-proc" "proc finish() { without process { exit 23 } }"
      .inferredProcedure [.process] int,
    exitCase "exit-pure-without-process" "pure finish() -> Int { without process { exit 23 } }"
      .pureFunction [.process] int,
    exitCase "exit-without-fs" "proc finish() [process] { without fs { exit 29 } }\nfinish()"
      (.declaredProcedure [.process]) [.fs] int (some 29),
    exitCase "exit-without-io" "proc finish() [process] { without io { exit 35 } }\nfinish()"
      (.declaredProcedure [.process]) [.io] int (some 35),
    exitCase "exit-missing-clause-and-bound" "proc finish() [] { without process { exit 23 } }"
      (.declaredProcedure []) [.process] int,
    exitCase "exit-string-status" "exit \"no\"" .script [] str,
    exitCase "exit-bool-status" "exit true" .script [] bool,
    exitCase "exit-dynamic-status" "let code: Any = 1\nexit code" .script [] (.primitive .any),
    exitCase "exit-optional-status" "let code: Int? = null\nexit code" .script [] (.optional int),
    exitCase "exit-result-status" "let code: Result[Int] = Ok(1)\nexit code"
      .script [] (.result int (.primitive .error)),
    exitCase "exit-fits-uint-status" "let code: UInt = 31\nexit code" .script [] uint (some 31),
    exitCase "exit-pure-and-bad-type" "pure finish() -> Int { exit \"no\" }"
      .pureFunction [] str
  ]

def main : IO Unit := do
  IO.println "# case, checker errors, observed expression, checked type, optional script status"
  for c in cases ++ optionalCases ++ patternLoopCases ++ cleanupLoopCases ++ cleanupReturnCases ++ explicitExitCases ++ exitTypingCases do
    let (expression, type) ← match c.observed with
      | none => pure ("-", "-")
      | some (text, ty) =>
        match spelling ty with
        | some name => pure (text, name)
        | none => throw (IO.userError s!"{c.label}: no spelling for the observed type")
    let codes := if c.errors.isEmpty then "-" else String.intercalate "," (c.errors.map Diagnostic.code)
    if c.label.startsWith "optional-runtime-" && c.status.isNone then
      throw (IO.userError s!"{c.label}: no script status")
    let status := c.status.map toString |>.getD "-"
    IO.println s!"\n{c.label}\t{codes}\t{expression}\t{type}\t{status}"
    IO.println c.source
