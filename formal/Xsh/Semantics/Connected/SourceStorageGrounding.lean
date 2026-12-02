import Xsh.Semantics.Connected.AuthenticatedSourceMembership
namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

mutual
  def blockStorage : List StatementNode → List (BindingKind × MonoType)
    | [] => []
    | .binding _ kind raw value :: rest => (kind, raw) :: nodeStorage value ++ blockStorage rest
    | .assignment _ value :: rest | .evaluated value :: rest | .returned value :: rest =>
      nodeStorage value ++ blockStorage rest
    | .conditional branches fallback :: rest => branchStorage branches ++ blockStorage fallback ++ blockStorage rest
  def branchStorage : List (Node × List StatementNode) → List (BindingKind × MonoType)
    | [] => []
    | (condition, body) :: rest => nodeStorage condition ++ blockStorage body ++ branchStorage rest
  def nodeStorage : Node → List (BindingKind × MonoType)
    | .integer _ | .boolean _ | .string _ | .read _ _ => []
    | .binary _ left right => nodeStorage left ++ nodeStorage right
    | .call target arguments => nodeStorage target ++ argumentStorage arguments
    | .record fields => fieldStorage fields
    | .field base _ | .propagate base _ | .requireValue _ _ base => nodeStorage base
    | .conditional branches otherwise => expressionBranchStorage branches ++ nodeStorage otherwise
    | .valueBlock _ body => blockStorage body
  def argumentStorage : List Node → List (BindingKind × MonoType)
    | [] => []
    | node :: rest => nodeStorage node ++ argumentStorage rest
  def fieldStorage : List (NameId × Node) → List (BindingKind × MonoType)
    | [] => []
    | (_, node) :: rest => nodeStorage node ++ fieldStorage rest
  def expressionBranchStorage : List (Node × Node) → List (BindingKind × MonoType)
    | [] => []
    | (condition, value) :: rest => nodeStorage condition ++ nodeStorage value ++ expressionBranchStorage rest
end

def StorageReady (runtime : Substitution) (items : List (BindingKind × MonoType)) : Prop :=
  ∀ item ∈ items, (item.1 = .immutable ∨ item.1 = .mutable) ∧ RuntimeClosed (substitute runtime item.2)

def checksStorageReady (runtime : Substitution) (items : List (BindingKind × MonoType)) : Bool :=
  items.all fun item => decide (item.1 = .immutable ∨ item.1 = .mutable) &&
    (monoRuntime (substitute runtime item.2)).isSome

theorem checks_storage_ready_iff (runtime : Substitution) (items : List (BindingKind × MonoType)) :
    checksStorageReady runtime items = true ↔ StorageReady runtime items := by
  simp [checksStorageReady, StorageReady, RuntimeClosed, List.all_eq_true, Bool.and_eq_true,
    Option.isSome_iff_exists]

theorem storage_ready_parts (runtime : Substitution) (first second : List (BindingKind × MonoType)) :
    StorageReady runtime (first ++ second) ↔ StorageReady runtime first ∧ StorageReady runtime second := by
  constructor
  · intro ready
    exact ⟨fun item member => ready item (List.mem_append_left _ member),
      fun item member => ready item (List.mem_append_right _ member)⟩
  · rintro ⟨left, right⟩ item member
    rcases List.mem_append.mp member with member | member
    · exact left item member
    · exact right item member

theorem storage_ready_cons (runtime : Substitution) (item : BindingKind × MonoType)
    (rest : List (BindingKind × MonoType)) :
    StorageReady runtime (item :: rest) ↔
      ((item.1 = .immutable ∨ item.1 = .mutable) ∧ RuntimeClosed (substitute runtime item.2)) ∧
        StorageReady runtime rest := by
  constructor
  · intro ready
    exact ⟨ready item (by simp), fun other member => ready other (by simp [member])⟩
  · rintro ⟨head, tail⟩ other member
    rcases List.mem_cons.mp member with same | later
    · simpa [same] using head
    · exact tail other later

