import Xsh.Semantics.Connected.SourceStorageGrounding
namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected

theorem compatible_target_runtime_closed {expected actual : MonoType}
    (compatible : StoreCompatible expected actual) : RuntimeClosed actual → RuntimeClosed expected := by
  induction compatible using StoreCompatible.rec
    (motive_2 := fun expected actual _ => RuntimeClosed actual → RuntimeClosed expected) with
  | same ty => exact fun closed => closed
  | result value error ihValue ihError =>
    rintro ⟨tag, closed⟩
    simp [monoRuntime, Option.bind_eq_some_iff] at closed
    obtain ⟨actualValue, valueClosed, actualError, errorClosed, _⟩ := closed
    obtain ⟨expectedValue, expectedValueClosed⟩ := ihValue ⟨actualValue, valueClosed⟩
    obtain ⟨expectedError, expectedErrorClosed⟩ := ihError ⟨actualError, errorClosed⟩
    exact ⟨.result expectedValue expectedError, by simp [monoRuntime, expectedValueClosed, expectedErrorClosed]⟩
  | record row ih =>
    rintro ⟨tag, closed⟩
    simp [monoRuntime] at closed
    obtain ⟨actualRow, rowClosed, _⟩ := closed
    obtain ⟨expectedRow, expectedClosed⟩ := ih ⟨actualRow, rowClosed⟩
    exact ⟨.record expectedRow, by simp [monoRuntime, expectedClosed]⟩
  | @nominal identity expectedBaseType actualBaseType value ih =>
    rintro ⟨tag, closed⟩
    simp [monoRuntime] at closed
    obtain ⟨actualBase, baseClosed, _⟩ := closed
    obtain ⟨expectedBase, expectedClosed⟩ := ih ⟨actualBase, baseClosed⟩
    exact ⟨.nominal identity expectedBase, by simp [monoRuntime, expectedClosed]⟩
  | empty => exact ⟨.rowEmpty, rfl⟩
  | @field name expectedValueType expectedTailType actualRowType selectedType found value rest ihValue ihRest =>
    rename_i actualClosed
    obtain ⟨actualRow, rowClosed⟩ := actualClosed
    obtain ⟨selected, selectedClosed, _⟩ := runtime_field_occurs found actualRow rowClosed
    obtain ⟨expectedValue, valueClosed⟩ := ihValue ⟨selected, selectedClosed⟩
    obtain ⟨expectedTail, tailClosed⟩ := ihRest ⟨actualRow, rowClosed⟩
    exact ⟨.rowField name expectedValue expectedTail, by simp [monoRuntime, valueClosed, tailClosed]⟩

mutual
  def nodeHasReturn : Node → Bool
    | .integer _ | .boolean _ | .string _ | .read _ _ => false
    | .binary _ left right => nodeHasReturn left || nodeHasReturn right
    | .call target arguments => nodeHasReturn target || argumentsHaveReturn arguments
    | .record fields => fieldsHaveReturn fields
    | .field base _ | .propagate base _ | .requireValue _ _ base => nodeHasReturn base
    | .conditional branches otherwise => expressionBranchesHaveReturn branches || nodeHasReturn otherwise
    | .valueBlock _ body => blockHasReturn body
  def argumentsHaveReturn : List Node → Bool
    | [] => false
    | node :: rest => nodeHasReturn node || argumentsHaveReturn rest
  def fieldsHaveReturn : List (NameId × Node) → Bool
    | [] => false
    | (_, node) :: rest => nodeHasReturn node || fieldsHaveReturn rest
  def expressionBranchesHaveReturn : List (Node × Node) → Bool
    | [] => false
    | (condition, value) :: rest => nodeHasReturn condition || nodeHasReturn value || expressionBranchesHaveReturn rest
  def blockHasReturn : List StatementNode → Bool
    | [] => false
    | .returned _ :: _ => true
    | .binding _ _ _ value :: rest | .assignment _ value :: rest | .evaluated value :: rest =>
      nodeHasReturn value || blockHasReturn rest
    | .conditional branches fallback :: rest =>
      statementBranchesHaveReturn branches || blockHasReturn fallback || blockHasReturn rest
  def statementBranchesHaveReturn : List (Node × List StatementNode) → Bool
    | [] => false
    | (condition, body) :: rest => nodeHasReturn condition || blockHasReturn body || statementBranchesHaveReturn rest
