import Xsh.Conformance.Vertical.Submission

open Xsh.Conformance.Transport Xsh.Conformance.Vertical

private def usage := "Usage: lean --run formal/scripts/CheckTranslation.lean SOURCE FACTS RAW_IR EXPECTED\nCheck a vertical translation against four JSON files. EXPECTED is the independent ordered array of v4 observation records.\nExit 0 accepts, 1 rejects, 2 reports an invocation or file error. The verdict is JSON on stdout."

private def SubmissionError.label : SubmissionError → String
  | .expectedObservations => "expected-observations"
  | .sourceDocument => "source-document"
  | .facts => "facts"
  | .rawDocument => "raw-ir-document"
  | .translation => "translation"
  | .observations => "observations"

private def readDocument (path : System.FilePath) : IO String := do
  let metadata ← path.metadata
  unless metadata.type == .file do throw (IO.userError s!"expected a regular file: {path}")
  let bytes ← IO.FS.withFile path .read fun file => do
    let mut bytes := ByteArray.empty
    repeat
      let chunk ← file.read (maxDocumentBytes + 1 - bytes.size).toUSize
      if chunk.isEmpty then return bytes
      bytes := bytes ++ chunk
      if bytes.size > maxDocumentBytes then
        throw (IO.userError s!"document exceeds {maxDocumentBytes} bytes: {path}")
    return bytes
  let some text := String.fromUTF8? bytes | throw (IO.userError s!"invalid UTF-8: {path}")
  return text

def main (args : List String) : IO UInt32 := do
  match args with
  | ["--help"] | ["-h"] => IO.println usage; return 0
  | [source, facts, ir, expected] =>
    try
      match checkSubmission (codesOf (← readDocument source)) (codesOf (← readDocument facts))
          (codesOf (← readDocument ir)) (codesOf (← readDocument expected)) with
      | .ok () => IO.println "{\"verdict\":\"accepted\"}"; return 0
      | .error check =>
        IO.println ("{\"verdict\":\"rejected\",\"check\":\"" ++ SubmissionError.label check ++ "\"}")
        return 1
    catch error =>
      IO.eprintln error
      IO.println "{\"verdict\":\"input-error\"}"
      return 2
  | _ =>
    IO.eprintln usage
    IO.println "{\"verdict\":\"input-error\"}"
    return 2
