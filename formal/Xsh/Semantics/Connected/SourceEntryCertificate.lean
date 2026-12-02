import Xsh.Semantics.Connected.SafetyDerivedInvocation
import Xsh.Semantics.Connected.StoreRuntime

namespace Xsh.Semantics.Connected

open Xsh.Foundation Xsh.Syntax Xsh.Typing.Connected Xsh.Conformance.Connected

def BindersDisjoint (scope : Scope) (binders : List BinderId) : Prop :=
  ∀ binding ∈ scope, binding.binder ∉ binders

theorem typed_block_binders_disjoint (solution : Substitution) (scope : Scope) (result : MonoType)
    (completion : Option MonoType) (nodes : List StatementNode)
    (typed : NodeBlockHasCompletion solution scope result completion nodes) :
    BindersDisjoint scope (declaredBinders nodes) := by
  apply NodeBlockHasCompletion.rec
    (motive_1 := fun _ scope node _ _ => BindersDisjoint scope (nodeDeclaredBinders node))
    (motive_2 := fun _ scope nodes _ _ => BindersDisjoint scope (argumentBinders nodes))
    (motive_3 := fun _ scope fields _ _ => BindersDisjoint scope (fieldBinders fields))
    (motive_4 := fun _ scope branches _ _ => BindersDisjoint scope (expressionBranchBinders branches))
    (motive_5 := fun scope _ _ nodes _ => BindersDisjoint scope (declaredBinders nodes))
    (motive_6 := fun scope _ _ branches _ => BindersDisjoint scope (branchBinders branches))
  all_goals try exact typed
  all_goals intros
  all_goals simp_all [BindersDisjoint, declaredBinders, nodeDeclaredBinders, argumentBinders, fieldBinders,
    expressionBranchBinders, branchBinders, List.mem_append]

theorem instantiated_scheme_solution_sorted (captured : Substitution) (scheme : Scheme)
    (arguments : List (Variable × MonoType)) (parameters result : RuntimeType)
    (normalized : List (Variable × MonoType))
    (capturedSorted : WellSorted captured)
    (instantiated : instantiateFunction captured scheme arguments = some (parameters, result, normalized)) :
    WellSorted (compose captured (schemeSubstitution scheme (witnessSubstitution arguments))) := by
  have valid : instantiationSortsValid captured arguments = true := by
    unfold instantiateFunction at instantiated
    split at instantiated <;> simp_all
  clear instantiated
  intro id
  by_cases quantified : id ∈ scheme.quantified
  · have argumentSorted : WellFormed (substitute captured (witnessSubstitution arguments id)) ∧
        typeSort (substitute captured (witnessSubstitution arguments id)) = id.kind.sort := by
      induction arguments with
      | nil => simpa [witnessSubstitution, substitute] using capturedSorted id
      | cons head rest ih =>
        obtain ⟨key, ty⟩ := head
        have parts : (checksWellFormed (substitute captured ty) &&
            decide (typeSort (substitute captured ty) = key.kind.sort)) = true ∧
            instantiationSortsValid captured rest = true := by
          simpa [instantiationSortsValid] using valid
        by_cases same : key = id
        · subst key
          simpa [witnessSubstitution, List.lookup, checks_well_formed_iff] using parts.1
        · have different : (id == key) = false := beq_eq_false_iff_ne.mpr (Ne.symm same)
          simpa [witnessSubstitution, List.lookup, different] using ih parts.2
    simpa [compose, schemeSubstitution, quantified] using argumentSorted
  · simpa [compose, schemeSubstitution, quantified, substitute] using capturedSorted id

theorem instantiated_scheme_solution_solves (captured : Substitution) (scheme : Scheme)
    (arguments : List (Variable × MonoType)) (parameters result : RuntimeType)
    (normalized : List (Variable × MonoType))
    (instantiated : instantiateFunction captured scheme arguments = some (parameters, result, normalized)) :
    Solves scheme.requirements (compose captured (schemeSubstitution scheme (witnessSubstitution arguments))) := by
  have checked : checksConstraints captured (scheme.requirements.map
      (mapConstraint (schemeSubstitution scheme (witnessSubstitution arguments)))) = true := by
    unfold instantiateFunction at instantiated
    split at instantiated <;> simp_all
  exact (solves_mapped _ _ _).mp ((checks_constraints_iff _ _).mp checked)