end

def ScopeRuntimeClosed (solution : Substitution) (scope : Scope) : Prop :=
  ∀ binding ∈ scope, binding.scheme.quantified = [] ∧ binding.scheme.requirements = [] ∧
    RuntimeClosed (substitute solution binding.scheme.body)

theorem return_free_node_runtime_closed (solution : Substitution) (context : Option MonoType) (scope : Scope)
    (node : Node) (ty : MonoType) (typed : NodeHasTypeIn solution context scope node ty)
    (closedScope : ScopeRuntimeClosed solution scope) (noReturn : nodeHasReturn node = false) : RuntimeClosed ty := by
  revert closedScope noReturn
  apply NodeHasTypeIn.rec
    (motive_1 := fun _ scope node ty _ => ScopeRuntimeClosed solution scope → nodeHasReturn node = false → RuntimeClosed ty)
    (motive_2 := fun _ scope nodes ty _ => ScopeRuntimeClosed solution scope → argumentsHaveReturn nodes = false → RuntimeClosed ty)
    (motive_3 := fun _ scope fields types _ => ScopeRuntimeClosed solution scope → fieldsHaveReturn fields = false →
      ∀ item ∈ types, RuntimeClosed item.2)
    (motive_4 := fun _ _ _ _ _ => True)
    (motive_5 := fun scope _ completion nodes _ => ScopeRuntimeClosed solution scope → blockHasReturn nodes = false →
      ∀ ty, completion = some ty → RuntimeClosed ty)
    (motive_6 := fun _ _ _ _ _ => True)
  all_goals try exact typed
  all_goals intros
  all_goals try trivial
  all_goals try solve | simp [RuntimeClosed, monoRuntime]
  case read =>
    rename_i binding arguments raw requirements found notSchema keys sorts instantiated solved wellFormed sort closedScope noReturn
    obtain ⟨quantified, requirementsEmpty, bindingClosed⟩ := closedScope _ (List.mem_of_find?_eq_some found)
    have identityInstance : schemeSubstitution binding.scheme (witnessSubstitution arguments) = identity := by
      funext id
      simp [schemeSubstitution, quantified, identity]
    obtain ⟨actual, _⟩ := instantiated
    rw [identityInstance, substitute_identity] at actual
    rw [actual]
    exact bindingClosed
  case binary =>
    rename_i leftTyped rightTyped operation ihLeft ihRight closedScope noReturn
    cases operation <;> simp [RuntimeClosed, monoRuntime]
  case call =>
    rename_i calleeTyped argumentsTyped ihCallee ihArguments closedScope noReturn
    simp only [nodeHasReturn, Bool.or_eq_false_iff] at noReturn
    obtain ⟨tag, closed⟩ := ihCallee closedScope noReturn.1
    simp [monoRuntime, Option.bind_eq_some_iff] at closed
    obtain ⟨_, _, resultTag, resultClosed, _⟩ := closed
    exact ⟨resultTag, resultClosed⟩
  case record =>
    rename_i types fieldsTyped unique ih closedScope noReturn
    have fieldsClosed := ih closedScope (by simpa [nodeHasReturn] using noReturn)
    have allFields : ∀ item ∈ Xsh.Typing.Connected.canonicalFields types, RuntimeClosed item.2 := by
      intro item member
      exact fieldsClosed item ((canonical_fields_preserve_membership types).mem_iff.mp member)
    obtain ⟨tag, closed⟩ := runtime_row_closed (Xsh.Typing.Connected.canonicalFields types) allFields
    exact ⟨.record tag, by simp [monoRuntime, closed]⟩
  case field =>
    rename_i baseTyped found ih closedScope noReturn
    obtain ⟨tag, closed⟩ := ih closedScope (by simpa [nodeHasReturn] using noReturn)
    simp [monoRuntime] at closed
    obtain ⟨row, rowClosed, _⟩ := closed
    obtain ⟨resultTag, resultClosed, _⟩ := runtime_field_occurs found row rowClosed
    exact ⟨resultTag, resultClosed⟩
  case conditional =>
    rename_i branchesTyped fallbackTyped ihBranches ihFallback closedScope noReturn
    simp only [nodeHasReturn, Bool.or_eq_false_iff] at noReturn
    exact ihFallback closedScope noReturn.2
  case requireValue =>
    rename_i found kind quantified requirements shape wellFormed valueTyped ih closedScope noReturn
    obtain ⟨_, _, ⟨tag, closed⟩⟩ := closedScope _ (List.mem_of_find?_eq_some found)
    rw [shape] at closed
    simp [substitute, monoRuntime] at closed ⊢
    obtain ⟨row, rowClosed, _⟩ := closed
    simp [RuntimeClosed, monoRuntime, rowClosed]
  case propagate =>
    rename_i valueTyped errorEq ih closedScope noReturn
    obtain ⟨tag, closed⟩ := ih closedScope (by simpa [nodeHasReturn] using noReturn)
    simp [monoRuntime, Option.bind_eq_some_iff] at closed
    obtain ⟨resultTag, resultClosed, _, _, _⟩ := closed
    exact ⟨resultTag, resultClosed⟩
  case valueBlock =>
    rename_i bodyTyped ih closedScope noReturn
    exact ih closedScope (by simpa [nodeHasReturn] using noReturn) _ rfl
  case cons =>
    rename_i nodeTyped restTyped ihNode ihRest closedScope noReturn
    simp only [argumentsHaveReturn, Bool.or_eq_false_iff] at noReturn
    obtain ⟨first, firstClosed⟩ := ihNode closedScope noReturn.1
    obtain ⟨rest, restClosed⟩ := ihRest closedScope noReturn.2
    exact ⟨.argument first rest, by simp [monoRuntime, firstClosed, restClosed]⟩
  case cons =>
    rename_i nodeTyped restTyped ihNode ihRest closedScope noReturn item member
    simp only [fieldsHaveReturn, Bool.or_eq_false_iff] at noReturn
    rcases List.mem_cons.mp member with same | later
    · cases same
      exact ihNode closedScope noReturn.1
    · exact ihRest closedScope noReturn.2 item later
  case nil =>
    rename_i accepts closedScope noReturn actual same
    rw [same] at accepts
    simp [CompletionAccepts] at accepts
    subst actual
    exact ⟨.unit, rfl⟩
  case binding =>
    rename_i currentScope bodyResult completion name binder kind raw initializer rest valueType
      initializerTyped compatible fresh tailTyped ihInitializer ihTail closedScope noReturn actual same
    simp only [blockHasReturn, Bool.or_eq_false_iff] at noReturn
    have valueClosed := ihInitializer closedScope noReturn.1
    have storageClosed := compatible_target_runtime_closed compatible valueClosed
    have extendedScope : ScopeRuntimeClosed solution (⟨name, binder, kind, ⟨[], raw, []⟩⟩ :: currentScope) := by
      simp only [ScopeRuntimeClosed, List.mem_cons]
      intro binding member
      rcases member with rfl | later
      · exact ⟨rfl, rfl, storageClosed⟩
      · exact closedScope binding later
    exact ihTail extendedScope noReturn.2 actual same
  case assignment =>
    rename_i found mutable valueTyped compatible restTyped ihValue ihRest closedScope noReturn actual same
    simp only [blockHasReturn, Bool.or_eq_false_iff] at noReturn
    exact ihRest closedScope noReturn.2 actual same
  case evaluatedTail =>
    rename_i valueTyped accepts ih closedScope noReturn actual same
    rw [same] at accepts
    simp only [CompletionAccepts, Option.some_ne_none, false_or, Option.some.injEq] at accepts
    subst actual
    exact ih closedScope (by simpa [blockHasReturn] using noReturn)
  case evaluatedNext =>
    rename_i valueTyped restTyped ihValue ihRest closedScope noReturn actual same
    simp only [blockHasReturn, Bool.or_eq_false_iff] at noReturn
    exact ihRest closedScope noReturn.2 actual same
  case conditionalTail =>
    rename_i branchesTyped fallbackTyped ihBranches ihFallback closedScope noReturn actual same
    simp [blockHasReturn] at noReturn
    exact ihFallback closedScope noReturn.2 actual same
  case conditionalNext =>
    rename_i branchesTyped fallbackTyped restTyped ihBranches ihFallback ihRest closedScope noReturn actual same
    simp only [blockHasReturn, Bool.or_eq_false_iff] at noReturn
    exact ihRest closedScope noReturn.2 actual same

