import Xsh.Semantics.Connected.SourceTableConstruction
import Xsh.Conformance.Connected.ActualFacts
import Xsh.Semantics.Connected.SafetyDerivedInvocationFixture
namespace Xsh.Semantics.Connected.AuthenticatedMembership
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments Xsh.Core CoreBridge

def buildCompleteSourceTableEntries (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable) :
    Except ValidationError (List (DeclarationId × Function)) := do
  if checksSourceFunctions unit facts.functions &&
      decide (plans.map SourceTablePlan.bodyIndex = List.range facts.bodies.length) then pure () else throw .mismatch
  let entries ← buildSourceTableEntries unit facts scopes plans
  if decide ((entries.map Prod.fst).Nodup) && entries.all (fun entry => (builtins entry.1).isNone) then
    pure entries
  else throw .mismatch

theorem complete_table_checks (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (entries : List (DeclarationId × Function))
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries) :
    checksSourceFunctions unit facts.functions = true ∧
    plans.map SourceTablePlan.bodyIndex = List.range facts.bodies.length ∧
    buildSourceTableEntries unit facts scopes plans = .ok entries ∧
    (entries.map Prod.fst).Nodup ∧
    (∀ declaration function, (declaration, function) ∈ entries → builtins declaration = none) := by
  unfold buildCompleteSourceTableEntries at built
  split at built <;> simp [except_bind_ok, pure, Except.pure, throwThe, MonadExceptOf.throw,
    Bind.bind, Except.bind] at built
  rename_i checks
  have conditions : checksSourceFunctions unit facts.functions = true ∧ plans.map SourceTablePlan.bodyIndex = List.range facts.bodies.length := by simpa using checks
  have order := conditions.2
  cases output : buildSourceTableEntries unit facts scopes plans with
  | error error => simp [output] at built
  | ok candidate =>
    simp [output] at built
    split at built <;> simp [throwThe, MonadExceptOf.throw] at built
    rename_i valid
    subst candidate
    have candidateFacts : (entries.map Prod.fst).Nodup ∧ entries.all (fun entry => (builtins entry.1).isNone) = true := by simpa using valid
    refine ⟨conditions.1, order, rfl, candidateFacts.1, ?_⟩
    intro declaration function member
    have noBuiltin := (List.all_eq_true.mp candidateFacts.2) (declaration, function) member
    simpa using noBuiltin

theorem source_table_plan_present (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function))
    (built : buildSourceTableEntries unit facts scopes plans = .ok entries)
    (plan : SourceTablePlan) (member : plan ∈ plans) :
    ∃ declaration function, (declaration, function) ∈ entries ∧
      buildSourceTableEntry unit facts scopes plan = .ok (declaration, function) := by
  induction plans generalizing entries with
  | nil => simp at member
  | cons first rest ih =>
    simp [buildSourceTableEntries, except_bind_ok, pure, Except.pure] at built
    obtain ⟨firstDeclaration, firstFunction, firstBuilt, following, remaining, same⟩ := built
    rw [← same]
    simp only [List.mem_cons] at member
    rcases member with samePlan | later
    · subst first
      exact ⟨firstDeclaration, firstFunction, by simp, firstBuilt⟩
    · obtain ⟨declaration, function, inFollowing, checked⟩ := ih following remaining later
      exact ⟨declaration, function, by simp [inFollowing], checked⟩

theorem lookup_of_unique_member (entries : List (DeclarationId × Function))
    (unique : (entries.map Prod.fst).Nodup) (declaration : DeclarationId) (function : Function)
    (member : (declaration, function) ∈ entries) : entries.lookup declaration = some function := by
  induction entries with
  | nil => simp at member
  | cons head rest ih =>
    rcases head with ⟨firstDeclaration, firstFunction⟩
    simp only [List.map_cons, List.nodup_cons] at unique
    simp only [List.mem_cons] at member
    rcases member with same | later
    · cases same; simp
    · have different : declaration ≠ firstDeclaration := by
        intro same
        subst firstDeclaration
        apply unique.1
        exact List.mem_map.mpr ⟨(declaration, function), later, rfl⟩
      have neq : (declaration == firstDeclaration) = false := beq_eq_false_iff_ne.mpr different
      simp [List.lookup_cons, neq, ih unique.2 later]

