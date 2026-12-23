import Xsh.Calls.OrdinaryInvocation

/-! Default evidence and declaration layout for ordinary user function
parameters. Evidence is the type shape of a checked default, not its
evaluated contents. Recovery and unsolved type variables are represented by
`unresolved`. This fragment covers primitive, container, Result, and
structural record evidence; it does not solve dependencies, infer schemas,
or handle module export, opaque callable, or resource contracts. -/
namespace Xsh.Calls.DefaultParameters

open Xsh.Core (PrimitiveType)
open Xsh.Calls.OrdinaryInvocation (Ty)
open Xsh.Typing.Assignability (fits)

mutual
inductive Evidence where
  | unresolved
  | primitive (type : PrimitiveType)
  | list (element : Evidence)
  | set (element : Evidence)
  | stream (element : Evidence)
  | optional (element : Evidence)
  | map (key value : Evidence)
  | result (success failure : Evidence)
  | record (fields : Fields)
inductive Fields where
  | empty
  | field (value : Evidence) (rest : Fields)
end

mutual
/-- A default by itself must establish a concrete type. Recursing through a
container checks its type evidence, even when its runtime value is empty. -/
def concrete : Evidence → Bool
  | .unresolved => false
  | .primitive .any | .primitive .null | .primitive .dynamicModule => false
  | .primitive _ => true
  | .list element | .set element | .stream element | .optional element => concrete element
  | .map key value | .result key value => concrete key && concrete value
  | .record .empty => false
  | .record (.field value rest) => concrete value && concreteFields rest
def concreteFields : Fields → Bool
  | .empty => true
  | .field value rest => concrete value && concreteFields rest
end

inductive Diagnostic where
  | inferParameter | unresolvedName | typeMismatch
  | duplicateName | restPosition | restType | defaultParameter
  deriving DecidableEq, Repr

def Diagnostic.code : Diagnostic → String
  | .inferParameter => "check.infer-param"
  | .unresolvedName => "check.unresolved-name"
  | .typeMismatch => "check.type-mismatch"
  | .duplicateName => "check.duplicate-name"
  | .restPosition => "check.rest-position"
  | .restType => "check.rest-type"
  | .defaultParameter => "check.default-param"

def defaultErrors (annotation : Bool) (evidence : Evidence) : List Diagnostic :=
  if annotation || concrete evidence then [] else [.inferParameter]

/-- With an annotation the ordinary expected-type check applies, rather
than requiring the default to infer the type by itself. -/
def annotatedErrors (annotation actual : Ty) : List Diagnostic :=
  if fits "ProcessError" actual annotation then [] else [.typeMismatch]

/-- Defaults see the declaration's bindings, not argument bindings at the
call site. This projection starts after lexical binding identity selection. -/
def nameDefaultErrors (annotation : Bool) (name : String)
    (declarations : List (String × Evidence)) : List Diagnostic :=
  match declarations.lookup name with
  | some evidence => defaultErrors annotation evidence
  | none => defaultErrors annotation .unresolved ++ [.unresolvedName]

structure Parameter where
  name : String
  defaulted : Bool := false
  rest : Bool := false
  restList : Bool := false

/-- The parser has already excluded a rest parameter with a default. The
remaining layout diagnostics are independent, so one malformed declaration
can report several errors. -/
def layout (seen : List String) (sawDefault : Bool) : List Parameter → List Diagnostic
  | [] => []
  | parameter :: rest =>
    (if seen.contains parameter.name then [.duplicateName] else []) ++
    (if parameter.rest && !rest.isEmpty then [.restPosition] else []) ++
    (if parameter.rest && !parameter.restList then [.restType] else []) ++
    (if sawDefault && !parameter.defaulted && !parameter.rest then [.defaultParameter] else []) ++
    layout (parameter.name :: seen) (sawDefault || parameter.defaulted) rest

theorem unannotated_requires_concrete (evidence : Evidence) :
    defaultErrors false evidence = (if concrete evidence then [] else [.inferParameter]) := rfl

theorem annotation_supplies_anchor (evidence : Evidence) :
    defaultErrors true evidence = [] := rfl

theorem nested_any_is_not_anchor :
    concrete (.record (.field (.list (.primitive .any)) .empty)) = false := rfl

theorem empty_record_is_not_anchor :
    concrete (.record .empty) = false := rfl

theorem typed_list_anchor_is_element_type (element : Evidence) :
    concrete (.list element) = concrete element := rfl

theorem result_anchor_requires_both_domains (success failure : Evidence) :
    concrete (.result success failure) = (concrete success && concrete failure) := rfl

theorem absent_declaration_name_rejected (name : String) :
    nameDefaultErrors true name [] = [.unresolvedName] ∧
    nameDefaultErrors false name [] = [.inferParameter, .unresolvedName] := ⟨rfl, rfl⟩

theorem default_before_required_is_rejected :
    layout [] false [⟨"a", true, false, false⟩, ⟨"b", false, false, false⟩] =
      [.defaultParameter] := rfl

theorem valid_rest_may_follow_default :
    layout [] false [⟨"a", true, false, false⟩, ⟨"b", false, true, true⟩] = [] := rfl

theorem layout_faults_are_independent :
    layout [] false [⟨"a", true, false, false⟩, ⟨"a", false, true, false⟩, ⟨"b", false, false, false⟩] =
      [.duplicateName, .restPosition, .restType, .defaultParameter] := rfl

end Xsh.Calls.DefaultParameters
