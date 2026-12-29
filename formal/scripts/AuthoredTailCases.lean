import Xsh.Results.AuthoredTail

open Xsh.Results.AuthoredTail
open Xsh.Calls.OrdinaryInvocation (Ty)

private def int : Ty := .primitive .integer
private def error : Ty := .primitive .error
private def result (ty : Ty) : Ty := .result ty error

private def leaf := "error TailError = Bad(message: Str)\npure leaf(flag: Bool) -> Result[Int] { if flag { Ok(7) } else { Err(TailError.Bad(\"bad\")) } }\n"

inductive Outcome where
  | wrappedSuccess | propagating | nested | selectedBranch
  deriving DecidableEq

private def asserts : Outcome → String
  | .wrappedSuccess => "\nassert examine(true) == Ok(7)\nassert examine(false) == Ok(7)"
  | .propagating => "\nassert examine(true) == Ok(7)\nassert examine(false) is Err(_)"
  | .nested => "\nassert examine(true) == Ok(Ok(7))\nassert examine(false) is Ok(Err(_))"
  | .selectedBranch => "\nassert examine(true) is Err(_)\nassert examine(false) == Ok(7)"

private def emitCount (label : String) (count : Nat)
    (target body : String) (outcome : Outcome) : IO Unit := do
  let codes := if count == 0 then "-" else String.intercalate "," (List.replicate count "check.type-mismatch")
  IO.println s!"\n{label}\t{codes}"
  IO.println (leaf ++ ("proc examine(flag: Bool) -> " ++ target ++ " { " ++ body ++ " }") ++
    if count == 0 then asserts outcome else "")

private def emit (label : String) (site : TailSite) (success actual : Ty)
    (target body : String) (outcome : Outcome) : IO Unit :=
  emitCount label (mismatchCount site success error actual) target body outcome

def main : IO Unit := do
  IO.println "# case, checker errors"
  let transparent : List (String × TailSite × (String → String)) := [
      ("direct", .direct, fun e => e),
      ("return", .direct, fun e => "return " ++ e),
      ("block", .bareBlock, fun e => "{ " ++ e ++ " }"),
      ("nested-block", .bareBlock, fun e => "{ { " ++ e ++ " } }"),
      ("if-branches", .branch, fun e => "if flag { " ++ e ++ " } else { " ++ e ++ " }"),
      ("match-branches", .branch, fun e => "match flag { true => " ++ e ++ ", false => " ++ e ++ " }")]
  for (name, site, format) in transparent do
    emit (name ++ "-result") site int (result int) "Result[Int]" (format "leaf(flag)") .propagating
    emit (name ++ "-plain") site int int "Result[Int]" (format "7") .wrappedSuccess
  let mixed := mismatchCount .branch int error (result int) + mismatchCount .branch int error int
  emitCount "if-mixed" mixed "Result[Int]" "if flag { leaf(false) } else { 7 }" .selectedBranch
  emitCount "match-mixed" mixed "Result[Int]" "match flag { true => leaf(false), false => 7 }" .selectedBranch
  emit "direct-nested-raw" .direct (result int) (result int) "Result[Result[Int]]" "leaf(flag)" .nested
  emit "block-nested-raw" .bareBlock (result int) (result int) "Result[Result[Int]]" "{ leaf(flag) }" .nested
  emit "direct-nested-explicit-ok" .direct (result int) (result (result int)) "Result[Result[Int]]" "Ok(leaf(flag))" .nested
  emit "block-nested-explicit-ok" .bareBlock (result int) (result (result int)) "Result[Result[Int]]" "{ Ok(leaf(flag)) }" .nested
  let scopes : List (String × (String → String)) := [
      ("try", fun e => "try { " ++ e ++ " }"),
      ("cd", fun e => "cd (p\"/\") { " ++ e ++ " }"),
      ("env", fun e => "env ({XSH_TEST_TAIL: \"value\"}) { " ++ e ++ " }"),
      ("tempdir", fun e => "tempdir root { " ++ e ++ " }"),
      ("within", fun e => "within 1s { " ++ e ++ " }")]
  for (name, format) in scopes do
    emit (name ++ "-raw-result") .capture int (result int) "Result[Int]" (format "leaf(flag)") .propagating
    emit (name ++ "-plain") .capture int int "Result[Int]" (format "7") .wrappedSuccess
    emit (name ++ "-question") .capture int int "Result[Int]" (format "leaf(flag)?") .propagating
    emit (name ++ "-nested-data") .capture (result int) (result int) "Result[Result[Int]]" (format "leaf(flag)") .nested