theorem complete_table_covers_body (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (entries : List (DeclarationId × Function))
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries)
    (index : Nat) (body : ScopedBodyDocument) (bodyAt : facts.bodies[index]? = some body) :
    ∃ plan declaration function target source, plan ∈ plans ∧ plan.bodyIndex = index ∧
      sourceTable entries builtins declaration = some (.function function) ∧
      facts.functions[plan.targetIndex]? = some target ∧
      unit.declarations[plan.declaration]? = some (.function source) ∧
      targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
      BinderId.decode? target.definition = some declaration.binder ∧
      buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
        plan.solvedCount plan.binderTypes plan.fields plan.inhabitant = .ok function := by
  obtain ⟨checks, order, entriesBuilt, unique, noConflict⟩ := complete_table_checks unit facts scopes plans builtins entries built
  have within : index < facts.bodies.length := by
    obtain ⟨bound, same⟩ := List.getElem?_eq_some_iff.mp bodyAt
    exact bound
  have indexPresent : index ∈ plans.map SourceTablePlan.bodyIndex := by
    rw [order]
    exact List.mem_range.mpr within
  obtain ⟨plan, planMember, sameIndex⟩ := List.mem_map.mp indexPresent
  obtain ⟨declaration, function, entryMember, entryBuilt⟩ :=
    source_table_plan_present unit facts scopes plans entries entriesBuilt plan planMember
  obtain ⟨target, source, targetAt, sourceAt, identity, decoded, checked⟩ :=
    built_source_table_entry_sound unit facts scopes plan declaration function entryBuilt
  have looked := lookup_of_unique_member entries unique declaration function entryMember
  refine ⟨plan, declaration, function, target, source, planMember, sameIndex, ?_, targetAt, sourceAt, identity, decoded, checked⟩
  simp [sourceTable, looked]

theorem complete_table_rejects_noncanonical_plans (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (noncanonical : plans.map SourceTablePlan.bodyIndex ≠ List.range facts.bodies.length) :
    ∀ entries, buildCompleteSourceTableEntries unit facts scopes plans builtins ≠ .ok entries := by
  intro entries built
  exact noncanonical (complete_table_checks unit facts scopes plans builtins entries built).2.1

theorem complete_table_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function)) (builtins : FunctionTable)
    (function : Function) (selected : SelectedInvocation) (arguments : List Value)
    (normalized : List (Variable × MonoType)) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries)
    (builtinOnly : ∀ declaration function, builtins declaration ≠ some (.function function))
    (found : entries.lookup selected.declaration = some function)
    (instantiated : instantiateFunction identity function.scheme selected.typeArguments =
      some (selected.parameters, selected.result, normalized))
    (argumentsTyped : RuntimeArguments (sourceTable entries builtins) arguments selected.parameters) :
    ∀ final events, Execution (invocationMachineWithTable base selected (sourceTable entries builtins) arguments) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  have entriesBuilt := (complete_table_checks unit facts scopes plans builtins entries built).2.2.1
  exact admitted_constructed_table_invocation_store_membership base unit facts scopes plans entries builtins function
    selected arguments normalized response sourceId source admitted entriesBuilt builtinOnly found instantiated argumentsTyped

/-- The Rust-backed projection document has two declaration targets but only
one exported generic body; the second target is therefore not a generic row. -/
theorem projection_export_omits_monomorphic_body :
    projectionFacts.functions.length = 2 ∧ projectionFacts.bodies.length = 1 ∧
    projectionFacts.functions[1]?.map FunctionTarget.body = some ⟨0, 63, 39⟩ ∧
    projectionFacts.bodies.all (fun body => decide (body.site ≠ ⟨0, 63, 39⟩)) = true := by
  decide +kernel

theorem validated_body_has_source_site (fuel : Nat) (unit : SourceUnit) (source : SourceFunction)
    (variables : VariableResolver) (names : TypeNames) (parameters globals : List Binding) (result : MonoType)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat) (candidate : List StatementNode)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (document : ScopedBodyDocument) (principal : Substitution)
    (accepted : validateScopedBodyFacts fuel unit source variables names parameters globals result ordered steps
      solvedCount candidate binderTypes fields inhabitant document = .ok principal) :
    document.body.site = source.bodySite := by
  by_cases same : document.body.site = source.bodySite
  · exact same
  · have different := same
    have rejected : (decide (document.body.site = source.bodySite) && decide (document.body.kind = .pure) &&
      decide (source.kind = .pure) && decide (document.body.explicitReturn = source.result.isSome)) = false := by
      simp [different]
    cases empty : globals.isEmpty <;>
      simp [validateScopedBodyFacts, empty, rejected, except_bind_ok, exists_require_ok] at accepted