theorem propagation_context_result (result failure : MonoType)
    (context : propagationContext result = some failure) : ∃ success, result = .result success failure := by
  cases result <;> simp [propagationContext] at context
  case result value error => exact ⟨value, by simp_all⟩

theorem typed_block_grounded_if_storage_ready (solution runtime extension : Substitution) (scope : Scope) (result : MonoType)
    (completion : Option MonoType) (nodes : List StatementNode)
    (typed : NodeBlockHasCompletion solution scope result completion nodes)
    (composes : solution = compose extension runtime)
    (closedSolution : ∀ raw, RuntimeClosed (substitute solution raw))
    (storageReady : StorageReady runtime (blockStorage nodes))
    (propagation : PropagationMatches (propagationContext result) solution (statementPropagationErrors nodes)) :
    GroundBlock solution runtime (fun _ => .ordinary) scope result completion nodes := by
  revert storageReady propagation
  apply NodeBlockHasCompletion.rec
    (motive_1 := fun context scope node ty _ => ∀ result, context = some result →
      StorageReady runtime (nodeStorage node) →
      PropagationMatches (propagationContext result) solution (propagationErrors node) →
      GroundNode solution runtime (fun _ => .ordinary) scope result node ty)
    (motive_2 := fun context scope nodes ty _ => ∀ result, context = some result →
      StorageReady runtime (argumentStorage nodes) →
      PropagationMatches (propagationContext result) solution (argumentErrors nodes) →
      GroundArguments solution runtime (fun _ => .ordinary) scope result nodes ty)
    (motive_3 := fun context scope fields types _ => ∀ result, context = some result →
      StorageReady runtime (fieldStorage fields) →
      PropagationMatches (propagationContext result) solution (recordErrors fields) →
      GroundFields solution runtime (fun _ => .ordinary) scope result fields types)
    (motive_4 := fun context scope branches ty _ => ∀ result, context = some result →
      StorageReady runtime (expressionBranchStorage branches) →
      PropagationMatches (propagationContext result) solution (branchErrors branches) →
      GroundBranches solution runtime (fun _ => .ordinary) scope result branches ty)
    (motive_5 := fun scope result completion nodes _ =>
      StorageReady runtime (blockStorage nodes) →
      PropagationMatches (propagationContext result) solution (statementPropagationErrors nodes) →
      GroundBlock solution runtime (fun _ => .ordinary) scope result completion nodes)
    (motive_6 := fun scope result completion branches _ =>
      StorageReady runtime (branchStorage branches) →
      PropagationMatches (propagationContext result) solution (statementBranchPropagationErrors branches) →
      GroundStatementBranches solution runtime (fun _ => .ordinary) scope result completion branches)
  all_goals try exact typed
  all_goals intros
  all_goals try simp_all [nodeStorage, argumentStorage, fieldStorage, expressionBranchStorage,
    blockStorage, branchStorage, storage_ready_parts, PropagationMatches, propagationErrors,
    argumentErrors, recordErrors, branchErrors, statementPropagationErrors, statementBranchPropagationErrors,
    List.mem_append]
  all_goals try solve | constructor <;> assumption
  all_goals try solve | constructor <;> grind
  case evaluatedTail =>
    rename_i nodeTyped accepts ih ready prop
    exact .evaluatedTail (ih prop) accepts
  case evaluatedNext =>
    rename_i nodeTyped tailTyped ihNode ihTail ready prop
    exact .evaluatedNext (ihNode (fun error member => prop error (Or.inl member)))
      (ihTail (fun error member => prop error (Or.inr member)))
  case assignment =>
    rename_i found mutable nodeTyped compatible tailTyped ihNode ihTail ready prop
    exact .assignment found mutable (ihNode (fun error member => prop error (Or.inl member))) compatible
      (ihTail (fun error member => prop error (Or.inr member)))
  case valueBlock =>
    rename_i raw bodyResult bodyTyped ih same ready prop
    obtain ⟨tag, closed⟩ := closedSolution raw
    exact .valueBlock (ih prop) closed
  case read =>
    rename_i raw requirements currentResult found notSchema keys sorts instantiated solved wellFormed sort same ready
    obtain ⟨tag, closed⟩ := closedSolution raw
    have typedRead : NodeHasTypeIn (compose extension runtime) (some currentResult) _ (.read _ _)
        (substitute (compose extension runtime) raw) :=
      .read found notSchema keys sorts instantiated solved wellFormed sort
    exact .read typedRead closed (by simp [ReadContract])
  case binary =>
    rename_i leftTyped rightTyped operation ihLeft ihRight same ready prop
    have leftGround := ihLeft (fun error member => prop error (Or.inl member))
    have rightGround := ihRight (fun error member => prop error (Or.inr member))
    cases operation <;> exact .binary leftGround rightGround (by constructor) rfl
  case call =>
    rename_i calleeTyped argsTyped ihC ihA same ready prop
    have callTyped := NodeHasTypeIn.call calleeTyped argsTyped
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ callTyped closedSolution
    exact .call (ihC (fun error member => prop error (Or.inl member)))
      (ihA (fun error member => prop error (Or.inr member))) closed
  case record =>
    rename_i fieldsTyped unique ih same ready prop
    have nodeTyped := NodeHasTypeIn.record fieldsTyped unique
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ nodeTyped closedSolution
    exact .record (ih prop) unique closed
  case field =>
    rename_i baseTyped found ih same ready prop
    have nodeTyped := NodeHasTypeIn.field baseTyped found
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ nodeTyped closedSolution
    exact .field (ih prop) found closed
  case conditional =>
    rename_i branchesTyped fallbackTyped ihBranches ihFallback same ready prop
    have nodeTyped := NodeHasTypeIn.conditional branchesTyped fallbackTyped
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ nodeTyped closedSolution
    exact .conditional (ihBranches (fun error member => prop error (Or.inl member)))
      (ihFallback (fun error member => prop error (Or.inr member))) closed
  case requireValue =>
    rename_i found kind quantified requirements shape wellFormed valueTyped ih same ready prop
    have nodeTyped := NodeHasTypeIn.requireValue found kind quantified requirements shape wellFormed valueTyped
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ nodeTyped closedSolution
    exact .requireValue nodeTyped (ih prop) closed
  case propagate =>
    rename_i valueTyped sameError ih same ready prop
    have nodeTyped := NodeHasTypeIn.propagate valueTyped rfl
    obtain ⟨tag, closed⟩ := node_type_closed _ _ _ _ _ nodeTyped closedSolution
    have resultShape := propagation_context_result _ _ prop.1
    exact .propagate (ih (fun error member => Option.some.inj (prop.1.symm.trans (prop.2 error member)))) rfl resultShape closed
  case binding =>
    rename_i initializerTyped compatible fresh tailTyped ihInit ihTail ready prop
    simp only [storage_ready_cons, storage_ready_parts] at ready
    obtain ⟨tag, runtimeClosed⟩ := ready.1.2
    have proofClosed := runtime_closed_storage_survives_extension extension runtime _ tag runtimeClosed
    exact .binding (ihInit ready.2.1 (fun error member => prop error (Or.inl member))) compatible
      proofClosed runtimeClosed ready.1.1 rfl fresh
      (ihTail ready.2.2 (fun error member => prop error (Or.inr member)))

