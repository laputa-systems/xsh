import Xsh.Host.Command
import Xsh.Host.CommandOutput
import Xsh.Host.Scope
import Xsh.Host.CommandEnv
import scripts.HostTrace.Decode
import scripts.HostTrace.Argv

/-!
Section 10 cases. Every case's model may name a check-time diagnostic,
`{"diagnostic": "check.module-command-syntax"}`: the run then ends with status 2 and
reports that code. Otherwise the section's facet states what the definitions
compute and the checker compares it with the recorded run:

- 10.1 `{"head": "module", "next": "argument"}`: `Xsh.Host.Command.classify`.
  A command or an expression runs (status 0); a rejection reports its code.
- 10.2 `{"target": ..., "args": [{"word": [{"text": "-j"}, {"interp": {"int": 4}}]},
  {"splice": ...}, {"typed": ...}], "typed": true}`: the first launch has the
  vector `Xsh.Host.Command.arguments` gives, or nothing starts.
- 10.3 `{"writes": [{"print": [{"str": "a"}]}, {"eprint": [...]},
  {"write": "stdout", "text": "x", "flush": false}, {"child": "stdout", "text": "y\n"}]}`:
  stdout and stderr are `Xsh.Host.CommandOutput.render`.
- 10.4 `{"names": ["XSH_A"], "program": [...]}`: each launch has the directory,
  and prints the variables, that `Xsh.Host.Scope.exec` says it sees.
  `{"within": [100, 30000], "now": 100}`, `{"with": [{...}], "body": "complete"}`
  and `{"tempdir": {...}}` print the outcome the definitions give, and a `with`
  case reports each release failure that is not its `Err` on stderr.
  `{"pathList": ["/a", "/b:c"]}`: a child sees the joined value, or the scope
  fails with `env-value`.
- 10.5 `{"env": [{"name": "XSH_A", "value": "1"}], "reads": [...]}`: each read
  prints `ok:` and its value, or `err:` and the runtime's message for the
  read error, as `Xsh.Host.CommandEnv` computes it.
-/

namespace HostTrace.Commands

open Lean Xsh.Host

/-! ## Shared -/

def checkDiagnostic (case : Case) (code : String) : Except String Unit := do
  unless case.observation.diagnostics.contains code do
    throw s!"expected diagnostic {code}, got {case.observation.diagnostics}"
  unless case.observation.exitCode == 2 do
    throw s!"a check failure ends with 2, not {case.observation.exitCode}"

def expectOutput (case : Case) (stdout stderr : Bytes) : Except String Unit := do
  unless case.observation.stdout == stdout do
    throw s!"stdout {repr (String.fromUTF8! (ByteArray.mk case.observation.stdout.toArray))}, expected {repr (String.fromUTF8! (ByteArray.mk stdout.toArray))}"
  unless case.observation.stderr == stderr do
    throw s!"stderr {repr (String.fromUTF8! (ByteArray.mk case.observation.stderr.toArray))}, expected {repr (String.fromUTF8! (ByteArray.mk stderr.toArray))}"

def lines (items : List String) : Bytes := utf8 (String.join (items.map (· ++ "\n")))

def bytesText (bytes : Bytes) : String := String.fromUTF8! (ByteArray.mk bytes.toArray)

def textField (json : Json) (field : String) : Except String Bytes := do
  match json.getObjValAs? String field with
  | .ok text => return utf8 text
  | .error _ => hexField json (field ++ "Hex")

def withDiagnostic (case : Case) (check : Case → Except String Unit) : Except String Unit :=
  match case.model.getObjValAs? String "diagnostic" with
  | .ok code => checkDiagnostic case code
  | .error _ => check case

/-! ## 10.1 -/

def decodeHead : String → Except String Command.Head
  | "core" => pure .coreCommand | "run" => pure .runForm | "module" => pure .moduleApi
  | "proc" => pure .userProc | "other" => pure .other
  | other => throw s!"unknown head {other}"

def decodeNext : String → Except String Command.Next
  | "pipe" => pure .pipe | "binop" => pure .binaryOp | "argument" => pure .argument
  | "call" => pure .call | "end" => pure .statementEnd
  | other => throw s!"unknown next {other}"

def checkStatement (case : Case) : Except String Unit := do
  let statement :=
    match case.model.getObjValAs? String "declaration" with
    | .ok name => pure ((Command.declarationCheck name).map Command.Statement.rejected
        |>.getD .expression)
    | .error _ => do
      return Command.classify (← decodeHead (← case.model.getObjValAs? String "head"))
        (← decodeNext (← case.model.getObjValAs? String "next"))
  match ← statement with
  | .rejected code => checkDiagnostic case code
  | _ =>
    unless case.observation.exitCode == 0 do
      throw s!"a command or expression runs, but the case ended with {case.observation.exitCode}"

