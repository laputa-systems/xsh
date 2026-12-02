import Xsh.Semantics.Connected.SourceGeneratedMembership
namespace Xsh.Semantics.Connected.AuthenticatedMembership
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments Xsh.Core CoreBridge

structure SourceTablePlan where
  targetIndex : Nat
  declaration : Nat
  bodyIndex : Nat
  fuel : Nat
  ordered : List Constraint
  steps : List DerivationStep
  solvedCount : Nat
  binderTypes : BinderTypes
  fields : FieldResults
  inhabitant : List (Variable × MonoType)

def buildSourceTableEntry (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plan : SourceTablePlan) :
    Except ValidationError (DeclarationId × Function) := do
  let some target := facts.functions[plan.targetIndex]? | throw .mismatch
  let some (.function source) := unit.declarations[plan.declaration]? | throw .mismatch
  if targetSourceIdentity unit target = some (source.name, source.bodySite) then pure () else throw .mismatch
  let some binder := BinderId.decode? target.definition | throw .mismatch
  let function ← buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
    plan.solvedCount plan.binderTypes plan.fields plan.inhabitant
  pure (⟨binder⟩, function)

def buildSourceTableEntries (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) : List SourceTablePlan →
    Except ValidationError (List (DeclarationId × Function))
  | [] => .ok []
  | plan :: rest => do
      let entry ← buildSourceTableEntry unit facts scopes plan
      let following ← buildSourceTableEntries unit facts scopes rest
      pure (entry :: following)

def sourceTable (entries : List (DeclarationId × Function)) (builtins : FunctionTable) : FunctionTable :=
  fun declaration => match entries.lookup declaration with
    | some function => some (.function function)
    | none => builtins declaration

theorem built_source_table_entry_sound (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plan : SourceTablePlan) (declaration : DeclarationId)
    (function : Function) (built : buildSourceTableEntry unit facts scopes plan = .ok (declaration, function)) :
    ∃ target source, facts.functions[plan.targetIndex]? = some target ∧
      unit.declarations[plan.declaration]? = some (.function source) ∧
      targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
      BinderId.decode? target.definition = some declaration.binder ∧
      buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
        plan.solvedCount plan.binderTypes plan.fields plan.inhabitant = .ok function := by
  unfold buildSourceTableEntry at built
  cases targetAt : facts.functions[plan.targetIndex]? with
  | none => simp [targetAt, throwThe, MonadExceptOf.throw] at built
  | some target =>
    cases sourceAt : unit.declarations[plan.declaration]? with
    | none => simp [targetAt, sourceAt, throwThe, MonadExceptOf.throw] at built
    | some item =>
      cases item with
      | statement statement expressions statements => simp [targetAt, sourceAt, throwThe, MonadExceptOf.throw] at built
      | function source =>
        by_cases identity : targetSourceIdentity unit target = some (source.name, source.bodySite)
        · cases binderAt : BinderId.decode? target.definition with
          | none => simp [targetAt, sourceAt, identity, binderAt, throwThe, MonadExceptOf.throw] at built
          | some binder =>
            simp [targetAt, sourceAt, identity, binderAt, except_bind_ok, pure, Except.pure] at built
            obtain ⟨generated, accepted, sameDeclaration, sameFunction⟩ := built
            exact ⟨target, source, rfl, rfl, identity, binderAt, generated⟩
        · simp [targetAt, sourceAt, identity, throwThe, MonadExceptOf.throw, Bind.bind, Except.bind] at built