theorem checked_function_structure (fuel : Nat) (names : TypeNames)
    (parameters globals : List Binding) (result : MonoType) (body : List Statement)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat) (scheme : Scheme)
    (candidate : List StatementNode) (binderTypes : BinderTypes) (fields : FieldResults)
    (inhabitant : List (Variable × MonoType)) (principal : Substitution)
    (accepted : validateQualifiedFunction fuel names parameters globals result body ordered steps solvedCount
      scheme candidate binderTypes fields inhabitant = .ok principal) :
    parameterDeclarationsValid parameters globals = true ∧
      WellSorted principal ∧
      scheme.body = substitute principal (.function (parameterTypes parameters) result) ∧
      (declaredBinders candidate).Nodup ∧
      PropagationMatches (propagationContext (substitute principal result)) principal (blockPropagationErrors candidate) := by
  cases complete : guaranteesFunctionResult candidate with
  | false =>
    cases supported : supportedStatementTails true candidate <;>
      simp [validateQualifiedFunction, except_bind_ok, except_map_ok, exists_require_ok, complete, supported] at accepted
  | true =>
    cases supported : supportedStatementTails true candidate with
    | false =>
      simp [validateQualifiedFunction, except_bind_ok, except_map_ok, exists_require_ok, supported, complete] at accepted
    | true =>
      simp [validateQualifiedFunction, except_bind_ok, except_map_ok, exists_require_ok, supported, complete,
        Bool.and_eq_true, checks_constraints_iff] at accepted
      obtain ⟨_, chosen, found, unique, propagation, _, same⟩ := accepted
      subst chosen
      have valid : parameterDeclarationsValid parameters globals = true := by
        cases valid : parameterDeclarationsValid parameters globals with
        | false => simp [validateGeneratedFunctionScheme, valid, except_bind_ok] at found
        | true => rfl
      obtain ⟨_, _, _, qualified⟩ := generated_function_scheme_is_principal fuel names parameters globals result body
        ordered steps solvedCount scheme principal found
      exact ⟨valid, qualified.1.1, qualified.2.1, unique, (checks_propagation_errors_iff _ _ _).mp propagation⟩

theorem valid_parameters_have_runtime_types (parameters : List Binding) (solution : Substitution)
    (runtime : RuntimeType) (valid : parameterDeclarationsValid parameters [] = true)
    (closed : monoRuntime (substitute solution (parameterTypes parameters)) = some runtime) :
    ParameterTypesTyped solution parameters runtime := by
  have bindings : parameters.all (fun binding => decide (binding.kind = .immutable) &&
      binding.scheme.quantified.isEmpty && binding.scheme.requirements.isEmpty) = true := by
    simp [parameterDeclarationsValid, Bool.and_eq_true] at valid
    simpa [List.all_eq_true, Bool.and_eq_true] using valid.2
  clear valid
  induction parameters generalizing runtime with
  | nil =>
    simp [parameterTypes, substitute, monoRuntime] at closed
    subst runtime
    exact .nil
  | cons binding rest ih =>
    have parts := List.all_eq_true.mp bindings
    have first := parts binding (by simp)
    have restValid : rest.all (fun binding => decide (binding.kind = .immutable) &&
        binding.scheme.quantified.isEmpty && binding.scheme.requirements.isEmpty) = true := by
      apply List.all_eq_true.mpr
      intro candidate member
      exact parts candidate (by simp [member])
    cases binding with
    | mk name binder kind scheme =>
      cases scheme with
      | mk quantified raw requirements =>
        simp only [Bool.and_eq_true, decide_eq_true_eq, List.isEmpty_iff] at first
        obtain ⟨⟨rfl, rfl⟩, rfl⟩ := first
        simp only [parameterTypes, List.foldr_cons, substitute, monoRuntime] at closed
        cases rawRuntime : monoRuntime (substitute solution raw) with
        | none => simp [rawRuntime] at closed
        | some actual =>
          cases restRuntime : monoRuntime (substitute solution (parameterTypes rest)) with
          | none =>
            simp [parameterTypes] at restRuntime
            simp [rawRuntime, restRuntime] at closed
          | some remaining =>
            simp [parameterTypes] at restRuntime
            simp [rawRuntime, restRuntime] at closed
            subst runtime
            exact .cons rawRuntime (ih remaining restRuntime restValid)

