import Xsh.Typing.Conversion

open Xsh.Core Xsh.Typing.Conversion
open Xsh.Typing.ResultControl (Context)

private def intBound : Xsh.Validation.BoundedSpec :=
  ⟨.int, 1, 7, by decide, by unfold Xsh.Validation.IntegerBase.accepts; decide, by unfold Xsh.Validation.IntegerBase.accepts; decide⟩
private def uintBound : Xsh.Validation.BoundedSpec :=
  ⟨.uint, 1, 7, by decide, by unfold Xsh.Validation.IntegerBase.accepts; decide, by unfold Xsh.Validation.IntegerBase.accepts; decide⟩

private structure Domain where
  written : String
  ty : Ty
  displayed : String

private def primitive (name : String) (ty : PrimitiveType) : Domain :=
  ⟨name, .primitive ty, name⟩

private def domains : List Domain := [
  primitive "Str" .string, primitive "Bytes" .bytes, primitive "Int" .integer,
  primitive "UInt" .unsignedInteger, primitive "Float" .float, primitive "Path" .path,
  primitive "Bool" .boolean, primitive "Any" .any,
  ⟨"Str?", .optional (.primitive .string), "Str?"⟩,
  ⟨"Result[Str]", .result (.primitive .string) (.primitive .error), "Result[Str, Error]"⟩,
  ⟨"Port", .boundedInteger intBound, "Int range 1..=7"⟩,
  ⟨"UPort", .boundedInteger uintBound, "UInt range 1..=7"⟩,
  ⟨"RelPath", .relativePath, "RelPath"⟩,
  ⟨"List[Int]", .list (.primitive .integer), "List[Int]"⟩,
  primitive "Null" .null
]

private def prelude := "type Port = Int range 1..=7\ntype UPort = UInt range 1..=7\n"

private def emit (label : String) (context : Context) (sourceDomain targetDomain : Domain)
    (source : String) : IO Unit := do
  let judgment := check context sourceDomain.ty targetDomain.ty
  let operation := judgment.operation.map Operation.name |>.getD "-"
  let displayed := if judgment.value.isSome && judgment.diagnostics.isEmpty then targetDomain.displayed else "-"
  let errors := String.intercalate "|" (judgment.diagnostics.map fun row =>
    row.code ++ "~" ++ row.note.getD "-")
  IO.println s!"\nchecker\t{label}\t{operation}\t{displayed}\tvalue as {targetDomain.written}\t{if errors.isEmpty then "-" else errors}"
  IO.println (prelude ++ source)

private def matrix : IO Unit := do
  for sourceDomain in domains do
    for targetDomain in domains do
      emit s!"{sourceDomain.written}-to-{targetDomain.written}" (.pureFunction none) sourceDomain targetDomain
        ("pure probe(value: " ++ sourceDomain.written ++ ") -> Unit { let _ = value as " ++ targetDomain.written ++ " }")

private def contexts : IO Unit := do
  let text := primitive "Str" .string
  let integer := primitive "Int" .integer
  let float := primitive "Float" .float
  let error : Ty := .primitive .error
  let localError : Ty := .errorFamily "Local"
  let nominal := "error Local = Bad(message: Str)\n"
  emit "ordinary-pure" (.pureFunction none) text integer
    "pure probe(value: Str) -> Int { value as Int }"
  emit "restricted-proc" (.procedure false none) text integer
    "proc probe(value: Str) [] -> Int { value as Int }"
  emit "allowed-proc" (.procedure true none) text integer
    "proc probe(value: Str) [error] -> Int { value as Int }"
  emit "capture-restricted" .capture text integer
    "proc probe(value: Str) [] -> Result[Int] { try { value as Int } }"
  emit "restricted-invalid-pair" (.procedure false none) float integer
    "proc probe(value: Float) [] -> Int { value as Int }"
  emit "nominal-result-proc" (.procedure true (some localError)) text integer
    (nominal ++ "proc probe(value: Str) [error] -> Result[Int, Local] { value as Int }")
  emit "nominal-result-restricted" (.procedure false (some localError)) text integer
    (nominal ++ "proc probe(value: Str) [] -> Result[Int, Local] { value as Int }")
  emit "general-result-proc" (.procedure true (some error)) text integer
    "proc probe(value: Str) [error] -> Result[Int] { value as Int }"
  emit "nominal-result-pure" (.pureFunction (some localError)) text integer
    (nominal ++ "pure probe(value: Str) -> Result[Int, Local] { value as Int }")

private def runtime (label : String) (source : Domain) (target : Domain)
    (expression : String) (success : Bool) : IO Unit := do
  let some operation := select source.ty target.ty
    | throw (IO.userError ("unexpected rejected runtime row: " ++ label))
  let directExpression := operation.call "value" target.written
  IO.println s!"\nruntime\t{label}"
  IO.println (prelude ++ s!"let value: {source.written} = {expression}\n" ++
    ("let converted = try { value as " ++ target.written ++ " }\nlet direct = " ++ directExpression ++ "\n") ++
    (if success then
      "assert converted is Ok(_)\nassert direct is Ok(_)\nassert converted == direct"
    else
      "assert converted is Err(_)\nassert direct is Err(_)\n" ++
      "if let Err(problem) = converted {\n  if let Err(reference) = direct {\n" ++
      "    assert problem.message == reference.message\n  } else { assert false }\n} else { assert false }"))
  unless success do
    IO.println s!"\nfailure\t{label}\t{target.written}\t{directExpression}"
    IO.println (prelude ++ s!"let value: {source.written} = {expression}")

private def runtimeCases : IO Unit := do
  let text := primitive "Str" .string
  let bytes := primitive "Bytes" .bytes
  let integer := primitive "Int" .integer
  let unsigned := primitive "UInt" .unsignedInteger
  let float := primitive "Float" .float
  let path := primitive "Path" .path
  let port : Domain := ⟨"Port", .boundedInteger intBound, "Int range 1..=7"⟩
  let uport : Domain := ⟨"UPort", .boundedInteger uintBound, "UInt range 1..=7"⟩
  runtime "text-int-success" text integer "\" -0x10 \"" true
  runtime "text-int-overflow" text integer "\"9223372036854775808\"" false
  runtime "text-uint-success" text unsigned "\"007\"" true
  runtime "text-uint-negative" text unsigned "\"-1\"" false
  runtime "text-float-success" text float "\"1_000.5\"" true
  runtime "text-float-invalid" text float "\"not a number\"" false
  runtime "text-path-success" text path "\"a/../b\"" true
  runtime "text-path-nul" text path "\"a\\0b\"" false
  runtime "bytes-text-success" bytes text "bytes.from_text(\"naïve\")" true
  runtime "bytes-text-invalid" bytes text "b\"\\xff\"" false
  runtime "bytes-path-success" bytes path "b\"a/../b\"" true
  runtime "bytes-path-nul" bytes path "b\"a\\0b\"" false
  runtime "int-uint-zero" integer unsigned "0" true
  runtime "int-uint-negative" integer unsigned "-1" false
  runtime "int-bounded-success" integer port "7" true
  runtime "int-bounded-failure" integer port "8" false
  runtime "uint-bounded-success" unsigned uport "1" true
  runtime "uint-bounded-failure" unsigned uport "0" false
  runtime "bounded-uint-success" port unsigned "3 as Port" true
  runtime "bounded-same-target" port port "3 as Port" true
  runtime "bounded-cross-target" uport port "3 as UInt as UPort" true

def main : IO Unit := do
  IO.println "# Concrete conversion observations v1"
  matrix
  contexts
  runtimeCases