mutual
  def nodeInitializersSafe : Node → Bool
    | .integer _ | .boolean _ | .string _ | .read _ _ => true
    | .binary _ left right => nodeInitializersSafe left && nodeInitializersSafe right
    | .call target arguments => nodeInitializersSafe target && argumentsInitializersSafe arguments
    | .record fields => fieldsInitializersSafe fields
    | .field base _ | .propagate base _ | .requireValue _ _ base => nodeInitializersSafe base
    | .conditional branches otherwise => expressionBranchesInitializersSafe branches && nodeInitializersSafe otherwise
    | .valueBlock _ body => blockInitializersSafe body
  def argumentsInitializersSafe : List Node → Bool
    | [] => true
    | node :: rest => nodeInitializersSafe node && argumentsInitializersSafe rest
  def fieldsInitializersSafe : List (NameId × Node) → Bool
    | [] => true
    | (_, node) :: rest => nodeInitializersSafe node && fieldsInitializersSafe rest
  def expressionBranchesInitializersSafe : List (Node × Node) → Bool
    | [] => true
    | (condition, value) :: rest => nodeInitializersSafe condition && nodeInitializersSafe value && expressionBranchesInitializersSafe rest
  def blockInitializersSafe : List StatementNode → Bool
    | [] => true
    | .binding _ kind _ value :: rest =>
      decide (kind = .immutable ∨ kind = .mutable) && !nodeHasReturn value &&
        nodeInitializersSafe value && blockInitializersSafe rest
    | .assignment _ value :: rest | .evaluated value :: rest | .returned value :: rest =>
      nodeInitializersSafe value && blockInitializersSafe rest
    | .conditional branches fallback :: rest =>
      statementBranchesInitializersSafe branches && blockInitializersSafe fallback && blockInitializersSafe rest
  def statementBranchesInitializersSafe : List (Node × List StatementNode) → Bool
    | [] => true
    | (condition, body) :: rest => nodeInitializersSafe condition && blockInitializersSafe body && statementBranchesInitializersSafe rest