theorem built_source_table_entries_sound (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function)) (built : buildSourceTableEntries unit facts scopes plans = .ok entries)
    (declaration : DeclarationId) (function : Function) (member : (declaration, function) ∈ entries) :
    ∃ plan ∈ plans, ∃ target source, facts.functions[plan.targetIndex]? = some target ∧
      unit.declarations[plan.declaration]? = some (.function source) ∧
      targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
      BinderId.decode? target.definition = some declaration.binder ∧
      buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
        plan.solvedCount plan.binderTypes plan.fields plan.inhabitant = .ok function := by
  induction plans generalizing entries with
  | nil => simp [buildSourceTableEntries] at built; subst entries; simp at member
  | cons plan rest ih =>
    simp [buildSourceTableEntries, except_bind_ok, pure, Except.pure] at built
    obtain ⟨firstDeclaration, firstFunction, first, following, remaining, same⟩ := built
    rw [← same] at member
    simp only [List.mem_cons] at member
    rcases member with same | later
    · cases same
      exact ⟨plan, by simp, built_source_table_entry_sound unit facts scopes plan declaration function first⟩
    · obtain ⟨other, inRest, evidence⟩ := ih following remaining later
      exact ⟨other, by simp [inRest], evidence⟩

theorem built_source_table_identity (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function)) (builtins : FunctionTable)
    (built : buildSourceTableEntries unit facts scopes plans = .ok entries)
    (builtinOnly : ∀ declaration function, builtins declaration ≠ some (.function function))
    (declaration : DeclarationId) (function : Function)
    (present : sourceTable entries builtins declaration = some (.function function)) :
    ∃ plan ∈ plans, ∃ target source, facts.functions[plan.targetIndex]? = some target ∧
      unit.declarations[plan.declaration]? = some (.function source) ∧
      targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
      BinderId.decode? target.definition = some declaration.binder ∧
      buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
        plan.solvedCount plan.binderTypes plan.fields plan.inhabitant = .ok function := by
  cases looked : entries.lookup declaration with
  | none =>
    have impossible := builtinOnly declaration function
    simp [sourceTable, looked] at present
    contradiction
  | some candidate =>
    simp [sourceTable, looked] at present
    subst candidate
    obtain ⟨before, after, same, _⟩ := List.lookup_eq_some_iff.mp looked
    have member : (declaration, function) ∈ entries := by rw [same]; simp
    exact built_source_table_entries_sound unit facts scopes plans entries built declaration function member

theorem built_source_table_is_source_built (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function)) (builtins : FunctionTable)
    (built : buildSourceTableEntries unit facts scopes plans = .ok entries)
    (builtinOnly : ∀ declaration function, builtins declaration ≠ some (.function function)) :
    SourceBuiltFunctionTable unit facts scopes (sourceTable entries builtins) := by
  intro declaration function present
  obtain ⟨plan, _, target, source, _, _, _, _, checked⟩ :=
    built_source_table_identity unit facts scopes plans entries builtins built builtinOnly declaration function present
  exact ⟨plan.fuel, plan.declaration, plan.bodyIndex, plan.ordered, plan.steps, plan.solvedCount,
    plan.binderTypes, plan.fields, plan.inhabitant, checked⟩

theorem admitted_constructed_table_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function)) (builtins : FunctionTable)
    (function : Function) (selected : SelectedInvocation) (arguments : List Value)
    (normalized : List (Variable × MonoType)) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildSourceTableEntries unit facts scopes plans = .ok entries)
    (builtinOnly : ∀ declaration function, builtins declaration ≠ some (.function function))
    (found : entries.lookup selected.declaration = some function)
    (instantiated : instantiateFunction identity function.scheme selected.typeArguments =
      some (selected.parameters, selected.result, normalized))
    (argumentsTyped : RuntimeArguments (sourceTable entries builtins) arguments selected.parameters) :
    ∀ final events, Execution (invocationMachineWithTable base selected (sourceTable entries builtins) arguments) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  have tableBuilt := built_source_table_is_source_built unit facts scopes plans entries builtins built builtinOnly
  have present : sourceTable entries builtins selected.declaration = some (.function function) := by
    simp [sourceTable, found]
  exact admitted_source_table_invocation_store_membership base unit facts scopes (sourceTable entries builtins) function
    selected arguments normalized response sourceId source admitted tableBuilt present instantiated argumentsTyped

end Xsh.Semantics.Connected.AuthenticatedMembership
