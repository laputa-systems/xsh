import Lean.Data.Json
import Xsh.Typing.Assignability
import Xsh.Typing.Optional
import Xsh.Typing.Union
import Xsh.Validation.Core.Union

/-!
Checks assignability, union admissibility and static member selection against
the Rust typing corpus `formal/corpus/typing.json`, which the test
`typing_corpus_is_current` (`src/runtime/eval/lower.rs`) writes and keeps
current. The corpus holds every pair of types `Type::matches_expected`
compares while it checks the repository's sources, and every pair of a set of
generated small types, each with the checker's verdict. The optional witnesses compare guarded-result
construction and assignability for ordinary types. The encoding of a type
is described in `src/sema/types/typing_corpus.rs`.

Exit 0 when Lean and the checker agree on every case, 1 when they differ, and
2 on a usage, file or decoding error.
-/

open Lean Xsh.Core

namespace Xsh.Typing.Corpus

abbrev Ty := ValueType String

private def usage :=
  "Usage: typing-corpus CORPUS [--limit N]\n" ++
  "Exit 0 when Lean agrees with every recorded verdict, 1 when they differ, 2 on a usage, file or decoding error."

private def primitive : String → Option Ty
  | "Any" => some (.primitive .any)
  | "Null" => some (.primitive .null)
  | "Bool" => some (.primitive .boolean)
  | "Int" => some (.primitive .integer)
  | "UInt" => some (.primitive .unsignedInteger)
  | "Float" => some (.primitive .float)
  | "Duration" => some (.primitive .duration)
  | "Str" => some (.primitive .string)
  | "Bytes" => some (.primitive .bytes)
  | "Digest" => some (.primitive .digest)
  | "Regex" => some (.primitive .regex)
  | "Path" => some (.primitive .path)
  | "ErasedRecord" => some (.primitive .erasedRecord)
  | "DynamicModule" => some (.primitive .dynamicModule)
  | "Status" => some (.primitive .status)
  | "EnvPathList" => some (.primitive .environmentPaths)
  | "Error" => some (.primitive .error)
  | "ProcessError" => some (.primitive .processError)
  | "Command" => some (.primitive .command)
  | "ProcessHandle" => some (.primitive .processHandle)
  | "NetJob" => some (.primitive .networkJob)
  | "FsRoot" => some (.primitive .filesystemRoot)
  | "FsLock" => some (.primitive .filesystemLock)
  | "FsFile" => some (.primitive .filesystemFile)
  | "SharedMap" => some (.primitive .filesystemSharedMap)
  | "SshSession" => some (.primitive .sshSession)
  | "Unit" => some (.primitive .unit)
  | "RelPath" => some .relativePath
  | _ => none

private def callableKind : Json → Except String CallableKind
  | .str "pure" => pure .pure
  | .str "proc" => pure .procedure
  | .str "stream" => pure .producer
  | other => throw s!"unknown callable kind {other.compress}"

private def effect : String → Except String Xsh.Syntax.Effect
  | "fs" => pure .fs
  | "net" => pure .net
  | "process" => pure .process
  | "env" => pure .env
  | "time" => pure .time
  | "error" => pure .error
  | "io" => pure .io
  | other => throw s!"unknown effect {other}"

private def effects : Json → Except String (EffectBound 0)
  | .null => pure .unrestricted
  | .str "?" => pure .unknown
  | .arr names => do
      let names ← names.toList.mapM fun name => do effect (← name.getStr?)
      pure (.known (EffectExpression.finite (EffectSet.ofList names)))
  | other => throw s!"unknown effects {other.compress}"

private def policy (kind : CallableKind) (bound : EffectBound 0) : InvocationPolicy 0 :=
  match kind with
  | .pure => .pure
  | .procedure => .procedure bound
  | .producer => .producer bound

private instance (base : Xsh.Validation.IntegerBase) (value : Int) : Decidable (base.accepts value) := by
  cases base <;> dsimp [Xsh.Validation.IntegerBase.accepts] <;> infer_instance

