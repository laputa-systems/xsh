import Xsh.Results.Diagnostics

open Xsh.Core Xsh.Results.Diagnostics

private def moduleDoc := "##! Written result signatures.\n## Returns a local value.\n"

private structure Site where
  surface : Surface
  before : String
  success : String
  error : Option String := none

private def Site.writtenType (site : Site) : String :=
  "Result[" ++ site.success ++ (site.error.map (", " ++ ·)).getD "" ++ "]"

private def Site.expect (site : Site) : Option String :=
  let start := site.before.utf8ByteSize
  let successEnd := start + "Result[".utf8ByteSize + site.success.utf8ByteSize
  let stop := start + site.writtenType.utf8ByteSize
  (publicResultDiagnostic site.surface ⟨site.error.isSome, true, start, stop, successEnd⟩).map
    fun (start, stop, fix) => s!"{start}:{stop}:{fix}"

private def emitSignature (label : String) (sites : List Site) (source : String) : IO Unit := do
  let expected := sites.filterMap Site.expect
  IO.println s!"\nchecker\t{label}\t{if expected.isEmpty then "-" else String.intercalate "," expected}"
  IO.println source

private def singleSignature (label : String) (site : Site) (after : String) : IO Unit :=
  emitSignature label [site] (site.before ++ site.writtenType ++ after)

private def signatureCases : IO Unit := do
  let before := moduleDoc ++ "export pure keep(value: "
  let parameter : Site := ⟨.exportedDeclaration, before, "Int", none⟩
  let returned : Site := ⟨.exportedDeclaration, before ++ parameter.writtenType ++ ") -> ", "Int", none⟩
  emitSignature "public-parameter-and-return" [parameter, returned]
    (returned.before ++ returned.writtenType ++ " { value }")
  singleSignature "nested-public-result"
    ⟨.exportedDeclaration, moduleDoc ++ "export pure count(value: List[", "Int", none⟩
    "]) -> Int { value.len() }"
  singleSignature "public-explicit-result"
    ⟨.exportedDeclaration, moduleDoc ++ "export pure count() -> ", "Int", some "Error"⟩
    " { Ok(7) }"
  let nominal := "##! Nominal results.\n## Lookup failure.\nexport error LookupFailure = Missing(message: Str)\n"
  singleSignature "public-nominal-result"
    ⟨.exportedDeclaration, nominal ++ "## Finds a value.\nexport pure count() -> ", "Int", some "LookupFailure"⟩
    " { Ok(7) }"
  singleSignature "private-signature" ⟨.privateBodyOrSignature, "pure count() -> ", "Int", none⟩ " { Ok(7) }"
  singleSignature "private-local"
    ⟨.privateBodyOrSignature, moduleDoc ++ "export pure count() -> Int { let saved: ", "Int", none⟩
    " = Ok(7); saved ?? 0 }"
  singleSignature "module-contract"
    ⟨.moduleContract, "type Public = module {\n  export pure count() -> ", "Int", none⟩ "\n}"
  singleSignature "exported-alias"
    ⟨.exportedDeclaration, moduleDoc ++ "export type Number = ", "Int", none⟩ ""
  singleSignature "exported-value"
    ⟨.exportedDeclaration, moduleDoc ++ "export let found: ", "Int", none⟩ " = Ok(7)"
  let inferred := moduleDoc ++ "export proc count() {}"
  let expected := publicResultDiagnostic .exportedDeclaration ⟨false, false, 0, 0, 0⟩
  unless expected.isNone do throw (IO.userError "an omitted Result type was diagnosed")
  emitSignature "inferred-public-return" [] inferred

private abbrev Error := ErrorData String Unit Unit
private abbrev ResultValue := Value String Unit Unit
private def originalMessage := "déjà missing"

