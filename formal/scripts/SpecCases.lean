import Xsh.Conformance.Spec.Trees
import Xsh.Semantics.SpecMachine

/-!
Writes the native test of each spec case file: `tests/xsh/spec/<file>.xsh`
from `formal/tests/spec/<file>.xsh`, with the result Lean computes for every
case.

A case is a top-level `let case_*` or `const case_*` binding. Lean runs the
case after the statements before it (`SpecMachine.run`), leaving out the
cases before it that fail, because the runtime would stop at them:

* a case that binds a value stays in the test file where it is, and a test
  asserts the value (floats exactly; NaN as `x != x`; `-0.0` through
  `1.0 / x`);
* a case that fails becomes a test that runs the statements before it and
  the case with `test.run_script`, and checks the error kind on stderr.

A case Lean cannot judge (a form the machine does not model, a stuck or
unsupported evaluation, fuel running out, a value with no literal) stops
generation with the file and the case's name.

Usage, from the repository root:
  lake ... exe spec-cases          writes every test file
  lake ... exe spec-cases --check  fails when a test file is stale
-/

open Xsh.Core
open Xsh.Values
open Xsh.Values.FloatOps
open Xsh.Semantics.CoreWorld
open Xsh.Semantics.CoreControl
open Xsh.Semantics.SpecMachine
open Xsh.Conformance.Spec.Case

namespace SpecCases

def caseDir : String := "formal/tests/spec"
def testDir : String := "tests/xsh/spec"
def command : String :=
  "lake --dir=.work --file=formal/lakefile.toml exe spec-cases"

/-- How much evaluation one case may take. -/
def fuel : Nat := 4096

/-! ## Literals -/

/-- An XSH string literal with exactly the characters of `text`. -/
def stringLiteral (text : String) : String :=
  let body := text.toList.foldl (fun out char =>
    out ++ match char with
      | '"' => "\\\""
      | '\\' => "\\\\"
      | '$' => "\\$"
      | '\n' => "\\n"
      | '\r' => "\\r"
      | '\t' => "\\t"
      | char =>
        if char.val < 32 ∨ char.val = 127 then
          "\\u{" ++ String.ofList (Nat.toDigits 16 char.val.toNat) ++ "}"
        else char.toString) ""
  "\"" ++ body ++ "\""

def hexByte (byte : UInt8) : String :=
  let digits := Nat.toDigits 16 byte.toNat
  "\\x" ++ String.ofList (if digits.length < 2 then '0' :: digits else digits)

/-- A bytes literal: printable ASCII as itself, other bytes as `\xNN`. -/
def bytesLiteral (bytes : List UInt8) : String :=
  "b\"" ++ bytes.foldl (fun out byte =>
    out ++ if byte = 34 then "\\\"" else if byte = 92 then "\\\\" else if byte = 36 then "\\$"
      else if 32 ≤ byte ∧ byte < 127 then (Char.ofNat byte.toNat).toString
      else hexByte byte) "" ++ "\""

def intLiteral (value : Int) : String :=
  -- `-9223372036854775808` is not a literal: its magnitude is outside `Int`.
  if value = signed64Min then "(-9223372036854775807 - 1)" else toString value

/-- The decimal digits of `value`, at least one. -/
def digitsOf (value : Nat) : String := toString value

/-- The `p` significant digits of `num / den` (`num > 0`), rounded to nearest,
ties to even, and the decimal exponent of the first digit. -/
def significant (num den p : Nat) : Nat × Int :=
  -- The exponent `e` with `10^e ≤ num/den < 10^(e+1)`.
  let rec lower (fuel : Nat) (e : Int) : Int :=
    match fuel with
    | 0 => e
    | fuel + 1 =>
      let below := if e ≥ 0 then num < den * 10 ^ e.toNat else num * 10 ^ (-e).toNat < den
      if below then lower fuel (e - 1) else e
  let rec upper (fuel : Nat) (e : Int) : Int :=
    match fuel with
    | 0 => e
    | fuel + 1 =>
      let above := if e + 1 ≥ 0 then num ≥ den * 10 ^ (e + 1).toNat else num * 10 ^ (-(e + 1)).toNat ≥ den
      if above then upper fuel (e + 1) else e
  let e := lower 400 (upper 400 0)
  -- digits = round(num/den * 10^(p-1-e))
  let shift : Int := (p : Int) - 1 - e
  let (n, d) := if shift ≥ 0 then (num * 10 ^ shift.toNat, den) else (num, den * 10 ^ (-shift).toNat)
  let q := n / d
  let r := n % d
  let digits := if 2 * r > d ∨ (2 * r = d ∧ q % 2 = 1) then q + 1 else q
  -- Rounding up can carry into a new digit: 9.99 to 10.0.
  if digits = 10 ^ p then (10 ^ (p - 1), e + 1) else (digits, e)

