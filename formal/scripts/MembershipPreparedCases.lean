import Xsh.Core.MembershipDecision

open Xsh.Core Xsh.Values

abbrev T := ValueType String
abbrev V := Value String Unit Unit

def pathA : NativePath := ⟨[97], by decide⟩
def intSignature : TypeVariableFreeTerm 0 String String .signature :=
  .signature .pure .argumentsEmpty (.primitive .integer)
def strSignature : TypeVariableFreeTerm 0 String String .signature :=
  .signature .pure .argumentsEmpty (.primitive .string)

def world : MembershipWorld String Unit Unit where
  entryFields := fun _ => [("name", .scalar (.string "a"))]
  stream := fun _ retained => retained = (.primitive .integer : T)
  callable := fun _ retained => retained = intSignature
  scheme := fun _ _ => True
  generic := fun _ _ => True

def contracts : ContractDecisions world where
  stream := fun _ type =>
    if h : type = (.primitive .integer : T) then
      h ▸ isTrue ⟨.primitive .integer, rfl, .refl _⟩
    else isFalse (by
      rintro ⟨retained, hret, chain⟩
      apply h
      rw [hret] at chain
      exact chain_primitive_iff.mp chain)
  callable := fun _ type =>
    if h : type = intSignature then
      h ▸ isTrue ⟨intSignature, rfl, .refl _⟩
    else isFalse (by
      rintro ⟨retained, hret, chain⟩
      apply h
      rw [hret] at chain
      exact signature_chain_primitive_iff.mp chain)
  scheme := fun _ _ => isTrue trivial
  generic := fun _ _ => isTrue trivial

def moduleX : T := .module .open (.exportValue "x" .required (.primitive .integer) .exportsEmpty)
def moduleExactX : T := .module .exact (.exportValue "x" .required (.primitive .integer) .exportsEmpty)
def moduleGenericPure : T := .module .open (.exportGenericCallable "f" .required .pure .exportsEmpty)
def moduleFnInt : T := .module .open (.exportCallable "f" .required intSignature .exportsEmpty)
def moduleFnStr : T := .module .open (.exportCallable "f" .required strSignature .exportsEmpty)

def valueModuleX : V := .module ⟨()⟩ [("x", .scalar (.integer intOne))]
def valueModuleY : V := .module ⟨()⟩ [("y", .scalar (.integer intOne))]
def valueModuleEmpty : V := .module ⟨()⟩ []
def valueModuleGeneric : V := .module ⟨()⟩ [("f", .callable ⟨()⟩ .pure)]
def valueModuleCallable : V := .module ⟨()⟩ [("f", .callable ⟨()⟩ .pure)]

def types : List (String × T) := [
  ("environment-paths", .primitive .environmentPaths),
  ("list-path", .list (.primitive .path)),
  ("nonempty-path", .nonEmpty (.primitive .path)),
  ("module-x", moduleX), ("module-exact-x", moduleExactX),
  ("module-generic-pure", moduleGenericPure),
  ("module-fn-int", moduleFnInt), ("module-fn-str", moduleFnStr),
  ("callable-int", .callable intSignature), ("callable-str", .callable strSignature),
  ("scheme-decl", .schemeCallable "decl"),
  ("stream-int", .stream (.primitive .integer)), ("stream-str", .stream (.primitive .string)),
  ("function-pure", .functionClass .pure), ("function-procedure", .functionClass .procedure),
  ("status", .primitive .status), ("erased-record", .primitive .erasedRecord),
  ("record-name-str", .record (.rowField "name" (.primitive .string) .rowEmpty))]

def values : List (String × V) := [
  ("env-paths", .environmentPaths [pathA]), ("env-paths-empty", .environmentPaths []),
  ("module-x", valueModuleX), ("module-y", valueModuleY), ("module-empty", valueModuleEmpty),
  ("module-f-generic", valueModuleGeneric), ("module-f-callable", valueModuleCallable),
  ("callable-pure", .callable ⟨()⟩ .pure), ("callable-procedure", .callable ⟨()⟩ .procedure),
  ("stream", .stream ⟨()⟩), ("status-ok", .status ⟨true, .exit, some intZero, []⟩),
  ("fs-entry", .filesystemEntry ⟨()⟩)]

def main : IO Unit := do
  let out ← IO.getStdout
  out.putStrLn "membership-prepared-v1"
  for (name, type) in types do
    for (valueName, candidate) in values do
      out.putStrLn s!"{name} {valueName} {if Membership.check world contracts type candidate then "1" else "0"}"