def checkStatements (case : Case) : Except String Unit := withDiagnostic case checkStatement

/-! ## 10.2 -/

def decodePart (json : Json) : Except String Command.Part := do
  match json.getObjVal? "interp", json.getObjVal? "display" with
  | .ok value, _ => return .interp (← Argv.decodeValue value)
  | _, .ok text => return .display (← text.getStr?)
  | _, _ => return .text (← textField json "text")

def decodeArgSyntax (json : Json) : Except String Command.ArgSyntax := do
  match json.getObjVal? "word", json.getObjVal? "splice", json.getObjVal? "typed" with
  | .ok parts, _, _ => return .word (← (← parts.getArr?).toList.mapM decodePart)
  | _, .ok value, _ => return .splice (← Argv.decodeValue value)
  | _, _, .ok value => return .typed (← Argv.decodeValue value)
  | _, _, _ => throw s!"unknown argument {json.compress}"

def checkArguments (case : Case) : Except String Unit := do
  let target ← Argv.decodeTarget (← case.model.getObjVal? "target")
  let written ← (← case.model.getObjValAs? (Array Json) "args").toList.mapM decodeArgSyntax
  let typed ← case.model.getObjValAs? Bool "typed"
  let observed := launches case.observation.events
  let expected : Except Xsh.Host.Argv.Rejection (Bytes × List Bytes) := do
    let items ← Command.arguments written
    let (first, vector) ← Xsh.Host.Argv.command target []
    return (first, vector ++ items)
  match expected with
  | .ok (expectedTarget, expectedArgv) =>
    match observed with
    | [] => throw "no launch, but the arguments convert"
    | launch :: _ =>
      unless launch.target == expectedTarget do
        throw s!"target {repr launch.target}, expected {repr expectedTarget}"
      unless launch.argv == expectedArgv do
        throw s!"argv {repr launch.argv}, expected {repr expectedArgv}"
  | .error rejection =>
    unless observed.isEmpty do
      throw s!"{repr rejection}, but a process started"
    let ending := Argv.expectedEnding typed rejection
    unless case.observation.exitCode == ending.code do
      throw s!"{repr rejection} should end with {ending.code}, not {case.observation.exitCode}"

def checkArgumentList (case : Case) : Except String Unit := withDiagnostic case checkArguments

/-! ## 10.3 -/

def decodeShown (json : Json) : Except String CommandOutput.Shown := do
  match json.getObjVal? "str", json.getObjVal? "int", json.getObjVal? "uint",
      json.getObjVal? "displayed", json.getObjVal? "bool", json.getObjVal? "path",
      json.getObjVal? "wire" with
  | .ok v, _, _, _, _, _, _ => return .str (← v.getStr?)
  | _, .ok v, _, _, _, _, _ => return .int (← v.getInt?)
  | _, _, .ok v, _, _, _, _ => return .uint (← v.getNat?)
  | _, _, _, .ok v, _, _, _ => return .displayed (← v.getStr?)
  | _, _, _, _, .ok v, _, _ => return .bool (← v.getBool?)
  | _, _, _, _, _, .ok v, _ => return .path (← v.getStr?)
  | _, _, _, _, _, _, .ok v => return .wire (← v.getStr?)
  | _, _, _, _, _, _, _ => throw s!"unknown shown value {json.compress}"

def decodeStream : String → Except String CommandOutput.Stream
  | "stdout" => pure .stdout | "stderr" => pure .stderr
  | other => throw s!"unknown stream {other}"

def decodeWrite (json : Json) : Except String CommandOutput.Write := do
  let flush := (json.getObjValAs? Bool "flush").toOption.getD false
  match json.getObjVal? "print", json.getObjVal? "eprint", json.getObjVal? "write",
      json.getObjVal? "child" with
  | .ok args, _, _, _ =>
    return .script .stdout (CommandOutput.printBytes (← (← args.getArr?).toList.mapM decodeShown)) flush
  | _, .ok args, _, _ =>
    return .script .stderr (CommandOutput.printBytes (← (← args.getArr?).toList.mapM decodeShown)) flush
  | _, _, .ok stream, _ => return .script (← decodeStream (← stream.getStr?)) (← textField json "text") flush
  | _, _, _, .ok stream => return .child (← decodeStream (← stream.getStr?)) (← textField json "text")
  | _, _, _, _ => throw s!"unknown write {json.compress}"