theorem typed_parameter_binding_closed (solution : Substitution) (parameters : Scope) (runtime : RuntimeType)
    (typed : ParameterTypesTyped solution parameters runtime) (binding : Binding) (member : binding ∈ parameters) :
    ∃ raw tag, binding.kind = .immutable ∧ binding.scheme = ⟨[], raw, []⟩ ∧
      monoRuntime (substitute solution raw) = some tag := by
  induction typed with
  | nil => simp at member
  | @cons name binder raw rest ty types closed tail ih =>
    simp only [List.mem_cons] at member
    rcases member with same | later
    · subst binding
      exact ⟨raw, ty, rfl, rfl, closed⟩
    · exact ih later

theorem parameter_types_survive_extension (runtime extension : Substitution) (parameters : Scope)
    (tag : RuntimeType) (typed : ParameterTypesTyped runtime parameters tag) :
    ParameterTypesTyped (compose extension runtime) parameters tag := by
  induction typed with
  | nil => exact .nil
  | cons closed _ ih =>
    exact .cons (runtime_closed_storage_survives_extension extension runtime _ _ closed) ih

theorem typed_parameter_read_grounded (solution : Substitution) (parameters scope : Scope) (runtime : RuntimeType)
    (functionResult : MonoType) (binder : BinderId) (arguments : List (Variable × MonoType)) (ty : MonoType)
    (parametersTyped : ParameterTypesTyped solution parameters runtime)
    (unique : (scope.map Binding.binder).Nodup)
    (included : ∀ binding ∈ parameters, binding ∈ scope)
    (member : binder ∈ parameters.map Binding.binder)
    (typed : NodeHasTypeIn solution (some functionResult) scope (.read binder arguments) ty) :
    GroundNode solution solution (fun _ => .ordinary) scope functionResult (.read binder arguments) ty := by
  obtain ⟨binding, bindingMember, sameBinder⟩ := List.mem_map.mp member
  obtain ⟨raw, tag, kind, scheme, closed⟩ :=
    typed_parameter_binding_closed solution parameters runtime parametersTyped binding bindingMember
  have emptyArguments : arguments = [] := by
    cases typed with
    | read found notSchema keys sorts instantiated solved wellFormed sort =>
      rename_i foundName foundBinding actual requirements
      have same := scope_binding_unique scope foundBinding binding unique
        (List.mem_of_find?_eq_some found) (included binding bindingMember) sameBinder.symm
      rw [same, scheme] at keys
      exact (by simpa [instantiationKeysValid] using keys : (arguments.map Prod.fst).Nodup ∧ arguments = []).2
  subst arguments
  cases binding with
  | mk name foundBinder foundKind foundScheme =>
    simp only at kind scheme sameBinder
    subst foundKind
    subst foundScheme
    subst foundBinder
    exact ground_monomorphic_read scope solution solution (fun _ => .ordinary) functionResult name binder
      .immutable raw ty tag typed unique (included _ bindingMember) closed rfl

theorem propagation_matches_after_substitution (result : MonoType) (principal later : Substitution)
    (errors : List MonoType) (matched : PropagationMatches (propagationContext result) principal errors) :
    PropagationMatches (propagationContext (substitute later result)) (compose later principal) errors := by
  intro error member
  obtain ⟨expected, context, equal⟩ := matched error member
  cases result <;> simp [propagationContext] at context
  case result value failure =>
    refine ⟨substitute later failure, rfl, ?_⟩
    rw [substitute_compose, equal, context]