private def bounded (base : Xsh.Validation.IntegerBase) (low high : Int) : Except String Xsh.Validation.BoundedSpec :=
  if nonempty : low ≤ high then
    if lowIn : base.accepts low then
      if highIn : base.accepts high then pure ⟨base, low, high, nonempty, lowIn, highIn⟩
      else throw s!"range bound {high} outside its base"
    else throw s!"range bound {low} outside its base"
  else throw s!"empty range {low}..={high}"

private def arr (json : Json) : Except String (List Json) := do
  pure (← json.getArr?).toList

mutual

private partial def valueType (json : Json) : Except String Ty := do
  match json with
  | .str name =>
      match primitive name with
      | some type => pure type
      | none => throw s!"unknown type {name}"
  | .arr items =>
      match items.toList with
      | [.str "List", element] => return .list (← valueType element)
      | [.str "Set", element] => return .set (← valueType element)
      | [.str "Stream", element] => return .stream (← valueType element)
      | [.str "Opt", element] => return .optional (← valueType element)
      | [.str "Map", key, value] => return .map (← valueType key) (← valueType value)
      | [.str "Result", value, error] => return .result (← valueType value) (← valueType error)
      | [.str "Rec", fields] => return .record (← row fields)
      | [.str "Union", members] =>
          match ← (← arr members).mapM valueType with
          | first :: second :: rest =>
              return .union first second (Xsh.Validation.Core.Union.tailOf rest)
          | _ => throw "a union with fewer than two members"
      | [.str "Fn", kind] => return .functionClass (← callableKind kind)
      | [.str "Callable", kind, parameters, result, bound] =>
          return .callable (← signature kind parameters result bound)
      | [.str "Scheme", .str id] => return .schemeCallable id
      | [.str "Tag", .str name] => return .tagged name
      | [.str "ErrFamily", .str name] => return .errorFamily name
      | [.str "ErrVariant", .str family, .str variant] => return .errorVariant family variant
      | [.str "ErrFacet", .str name] => return .errorFacet name
      | [.str "NonEmpty", element] => return .nonEmpty (← valueType element)
      | [.str "Nominal", .str name, fields] => return .nominal name (← row fields)
      | [.str "Range", .str base, low, high] =>
          let base ← match base with
            | "Int" => pure Xsh.Validation.IntegerBase.int
            | "UInt" => pure .uint
            | other => throw s!"unknown range base {other}"
          return .boundedInteger (← bounded base (← low.getInt?) (← high.getInt?))
      | [.str "Module", .bool exact, entries] =>
          return .module (if exact then .exact else .open) (← exports (← arr entries))
      | _ => throw s!"unknown type {json.compress}"
  | _ => throw s!"unknown type {json.compress}"

private partial def row (json : Json) : Except String (RecordType String) := do
  let fields ← arr json
  fields.foldrM (init := .rowEmpty) fun field rest => do
    match field with
    | .arr #[.str name, type] => return .rowField name (← valueType type) rest
    | _ => throw s!"unknown field {field.compress}"