/-- `digits` (with `p` digits) times `10^(exponent - p + 1)` as a Float literal
that the lexer reads as a Float: it always has a `.`. -/
def renderDecimal (digits : Nat) (p : Nat) (exponent : Int) : String :=
  let shown := (digitsOf digits).toList
  let text := List.replicate (p - shown.length) '0' ++ shown
  let trim (chars : List Char) : List Char := (chars.reverse.dropWhile (· = '0')).reverse
  let orZero (chars : List Char) : List Char := if chars.isEmpty then ['0'] else chars
  let chars :=
    if -5 ≤ exponent ∧ exponent < 17 then
      if exponent ≥ 0 then
        let width := exponent.toNat + 1
        let whole := text.take width
        whole ++ List.replicate (width - whole.length) '0' ++ ['.'] ++ orZero (trim (text.drop width))
      else
        ['0', '.'] ++ List.replicate ((-exponent).toNat - 1) '0' ++ trim text
    else
      text.take 1 ++ ['.'] ++ orZero (trim (text.drop 1)) ++ ['e'] ++ (toString exponent).toList
  String.ofList chars

/-- The shortest Float literal that the lexer reads as exactly `units`
times `2^-1074`, a positive finite magnitude. -/
def magnitudeLiteral (units : Nat) : Option String :=
  let den := 2 ^ 1074
  let target := roundToFloat false units den
  (List.range 17).findSome? fun index =>
    let p := index + 1
    let (digits, exponent) := significant units den p
    let text := renderDecimal digits p exponent
    if FloatLiterals.decimalFloat text = some target then some text else none

/-! ## Expected values -/

/-- An XSH expression that evaluates to `value`, where there is one that
compares equal to it with `==`. -/
partial def expression : SpecValue → Except String String
  | .scalar .null => throw "null has no literal"
  | .scalar (.boolean value) => pure (if value then "true" else "false")
  | .scalar (.integer value) => pure (intLiteral value.val)
  | .scalar (.float bits) =>
    match floatClass bits with
    | .finite negative 0 => if negative then throw "-0.0 inside a value" else pure "0.0"
    | .finite negative units =>
      match magnitudeLiteral units with
      | some text => pure ((if negative then "-" else "") ++ text)
      | none => throw "a Float with no literal"
    | _ => throw "a NaN or infinite Float inside a value"
  | .scalar (.duration value) => pure (toString value.val ++ "ms")
  | .scalar (.string text) => pure (stringLiteral text)
  | .scalar (.bytes bytes) => pure (bytesLiteral bytes)
  | .list values => do
    let items ← values.mapM expression
    pure ("[" ++ ", ".intercalate items ++ "]")
  | .record fields => do
    if fields.isEmpty then throw "an empty record"
    let items ← fields.mapM fun (label, value) => do pure (label ++ ": " ++ (← expression value))
    pure ("{" ++ ", ".intercalate items ++ "}")
  | .ok value => do pure ("Ok(" ++ (← expression value) ++ ")")
  | .err value => do pure ("Err(" ++ (← expression value) ++ ")")
  | _ => throw "a value with no literal"

/-- The assertions that `name` holds `value`. -/
def assertions (name : String) : SpecValue → Except String (List String)
  | .scalar (.float bits) =>
    match floatClass bits with
    | .nan => pure [s!"{name} != {name}"]
    | .infinite false => pure [s!"{name} > 1.7976931348623157e308"]
    | .infinite true => pure [s!"{name} < -1.7976931348623157e308"]
    | .finite true 0 => pure [s!"{name} == 0.0", s!"1.0 / {name} < 0.0"]
    | .finite false 0 => pure [s!"{name} == 0.0", s!"1.0 / {name} > 0.0"]
    | _ => do pure [s!"{name} == {← expression (.scalar (.float bits))}"]
  | value => do pure [s!"{name} == {← expression value}"]

/-! ## Cases -/

/-- The name a statement binds when it is a case. -/
def caseName (file : CaseFile) : Xsh.Syntax.Statement → Option Xsh.Syntax.RawName
  | .binding .letBinding (.name name) _ _ | .binding .const (.name name) _ _ =>
    if (file.spelling name).startsWith "case_" then some name else none
  | _ => none

