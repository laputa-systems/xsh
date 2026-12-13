import Xsh.Typing.ResultControl

/-! Static rules for concrete List and Result[List] sources and resolved
    direct range calls in SPEC §8.6. Other iterable shapes, inferred schemas,
    and latent stream effects are delegated to their respective judgments. -/
namespace Xsh.Typing.OrdinaryIteration

open Xsh.Typing.ResultControl (Context Ty checkQuestion)
open Xsh.Typing.Assignability (fits)

inductive Bound where
  | positional (type : Ty)
  | named (type : Ty)

inductive Source where
  | checked (type : Ty)
  | builtinRange (bounds : List Bound)

structure Verdict where
  item : Option Ty
  errors : List String
  builtinRange : Bool := false

private def boundErrors (bound : Bound) : List String :=
  let (named, type) := match bound with
    | .positional type => (false, type)
    | .named type => (true, type)
  (if named then ["check.named-arg"] else []) ++
    (if fits "ProcessError" type (.primitive .integer) then [] else
      if type == .primitive .any then ["check.dynamic-boundary"] else ["check.type-mismatch"])

def checkSource (context : Context) : Source → Verdict
  | .checked (.list item) => ⟨some item, [], false⟩
  | .checked (type@(.result (.list item) _)) =>
    ⟨some item, (checkQuestion context type).diagnostics.map fun code => code.code, false⟩
  | .checked (.primitive .any) => ⟨none, ["check.dynamic-boundary"], false⟩
  | .checked _ => ⟨none, ["check.for-iterator"], false⟩
  | .builtinRange bounds =>
    let arity := if bounds.length == 1 || bounds.length == 2 then [] else ["check.arity"]
    let errors := arity ++ bounds.flatMap boundErrors
    ⟨some (.primitive .integer), errors, errors.isEmpty⟩

/-- The ordinary named item binding is immutable. -/
def checkItemWrite : List String := ["check.assign-let"]

theorem list_item_projection (context : Context) (item error : Ty) :
    (checkSource context (.checked (.list item))).item = some item ∧
    (checkSource context (.checked (.result (.list item) error))).item = some item :=
  ⟨rfl, rfl⟩

theorem range_positional_bounds :
    (checkSource .script (.builtinRange [.positional (.primitive .integer)])).builtinRange = true ∧
    (checkSource .script (.builtinRange [.named (.primitive .integer)])).errors = ["check.named-arg"] := by
  decide +kernel

end Xsh.Typing.OrdinaryIteration