private partial def arguments : List Json → Except String (TypeVariableFreeTerm 0 String String .arguments)
  | [] => pure .argumentsEmpty
  | [.arr #[.str name, type, .bool false, .bool true]] => do return .restParameter name (← valueType type)
  | .arr #[.str name, type, .bool defaulted, .bool false] :: rest => do
      return .parameter (if defaulted then .defaulted else .required) name (← valueType type) (← arguments rest)
  | other => throw s!"unknown parameters {(Json.arr other.toArray).compress}"

private partial def signature (kind parameters result bound : Json) :
    Except String (SignatureType String) := do
  return .signature (policy (← callableKind kind) (← effects bound)) (← arguments (← arr parameters)) (← valueType result)

private partial def exports : List Json → Except String (ExportType String)
  | [] => pure .exportsEmpty
  | .arr #[.str name, entry] :: rest => do
      let rest ← exports rest
      let presence (optional : Bool) : ExportPresence := if optional then .optional else .required
      match entry with
      | .arr #[.str "Value", .bool optional, type] => return .exportValue name (presence optional) (← valueType type) rest
      | .arr #[.str "Callable", .bool optional, kind, parameters, result, bound] =>
          return .exportCallable name (presence optional) (← signature kind parameters result bound) rest
      | .arr #[.str "Generic", .bool optional, kind] =>
          return .exportGenericCallable name (presence optional) (← callableKind kind) rest
      | _ => throw s!"unknown export {entry.compress}"
  | other => throw s!"unknown exports {(Json.arr other.toArray).compress}"

end

private def decodePair (line : String) : Except String (Ty × Ty × Bool) := do
  let line := if line.endsWith "," then (line.dropEnd 1).toString else line
  match ← Json.parse line with
  | .arr #[actual, expected, .bool verdict] => return (← valueType actual, ← valueType expected, verdict)
  | other => throw s!"not a pair: {(other.compress.take 200).toString}"

private def checkUnion (processError : String) (row : Json) : Except String Bool := do
  match row with
  | .arr #[members, actual, .bool verdict, selected] =>
      let members ← (← arr members).mapM valueType
      let actual ← valueType actual
      let expected ← match selected with
        | .null => pure none
        | type => some <$> valueType type
      return Union.admissible processError members == verdict &&
        Union.firstAccepting processError members actual == expected
  | _ => throw s!"invalid union case {row.compress}"

private def parseLimit : List String → Except String (Option Nat)
  | [] => pure none
  | ["--limit", count] => match count.toNat? with
    | some count => pure (some count)
    | none => throw usage
  | _ => throw usage

def run (path : String) (limit : Option Nat) : IO UInt32 := do
  let text ← IO.FS.readFile path
  let lines := text.splitOn "\n"
  let some header := lines.head? | IO.eprintln "empty corpus"; return 2
  let .ok metadata := Json.parse (header ++ "]}") | IO.eprintln "bad corpus header"; return 2
  let .ok processError := metadata.getObjValAs? String "processError"
    | IO.eprintln "missing process error type"; return 2
  let .ok unions := (metadata.getObjVal? "unions").bind arr
    | IO.eprintln "missing union witnesses"; return 2
  let .ok witnesses := metadata.getObjValAs? (Array Json) "optional"
    | IO.eprintln "missing optional witnesses"; return 2
  for witness in witnesses do
    let .arr #[a, p, e, .bool verdict] := witness | IO.eprintln "bad optional witness"; return 2
    let .ok actual := valueType a | IO.eprintln "bad actual type"; return 2
    let .ok payload := valueType p | IO.eprintln "bad optional payload"; return 2
    let .ok expected := valueType e | IO.eprintln "bad expected type"; return 2
    unless Optional.make payload == expected && Assignability.fits processError actual expected == verdict do
      IO.eprintln s!"optional witness differs: {witness.compress}"
      return 1
  let mut pairs := 0
  let mut differences := 0
  for row in unions do
    match checkUnion processError row with
    | .ok true => pure ()
    | .ok false => IO.eprintln s!"union differs: {row.compress}"; differences := differences + 1
    | .error message => IO.eprintln message; return 2
  for line in lines.drop 1 do
    unless line.startsWith "[" do continue
    if limit.any (pairs ≥ ·) then break
    match decodePair line with
    | .error message =>
        IO.eprintln s!"cannot decode a pair: {message}\n  {(line.take 300).toString}"
        return 2
    | .ok (actual, expected, verdict) =>
        pairs := pairs + 1
        let lean := Assignability.fits processError actual expected
        if lean != verdict then
          differences := differences + 1
          if differences ≤ 40 then
            IO.println s!"differ: Rust {verdict}, Lean {lean}: {(line.take 400).toString}"
  IO.println s!"typing corpus: {witnesses.size} optional witnesses, {unions.length} union cases, {pairs} pairs, differ {differences}"
  return if differences == 0 then 0 else 1

end Xsh.Typing.Corpus

def main (args : List String) : IO UInt32 := do
  match args with
  | path :: rest =>
      match Xsh.Typing.Corpus.parseLimit rest with
      | .ok limit => Xsh.Typing.Corpus.run path limit
      | .error message => IO.eprintln message; return 2
  | [] => IO.eprintln Xsh.Typing.Corpus.usage; return 2