/-- What a case comes to. -/
inductive Outcome where
  | value (name : String) (checks : List String)
  | failure (name : String) (kind : String) (script : String)

def describe : Exec world → String
  | .normal _ => "it bound no value"
  | .broke _ => "a break left the script"
  | .continued _ => "a continue left the script"
  | .returned _ _ => "a return left the script"
  | .failed _ _ => "it failed with an error that has no kind"
  | .internal _ _ => "an internal fault"
  | .exited _ _ => "an exit"
  | .consumed _ _ => "a consumer exit"
  | .stuck => "evaluation is stuck"
  | .unsupported => "a form Lean does not model"
  | .outOfFuel => "it ran out of fuel"

/-- Runs each case of a file after the statements before it. The kept text
is the file without the failing cases. -/
def judge (file : CaseFile) : Except String (List String × List Outcome) := do
  let spelling := file.spelling
  let mut prelude : List Xsh.Syntax.Statement := []
  let mut preludeText : List String := []
  let mut outcomes : List Outcome := []
  for entry in file.entries do
    match caseName file entry.statement with
    | none =>
      prelude := prelude ++ [entry.statement]
      preludeText := preludeText ++ [entry.text]
    | some name =>
      let label := spelling name
      let fail := fun (why : String) => s!"{caseDir}/{file.stem}.xsh: {label}: {why}"
      let program := prelude ++ [entry.statement]
      match run spelling fuel program with
      | .failed failure frame =>
        match failureKind failure with
        | some kind =>
          if kind = unsupportedKind then
            match failure with
            | .runtime (.error data) => throw (fail s!"{data.message} is not modeled")
            | _ => throw (fail "a form Lean does not model")
          let script := "\n".intercalate (preludeText ++ [entry.text]) ++ "\n"
          outcomes := outcomes ++ [.failure label kind script]
        | none => throw (fail (describe (.failed failure frame)))
      | result =>
        match bound name result with
        | some value =>
          match assertions label value with
          | .ok checks =>
            outcomes := outcomes ++ [.value label checks]
            prelude := prelude ++ [entry.statement]
            preludeText := preludeText ++ [entry.text]
          | .error why => throw (fail why)
        | none => throw (fail (describe result))
  return (preludeText, outcomes)

/-- The test file of a case file. -/
def render (file : CaseFile) : Except String String := do
  let (kept, outcomes) ← judge file
  let header :=
    s!"# Generated from {caseDir}/{file.stem}.xsh by `{command}`; do not edit.\n" ++
    "# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.\n"
  let tests := outcomes.map fun
    | .value name checks =>
      s!"test test_{name} " ++ "{\n" ++ String.join (checks.map (s!"  assert " ++ · ++ "\n")) ++ "}\n"
    | .failure name kind script =>
      s!"test test_{name} " ++ "{ |ctx|\n" ++
      s!"  let output = test.run_script(ctx, {stringLiteral script})?\n" ++
      "  assert ! output.success, output.stderr\n" ++
      s!"  assert {stringLiteral ("err: " ++ kind ++ ":")} in output.stderr, output.stderr\n" ++ "}\n"
  pure (header ++ "\n" ++ String.join (kept.map (· ++ "\n")) ++ "\n" ++ "\n".intercalate tests)

end SpecCases

open SpecCases in
def main (args : List String) : IO UInt32 := do
  let check ← match args with
    | [] => pure false
    | ["--check"] => pure true
    | _ => do
      IO.eprintln "usage: spec-cases [--check]"
      return 2
  let mut stale : List String := []
  let mut failed := false
  let mut wanted : List String := []
  for file in Xsh.Conformance.Spec.Trees.files do
    let path := s!"{testDir}/{file.stem}.xsh"
    wanted := wanted ++ [path]
    match render file with
    | .error why =>
      IO.eprintln why
      failed := true
    | .ok text =>
      if check then
        let current ← try IO.FS.readFile path catch _ => pure ""
        if current ≠ text then stale := stale ++ [path]
      else
        IO.FS.createDirAll testDir
        IO.FS.writeFile path text
  -- Test files whose case file is gone.
  if ← System.FilePath.isDir testDir then
    for entry in ← System.FilePath.readDir testDir do
      let path := s!"{testDir}/{entry.fileName}"
      if entry.fileName.endsWith ".xsh" ∧ path ∉ wanted then
        if check then stale := stale ++ [path] else IO.FS.removeFile path
  if failed then return 1
  for path in stale do
    IO.eprintln s!"{path} is stale; run `{command}`"
  return if stale.isEmpty then 0 else 1
