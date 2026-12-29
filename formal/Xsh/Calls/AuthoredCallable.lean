import Xsh.Calls.OrdinaryInvocation
import Xsh.Effects.Bounds

/-! Ordinary authored callable types: formation, fitting an already resolved
named declaration, fixed-slot call binding, and charging the declared contract.
Inference, dynamic runtime casts, producer lifecycle and quantified contracts
are not covered by this fragment. -/
namespace Xsh.Calls.AuthoredCallable

open Xsh.Core
open Xsh.Calls.OrdinaryInvocation (Parameter Argument Datum Fault)

structure ParameterSyntax where
  name : String
  hasType : Bool := true
  defaulted : Bool := false
  rest : Bool := false

inductive FormationFault where
  | rest (name : String)
  | missingType (name : String)
  | defaulted (name : String)
  | duplicate (name : String)
  deriving DecidableEq, Repr

def FormationFault.message : FormationFault → String
  | .rest name => s!"a callable type cannot have a rest parameter (`...{name}`)"
  | .missingType name => s!"parameter `{name}` of a callable type needs a type"
  | .defaulted name => s!"parameter `{name}` of a callable type cannot have a default"
  | .duplicate name => s!"a callable type names parameter `{name}` twice"

/-- First invalid parameter, with the local diagnostic precedence. -/
def formation (seen : List String) : List ParameterSyntax → Option FormationFault
  | [] => none
  | p :: ps =>
    if p.rest then some (.rest p.name)
    else if !p.hasType then some (.missingType p.name)
    else if p.defaulted then some (.defaulted p.name)
    else if seen.contains p.name then some (.duplicate p.name)
    else formation (p.name :: seen) ps

inductive Source where
  | named (signature : SignatureType String)
  | dynamic

/-- A dynamic handle has no checked signature to fit. -/
def fits (source : Source) (expected : SignatureType String) : Bool :=
  match source with
  | .named actual => Xsh.Typing.Assignability.signatureFits "ProcessError" actual expected
  | .dynamic => false

inductive Surface where
  | alias
  | authored
  deriving DecidableEq

inductive WrittenArgument where
  | single (argument : Argument)
  | recordSpread (fields : List (String × Argument))
  | listSplice
/-- Already checked record fields are expanded as named arguments. This model
does not classify the expression which supplied the record. -/
def expand : List WrittenArgument → Except String (List Argument)
  | [] => .ok []
  | .single argument :: rest => (expand rest).map (argument :: ·)
  | .recordSpread fields :: rest =>
      (expand rest).map ((fields.map fun (name, value) => { value with label := some name }) ++ ·)
  | .listSplice :: _ => .error "check.callable-mismatch"

/-- An unannotated alias carries source defaults. Through an authored type every
slot must be provided, irrespective of the selected implementation defaults.
List splices are rejected through an authored type; alias splices are outside
this fixed-slot fragment. -/
def bind (surface : Surface) (parameters : List Parameter)
    (arguments : List WrittenArgument) : Except String (List Datum) := do
  let expanded ← expand arguments
  let slots := match surface with
    | .alias => parameters
    | .authored => parameters.map fun parameter => { parameter with defaultValue := none }
  (Xsh.Calls.OrdinaryInvocation.bind slots expanded).mapError Fault.code

/-- An omitted authored procedure bound is unrestricted, not empty. -/
def declaredBound (written : Option (EffectBound 0)) : EffectBound 0 :=
  written.getD .unrestricted

/-- The declaration bound of the authored type, not the narrower selected
implementation, supplies the effect requirement. -/
def charged (context : Xsh.Semantics.Effects.Bounds.Context 0)
    (path : List (List Xsh.Syntax.Effect)) (contract : EffectBound 0) : Bool :=
  Xsh.Semantics.Effects.Bounds.scopedCheck context path contract

theorem first_parameter_before_later_fault :
    formation [] [⟨"a", false, true, false⟩, ⟨"b", true, false, true⟩] =
      some (.missingType "a") := rfl

theorem rest_before_other_faults :
    formation ["a"] [⟨"a", false, true, true⟩] = some (.rest "a") := rfl

theorem default_before_duplicate :
    formation ["a"] [⟨"a", true, true, false⟩] = some (.defaulted "a") := rfl

theorem dynamic_cannot_fit (signature : SignatureType String) :
    fits .dynamic signature = false := rfl

theorem authored_single_default_is_required (parameter : Parameter) :
    bind .authored [parameter] [] = .error "check.arity" := rfl

theorem list_splice_not_fixed_arity (parameters : List Parameter) :
    bind .authored parameters [.listSplice] = .error "check.callable-mismatch" := rfl

theorem omitted_bound_not_permitted_by_empty_clause :
    charged ⟨some (.finite (EffectSet.ofList [])), []⟩ [] (declaredBound none) = false := by decide

theorem omitted_bound_not_permitted_under_without :
    charged ⟨none, []⟩ [[.fs]] (declaredBound none) = false := by decide

end Xsh.Calls.AuthoredCallable
