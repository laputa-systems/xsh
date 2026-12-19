import Xsh.Proofs.Core.Exits

namespace Xsh.Proofs.Core.StatementCases

open Xsh.Proofs.Core.Control.Witness Xsh.Proofs.Core.Callables.Witness
open Xsh.Proofs.Core.Exits.Witness
open Xsh.Syntax

/-- BLAKE3 of the runtime spans checked by the paired Rust test. -/
def rustDigest := "241efdf9440436b7bb7fae6d6462da48c36c1c779671d0eef7f317679a3aabcc"

structure Case where
  label : String
  source : String
  body : List Statement
  status : Nat
  log : Int

private def tails := "proc fails() { try { assert false } }\nproc unitTail() -> Unit { fails() }\nproc valueTail() { fails() }\n"
private def cleanup := "errdefer { log += 7 }\ndefer { log += 1 }\n"
private def failedInt : Expr := .capture [.assert (.literal (.bool false)) none, .expression (code "1")]
private def valueName := name 272 (by decide)
private def intName := name 273 (by decide)
private def bindFailed : Statement :=
  .binding .letBinding (.name valueName) (some (.result (.named intName))) failedInt
private def failureSource := "let value: Result[Int] = try { assert false; 1 }\n"
private def handlers : List Statement :=
  [.defer .error (.valueBlock [bumpBy "7"]), .defer .exit (.valueBlock [bumpBy "1"])]

private def questionCleanupMessage := "question cleanup original error"

private def questionCleanupError : Statement :=
  .defer .error (.valueBlock [bumpBy "7"])

private def questionCleanupAlways : Statement :=
  .defer .exit (.valueBlock [.assign (.name logVar) .add (ident logVar)])

private def questionCleanupBody (actions : List Statement) : List Statement :=
  actions ++ [bumpBy "1",
    .binding .letBinding (.name valueName) (some (.result (.named intName)))
      (.capture [.assert (.literal (.bool false)) (some (.literal (.string questionCleanupMessage))),
        .expression (code "1")]),
    letOf heldName (.tryExpr (ident valueName)), bumpBy "10"]

private def captureCleanupActions : List Statement :=
  [.defer .error (.valueBlock [bumpBy "7"]),
   .defer .exit (.valueBlock [.assign (.name logVar) .add (ident logVar)])]

private def captureCleanupBody (actions : List Statement) : List Statement :=
  [.defer .error (.valueBlock [bumpBy "2"]),
   .binding .letBinding (.name valueName) (some (.result (.named intName)))
     (.capture (actions ++ [bumpBy "1", .assert (.literal (.bool false)) none,
       .expression (code "2")])),
   .assign (.name logVar) .add (.binary .resultFallback (ident valueName) (code "8"))]

-- The witness machine spells vName as "value" and kName as "key".
private def differenceSource := "pure difference(value: Int, key: Int = 7) -> Int { value - key }\n"
private def differenceName := name 274 (by decide)
private def differenceCase (label callSource : String) (arguments : List CallArgument) (expected : Int) : Case :=
  ⟨label, differenceSource ++ "log += " ++ callSource,
   [.functionDef .pure differenceName
      [.mk vName (some (.named intName)) none false, .mk kName (some (.named intName)) (some (code "7")) false]
      none (some (.named intName)) [.expression (.binary .sub (ident vName) (ident kName))] none false,
    .assign (.name logVar) .add (.call (ident differenceName) arguments)], 0, expected⟩

private def optionalFallbackWith (operand : Expr) (tail : List Statement) : List Statement :=
  [.binding .letBinding (.name valueName) (some (.optional (.named intName))) operand,
   letOf heldName (.binary .resultFallback (ident valueName)
     (.ifExpr [(.literal (.bool true), .valueBlock (tail ++ [.expression (code "7")]))] (code "0"))),
   .assign (.name logVar) .add (ident heldName)]

private def optionalFallbackBody (tail : List Statement) : List Statement :=
  optionalFallbackWith (.literal .null) tail

private def optionalFailureMessage := "optional fallback tail marker"

private def optionalFailureTail : List Statement :=
  [bumpBy "1", .assert (.literal (.bool false)) (some (.literal (.string optionalFailureMessage)))]

private def optionalFailureSource (operand : String) : String :=
  "let value: Int? = " ++ operand ++
    "\nlet held = value ?? (if true { log += 1; assert false, \"optional fallback tail marker\"; 7 } else { 0 })\nlog += held"