private def original : Error :=
  ⟨"LookupFailure", "Missing", "LookupFailure.Missing", originalMessage,
    [("code", .scalar (.integer ⟨7, by decide⟩)), ("message", .scalar (.string originalMessage))],
    [], none, [], some (.error ⟨"LookupCause", "Failed", "LookupCause.Failed", "detail",
      [("message", .scalar (.string "detail"))], [], none, [], none, none⟩), none⟩

private def runtimePrelude :=
  "error LookupFailure = Missing(code: Int, message: Str)\n" ++
  "error LookupCause = Failed(message: Str)\n" ++
  "pure raw() -> Result[Int, LookupFailure] {\n" ++
  s!"  Err(LookupFailure.Missing(code: 7, message: {reprStr originalMessage}), cause: LookupCause.Failed(\"detail\"))\n" ++
  "}\nproc observed() -> Result[Int, LookupFailure] {\n"

private def textRange (leading region : String) : SourceSpan Unit :=
  ⟨(), leading.utf8ByteSize, leading.utf8ByteSize + region.utf8ByteSize, Nat.le_add_right ..⟩

private def showFrame (frame : ErrorContext Unit) : String :=
  let span := (frame.span.map fun span => s!"{span.start}:{span.stop}").getD "-"
  s!"{frame.kind}|{frame.message.getD "-"}|{span}"

private def emitValue (label source : String) (value : ResultValue) : IO Unit := do
  match value with
  | .ok (.scalar (.integer value)) =>
    IO.println s!"\nruntime\t{label}\tok\t{value.val}"
  | .err (.error error) =>
    let some (.scalar (.integer code)) := error.payload.lookup "code"
      | throw (IO.userError "missing code payload")
    let some (.scalar (.string payloadMessage)) := error.payload.lookup "message"
      | throw (IO.userError "missing message payload")
    let some (.error cause) := error.cause | throw (IO.userError "missing nominal cause")
    let frames := String.intercalate ";" (error.contexts.map showFrame)
    IO.println s!"\nruntime\t{label}\terr\t{error.family}\t{error.variant}\t{error.kind}\t{error.message}\t{code.val}\t{payloadMessage}\t{cause.family}\t{cause.variant}\t{cause.message}\t{frames}"
  | _ => throw (IO.userError s!"{label}: unexpected runtime model output")
  IO.println source

private def runtimeCases : IO Unit := do
  let decorated := resultContext "lookup" (some "first") (.err (.error original))
  let doubly := resultContext "retained" none decorated
  let beforeOuter := runtimePrelude ++ "  try {\n    let found = "
  let outerHead := "ctx \"outer\" {\n      "
  let inner := "ctx \"inner\" {\n        raw().context(\"lookup\", \"first\").context(\"retained\")?\n      }"
  let outer := outerHead ++ inner ++ "\n    }"
  let source := beforeOuter ++ outer ++ "\n    found\n  }\n}"
  let .err (.error escaped) := doubly | throw (IO.userError "missing decorated error")
  let completed := leaveContext "outer" (textRange beforeOuter outer)
    (leaveContext "inner" (textRange (beforeOuter ++ outerHead) inner) (.error escaped))
  let .error captured := completed | throw (IO.userError "expected escaping failure")
  emitValue "nested-ctx-and-method" source (.err (.error captured))
  let leading := runtimePrelude ++ "  let held = "
  let ignored := "ctx \"ignored\" { raw().context(\"lookup\", \"first\") }"
  let .ok stored := leaveContext "ignored" (textRange leading ignored) (.ok decorated)
    | throw (IO.userError "ordinary Result data escaped")
  emitValue "stored-error-data" (leading ++ ignored ++ "\n  held\n}") stored
  emitValue "success-unchanged"
    (runtimePrelude ++ "  let value: Result[Int, LookupFailure] = Ok(17)\n  value.context(\"ignored\", \"success\")\n}")
    (resultContext "ignored" (some "success") (.ok (.scalar (.integer ⟨17, by decide⟩))))

def main : IO Unit := do
  IO.println "# Result diagnostic observations v1"
  signatureCases
  runtimeCases