theorem grounded_block_storage_ready (solution runtime : Substitution) (storage : BindingStorageMap)
    (scope : Scope) (result : MonoType) (completion : Option MonoType) (nodes : List StatementNode)
    (grounded : GroundBlock solution runtime storage scope result completion nodes) :
    StorageReady runtime (blockStorage nodes) := by
  apply GroundBlock.rec
    (motive_1 := fun _ _ node _ _ => StorageReady runtime (nodeStorage node))
    (motive_2 := fun _ _ nodes _ _ => StorageReady runtime (argumentStorage nodes))
    (motive_3 := fun _ _ fields _ _ => StorageReady runtime (fieldStorage fields))
    (motive_4 := fun _ _ branches _ _ => StorageReady runtime (expressionBranchStorage branches))
    (motive_5 := fun _ _ _ nodes _ => StorageReady runtime (blockStorage nodes))
    (motive_6 := fun _ _ _ branches _ => StorageReady runtime (branchStorage branches))
  all_goals try exact grounded
  all_goals intros
  all_goals try simp_all [nodeStorage, argumentStorage, fieldStorage, expressionBranchStorage,
    blockStorage, branchStorage, StorageReady, RuntimeClosed]
  all_goals try grind

theorem typed_block_grounding_iff_storage_ready (solution runtime extension : Substitution)
    (scope : Scope) (result : MonoType) (completion : Option MonoType) (nodes : List StatementNode)
    (typed : NodeBlockHasCompletion solution scope result completion nodes)
    (composes : solution = compose extension runtime)
    (closedSolution : ∀ raw, RuntimeClosed (substitute solution raw))
    (propagation : PropagationMatches (propagationContext result) solution (statementPropagationErrors nodes)) :
    GroundBlock solution runtime (fun _ => .ordinary) scope result completion nodes ↔
      StorageReady runtime (blockStorage nodes) := by
  constructor
  · exact grounded_block_storage_ready solution runtime (fun _ => .ordinary) scope result completion nodes
  · intro ready
    exact typed_block_grounded_if_storage_ready solution runtime extension scope result completion nodes typed composes
      closedSolution ready propagation