theorem built_scoped_entry_has_checked_function (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType)) (entry : Function)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    ∃ source document names parameters, unit.declarations[declaration]? = some (.function source) ∧
      facts.bodies[bodyIndex]? = some document ∧
      sourceTypeNames unit = some names ∧
      sourceParameterBindings unit document.body.parameters = some parameters ∧
      entry.parameters = parameters.map Binding.binder ∧
      generateScopedFunctionBody fuel unit declaration names parameters document.body.result = .ok entry.body ∧
      schemeFromScopedBody (scopedVariableResolver scopes) document = some entry.scheme ∧
      validateQualifiedFunction fuel names parameters [] document.body.result source.body ordered steps solvedCount
        entry.scheme entry.body binderTypes fields inhabitant = .ok entry.elaboration := by
  unfold buildScopedEntry at built
  cases docAt : facts.bodies[bodyIndex]? with
  | none => simp [docAt] at built
  | some document =>
    cases namesAt : sourceTypeNames unit with
    | none => simp [docAt, namesAt] at built
    | some names =>
      cases paramsAt : sourceParameterBindings unit document.body.parameters with
      | none => simp [docAt, namesAt, paramsAt] at built
      | some parameters =>
        cases schemeAt : schemeFromScopedBody (scopedVariableResolver scopes) document with
        | none => simp [docAt, namesAt, paramsAt, schemeAt] at built
        | some scheme =>
          simp only [docAt, namesAt, paramsAt, schemeAt, except_bind_ok] at built
          obtain ⟨nodes, generated, principal, accepted, final⟩ := built
          cases final
          obtain ⟨source, checkedDoc, sourceAt, checkedDocAt, bodyAccepted⟩ :=
            validated_scoped_document_has_body fuel unit facts scopes declaration bodyIndex names parameters []
              document.body.result ordered steps solvedCount nodes binderTypes fields inhabitant principal accepted
          rw [docAt] at checkedDocAt
          cases checkedDocAt
          obtain ⟨checkedScheme, checkedSchemeAt, checked⟩ :=
            validated_scoped_body_has_function_certificate fuel unit source (scopedVariableResolver scopes)
              names parameters [] document.body.result ordered steps solvedCount nodes binderTypes fields inhabitant
              document principal bodyAccepted
          rw [schemeAt] at checkedSchemeAt
          cases checkedSchemeAt
          exact ⟨source, document, names, parameters, sourceAt, rfl, rfl, paramsAt, rfl, generated, schemeAt, checked⟩

theorem built_scoped_entry_types_runtime_instances (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType)) (entry : Function)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    ∃ document names parameters, facts.bodies[bodyIndex]? = some document ∧
      sourceTypeNames unit = some names ∧
      sourceParameterBindings unit document.body.parameters = some parameters ∧
      entry.parameters = parameters.map Binding.binder ∧
      generateScopedFunctionBody fuel unit declaration names parameters document.body.result = .ok entry.body ∧
      schemeFromScopedBody (scopedVariableResolver scopes) document = some entry.scheme ∧
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        NodeBlockHasType
          (compose (compose captured (schemeSubstitution entry.scheme (witnessSubstitution arguments))) entry.elaboration)
          parameters
          (substitute (compose (compose captured (schemeSubstitution entry.scheme (witnessSubstitution arguments)))
            entry.elaboration) document.body.result) entry.body := by
  obtain ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, generated, schemeAt, typed⟩ :=
    built_scoped_entry_types_every_instance fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  refine ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, generated, schemeAt, ?_⟩
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  exact typed _ (instantiated_scheme_solution_sorted captured entry.scheme arguments runtimeParameters runtimeResult
    normalized sorted instantiated) (instantiated_scheme_solution_solves captured entry.scheme arguments
      runtimeParameters runtimeResult normalized instantiated)