theorem built_scoped_entry_body_site (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plan : SourceTablePlan) (source : SourceFunction)
    (body : ScopedBodyDocument) (function : Function)
    (sourceAt : unit.declarations[plan.declaration]? = some (.function source))
    (bodyAt : facts.bodies[plan.bodyIndex]? = some body)
    (built : buildScopedEntry plan.fuel unit facts scopes plan.declaration plan.bodyIndex plan.ordered plan.steps
      plan.solvedCount plan.binderTypes plan.fields plan.inhabitant = .ok function) :
    body.body.site = source.bodySite := by
  unfold buildScopedEntry at built
  simp only [bodyAt] at built
  cases namesAt : sourceTypeNames unit with
  | none => simp [namesAt] at built
  | some names =>
    cases paramsAt : sourceParameterBindings unit body.body.parameters with
    | none => simp [namesAt, paramsAt] at built
    | some parameters =>
      cases schemeAt : schemeFromScopedBody (scopedVariableResolver scopes) body with
      | none => simp [namesAt, paramsAt, schemeAt] at built
      | some scheme =>
        simp only [namesAt, paramsAt, schemeAt, except_bind_ok] at built
        obtain ⟨nodes, generated, principal, accepted, final⟩ := built
        obtain ⟨checkedSource, checkedBody, checkedSourceAt, checkedBodyAt, bodyAccepted⟩ :=
          validated_scoped_document_has_body plan.fuel unit facts scopes plan.declaration plan.bodyIndex names parameters []
            body.body.result plan.ordered plan.steps plan.solvedCount nodes plan.binderTypes plan.fields plan.inhabitant principal accepted
        rw [sourceAt] at checkedSourceAt
        cases checkedSourceAt
        rw [bodyAt] at checkedBodyAt
        cases checkedBodyAt
        exact validated_body_has_source_site _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ bodyAccepted

theorem complete_table_body_identity (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (entries : List (DeclarationId × Function))
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries)
    (index : Nat) (body : ScopedBodyDocument) (bodyAt : facts.bodies[index]? = some body) :
    ∃ plan declaration function target source, plan ∈ plans ∧ plan.bodyIndex = index ∧
      sourceTable entries builtins declaration = some (.function function) ∧
      facts.functions[plan.targetIndex]? = some target ∧
      unit.declarations[plan.declaration]? = some (.function source) ∧
      targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
      target.body = body.body.site ∧ BinderId.decode? target.definition = some declaration.binder := by
  obtain ⟨plan, declaration, function, target, source, inPlans, sameIndex, present, targetAt, sourceAt,
    identity, decoded, checked⟩ := complete_table_covers_body unit facts scopes plans builtins entries built index body bodyAt
  have bodyAtPlan : facts.bodies[plan.bodyIndex]? = some body := by simpa [sameIndex] using bodyAt
  have bodySite := built_scoped_entry_body_site unit facts scopes plan source body function sourceAt bodyAtPlan checked
  have targetSite : target.body = source.bodySite := by
    simp [targetSourceIdentity, Option.bind_eq_some_iff] at identity
    obtain ⟨_, _, _, _, site⟩ := identity
    exact site
  exact ⟨plan, declaration, function, target, source, inPlans, sameIndex, present, targetAt, sourceAt,
    identity, by rw [targetSite, ← bodySite], decoded⟩

theorem source_table_entries_length (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan)
    (entries : List (DeclarationId × Function))
    (built : buildSourceTableEntries unit facts scopes plans = .ok entries) : entries.length = plans.length := by
  induction plans generalizing entries with
  | nil => simp [buildSourceTableEntries] at built; subst entries; rfl
  | cons plan rest ih =>
    simp [buildSourceTableEntries, except_bind_ok, pure, Except.pure] at built
    obtain ⟨firstDeclaration, firstFunction, first, following, remaining, same⟩ := built
    rw [← same]
    simp [ih following remaining]

