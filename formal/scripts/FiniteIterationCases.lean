import Xsh.Iteration.FiniteControl

open Xsh.Iteration.FiniteControl
open Xsh.Iteration.Snapshot (Source Item Exit executeResult)
open Xsh.Maps.Literal (CheckedKeySpace)
open Xsh.Collections.KeyOrder (Key)
open Xsh.Values (IntValue signed64Min signed64Limit)
open Xsh.Values.MapPresence (EntryValue FiniteMap)
open Xsh.Typing.ResultControl (Ty Context)
open Xsh.Core (rowEntries)

private def signedKey (i : Fin 5) : IntValue :=
  ⟨(i.val : Int) - 2, by
    have bound := i.isLt
    simp [signed64Min, signed64Limit]
    omega⟩

private abbrev signedSpace : CheckedKeySpace where
  domain := .int
  size := 5
  keyAt := signedKey
  keyAt_injective := by
    intro left right equal
    have keyEqual := congrArg Subtype.val equal
    apply Fin.ext
    simp [signedKey] at keyEqual
    omega
  keyAt_ordered := by
    intro left right order
    change (left.val : Int) - 2 ≤ (right.val : Int) - 2
    omega

private def wordKey (i : Fin 3) : String :=
  if i.val = 0 then "a" else if i.val = 1 then "z" else "é"

private abbrev wordSpace : CheckedKeySpace where
  domain := .string
  size := 3
  keyAt := wordKey
  keyAt_injective := by
    show ∀ (a b : Fin 3), wordKey a = wordKey b → a = b
    decide +kernel
  keyAt_ordered := by
    show ∀ (a b : Fin 3), a.val < b.val → wordKey a ≤ wordKey b
    decide +kernel

private def int : Ty := .primitive .integer
private def str : Ty := .primitive .string
private def bytes : Ty := .primitive .bytes
private def errorTy : Ty := .primitive .error

private def showType : Ty → Option String
  | .primitive .integer => some "Int"
  | .primitive .string => some "Str"
  | .primitive .bytes => some "Bytes"
  | .optional element => (showType element).map (· ++ "?")
  | _ => none

private def showList (items : List String) : String := "[" ++ String.intercalate ", " items ++ "]"

private def byteLiteral (values : List UInt8) : String :=
  let digit (n : Nat) := Char.ofNat (if n < 10 then 48 + n else 87 + n)
  let hex (b : UInt8) := "\\x" ++ String.ofList [digit (b.toNat / 16), digit (b.toNat % 16)]
  "b\"" ++ String.join (values.map hex) ++ "\""

structure Case where
  name : String
  errors : List String
  observations : List (String × Ty)
  source : String

private def project (type : FiniteType) (expectedError : Option Ty) (context : Context := .script) :
    List (String × Ty) × List String :=
  let (item, errors) := checkSource context type expectedError
  let observations := match item with
    | .record fields => (rowEntries fields).map fun (label, type) => ("item." ++ label, type)
    | _ => [("item", item)]
  (observations, errors)

private def scalarCase (name : String) (type : FiniteType) (literal replacementLiteral : String)
    (input replacement : Source signedSpace Int) (wrapped : Bool := false) : Case :=
  let (observations, errors) := project type (if wrapped then some errorTy else none)
  let replayed := replay input replacement
  let values := replayed.loop.observed.filterMap fun
    | .scalar char => some (reprStr (String.singleton char))
    | .byte value => some (toString value)
    | _ => none
  let start := if wrapped then
    s!"let wrapped = Ok({literal})\n" ++ "let seen = collect {\n  for item in wrapped "
    else s!"var live = {literal}\nvar reads = 0\n" ++
      "let seen = collect {\n  for item in { reads += 1; live } "
  let write := if wrapped then "" else s!"    live = {replacementLiteral}\n"
  let tail := if wrapped then "" else s!"\nassert reads == {replayed.sourceEvaluationCount}"
  ⟨name, errors, observations,
    start ++ "{\n" ++ write ++ "    let observed = item\n    yield observed\n  }\n}\n" ++
    s!"assert seen == {showList values}" ++ tail⟩

private def mapData (space : CheckedKeySpace) (entries : List (Fin space.size × EntryValue Int)) :
    FiniteMap space.size Int :=
  entries.foldl (fun map (key, value) => Xsh.Values.MapPresence.set map key value)
    (Xsh.Values.MapPresence.empty space.size Int)

private def entryText : EntryValue Int → String
  | .null => "null"
  | .payload value => toString value