theorem built_scoped_entry_binders_disjoint (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType)) (entry : Function)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    ∀ binder ∈ declaredBinders entry.body, binder ∉ entry.parameters := by
  obtain ⟨source, document, names, parameters, _, _, _, _, binders, _, _, checked⟩ :=
    built_scoped_entry_has_checked_function fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  obtain ⟨sorted, solves⟩ := qualified_function_inhabitant_solves fuel names parameters [] document.body.result
    source.body ordered steps solvedCount entry.scheme entry.body binderTypes fields entry.elaboration inhabitant checked
  have typed := qualified_function_candidate_types_every_solution fuel names parameters [] document.body.result
    source.body ordered steps solvedCount entry.scheme entry.body binderTypes fields entry.elaboration
    (witnessSubstitution inhabitant) inhabitant checked sorted solves
  have disjoint := typed_block_binders_disjoint _ _ _ _ _ typed
  intro binder localMember parameterMember
  rw [binders] at parameterMember
  obtain ⟨binding, member, rfl⟩ := List.mem_map.mp parameterMember
  exact disjoint binding (by simpa using member) localMember

theorem built_scoped_entry_runtime_signature (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType)) (entry : Function)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) :
    ∃ document names parameters, facts.bodies[bodyIndex]? = some document ∧
      sourceTypeNames unit = some names ∧
      sourceParameterBindings unit document.body.parameters = some parameters ∧
      entry.parameters = parameters.map Binding.binder ∧
      (entry.parameters).Nodup ∧ (declaredBinders entry.body).Nodup ∧
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        let runtime := compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)
        WellSorted runtime ∧ ParameterTypesTyped runtime parameters runtimeParameters ∧
        monoRuntime (substitute runtime document.body.result) = some runtimeResult ∧
        NodeBlockHasType runtime parameters (substitute runtime document.body.result) entry.body ∧
        PropagationMatches (propagationContext (substitute runtime document.body.result)) runtime
          (blockPropagationErrors entry.body) ∧
        ∀ scope binder arguments ty, (scope.map Binding.binder).Nodup →
          (∀ binding ∈ parameters, binding ∈ scope) → binder ∈ entry.parameters →
          NodeHasTypeIn runtime (some (substitute runtime document.body.result)) scope (.read binder arguments) ty →
          GroundNode runtime runtime (fun _ => .ordinary) scope (substitute runtime document.body.result)
            (.read binder arguments) ty := by
  obtain ⟨source, document, names, parameters, sourceAt, docAt, namesAt, paramsAt, binders, generated, schemeAt, checked⟩ :=
    built_scoped_entry_has_checked_function fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  obtain ⟨valid, principalSorted, shape, bodyUnique, propagation⟩ :=
    checked_function_structure fuel names parameters [] document.body.result source.body ordered steps solvedCount
      entry.scheme entry.body binderTypes fields inhabitant entry.elaboration checked
  have parameterUnique : entry.parameters.Nodup := by
    rw [binders]
    have parts := valid
    simp [parameterDeclarationsValid, Bool.and_eq_true] at parts
    simpa using parts.1.1
  obtain ⟨checkedDoc, checkedNames, checkedParameters, checkedDocAt, checkedNamesAt, checkedParamsAt,
    checkedBinders, checkedGenerated, checkedSchemeAt, typed⟩ :=
      built_scoped_entry_types_runtime_instances fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
        binderTypes fields inhabitant entry built
  rw [docAt] at checkedDocAt
  cases checkedDocAt
  rw [paramsAt] at checkedParamsAt
  cases checkedParamsAt
  refine ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, parameterUnique, bodyUnique, ?_⟩
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  have instSorted := instantiated_scheme_solution_sorted captured entry.scheme arguments runtimeParameters runtimeResult
    normalized sorted instantiated
  have runtimeSorted : WellSorted (compose captured (compose
      (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)) := by
    rw [compose_associative]
    exact compose_well_sorted instSorted principalSorted
  obtain ⟨sourceParameters, sourceResult, instantiatedShape, parametersClosed, resultClosed⟩ :=
    instantiate_function_components captured entry.scheme arguments runtimeParameters runtimeResult normalized instantiated
  rw [shape] at instantiatedShape
  simp [substitute] at instantiatedShape
  obtain ⟨parametersEq, resultEq⟩ := instantiatedShape
  have paramsClosed : monoRuntime (substitute (compose captured (compose
      (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration))
      (parameterTypes parameters)) = some runtimeParameters := by
    simp only [substitute_compose]
    rw [parametersEq]
    exact parametersClosed
  have resultClosed' : monoRuntime (substitute (compose captured (compose
      (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration))
      document.body.result) = some runtimeResult := by
    simp only [substitute_compose]
    rw [resultEq]
    exact resultClosed
  have parameterTypes := valid_parameters_have_runtime_types parameters _ _ valid paramsClosed
  refine ⟨runtimeSorted, parameterTypes, resultClosed', ?_, ?_, ?_⟩
  · simpa [compose_associative] using typed captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  · simpa [substitute_compose, compose_associative] using propagation_matches_after_substitution
      (substitute entry.elaboration document.body.result) entry.elaboration
      (compose captured (schemeSubstitution entry.scheme (witnessSubstitution arguments)))
      (blockPropagationErrors entry.body) propagation
  · intro scope binder arguments ty unique included member typedRead
    apply typed_parameter_read_grounded _ _ _ _ _ binder arguments ty parameterTypes unique included ?_ typedRead
    simpa [binders] using member

