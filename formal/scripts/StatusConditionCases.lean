import Xsh.Iteration.FiniteControl

open Xsh.Iteration.FiniteControl
open Xsh.Typing.ResultControl (Ty)

structure Case where
  label : String
  site : ConditionSite
  operand : Ty := .primitive .status
  source : String
  observe : Bool → Nat

private def twoWays (selected skipped : Nat) (success : Bool) : Nat :=
  if success then selected else skipped

private def cases : List Case :=
  [ { label := "if-status", site := .branch,
      source := "pure probe(status: Status) -> Int { if status { 17 } else { 4 } }",
      observe := twoWays 17 4 },
    { label := "guard-status", site := .guard,
      source := "pure probe(status: Status) -> Int { guard status else { return 4 }; 17 }",
      observe := twoWays 17 4 },
    { label := "while-status", site := .loop,
      source := "pure probe(status: Status) -> Int { var count = 0; while status { count += 1; break when count == 2 }; count }",
      observe := twoWays 2 0 },
    { label := "filter-status", site := .filter,
      source := "pure probe(status: Status) -> Int { [item for item in [1, 2] if status].len() }",
      observe := twoWays 2 0 },
    { label := "negated-status-condition", site := .branch,
      source := "pure probe(status: Status) -> Int { if !status { 17 } else { 4 } }",
      observe := twoWays 4 17 },
    { label := "assert-requires-bool", site := .assertion,
      source := "pure probe(status: Status) -> Result[Unit] { assert status; Ok() }",
      observe := fun _ => 0 },
    { label := "and-requires-bool", site := .booleanOperand,
      source := "pure probe(status: Status) -> Int { if status and true { 17 } else { 4 } }",
      observe := fun _ => 0 },
    { label := "filter-rejects-int", site := .filter, operand := .primitive .integer,
      source := "pure probe(value: Int) -> Int { [item for item in [1] if value].len() }",
      observe := fun _ => 0 },
    { label := "while-rejects-int", site := .loop, operand := .primitive .integer,
      source := "pure probe(value: Int) -> Int { while value { break }; 0 }",
      observe := fun _ => 0 },
    { label := "wrapped-status-requires-explicit-handling", site := .branch,
      operand := .result (.primitive .status) (.primitive .error),
      source := "pure probe(status: Result[Status]) -> Result[Int] { if status { Ok(17) } else { Ok(4) } }",
      observe := fun _ => 0 } ]

def main : IO Unit := do
  IO.println "# case, checker error, synthetic exit code and expected value"
  let codes : List Xsh.Values.IntValue := [Xsh.Values.intZero, Xsh.Values.intOne, ⟨7, by decide⟩]
  for case in cases do
    if acceptsCondition case.site case.operand then
      let values ← codes.mapM fun code => do
        let some result := truth (syntheticExit code)
          | throw (IO.userError s!"{case.label}: no condition value")
        pure s!"{code.val}:{case.observe result}"
      IO.println s!"\n{case.label}\t-\t{String.intercalate "," values}\n{case.source}"
    else
      IO.println s!"\n{case.label}\t{case.site.diagnostic}\t-\n{case.source}"
