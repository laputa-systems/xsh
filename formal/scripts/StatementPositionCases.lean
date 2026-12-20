import Xsh.Typing.StatementPosition
import Xsh.Effects.Bounds

open Xsh.Typing.StatementPosition

inductive Probe where
  | exitCode (code : Nat)
  | resultError
  | commandThenExit (succeeded : Bool) (tailCode : Nat)

structure Case where
  label : String
  site : Site
  ty : TypeClass
  source : String
  form : Form := .ordinary
  probe : Option Probe := none

def cases : List Case := [
  ⟨"initializer", .initializer, .bool, "let answer = false", .ordinary, none⟩,
  ⟨"argument", .argument, .bool,
    "pure flip(value: Bool) -> Bool { !value }\nlet answer = flip(false)", .ordinary, none⟩,
  ⟨"operand", .operand, .bool, "let answer = false == true", .ordinary, none⟩,
  ⟨"return-payload", .payload, .bool, "pure answer() -> Bool { return false }", .ordinary, none⟩,
  ⟨"condition", .condition, .bool, "if false { let _ = 1 }", .ordinary, none⟩,
  ⟨"bool-tail", .valueTail, .bool, "pure answer() -> Bool { false }", .ordinary, none⟩,
  ⟨"result-tail", .valueTail, .otherResult, "pure answer() -> Result[Int] { Ok(2) }", .ordinary, none⟩,
  ⟨"result-unit-construction", .valueTail, .resultUnit,
    "pure done() -> Result[Unit] { Ok() }", .ordinary, none⟩,
  ⟨"non-tail-body", .statement, .bool, "pure answer() -> Int { false; 2 }", .ordinary, none⟩,
  ⟨"block-statement", .statement, .int, "if true { 2 }", .ordinary, none⟩,
  ⟨"loop-statement", .statement, .int, "for item in [2] { item + 1 }", .ordinary, none⟩,
  ⟨"top-level-bool", .scriptTail, .bool, "false", .ordinary, none⟩,
  ⟨"non-final-int", .statement, .int, "2\n0", .ordinary, none⟩,
  ⟨"final-int", .scriptTail, .int, "7", .ordinary, some (.exitCode 7)⟩,
  ⟨"final-uint", .scriptTail, .uint, "const answer: UInt = 9\nanswer + 0",
    .ordinary, some (.exitCode 9)⟩,
  ⟨"implicit-main-owns-exit", .statement, .int, "proc main() [] -> Int { 4 }\n5", .ordinary, none⟩,
  ⟨"non-status-tail", .scriptTail, .other, "\"data\"", .ordinary, none⟩,
  ⟨"unit", .statement, .unit, "pure done() -> Unit {}\ndone()\n0", .ordinary, none⟩,
  ⟨"result-unit", .statement, .resultUnit, "pure done() -> Result[Unit] { Ok() }\ndone()\n0",
    .ordinary, none⟩,
  ⟨"result-unit-error-stops-script", .statement, .resultUnit,
    "error LocalError = Stop(message: Str)\nproc stop() [] -> Result[Unit, LocalError] { Err(LocalError.Stop(\"example\")) }\nstop()\n7",
    .ordinary, some .resultError⟩,
  ⟨"dropped-result", .statement, .otherResult,
    "pure answer() -> Result[Int] { Ok(2) }\nanswer()\n0", .ordinary, none⟩,
  ⟨"explicit-discard", .initializer, .bool, "let _ = false", .ordinary, none⟩,
  ⟨"unit-tail-bool", .unitTail, .bool, "proc work() [] -> Unit { false }", .ordinary, none⟩,
  ⟨"unit-tail-data", .unitTail, .other, "proc work() [] -> Unit { \"data\" }", .ordinary, none⟩,
  ⟨"result-unit-tail-bool", .resultUnitTail, .bool,
    "proc work() [] -> Result[Unit] { false }", .ordinary, none⟩,
  ⟨"result-unit-tail-forwards", .resultUnitTail, .resultUnit,
    "pure done() -> Result[Unit] { Ok() }\nproc work() [] -> Result[Unit] { done() }", .ordinary, none⟩,
  ⟨"discardable-success", .statement, .other,
    "test example { |ctx|\n  test.expect(ctx, \"0\", status: 0)?\n}", .discardableSuccess, none⟩,
  ⟨"discardable-unpropagated", .statement, .otherResult,
    "test example { |ctx|\n  test.expect(ctx, \"0\", status: 0)\n  let _ = 0\n}", .discardableSuccess, none⟩,
  ⟨"discardable-result-unit-tail", .resultUnitTail, .otherResult,
    "test example { |ctx|\n  test.expect(ctx, \"0\", status: 0)\n}", .discardableSuccess, none⟩,
  ⟨"inert-list", .statement, .other, "[]\n0", .inertConstructor, none⟩,
  ⟨"plain-run", .statement, .other, "run true\n0", .plainRun, none⟩,
  ⟨"status-run", .statement, .other, "run.status true\n0", .statusRun, none⟩,
  ⟨"plain-run-failure", .statement, .other, "run false\n7",
    .plainRun, some (.commandThenExit false 7)⟩,
  ⟨"status-run-failure", .statement, .other, "run.status false\n7",
    .statusRun, some (.commandThenExit false 7)⟩]