def checkOutput (case : Case) : Except String Unit := do
  let writes ← (← case.model.getObjValAs? (Array Json) "writes").toList.mapM decodeWrite
  let streams := CommandOutput.render writes
  expectOutput case streams.stdout streams.stderr

def checkOutputs (case : Case) : Except String Unit := withDiagnostic case checkOutput

/-! ## 10.4 -/

def decodeEntry (json : Json) : Except String (Bytes × Bytes) := do
  return (← textField json "name", ← textField json "value")

partial def decodeStep (json : Json) : Except String Scope.Step := do
  let kind ← json.getObjValAs? String "step"
  let body : Except String (List Scope.Step) := do
    (← json.getObjValAs? (Array Json) "body").toList.mapM decodeStep
  match kind with
  | "observe" => return .observe
  | "assign" => return .assign (← textField json "name") (← textField json "value")
  | "cd" => return .cd (← textField json "path") (← body)
  | "env" =>
    return .env (← (← json.getObjValAs? (Array Json) "overlay").toList.mapM decodeEntry) (← body)
  | "defer" => return .defer (← body)
  | "leave" => return .leave
  | "try" => return .try (← body)
  | other => throw s!"unknown step {other}"

/-- What an observing child prints: each named variable as `NAME=value`, or
`NAME-` when unset. -/
def printedEnv (names : List Bytes) (state : Scope.State) : Bytes :=
  (names.map fun name =>
    match state.env.get name with
    | some value => name ++ utf8 "=" ++ value ++ utf8 "\n"
    | none => name ++ utf8 "-\n").flatten

def checkProgram (case : Case) (program : List Scope.Step) : Except String Unit := do
  let names ← (← case.model.getObjValAs? (Array String) "names").toList.mapM (pure ∘ utf8)
  let observed := launches case.observation.events
  let some base := observed.head? | throw "the program starts no child"
  let expected := Scope.exec ⟨base.cwd, []⟩ program
  unless observed.length == expected.length do
    throw s!"{observed.length} children started, expected {expected.length}"
  for (launch, state) in observed.zip expected do
    unless launch.cwd == state.cwd do
      throw s!"a child ran in {repr launch.cwd}, expected {repr state.cwd}"
  expectOutput case (expected.map (printedEnv names) |>.flatten) []

def checkWithin (case : Case) (deadlines : List Nat) : Except String Unit := do
  let now ← case.model.getObjValAs? Nat "now"
  let ends := Scope.checkpoint now deadlines
  let reported := (List.range ends.length).filter fun index => ends[index]? = some .timedOut
  let line := match reported with
    | [index] => s!"timeout {index}"
    | _ => "finished"
  expectOutput case (lines [line]) []

def decodeBodyEnd : String → Except String Scope.BodyEnd
  | "complete" => pure .complete | "early" => pure .early
  | other => throw s!"unknown body end {other}"

def decodeBinding (json : Json) : Except String Scope.Binding := do
  let flag (field : String) (default : Bool) := (json.getObjValAs? Bool field).toOption.getD default
  return { opened := flag "opened" true, releases := flag "releases" true,
           releasedEarly := flag "releasedEarly" false }

/-- What a `with` case prints: `body` from inside the body when it runs, then
`err` for the scope's `Err`, `failed` when an open failure or the body's
failure went on, and `ok` otherwise. -/
def withLines (outcome : Scope.WithOutcome) (body : Scope.BodyEnd) : List String :=
  (if outcome.bodyRan then ["body"] else []) ++
    [if outcome.err.isSome then "err"
     else if outcome.openFailure.isSome || body == .early then "failed" else "ok"]

def checkWith (case : Case) (bindings : List Scope.Binding) : Except String Unit := do
  let body ← decodeBodyEnd (← case.model.getObjValAs? String "body")
  let outcome := Scope.withScope bindings body
  unless case.observation.stdout == lines (withLines outcome body) do
    throw s!"stdout {repr (bytesText case.observation.stdout)}, expected {repr (withLines outcome body)}"
  -- Each release failure that is not the scope's `Err` is one cleanup report on stderr.
  let reports := (bytesText case.observation.stderr).splitOn "\n" |>.filter (·.startsWith "cleanup error")
  unless reports.length == outcome.cleanupReports.length do
    throw s!"{reports.length} cleanup reports on stderr, expected {outcome.cleanupReports.length}"