theorem built_scoped_entry_grounding_iff_checked_storage (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType)) (entry : Function)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    ∃ document parameters, facts.bodies[bodyIndex]? = some document ∧
      sourceParameterBindings unit document.body.parameters = some parameters ∧
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        let runtime := compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)
        GroundBlock (compose closeVariables runtime) runtime (fun _ => .ordinary) parameters
          (substitute runtime document.body.result) (some (substitute runtime document.body.result)) entry.body ↔
        checksStorageReady runtime (blockStorage entry.body) = true := by
  obtain ⟨document, parameters, docAt, paramsAt, instances⟩ :=
    built_scoped_entry_closed_proof_solution fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  refine ⟨document, parameters, docAt, paramsAt, ?_⟩
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  obtain ⟨solutionSorted, parametersTyped, bodyTyped, propagation, allClosed, nodeTypesClosed⟩ :=
    instances captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  exact (typed_block_grounding_iff_storage_ready _ _ closeVariables parameters _ _ _ bodyTyped rfl allClosed propagation).trans
    (checks_storage_ready_iff _ _).symm

theorem built_scoped_entry_certified_of_storage_ready (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (entry : Function) (state : Machine)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry)
    (ready : ∀ captured arguments runtimeParameters runtimeResult normalized,
      WellSorted captured →
      instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
      StorageReady (compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments))
        entry.elaboration)) (blockStorage entry.body)) :
    FunctionBodyCertified [] (fun _ => .ordinary) state entry := by
  apply built_scoped_entry_certified_of_grounded fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
    binderTypes fields inhabitant entry state built
  intro document parameters docAt paramsAt captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  obtain ⟨checkedDocument, checkedParameters, checkedDocAt, checkedParamsAt, allInstances⟩ :=
    built_scoped_entry_closed_proof_solution fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  rw [docAt] at checkedDocAt
  cases checkedDocAt
  rw [paramsAt] at checkedParamsAt
  cases checkedParamsAt
  obtain ⟨solutionSorted, parametersTyped, bodyTyped, propagation, allClosed, nodeTypesClosed⟩ :=
    allInstances captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  refine ⟨closeVariables, close_variables_sorted, ?_⟩
  exact typed_block_grounded_if_storage_ready _ _ closeVariables parameters _ _ _ bodyTyped rfl allClosed
    (ready captured arguments runtimeParameters runtimeResult normalized sorted instantiated) propagation

