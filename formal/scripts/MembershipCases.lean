import Xsh.Core.MembershipDecision

open Xsh.Core Xsh.Values

abbrev T := ValueType String
abbrev V := Value String Unit Unit

def intFive : IntValue := ⟨5, by unfold signed64Min signed64Limit; omega⟩
def intTen : IntValue := ⟨10, by unfold signed64Min signed64Limit; omega⟩
def intEleven : IntValue := ⟨11, by unfold signed64Min signed64Limit; omega⟩

def boundedZeroTen : Xsh.Validation.BoundedSpec :=
  ⟨.int, 0, 10, by decide, by simp only [Xsh.Validation.IntegerBase.accepts]; (try unfold signed64Min); unfold signed64Limit; omega, by simp only [Xsh.Validation.IntegerBase.accepts]; (try unfold signed64Min); unfold signed64Limit; omega⟩
def boundedOneFive : Xsh.Validation.BoundedSpec :=
  ⟨.uint, 1, 5, by decide, by simp only [Xsh.Validation.IntegerBase.accepts]; (try unfold signed64Min); unfold signed64Limit; omega, by simp only [Xsh.Validation.IntegerBase.accepts]; (try unfold signed64Min); unfold signed64Limit; omega⟩

def intSignature : TypeVariableFreeTerm 0 String String .signature :=
  .signature .pure .argumentsEmpty (.primitive .integer)

def world : MembershipWorld String Unit Unit where
  entryFields := fun _ => [("name", .scalar (.string "a"))]
  stream := fun _ _ => True
  callable := fun _ _ => True
  scheme := fun _ _ => False
  generic := fun _ _ => False

def contracts : ContractDecisions world where
  stream := fun _ type => isTrue ⟨type, trivial, .refl type⟩
  callable := fun _ type => isTrue ⟨type, trivial, .refl type⟩
  scheme := fun _ _ => isFalse id
  generic := fun _ _ => isFalse id

def types : List (String × T) := [
  ("any", .primitive .any), ("null", .primitive .null), ("bool", .primitive .boolean),
  ("int", .primitive .integer), ("uint", .primitive .unsignedInteger),
  ("float", .primitive .float), ("str", .primitive .string), ("bytes", .primitive .bytes),
  ("duration", .primitive .duration), ("digest", .primitive .digest),
  ("regex", .primitive .regex), ("path", .primitive .path), ("unit", .primitive .unit),
  ("list-int", .list (.primitive .integer)), ("nonempty-int", .nonEmpty (.primitive .integer)),
  ("map-str-int", .map (.primitive .string) (.primitive .integer)),
  ("map-int-int", .map (.primitive .integer) (.primitive .integer)),
  ("set-int", .set (.primitive .integer)), ("optional-int", .optional (.primitive .integer)),
  ("record-x-int", .record (.rowField "x" (.primitive .integer) .rowEmpty)),
  ("union-int-str", .union (.primitive .integer) (.primitive .string) .membersEmpty),
  ("result-int-str", .result (.primitive .integer) (.primitive .string)),
  ("list-optional-int", .list (.optional (.primitive .integer))),
  ("map-str-record", .map (.primitive .string) (.record (.rowField "x" (.primitive .integer) .rowEmpty))),
  ("union-record-bool", .union (.record (.rowField "x" (.primitive .integer) .rowEmpty)) (.primitive .boolean) .membersEmpty),
  ("erased-record", .primitive .erasedRecord), ("tag-a", .tagged "A"), ("tag-b", .tagged "B"),
  ("error", .primitive .error), ("process-error", .primitive .processError),
  ("family-a", .errorFamily "FamilyA"), ("variant-a", .errorVariant "FamilyA" "Bad"),
  ("facet-io", .errorFacet "io"),
  ("map-bool-int", .map (.primitive .boolean) (.primitive .integer)),
  ("map-bytes-int", .map (.primitive .bytes) (.primitive .integer)),
  ("map-path-int", .map (.primitive .path) (.primitive .integer)),
  ("map-duration-int", .map (.primitive .duration) (.primitive .integer)),
  ("set-str", .set (.primitive .string)), ("set-bool", .set (.primitive .boolean)),
  ("result-list-int-str", .result (.list (.primitive .integer)) (.primitive .string)),
  ("union-list-map", .union (.list (.primitive .integer)) (.map (.primitive .string) (.primitive .integer)) .membersEmpty),
  ("bounded-int-0-10", .boundedInteger boundedZeroTen), ("bounded-uint-1-5", .boundedInteger boundedOneFive),
  ("list-bounded-0-10", .list (.boundedInteger boundedZeroTen)),
  ("status", .primitive .status), ("dynamic-module", .primitive .dynamicModule),
  ("environment-paths", .primitive .environmentPaths),
  ("list-path", .list (.primitive .path)), ("nonempty-path", .nonEmpty (.primitive .path)),
  ("module-x", .module .open (.exportValue "x" .required (.primitive .integer) .exportsEmpty)),
  ("module-exact-x", .module .exact (.exportValue "x" .required (.primitive .integer) .exportsEmpty)),
  ("module-optional-y", .module .exact (.exportValue "y" .optional (.primitive .integer) .exportsEmpty)),
  ("module-generic-pure", .module .open (.exportGenericCallable "f" .required .pure .exportsEmpty)),
  ("record-name-str", .record (.rowField "name" (.primitive .string) .rowEmpty)),
  ("callable-int", .callable intSignature), ("scheme-decl", .schemeCallable "decl"),
  ("stream-int", .stream (.primitive .integer)), ("function-pure", .functionClass .pure)]