private def mapCase (space : CheckedKeySpace) (keyText : Key space.domain → String)
    (name : String) (keyTy : Ty) (keyName : String) (nullable wrapped : Bool)
    (entries replacement : List (Fin space.size × EntryValue Int)) : Case :=
  let valueTy : Ty := if nullable then .optional int else int
  let kind := FiniteType.map keyTy valueTy
  let (observations, errors) := project kind (if wrapped then some errorTy else none)
  let observed := replay (.map (mapData space entries)) (.map (mapData space replacement))
  let visits := observed.loop.observed.filterMap fun
    | .mapEntry key value => some (keyText key, entryText value)
    | _ => none
  let keyList := showList (visits.map Prod.fst)
  let valueList := showList (visits.map Prod.snd)
  let valueName := if nullable then "Int?" else "Int"
  let mapName := s!"Map[{keyName}, {valueName}]"
  let literal (rows : List (Fin space.size × EntryValue Int)) :=
    "{" ++ String.intercalate ", " (rows.map fun (key, value) =>
      s!"[{keyText (space.keyAt key)}]: {entryText value}") ++ "}"
  let annotation := if nullable || visits.isEmpty then s!": List[{valueName}]" else ""
  let prelude := s!"const expected{annotation} = {valueList}\n"
  let collector := s!"var keys: List[{keyName}] = []\nvar values: List[{valueName}] = []\n"
  let start := if wrapped then
    s!"let wrapped: Result[{mapName}] = Ok({literal entries})\n" ++ collector ++ "for item in wrapped "
    else s!"var live: {mapName} = {literal entries}\n" ++ collector ++
      "var reads = 0\nfor item in { reads += 1; live } "
  let write := if wrapped then "" else s!"  live = {literal replacement}\n"
  let tail := if wrapped then "" else s!"\nassert reads == {observed.sourceEvaluationCount}"
  ⟨name, errors, observations,
    prelude ++ start ++ "{\n" ++ write ++
    "  let observed_key = item.key\n  keys += [observed_key]\n  let observed_value = item.value\n  values += [observed_value]\n}\n" ++
    s!"assert keys == {keyList}\nassert values == expected" ++ tail⟩

private def failCase : Case :=
  let problem := "Visit.Blocked"
  let (observations, errors) := project .text (some (.errorFamily "Visit"))
    (.procedure true (some (.errorFamily "Visit")))
  let count := match executeResult signedSpace (Payload := Int) (.error problem)
      (fun frame => (frame.source, frame.observed ++ [frame.item])) [] with
    | .completed result => result.observed.length
    | .propagated _ trace => trace.length
  ⟨"result-error-skips-finite-body", errors, observations,
    "error Visit = Blocked\nvar visits = 0\n" ++
    "proc gather(source: Result[Str, Visit]) [error] -> Result[List[Str], Visit] {\n" ++
    "  let seen = collect {\n    for item in source {\n      visits += 1\n      let observed = item\n      yield observed\n    }\n  }\n  Ok(seen)\n}\n" ++
    "let rejected: Result[Str, Visit] = Err(.Blocked(\"empty\"))\nlet out = gather(rejected)\n" ++
    "assert if let Err(.Blocked {message}) = out { message == \"empty\" } else { false }\n" ++
    s!"assert visits == {count}"⟩

private def missingEffect : Case :=
  let (observations, errors) := project .bytes (some errorTy) (.procedure false (some errorTy))
  ⟨"result-bytes-needs-error", errors, observations,
    "proc gather(source: Result[Bytes]) [] -> Result[List[Int]] { var seen: List[Int] = []; for item in source { seen += [item] }; Ok(seen) }"⟩

private def cases : List Case :=
  let data : List UInt8 := [0, 127, 128, 255]
  let replacement : List UInt8 := [33]
  let text := "Aé🙂é"
  let signedEntries : List (Fin 5 × EntryValue Int) := [(4, .payload 20), (1, .null), (2, .payload 10)]
  let textEntries : List (Fin 3 × EntryValue Int) := [(2, .payload 3), (0, .payload 1), (1, .payload 2)]
  [ mapCase signedSpace (fun key => toString key.val) "signed-map-order-and-null" int "Int" true false
      signedEntries [(3, .payload 99)],
    mapCase wordSpace reprStr "text-map-key-order" str "Str" false false textEntries [(0, .payload 99)],
    mapCase wordSpace reprStr "result-map-key-order" str "Str" false true textEntries [],
    mapCase signedSpace (fun key => toString key.val) "empty-map" int "Int" false false [] [(3, .payload 99)],
    scalarCase "unicode-scalars" .text (reprStr text) "\"!\"" (.text text) (.text "!"),
    scalarCase "empty-text" .text "\"\"" "\"!\"" (.text "") (.text "!"),
    scalarCase "result-text" .text (reprStr text) "\"\"" (.text text) (.text "") true,
    scalarCase "unsigned-bytes" .bytes (byteLiteral data) "b\"!\"" (.bytes data) (.bytes replacement),
    scalarCase "empty-bytes" .bytes "b\"\"" "b\"!\"" (.bytes []) (.bytes replacement),
    scalarCase "result-bytes" .bytes (byteLiteral data) "b\"\"" (.bytes data) (.bytes []) true,
    failCase,
    missingEffect ]

def main : IO Unit := do
  IO.println "# case, checker errors, observed expressions, observed types"
  for case in cases do
    let types ← case.observations.mapM fun (_, type) =>
      match showType type with
      | some text => pure text
      | none => throw (IO.userError s!"{case.name}: unrendered item type")
    let codes := if case.errors.isEmpty then "-" else String.intercalate "," case.errors
    let expressions := String.intercalate ";" (case.observations.map Prod.fst)
    IO.println s!"\n{case.name}\t{codes}\t{expressions}\t{String.intercalate ";" types}\n{case.source}"