/-- Each body starts after the shared counter declaration. The Rust observation
registers a printer first, so it sees the same counter after all other cleanup. -/
def cases : List Case := [
  ⟨"unit tail", tails ++ "unitTail()\nlog += 1",
    tailDeclarations ++ [.expression (.call (ident unitTailProc) []), bumpBy "1"], 3, 0⟩,
  ⟨"value tail", tails ++ "let held = valueTail()\nlog += 1",
    tailDeclarations ++ [letOf heldName (.call (ident valueTailProc) []), bumpBy "1"], 0, 1⟩,
  ⟨"explicit propagation", failureSource ++ "let held = value?\nlog += 1",
    [bindFailed, letOf heldName (.tryExpr (ident valueName)), bumpBy "1"], 3, 0⟩,
  ⟨"question failure unwinds script",
    "errdefer { log += 7 }\ndefer { log += log }\nlog += 1\nlet value: Result[Int] = try { assert false, \"question cleanup original error\"; 1 }\nlet held = value?\nlog += 10",
    questionCleanupBody [questionCleanupError, questionCleanupAlways], 3, 9⟩,
  ⟨"captured failure cleans up before recovery",
    "errdefer { log += 2 }\nlet value: Result[Int] = try {\n  errdefer { log += 7 }\n  defer { log += log }\n  log += 1\n  assert false\n  2\n}\nlog += (value ?? 8)",
    captureCleanupBody captureCleanupActions, 0, 17⟩,
  ⟨"fallback", failureSource ++ "let held = value ?? 5\nlog += held",
    [bindFailed, letOf heldName (.binary .resultFallback (ident valueName) (code "5")),
     .assign (.name logVar) .add (ident heldName)], 0, 5⟩,
  ⟨"optional fallback once",
    "let value: Int? = null\nlet held = value ?? (if true { log += 1; 7 } else { 0 })\nlog += held",
    optionalFallbackBody [bumpBy "1"], 0, 8⟩,
  ⟨"optional fallback raises", optionalFailureSource "null",
    optionalFallbackBody optionalFailureTail, 3, 1⟩,
  ⟨"present optional skips failing tail", optionalFailureSource "7",
    optionalFallbackWith (code "7") optionalFailureTail, 0, 7⟩,
  ⟨"assert success", "assert true\nlog += 1", [.assert (.literal (.bool true)) none, bumpBy "1"], 0, 1⟩,
  ⟨"assert failure", cleanup ++ "assert false\nlog += 10",
    handlers ++ [.assert (.literal (.bool false)) none, bumpBy "10"], 3, 8⟩,
  ⟨"exit failure", cleanup ++ "exit 1", handlers ++ [.exit (code "1")], 1, 8⟩,
  ⟨"exit success", cleanup ++ "exit 0", handlers ++ [.exit (code "0")], 0, 1⟩,
  ⟨"normal cleanup", cleanup ++ "log += 10", handlers ++ [bumpBy "10"], 0, 11⟩,
  ⟨"final integer", cleanup ++ "100", handlers ++ [.expression (code "100")], 100, 1⟩,
  ⟨"invalid status", "300", [.expression (code "300")], 3, 0⟩,
  ⟨"final binding", "let held = 5", [letOf heldName (code "5")], 0, 0⟩,
  differenceCase "omitted key" "difference(10)" [.positional (code "10")] 3,
  differenceCase "reordered named arguments" "difference(key: 1, value: 10)"
    [.named kName (code "1"), .named vName (code "10")] 9]

theorem statement_cases : cases.all (fun c =>
    scriptEnd (varOf logVar "0" :: c.body) == (some c.status, some c.log)) = true := by
  decide +kernel

/-- Duplicating the tail's visible effect while returning the same payload
changes the exact status/counter observation. -/
theorem repeated_optional_tail_is_detectable :
    scriptEnd (varOf logVar "0" :: optionalFallbackBody [bumpBy "1", bumpBy "1"]) =
      (some 0, some 9) := by
  decide +kernel

/-- The model exposes the assertion datum carried out of the ordinary tail. -/
theorem optional_fallback_preserves_assertion_message :
    (match Xsh.Semantics.CoreControl.runScript unitMachine 90 fullStart
      (varOf logVar "0" :: optionalFallbackBody optionalFailureTail) with
     | .failed (.raised (.scalar (.string message))) _ => message
     | _ => "") = optionalFailureMessage := by
  decide +kernel

/-- A swallowed failure, modeled by continuing the same tail with its effect
but no assertion, disagrees with both the required status and counter. -/
theorem swallowed_optional_tail_failure_is_detectable :
    scriptEnd (varOf logVar "0" :: optionalFallbackBody [bumpBy "1"]) ≠
      (some 3, some 1) := by
  decide +kernel

/-- The raised error is the one carried by the operand, after script cleanup. -/
theorem question_cleanup_preserves_assertion_message :
    (match Xsh.Semantics.CoreControl.runScript unitMachine 90 fullStart
      (varOf logVar "0" :: questionCleanupBody [questionCleanupError, questionCleanupAlways]) with
     | .failed (.raised (.scalar (.string message))) _ => message
     | _ => "") = questionCleanupMessage := by
  decide +kernel

/-- Reversing the registration order models replaying the original actions
in FIFO order, an observation distinguished by the exact counter. -/
theorem fifo_question_cleanup_is_detectable :
    scriptEnd (varOf logVar "0" ::
      questionCleanupBody [questionCleanupAlways, questionCleanupError]) = (some 3, some 16) := by
  decide +kernel

/-- Replaying inner actions in registration order changes the counter that the
    caller observes after successful recovery. -/
theorem fifo_capture_cleanup_is_detectable :
    scriptEnd (varOf logVar "0" ::
      captureCleanupBody captureCleanupActions.reverse) = (some 0, some 24) := by
  decide +kernel

end Xsh.Proofs.Core.StatementCases