def values : List (String × V) := [
  ("null", .scalar .null), ("bool", .scalar (.boolean true)),
  ("negative", .scalar (.integer intNegativeOne)), ("zero", .scalar (.integer intZero)),
  ("float", .scalar (.float ⟨0, by decide⟩)), ("str", .scalar (.string "a")),
  ("bytes", .scalar (.bytes [1])), ("duration", .scalar (.duration durationOne)),
  ("digest", .scalar (.digest ⟨"sha256", [1]⟩)), ("regex", .scalar (.regex "a")),
  ("path", .scalar (.path ⟨[97], by decide⟩)), ("unit", .scalar .unit), ("list-empty", .list []),
  ("list-int", .list [.scalar (.integer intOne)]),
  ("list-wrong", .list [.scalar (.string "a")]),
  ("map-empty", .map []), ("map-str-int", .map [(.string "a", .scalar (.integer intOne))]),
  ("map-int-int", .map [(.integer intOne, .scalar (.integer intOne))]),
  ("map-str-wrong", .map [(.string "a", .scalar (.string "a"))]),
  ("set-empty", .set []), ("set-int", .set [.integer intOne]),
  ("set-str", .set [.string "a"]), ("record-empty", .record []),
  ("record-x", .record [("x", .scalar (.integer intOne))]),
  ("record-wrong", .record [("x", .scalar (.string "a"))]),
  ("record-extra", .record [("x", .scalar (.integer intOne)), ("y", .scalar (.integer intOne))]),
  ("ok-int", .ok (.scalar (.integer intOne))), ("ok-str", .ok (.scalar (.string "a"))),
  ("err-str", .err (.scalar (.string "a"))), ("err-int", .err (.scalar (.integer intOne))),
  ("list-optional", .list [.scalar .null, .scalar (.integer intOne)]),
  ("list-optional-wrong", .list [.scalar .null, .scalar (.string "a")]),
  ("map-record", .map [(.string "a", .record [("x", .scalar (.integer intOne))])]),
  ("map-record-wrong", .map [(.string "a", .record [("x", .scalar (.string "a"))])]),
  ("tag-a-empty", .tagged "A" "One" []),
  ("tag-a-fields", .tagged "A" "Two" [.scalar (.integer intOne)]),
  ("tag-b-empty", .tagged "B" "One" []),
  ("error-a", .error ⟨"FamilyA", "Bad", "FamilyA.Bad", "bad", [], ["io"], none, [], none, none⟩),
  ("error-a-other", .error ⟨"FamilyA", "Other", "FamilyA.Other", "other", [], [], none, [], none, none⟩),
  ("error-b", .error ⟨"FamilyB", "Bad", "FamilyB.Bad", "bad", [], [], none, [], none, none⟩),
  ("run-error", .processError ⟨"failed", "failed", none, none, [], none⟩),
  ("map-bool-int", .map [(.boolean true, .scalar (.integer intOne))]),
  ("map-bytes-int", .map [(.bytes [1], .scalar (.integer intOne))]),
  ("map-path-int", .map [(.path ⟨[97], by decide⟩, .scalar (.integer intOne))]),
  ("map-duration-int", .map [(.duration durationOne, .scalar (.integer intOne))]),
  ("set-bool", .set [.boolean true]), ("set-path", .set [.path ⟨[97], by decide⟩]),
  ("ok-list", .ok (.list [.scalar (.integer intOne)])),
  ("ok-list-wrong", .ok (.list [.scalar (.string "a")])),
  ("five", .scalar (.integer intFive)), ("ten", .scalar (.integer intTen)),
  ("eleven", .scalar (.integer intEleven)),
  ("list-five", .list [.scalar (.integer intFive)]), ("list-eleven", .list [.scalar (.integer intEleven)]),
  ("status-ok", .status ⟨true, .exit, some intZero, []⟩),
  ("status-failed", .status ⟨false, .signal, some intOne, []⟩),
  ("module-x", .module ⟨()⟩ [("x", .scalar (.integer intOne))]),
  ("module-y", .module ⟨()⟩ [("y", .scalar (.integer intOne))]),
  ("module-empty", .module ⟨()⟩ []),
  ("module-x-y", .module ⟨()⟩ [("x", .scalar (.integer intOne)), ("y", .scalar (.integer intOne))]),
  ("env-paths", .environmentPaths [⟨[97], by decide⟩]),
  ("env-paths-empty", .environmentPaths []),
  ("fs-entry", .filesystemEntry ⟨()⟩),
  ("callable-pure", .callable ⟨()⟩ .pure),
  ("callable-procedure", .callable ⟨()⟩ .procedure),
  ("stream", .stream ⟨()⟩)]

def main : IO Unit := do
  let out ← IO.getStdout
  out.putStrLn "membership-v1"
  for (name, type) in types do
    for (valueName, candidate) in values do
      out.putStrLn s!"{name} {valueName} {if Membership.check world contracts type candidate then "1" else "0"}"
