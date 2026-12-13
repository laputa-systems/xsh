import Xsh.Calls.OrdinaryInvocation

/-! A rank-1 callable fragment with one unconstrained value formal and an
optional unary callback formal. The body determines the callback requirements
and the return source before client types are known. Local aliases are
immutable, and conditional tails must agree on the kind of return source.
Clients use ordinary, effect-free callbacks with fixed signatures. -/
namespace Xsh.Calls.ApplicationProvenance

open Xsh.Calls.OrdinaryInvocation (Ty Datum Completion completionType complete)
open Xsh.Typing.Assignability (fits)

inductive Body where
  | formal
  | local (index : Nat)
  | apply (label : Option String)
  | bind (value tail : Body)
  | branch (yes no : Body)
  deriving Repr

inductive Origin where
  | formal
  | application (sites : List Nat)
  deriving DecidableEq, Repr

def joinOrigins : Origin → Origin → Option Origin
  | .formal, .formal => some .formal
  | .application left, .application right => some (.application (left ++ right))
  | _, _ => none

structure Scheme where
  /-- Written callback sites, in body traversal order. Each receives the
      same formal value, with its own positional or named requirement. -/
  calls : List (Option String)
  resultSource : Origin
  deriving Repr

private def inferIn (locals : List Origin) (next : Nat) : Body → Option Scheme
  | .formal => some ⟨[], .formal⟩
  | .local index => locals[index]?.map (⟨[], ·⟩)
  | .apply label => some ⟨[label], .application [next]⟩
  | .bind value tail => do
    let value ← inferIn locals next value
    let tail ← inferIn (value.resultSource :: locals) (next + value.calls.length) tail
    some ⟨value.calls ++ tail.calls, tail.resultSource⟩
  | .branch yes no => do
    let yes ← inferIn locals next yes
    let no ← inferIn locals (next + yes.calls.length) no
    let origin ← joinOrigins yes.resultSource no.resultSource
    some ⟨yes.calls ++ no.calls, origin⟩

/-- Inference for the supported body syntax. A missing result means that the
    body is outside this fragment, including mixed-source conditional tails. -/
def infer (body : Body) : Option Scheme :=
  inferIn [] 0 body

inductive Kind where
  | pureFunction
  | procedure
  deriving DecidableEq, Repr

structure Callback where
  parameter : String
  input : Ty
  result : Ty

inductive Fault where
  | callbackRequirement
  | outsideFragment
  deriving DecidableEq, Repr

structure Instance where
  result : Ty
  completion : Completion

def completionFor (kind : Kind) (origin : Origin) (tail : Ty) : Completion :=
  match kind, origin, tail with
  | .pureFunction, _, _ => .pureValue
  | .procedure, .application _, .result .. => .procResult
  | .procedure, _, _ => .procData

/-- Resolve each invocation against the selected callback in this client.
    The scheme stays symbolic, so one client supplies no constraints to
    another. No error contributions need joining in this fragment. -/
def instantiate (kind : Kind) (scheme : Scheme) (input : Ty)
    (callback : Option Callback) : Except Fault Instance := do
  let callbackResult ← match scheme.calls, callback with
    | [], none => pure none
    | _ :: _, some signature =>
      if scheme.calls.all (fun label => label.all (· == signature.parameter)) &&
          fits "ProcessError" input signature.input then
        pure (some signature.result)
      else throw .callbackRequirement
    | _, _ => throw .outsideFragment
  let tail ← match scheme.resultSource, callbackResult with
    | .formal, _ => pure input
    | .application _, some result => pure result
    | .application _, none => throw .outsideFragment
  let mode := completionFor kind scheme.resultSource tail
  match completionType mode tail with
  | some result => pure ⟨result, mode⟩
  | none => throw .outsideFragment

private def evaluateIn (input : Datum) (callback : Option (Datum → Datum)) (flag : Bool)
    (locals : List Datum) : Body → Option Datum
  | .formal => some input
  | .local index => locals[index]?
  | .apply _ => callback.map (· input)
  | .bind value tail => do
    let value ← evaluateIn input callback flag locals value
    evaluateIn input callback flag (value :: locals) tail
  | .branch yes no =>
    if flag then evaluateIn input callback flag locals yes else evaluateIn input callback flag locals no

def replay (selected : Instance) (input : Datum) (callback : Option (Datum → Datum))
    (flag : Bool) (body : Body) : Option Datum :=
  (evaluateIn input callback flag [] body).bind (complete selected.completion)

theorem identity_instances_are_independent (first second : Ty) :
    (infer .formal).map (fun scheme => do
      let firstInstance ← instantiate .pureFunction scheme first none
      let secondInstance ← instantiate .pureFunction scheme second none
      pure (firstInstance.result, secondInstance.result)) = some (.ok (first, second)) :=
  rfl

theorem alias_keeps_application_site (label : Option String) :
    (infer (.bind (.apply label) (.local 0))).map Scheme.resultSource =
      some (.application [0]) :=
  rfl

theorem discarded_application_leaves_formal_provenance (label : Option String) :
    (infer (.bind (.apply label) .formal)).map Scheme.resultSource = some .formal ∧
    (infer (.bind (.apply label) .formal)).map Scheme.calls = some [label] :=
  ⟨rfl, rfl⟩

theorem agreeing_branches_retain_both_sites (label : Option String) :
    (infer (.branch (.apply label) (.apply label))).map Scheme.resultSource =
      some (.application [0, 1]) :=
  rfl

theorem same_result_type_completes_by_origin (success failure : Ty) (value : Datum)
    (message : String) :
    let result : Ty := .result success failure
    let data := completionFor .procedure .formal result
    let application := completionFor .procedure (.application [0]) result
    completionType data result = some (.result result (.primitive .error)) ∧
    completionType application result = some result ∧
    complete data (.ok value) = some (.ok (.ok value)) ∧
    complete application (.ok value) = some (.ok value) ∧
    complete data (.err message) = some (.ok (.err message)) ∧
    complete application (.err message) = some (.err message) :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

end Xsh.Calls.ApplicationProvenance