structure AssertionCase where
  label : String
  condition : AssertionType
  message : Option AssertionType
  source : String

def assertionCases : List AssertionCase := [
  ⟨"assert-non-bool-condition", .other, some .str, "assert 1, \"detail\""⟩,
  ⟨"assert-non-str-message", .bool, some .other, "assert true, 1"⟩,
  ⟨"assert-with-message", .bool, some .str, "assert true, \"detail\""⟩,
  ⟨"assert-without-message", .bool, none, "assert true"⟩]

private structure RetryDelayCase where
  label : String
  clause : List Xsh.Syntax.Effect
  delayCount : Nat
  source : String

private def retryDelayCases : List RetryDelayCase := [
  ⟨"retry-delay-requires-time", [.fs], 1,
    "proc main() [fs] -> Unit { let _ = retry [1ms] { 7 } }"⟩,
  ⟨"retry-delay-with-time", [.time], 1,
    "proc main() [time] -> Unit { let _ = retry [1ms] { 7 } }"⟩,
  ⟨"retry-no-delay-without-time", [.fs], 0,
    "proc main() [fs] -> Unit { let _ = retry [] { 7 } }"⟩]

def main : IO Unit := do
  IO.println "# case, checker errors and optional script status"
  for c in cases do
    let verdict := classify c.site c.ty c.form
    let status ← match c.probe, verdict with
      | none, _ => pure "-"
      | some (.exitCode code), .exitStatus => pure (toString code)
      | some .resultError, .propagate => pure "3"
      | some (.commandThenExit succeeded tailCode), .assertSuccess =>
        pure (if succeeded then toString tailCode else "3")
      | some (.commandThenExit _ tailCode), .discard => pure (toString tailCode)
      | some _, _ => throw (IO.userError s!"{c.label}: cannot observe {repr verdict}")
    IO.println s!"\n{c.label}\t{verdict.diagnostic}\t{status}"
    IO.println c.source

  for c in assertionCases do
    let diagnostic ← match assertionDiagnostics c.condition c.message with
      | [] => pure "-"
      | [code] => pure code
      | _ => throw (IO.userError s!"{c.label}: expected at most one checker diagnostic")
    IO.println s!"\n{c.label}\t{diagnostic}\t-"
    IO.println c.source

  for c in retryDelayCases do
    let context : Xsh.Semantics.Effects.Bounds.Context 0 :=
      ⟨some (.finite (Xsh.Core.EffectSet.ofList c.clause)), []⟩
    let accepted := Xsh.Semantics.Effects.Bounds.scopedCheck context []
      (Xsh.Semantics.Effects.Bounds.retryDelayRequirement c.delayCount)
    let diagnostic := if accepted then "-" else "check.effect-violation"
    IO.println s!"\n{c.label}\t{diagnostic}\t-"
    IO.println c.source