def RuntimeClosed (ty : MonoType) : Prop := ∃ tag, monoRuntime ty = some tag

theorem runtime_row_closed (fields : List (NameId × MonoType))
    (closed : ∀ item ∈ fields, RuntimeClosed item.2) :
    RuntimeClosed (fields.foldr (fun item tail => .rowField item.1 item.2 tail) .rowEmpty) := by
  induction fields with
  | nil => exact ⟨.rowEmpty, rfl⟩
  | cons field rest ih =>
    obtain ⟨value, valueClosed⟩ := closed field (by simp)
    obtain ⟨tail, tailClosed⟩ := ih (by intro item member; exact closed item (by simp [member]))
    exact ⟨.rowField field.1 value tail, by simp [monoRuntime, valueClosed, tailClosed]⟩

theorem node_type_closed (solution : Substitution) (context : Option MonoType) (scope : Scope)
    (node : Node) (ty : MonoType) (typed : NodeHasTypeIn solution context scope node ty)
    (closedSolution : ∀ raw, RuntimeClosed (substitute solution raw)) : RuntimeClosed ty := by
  apply NodeHasTypeIn.rec
    (motive_1 := fun _ _ _ ty _ => RuntimeClosed ty)
    (motive_2 := fun _ _ _ ty _ => RuntimeClosed ty)
    (motive_3 := fun _ _ _ types _ => ∀ item ∈ types, RuntimeClosed item.2)
    (motive_4 := fun _ _ _ _ _ => True)
    (motive_5 := fun _ _ _ _ _ => True)
    (motive_6 := fun _ _ _ _ _ => True)
  all_goals try exact typed
  all_goals intros
  all_goals try trivial
  all_goals try simp_all [RuntimeClosed, monoRuntime]
  all_goals try simp_all [Option.bind_eq_some_iff]
  case call =>
    rename_i targetClosed argsClosed
    obtain ⟨_, _, _, tag, closed, _⟩ := targetClosed
    exact ⟨tag, closed⟩
  case binary =>
    rename_i operation leftClosed rightClosed
    cases operation <;> simp [monoRuntime]
  case record =>
    rename_i types fieldsTyped unique fieldsClosed
    have allFields : ∀ item ∈ Xsh.Typing.Connected.canonicalFields types, RuntimeClosed item.2 := by
      intro item member
      exact fieldsClosed item.1 item.2 ((canonical_fields_preserve_membership types).mem_iff.mp member)
    obtain ⟨tag, closed⟩ := runtime_row_closed (Xsh.Typing.Connected.canonicalFields types) allFields
    exact ⟨.record tag, tag, closed, rfl⟩
  case field =>
    rename_i found baseClosed
    obtain ⟨_, tag, closed, _⟩ := baseClosed
    obtain ⟨resultTag, resultClosed, _⟩ := runtime_field_occurs found tag closed
    exact ⟨resultTag, resultClosed⟩
  case requireValue =>
    rename_i row input found kind quantified requirements shape wellFormed valueTyped valueClosed
    obtain ⟨tag, closed⟩ := closedSolution row
    simp [closed]
  case propagate =>
    rename_i valueTyped same innerClosed
    obtain ⟨_, tag, closed, _, _, _⟩ := innerClosed
    exact ⟨tag, closed⟩
  case cons =>
    rename_i first second
    obtain ⟨a, ha⟩ := first
    obtain ⟨b, hb⟩ := second
    exact ⟨_, a, ha, b, hb, rfl⟩
  case cons =>
    rename_i first rest member
    rcases member with same | later
    · cases same
      exact first
    · exact rest _ _ later


