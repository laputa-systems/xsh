import Xsh.Semantics.Connected.Callable

namespace Xsh.Semantics.Connected.AuthenticatedMembership

open Xsh.Foundation
open Xsh.Syntax.Foundation
open Xsh.Typing.Connected
open Xsh.Core
open CoreBridge

def world (functions : FunctionTable) : MembershipWorld Declaration CallableIdentity Unit where
  entryFields := fun _ => []
  stream := fun _ _ => False
  callable := fun reference signature =>
    ∃ parameters result captured arguments,
      reference.identity.type = .function parameters result ∧
      ValueCallables functions (.instantiatedFunction reference.identity.declaration parameters result captured arguments) ∧
      embedSignature parameters result = some signature
  scheme := fun _ _ => False
  generic := fun _ _ => False


theorem instantiated_member (functions : FunctionTable) (declaration : DeclarationId)
    (parameters result : RuntimeType) (captured : Substitution) (arguments : List (Variable × MonoType))
    (signature : SignatureType Declaration)
    (safe : ValueCallables functions (.instantiatedFunction declaration parameters result captured arguments))
    (embedded : embedSignature parameters result = some signature) :
    Membership.value (world functions) (.callable signature)
      (embedValue (.instantiatedFunction declaration parameters result captured arguments)) := by
  cases signature with
  | «variable» id => nomatch id
  | signature policy args ret =>
    simp only [embedSignature, Option.bind_eq_bind] at embedded
    cases a : embedArguments 0 parameters with
    | none => simp [a] at embedded
    | some args' =>
      cases b : embedType result with
      | none => simp [a, b] at embedded
      | some ret' =>
        simp [a, b] at embedded
        rcases embedded with ⟨rfl, rfl, rfl⟩
        simp only [embedValue, Membership.value, Membership.callable, Xsh.Core.Value.eraseNominal,
          Membership.signatureKind, Xsh.Core.InvocationPolicy.kind, true_and]
        exact ⟨_, ⟨parameters, result, captured, arguments, rfl, safe, by simp [embedSignature, a, b]⟩, .refl _⟩

theorem field_callables_lookup {functions : FunctionTable} {fields : List (NameId × Value)}
    {name : NameId} {value : Value} (safe : FieldCallables functions fields)
    (found : fields.lookup name = some value) : ValueCallables functions value := by
  induction fields with
  | nil => simp at found
  | cons head rest ih =>
    obtain ⟨other, headValue⟩ := head
    cases safe with
    | cons headSafe tailSafe =>
      by_cases same : name = other
      · subst other
        simp [List.lookup] at found
        subst found
        exact headSafe
      · have different : (name == other) = false := by simpa using same
        simp only [List.lookup, different] at found
        exact ih tailSafe found

theorem embedded_function_signature (arguments result : RuntimeType) (core : CoreType)
    (embedded : embedType (.function arguments result) = some core) :
    ∃ signature, embedSignature arguments result = some signature ∧ core = .callable signature := by
  simp only [embedType, Option.bind_eq_bind] at embedded
  cases a : embedArguments 0 arguments with
  | none => simp [a] at embedded
  | some coreArguments =>
    cases b : embedType result with
    | none => simp [a, b] at embedded
    | some coreResult =>
      simp [a, b] at embedded
      subst embedded
      exact ⟨_, by simp [embedSignature, a, b], rfl⟩

theorem support (functions : FunctionTable) : EmbeddingSupport (world functions) (ValueCallables functions) := by
  constructor
  · intro declaration arguments result core safe embedded
    obtain ⟨signature, signatureAt, rfl⟩ := embedded_function_signature arguments result core embedded
    cases safe with
    | functionOk found =>
      simpa [embedValue] using instantiated_member functions declaration _ _ identity [] signature
        (.instantiatedOk found) signatureAt
    | functionError found =>
      simpa [embedValue] using instantiated_member functions declaration _ _ identity [] signature
        (.instantiatedError found) signatureAt
    | functionTime found =>
      simpa [embedValue] using instantiated_member functions declaration _ _ identity [] signature
        (.instantiatedTime found) signatureAt
  · intro declaration arguments result solution typeArguments core safe embedded
    obtain ⟨signature, signatureAt, rfl⟩ := embedded_function_signature arguments result core embedded
    exact instantiated_member functions declaration arguments result solution typeArguments signature safe signatureAt
  · intro value failure safe
    cases safe with
    | ok inner => exact inner
  · intro value success safe
    cases safe with
    | error inner => exact inner
  · intro identity base value safe
    cases safe with
    | nominal inner => exact inner
  · intro fields name value safe found
    cases safe with
    | record fieldsSafe => exact field_callables_lookup fieldsSafe found

theorem authenticated_has_type (functions : FunctionTable) (type : RuntimeType) (candidate : Value) (core : CoreType)
    (safe : ValueCallables functions candidate) (typed : HasType type candidate) (embedded : embedType type = some core) :
    Membership.value (world functions) core (embedValue candidate) := by
  obtain ⟨actual, found, fits⟩ := (has_type_iff_compatible type candidate).mp typed
  exact member_of_fits_with_support (world functions) (ValueCallables functions) (support functions)
    candidate actual type core safe found fits embedded


end Xsh.Semantics.Connected.AuthenticatedMembership