end

theorem typed_safe_block_storage_ready (solution : Substitution) (scope : Scope) (result : MonoType)
    (completion : Option MonoType) (nodes : List StatementNode)
    (typed : NodeBlockHasCompletion solution scope result completion nodes)
    (closedScope : ScopeRuntimeClosed solution scope) (safe : blockInitializersSafe nodes = true) :
    StorageReady solution (blockStorage nodes) := by
  revert closedScope safe
  apply NodeBlockHasCompletion.rec
    (motive_1 := fun _ scope node ty proof => ScopeRuntimeClosed solution scope → nodeInitializersSafe node = true →
      StorageReady solution (nodeStorage node))
    (motive_2 := fun _ scope nodes ty proof => ScopeRuntimeClosed solution scope → argumentsInitializersSafe nodes = true →
      StorageReady solution (argumentStorage nodes))
    (motive_3 := fun _ scope fields types proof => ScopeRuntimeClosed solution scope → fieldsInitializersSafe fields = true →
      StorageReady solution (fieldStorage fields))
    (motive_4 := fun _ scope branches ty proof => ScopeRuntimeClosed solution scope → expressionBranchesInitializersSafe branches = true →
      StorageReady solution (expressionBranchStorage branches))
    (motive_5 := fun scope result completion nodes proof => ScopeRuntimeClosed solution scope → blockInitializersSafe nodes = true →
      StorageReady solution (blockStorage nodes))
    (motive_6 := fun scope result completion branches proof => ScopeRuntimeClosed solution scope → statementBranchesInitializersSafe branches = true →
      StorageReady solution (branchStorage branches))
  all_goals try exact typed
  all_goals intros
  all_goals try simp_all [nodeInitializersSafe, argumentsInitializersSafe, fieldsInitializersSafe,
    expressionBranchesInitializersSafe, blockInitializersSafe, statementBranchesInitializersSafe,
    nodeStorage, argumentStorage, fieldStorage, expressionBranchStorage, blockStorage, branchStorage,
    StorageReady, RuntimeClosed, Bool.and_eq_true]
  all_goals try grind
  case binding =>
    rename_i currentScope bodyResult completion name binder kind raw initializer rest valueType
      initializerTyped compatible fresh tailTyped ihInitializer ihTail closedScope safe
    have valueClosed := return_free_node_runtime_closed solution _ currentScope initializer valueType
      initializerTyped closedScope safe.1.1.2
    have storageClosed := compatible_target_runtime_closed compatible valueClosed
    have extendedScope : ScopeRuntimeClosed solution (⟨name, binder, kind, ⟨[], raw, []⟩⟩ :: currentScope) := by
      simp only [ScopeRuntimeClosed, List.mem_cons]
      intro binding member
      rcases member with rfl | later
      · exact ⟨rfl, rfl, storageClosed⟩
      · exact closedScope binding later
    refine ⟨storageClosed, ?_⟩
    intro otherKind otherRaw member
    rcases member with left | right
    · exact ihInitializer otherKind otherRaw left
    · exact ihTail extendedScope otherKind otherRaw right