def closeVariables : Substitution := fun id => match id.kind with
  | .value => .primitive .unit
  | .row => .rowEmpty

theorem close_variables_sorted : WellSorted closeVariables := by
  intro id
  cases id with
  | mk number kind => cases kind <;> simp [closeVariables, WellFormed, typeSort, VariableKind.sort]

theorem close_variables_runtime (ty : MonoType) : ∃ tag, monoRuntime (substitute closeVariables ty) = some tag := by
  induction ty with
  | «variable» id => cases id with | mk number kind => cases kind <;> simp [substitute, closeVariables, monoRuntime]
  | primitive value => cases value <;> simp [substitute, monoRuntime]
  | argumentsEmpty | rowEmpty => simp [substitute, monoRuntime]
  | function left right ihLeft ihRight | argument left right ihLeft ihRight
  | result left right ihLeft ihRight | rowField _ left right ihLeft ihRight =>
    obtain ⟨l, hl⟩ := ihLeft
    obtain ⟨r, hr⟩ := ihRight
    simp [substitute, monoRuntime, hl, hr]
  | record row ih | nominal _ row ih =>
    obtain ⟨r, hr⟩ := ih
    simp [substitute, monoRuntime, hr]

theorem built_scoped_entry_closed_proof_solution (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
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
        let solution := compose closeVariables runtime
        WellSorted solution ∧ ParameterTypesTyped solution parameters runtimeParameters ∧
        NodeBlockHasType solution parameters (substitute runtime document.body.result) entry.body ∧
        PropagationMatches (propagationContext (substitute runtime document.body.result)) solution
          (blockPropagationErrors entry.body) ∧
        (∀ raw, ∃ tag, monoRuntime (substitute solution raw) = some tag) ∧
        ∀ context scope node ty, NodeHasTypeIn solution context scope node ty → RuntimeClosed ty := by
  obtain ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, unique, locals, instances⟩ :=
    built_scoped_entry_runtime_signature fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  obtain ⟨otherDocument, otherNames, otherParameters, otherDocAt, otherNamesAt, otherParamsAt, otherBinders,
    generated, scheme, typed⟩ := built_scoped_entry_types_every_instance fuel unit facts scopes declaration bodyIndex
      ordered steps solvedCount binderTypes fields inhabitant entry built
  rw [docAt] at otherDocAt
  cases otherDocAt
  rw [paramsAt] at otherParamsAt
  cases otherParamsAt
  refine ⟨document, parameters, docAt, paramsAt, ?_⟩
  intro captured arguments runtimeParameters runtimeResult normalized capturedSorted instantiated
  let later := compose captured (schemeSubstitution entry.scheme (witnessSubstitution arguments))
  let runtime := compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)
  obtain ⟨runtimeSorted, parameterTypes, resultClosed, _, propagation, _⟩ :=
    instances captured arguments runtimeParameters runtimeResult normalized capturedSorted instantiated
  have laterSorted := instantiated_scheme_solution_sorted captured entry.scheme arguments runtimeParameters runtimeResult
    normalized capturedSorted instantiated
  have laterSolves := instantiated_scheme_solution_solves captured entry.scheme arguments runtimeParameters runtimeResult
    normalized instantiated
  have solvedTyped := typed (compose closeVariables later) (compose_well_sorted close_variables_sorted laterSorted)
    (solutions_are_preserved_by_instantiation laterSolves closeVariables)
  have resultFixed := closed_runtime_type_substitution_invariant _ _ resultClosed closeVariables
  have proofTypes := parameter_types_survive_extension runtime closeVariables parameters runtimeParameters parameterTypes
  have proofPropagation := propagation_matches_after_substitution (substitute runtime document.body.result) runtime
    closeVariables (blockPropagationErrors entry.body) propagation
  rw [resultFixed] at proofPropagation
  refine ⟨compose_well_sorted close_variables_sorted runtimeSorted, proofTypes, ?_, proofPropagation, ?_, ?_⟩
  · have sameSolution : compose (compose closeVariables later) entry.elaboration = compose closeVariables runtime := by
      simp [runtime, later, compose_associative]
    rw [sameSolution, substitute_compose, resultFixed] at solvedTyped
    exact solvedTyped
  · intro raw
    rw [substitute_compose]
    exact close_variables_runtime (substitute runtime raw)
  · intro context scope node ty nodeTyped
    apply node_type_closed _ context scope node ty nodeTyped
    intro raw
    rw [substitute_compose]
    exact close_variables_runtime (substitute runtime raw)