theorem built_scoped_entry_certified_iff_checked_storage (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (entry : Function) (state : Machine)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    FunctionBodyCertified [] (fun _ => .ordinary) state entry ↔
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        checksStorageReady (compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments))
          entry.elaboration)) (blockStorage entry.body) = true := by
  constructor
  · intro certified captured arguments runtimeParameters runtimeResult normalized sorted instantiated
    obtain ⟨extension, parameters, bodyResult, _, _, _, _, _, _, _, _, _, _, _, _, grounded, _, _, _, _⟩ :=
      certified captured arguments runtimeParameters runtimeResult normalized sorted instantiated
    exact (checks_storage_ready_iff _ _).mpr (grounded_block_storage_ready _ _ _ _ _ _ _ grounded)
  · intro checked
    apply built_scoped_entry_certified_of_storage_ready fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry state built
    intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
    exact (checks_storage_ready_iff _ _).mp (checked captured arguments runtimeParameters runtimeResult normalized sorted instantiated)

theorem scoped_source_storage_check_for_every_instance : ∃ principal,
    validateSourceScopedDecoded 128 scopedUnit scopedDocument scopedScopes 0 0 scopedFixtureNames
      scopedFixtureParameters [] (.variable scopedFixtureTypeVar) scopedFixtureOrdered [.bindLeft, .reflexive] 2
      scopedFixtureCandidate scopedFixtureBinders (fun _ => none) scopedFixtureInhabitant = .ok principal ∧
    ∀ captured arguments parameters result normalized,
      WellSorted captured →
      instantiateFunction captured scopedFixtureScheme arguments = some (parameters, result, normalized) →
      checksStorageReady (compose captured (compose
        (schemeSubstitution scopedFixtureScheme (witnessSubstitution arguments)) principal))
        (blockStorage scopedFixtureCandidate) = true := by
  obtain ⟨principal, accepted, fixed, instances⟩ := scoped_fixture_all_instances_typed
  refine ⟨principal, accepted, ?_⟩
  intro captured arguments parameters result normalized sorted instantiated
  obtain ⟨closed, typed⟩ := instances captured arguments parameters result normalized sorted instantiated
  have grounded := scoped_fixture_candidate_grounded _ result closed typed
  exact (checks_storage_ready_iff _ _).mpr (grounded_block_storage_ready _ _ _ _ _ _ _ grounded)

namespace AuthenticatedMembership

open Xsh.Syntax Xsh.Syntax.Foundation Xsh.Semantics.Environments Xsh.Core CoreBridge

theorem source_built_invocation_store_membership_of_checked_storage
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex callIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (derived : deriveSelectedInvocation unit facts scopes bodyIndex callIndex = some selected)
    (checked : ∀ captured arguments runtimeParameters runtimeResult normalized,
      WellSorted captured →
      instantiateFunction captured function.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
      checksStorageReady (compose captured (compose (schemeSubstitution function.scheme (witnessSubstitution arguments))
        function.elaboration)) (blockStorage function.body) = true) :
    admitSource sourceId source = .ok unit ∧
    ∀ final events, Execution (invocationMachine base selected function) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  apply source_built_invocation_store_membership base unit facts scopes fuel declaration bodyIndex callIndex ordered
    steps solvedCount binderTypes fields inhabitant function selected response sourceId source admitted built derived
  apply built_scoped_entry_certified_of_storage_ready fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
    binderTypes fields inhabitant function (invocationMachine base selected function) built
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  exact (checks_storage_ready_iff _ _).mp (checked captured arguments runtimeParameters runtimeResult normalized sorted instantiated)

end AuthenticatedMembership

end Xsh.Semantics.Connected