theorem parameter_types_scope_runtime_closed (solution : Substitution) (parameters : Scope) (runtime : RuntimeType)
    (typed : ParameterTypesTyped solution parameters runtime) : ScopeRuntimeClosed solution parameters := by
  intro binding member
  obtain ⟨raw, tag, kind, scheme, closed⟩ := typed_parameter_binding_closed solution parameters runtime typed binding member
  rw [scheme]
  exact ⟨rfl, rfl, ⟨tag, closed⟩⟩

theorem built_scoped_entry_certified_if_initializers_safe (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (entry : Function) (state : Machine)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry)
    (safe : blockInitializersSafe entry.body = true) :
    FunctionBodyCertified [] (fun _ => .ordinary) state entry := by
  apply built_scoped_entry_certified_of_storage_ready fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
    binderTypes fields inhabitant entry state built
  obtain ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, parameterUnique, bodyUnique, instances⟩ :=
    built_scoped_entry_runtime_signature fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  obtain ⟨runtimeSorted, parametersTyped, resultClosed, bodyTyped, propagation, readsGrounded⟩ :=
    instances captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  exact typed_safe_block_storage_ready _ parameters _ _ _ bodyTyped
    (parameter_types_scope_runtime_closed _ parameters runtimeParameters parametersTyped) safe

theorem scoped_source_initializers_safe : blockInitializersSafe scopedFixtureCandidate = true := by
  rw [scoped_fixture_generated_nodes]
  decide +kernel

namespace AuthenticatedMembership
open Xsh.Syntax Xsh.Syntax.Foundation Xsh.Semantics.Environments Xsh.Core CoreBridge

theorem source_built_invocation_store_membership_of_safe_initializers
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex callIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (derived : deriveSelectedInvocation unit facts scopes bodyIndex callIndex = some selected)
    (safe : blockInitializersSafe function.body = true) :
    admitSource sourceId source = .ok unit ∧
    ∀ final events, Execution (invocationMachine base selected function) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  apply source_built_invocation_store_membership base unit facts scopes fuel declaration bodyIndex callIndex ordered
    steps solvedCount binderTypes fields inhabitant function selected response sourceId source admitted built derived
  exact built_scoped_entry_certified_if_initializers_safe fuel unit facts scopes declaration bodyIndex ordered steps
    solvedCount binderTypes fields inhabitant function (invocationMachine base selected function) built safe

end AuthenticatedMembership

end Xsh.Semantics.Connected