theorem built_scoped_entry_certified_of_grounded (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (entry : Function) (state : Machine)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry)
    (grounded : ∀ document parameters, facts.bodies[bodyIndex]? = some document →
      sourceParameterBindings unit document.body.parameters = some parameters →
      ∀ captured arguments runtimeParameters runtimeResult normalized,
        WellSorted captured →
        instantiateFunction captured entry.scheme arguments = some (runtimeParameters, runtimeResult, normalized) →
        let runtime := compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)
        ∃ extension, WellSorted extension ∧
          GroundBlock (compose extension runtime) runtime (fun _ => .ordinary) parameters
            (substitute runtime document.body.result) (some (substitute runtime document.body.result)) entry.body) :
    FunctionBodyCertified [] (fun _ => .ordinary) state entry := by
  obtain ⟨document, names, parameters, docAt, namesAt, paramsAt, binders, parameterUnique, bodyUnique, instances⟩ :=
    built_scoped_entry_runtime_signature fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  have disjoint := built_scoped_entry_binders_disjoint fuel unit facts scopes declaration bodyIndex ordered steps
    solvedCount binderTypes fields inhabitant entry built
  intro captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  let runtime := compose captured (compose (schemeSubstitution entry.scheme (witnessSubstitution arguments)) entry.elaboration)
  obtain ⟨runtimeSorted, parametersTyped, resultClosed, bodyTyped, propagation, readsGrounded⟩ :=
    instances captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  obtain ⟨extension, extensionSorted, ground⟩ :=
    grounded document parameters docAt paramsAt captured arguments runtimeParameters runtimeResult normalized sorted instantiated
  have extendedPropagation := propagation_matches_after_substitution
    (substitute runtime document.body.result) runtime extension (blockPropagationErrors entry.body) propagation
  rw [closed_runtime_type_substitution_invariant _ _ resultClosed extension] at extendedPropagation
  refine ⟨extension, parameters, substitute runtime document.body.result, ?_⟩
  simp only [List.append_nil]
  refine ⟨extensionSorted, runtimeSorted, compose_well_sorted extensionSorted runtimeSorted, ?_, ?_, ?_, ?_, ?_, ?_, binders, ?_,
    parameter_types_survive_extension runtime extension parameters runtimeParameters parametersTyped,
    ground, resultClosed, bodyUnique, disjoint, extendedPropagation⟩
  all_goals try simp [ScopeValuesAgree, ScopeWritableContract, MutableCellsAgree, SchemaMatches]
  · simpa [binders] using parameterUnique

end Xsh.Semantics.Connected