/-- What a `tempdir` case prints: `body` from inside the body, then `err` for
the scope's `Err` or `failed` for the body's failure, then `removed` when the
directory is gone afterwards. -/
def checkTempdir (case : Case) (json : Json) : Except String Unit := do
  let entered := (json.getObjValAs? Bool "entered").toOption.getD true
  let body ← decodeBodyEnd ((json.getObjValAs? String "body").toOption.getD "complete")
  let outcome := Scope.tempdirScope entered body true
  let printed := (if outcome.bodyRan then ["body"] else []) ++
    [if outcome.err then "err" else if body == .early then "failed" else "ok"] ++
    (if outcome.removed then ["removed"] else [])
  expectOutput case (lines printed) []

/-- A path-list overlay value: a child prints `XSH_A=` and the joined value, or the
scope's `Err` is printed as `err:` and its message. -/
def checkPathList (case : Case) (entries : List Bytes) : Except String Unit := do
  match Scope.envBytes (.pathList entries) with
  | .ok bytes => expectOutput case (utf8 "XSH_A=" ++ bytes ++ utf8 "\n") []
  | .error (.separator index) =>
    expectOutput case
      (lines [s!"err:environment path list entry {index} contains the separator `:`"]) []
  | .error other => throw s!"a path list is never {repr other}"

def checkScopes (case : Case) : Except String Unit := do
  if let .ok entries := case.model.getObjValAs? (Array Json) "pathList" then
    return ← checkPathList case (← entries.toList.mapM fun entry => do
      match entry.getStr? with
      | .ok text => pure (utf8 text)
      | .error _ => hexField entry "hex")
  if let .ok program := case.model.getObjValAs? (Array Json) "program" then
    return ← checkProgram case (← program.toList.mapM decodeStep)
  if let .ok deadlines := case.model.getObjValAs? (Array Nat) "within" then
    return ← checkWithin case deadlines.toList
  if let .ok bindings := case.model.getObjValAs? (Array Json) "with" then
    return ← checkWith case (← bindings.toList.mapM decodeBinding)
  if let .ok tempdir := case.model.getObjVal? "tempdir" then
    return ← checkTempdir case tempdir
  throw s!"unknown 10.4 model {case.model.compress}"

def checkScopeCase (case : Case) : Except String Unit := withDiagnostic case checkScopes

/-! ## 10.5 -/

/-- The message the runtime gives each read error, which a case prints after `err:`;
scripts cannot read an error's kind. -/
def readMessage : CommandEnv.ReadError → String
  | .missing => "environment value is unset"
  | .invalidUtf8 => "environment value is not valid UTF-8"
  | .notInt => "environment value is not an integer"
  | .pathEmpty => "PATH is empty"

def showResult {α : Type} (render : α → String) : Except CommandEnv.ReadError α → String
  | .ok value => s!"ok:{render value}"
  | .error error => s!"err:{readMessage error}"

def readLine (env : Scope.Env) (json : Json) : Except String String := do
  let kind ← json.getObjValAs? String "read"
  let name := utf8 ((json.getObjValAs? String "name").toOption.getD "")
  let fallbackText := (json.getObjValAs? String "fallback").toOption.getD ""
  match kind with
  | "str" => return showResult id (CommandEnv.readStr env name)
  | "str_or" => return showResult id (CommandEnv.readStrOr env name fallbackText)
  | "else" => return s!"ok:{CommandEnv.readStrElse env name fallbackText}"
  | "int" =>
    let fallback := (json.getObjValAs? Int "fallback").toOption.getD 0
    return showResult toString (CommandEnv.readInt env name fallback)
  | "bool" =>
    let fallback := (json.getObjValAs? Bool "fallback").toOption.getD false
    return showResult toString (CommandEnv.readBool env name fallback)
  | "path_list" =>
    return showResult (fun entries => "|".intercalate (entries.map bytesText))
      (CommandEnv.readPathList env name)
  | "entries" =>
    return s!"ok:{",".intercalate ((CommandEnv.listed env).map fun (n, v) => bytesText n ++ "=" ++ bytesText v)}"
  | other => throw s!"unknown read {other}"

def checkEnvironment (case : Case) : Except String Unit := do
  let entries ← (← case.model.getObjValAs? (Array Json) "env").toList.mapM decodeEntry
  let env := Scope.Env.overlay [] entries
  let reads ← (← case.model.getObjValAs? (Array Json) "reads").toList.mapM (readLine env)
  expectOutput case (lines reads) []

def checkEnvironmentCase (case : Case) : Except String Unit := withDiagnostic case checkEnvironment

end HostTrace.Commands