theorem complete_table_exact_count (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (entries : List (DeclarationId × Function))
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries) :
    entries.length = facts.bodies.length ∧ (plans.map SourceTablePlan.bodyIndex).Nodup ∧
      (entries.map Prod.fst).Nodup := by
  obtain ⟨_, order, entriesBuilt, unique, _⟩ := complete_table_checks unit facts scopes plans builtins entries built
  have planLength : plans.length = facts.bodies.length := by
    have lengths := congrArg List.length order
    simpa using lengths
  refine ⟨(source_table_entries_length unit facts scopes plans entries entriesBuilt).trans planLength, ?_, unique⟩
  rw [order]
  exact List.nodup_range

def scopedCompletePlan : SourceTablePlan :=
  ⟨0, 0, 0, 128, scopedFixtureOrdered, [.bindLeft, .reflexive], 2, scopedFixtureBinders,
    (fun _ => none), scopedFixtureInhabitant⟩

theorem actual_scoped_artifact_has_complete_table :
    ∃ principal, buildCompleteSourceTableEntries scopedUnit scopedDocument scopedScopes [scopedCompletePlan]
      (fun _ => none) = .ok [(⟨scopedFixtureInput⟩, scopedFixtureFunction principal)] := by
  obtain ⟨principal, accepted⟩ := scoped_fixture_accepted
  have builtEntry := scoped_function_entry_is_derived principal accepted
  refine ⟨principal, ?_⟩
  have checks : checksSourceFunctions scopedUnit scopedDocument.functions = true := by decide +kernel
  have identity : targetSourceIdentity scopedUnit scopedTarget = some (scopedFunction.name, scopedFunction.bodySite) := by
    decide +kernel
  have binder : BinderId.decode? scopedTarget.definition = some scopedFixtureInput := by decide +kernel
  have entry : buildSourceTableEntry scopedUnit scopedDocument scopedScopes scopedCompletePlan =
      .ok (⟨scopedFixtureInput⟩, scopedFixtureFunction principal) := by
    simp only [buildSourceTableEntry, scopedCompletePlan]
    change (if targetSourceIdentity scopedUnit scopedTarget = some (scopedFunction.name, scopedFunction.bodySite) then
      (do let function ← buildScopedEntry 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureOrdered
            [.bindLeft, .reflexive] 2 scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant
          pure ((⟨scopedFixtureInput⟩ : DeclarationId), function)) else _) = _
    simp [identity, builtEntry, Bind.bind, Except.bind, pure, Except.pure]
  have order : [scopedCompletePlan].map SourceTablePlan.bodyIndex = List.range scopedDocument.bodies.length := by
    decide +kernel
  simp only [buildCompleteSourceTableEntries, checks, order, decide_true, Bool.true_and, ite_true,
    Bind.bind, Except.bind, buildSourceTableEntries, entry]
  rfl

theorem complete_table_exact_coverage (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (plans : List SourceTablePlan) (builtins : FunctionTable)
    (entries : List (DeclarationId × Function))
    (built : buildCompleteSourceTableEntries unit facts scopes plans builtins = .ok entries) :
    entries.length = facts.bodies.length ∧ (plans.map SourceTablePlan.bodyIndex).Nodup ∧
    (entries.map Prod.fst).Nodup ∧
    (∀ declaration function, (declaration, function) ∈ entries → builtins declaration = none) ∧
    (∀ index body, facts.bodies[index]? = some body →
      ∃ plan declaration function target source, plan ∈ plans ∧ plan.bodyIndex = index ∧
        sourceTable entries builtins declaration = some (.function function) ∧
        facts.functions[plan.targetIndex]? = some target ∧
        unit.declarations[plan.declaration]? = some (.function source) ∧
        targetSourceIdentity unit target = some (source.name, source.bodySite) ∧
        target.body = body.body.site ∧ BinderId.decode? target.definition = some declaration.binder) := by
  obtain ⟨count, uniquePlans, uniqueEntries⟩ := complete_table_exact_count unit facts scopes plans builtins entries built
  exact ⟨count, uniquePlans, uniqueEntries, (complete_table_checks unit facts scopes plans builtins entries built).2.2.2.2,
    complete_table_body_identity unit facts scopes plans builtins entries built⟩

end Xsh.Semantics.Connected.AuthenticatedMembership
