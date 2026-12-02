import Xsh.Conformance.Connected.SourceInitializerSyntax
import Xsh.Semantics.Connected.SourceInitializerGrounding
namespace Xsh.Conformance.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Typing.Connected Xsh.Semantics.Connected

-- Successful generation preserves source initializer safety and preserves
-- return-freedom for expressions admitted by the source expression parser.
@[simp] theorem generator_run_throw {α : Type} (error : GenerationError) (state : GenerationState) :
    ((throw error : Generator α).run state) = .error error := rfl

theorem source_expression_safe_cases (value : Expr)
    (safe : sourceStatementInitializersSafe (.expression value) = true) :
    expressionPureSyntax value = true ∨ ∃ body, value = .valueBlock body ∧ sourceBlockInitializersSafe body = true := by
  cases value <;> simp [sourceStatementInitializersSafe, sourceEvaluatedInitializersSafe] at * <;> exact safe

def GenerationShape (fuel : Nat) : Prop :=
  (∀ context scope source start generated finish,
    expressionPureSyntax source = true →
    (expressionIn fuel context scope source).run start = .ok (generated, finish) →
    nodeInitializersSafe generated.node = true ∧ nodeHasReturn generated.node = false) ∧
  (∀ context scope source start types nodes finish,
    argumentsPureSyntax source = true →
    (callArgumentsIn fuel context scope source).run start = .ok ((types, nodes), finish) →
    argumentsInitializersSafe nodes = true ∧ argumentsHaveReturn nodes = false) ∧
  (∀ context scope source start types nodes finish,
    fieldsPureSyntax source = true →
    (recordFieldsIn fuel context scope source).run start = .ok ((types, nodes), finish) →
    fieldsInitializersSafe nodes = true ∧ fieldsHaveReturn nodes = false) ∧
  (∀ context scope result source start nodes finish,
    branchesPureSyntax source = true →
    (conditionalBranchesIn fuel context scope result source).run start = .ok (nodes, finish) →
    expressionBranchesInitializersSafe nodes = true ∧ expressionBranchesHaveReturn nodes = false) ∧
  (∀ names scope result completion source start nodes finish,
    sourceBlockInitializersSafe source = true →
    (blockWithCompletion fuel names scope result completion source).run start = .ok (nodes, finish) →
    blockInitializersSafe nodes = true) ∧
  (∀ names scope result completion source start nodes finish,
    sourceStatementBranchesSafe source = true →
    (statementBranchesWithCompletion fuel names scope result completion source).run start = .ok (nodes, finish) →
    statementBranchesInitializersSafe nodes = true) ∧
  (∀ names scope result completion source start nodes finish,
    expressionBodyPureSyntax source = true →
    (blockWithCompletion fuel names scope result completion source).run start = .ok (nodes, finish) →
    blockInitializersSafe nodes = true ∧ blockHasReturn nodes = false) ∧
  (∀ context scope body start generated finish,
    sourceBlockInitializersSafe body = true →
    (expressionIn fuel context scope (.valueBlock body)).run start = .ok (generated, finish) →
    nodeInitializersSafe generated.node = true)
theorem generation_shape (fuel : Nat) : GenerationShape fuel := by
  induction fuel with
  | zero =>
    simp only [GenerationShape]
    repeat' constructor
    all_goals intros
    all_goals contradiction
  | succ fuel ih =>
    obtain ⟨expressionIH, argumentsIH, fieldsIH, branchesIH, blockIH, statementBranchesIH, expressionBodyIH, valueBlockIH⟩ := ih
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · intro context scope source start generated finish safe accepted
      cases source <;> simp [expressionPureSyntax] at safe
      all_goals simp [expressionIn, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
      case literal value =>
        cases value <;> simp [StateT.run_pure] at accepted
        all_goals repeat' (split at accepted <;> try simp [StateT.run_pure, StateT.run_map, except_map_ok] at accepted)
        all_goals try cases accepted
        all_goals try simp_all [generator_run_throw, nodeInitializersSafe, nodeHasReturn]
      case ident name =>
        obtain ⟨binding, middle, _, checked⟩ := accepted
        split at checked <;> simp [StateT.run_map, except_map_ok] at checked
        all_goals try simp [generator_run_throw, Bind.bind, Except.bind] at checked
        all_goals obtain ⟨ty, args, _, same⟩ := checked
        all_goals subst generated
        all_goals constructor <;> rfl
      case record fields =>
        obtain ⟨types, nodes, middle, built, checked⟩ := accepted
        split at checked <;> simp [StateT.run_pure, generator_run_throw, pure, Except.pure] at checked
        rcases checked with ⟨rfl, rfl⟩
        exact fieldsIH context scope fields start types nodes _ safe built
      case binary op left right =>
        split at accepted <;> try simp [generator_run_throw, StateT.run_bind, StateT.run_pure,
          StateT.run_map, except_bind_ok, except_map_ok] at accepted
        all_goals
          obtain ⟨first, middle, generatedLeft, second, afterSecond, generatedRight,
            a, b, _, c, d, _, e, f, _, _, same⟩ := accepted
          subst generated
          have leftSafe := expressionIH context scope left start first middle safe.1 generatedLeft
          have rightSafe := expressionIH context scope right middle second afterSecond safe.2 generatedRight
          simp [nodeInitializersSafe, nodeHasReturn, leftSafe.1, leftSafe.2, rightSafe.1, rightSafe.2]
      case valueBlock body =>
        cases context with
        | none => simp [generator_run_throw] at accepted
        | some pair =>
          rcases pair with ⟨names, result⟩
          simp [StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
          obtain ⟨completion, middle, _, nodes, built, same⟩ := accepted
          subst generated
          exact expressionBodyIH names scope result (some completion) body middle nodes finish safe built
      case field base name =>
        obtain ⟨a, b, generatedBase, a1, b1, _, a2, b2, _, _, same⟩ := accepted
        subst generated
        exact expressionIH context scope base start a b safe generatedBase
      case tryExpr base =>
        obtain ⟨a, b, generatedBase, a1, b1, _, a2, b2, _, a3, b3, _, _, same⟩ := accepted
        subst generated
        exact expressionIH context scope base start a b safe generatedBase
      case call callee arguments =>
        obtain ⟨a, b, generatedCallee, types, nodes, middle, generatedArgs, result, _, same⟩ := accepted
        subst generated
        have calleeSafe := expressionIH context scope callee start a b safe.1 generatedCallee
        have argsSafe := argumentsIH context scope arguments b types nodes middle safe.2 generatedArgs
        simp [nodeInitializersSafe, nodeHasReturn, calleeSafe.1, calleeSafe.2, argsSafe.1, argsSafe.2]
      case ifExpr branches otherwise =>
        obtain ⟨ty, middle, _, nodes, afterBranches, generatedBranches, fallback, afterFallback, generatedFallback, _, same⟩ := accepted
        subst generated
        have branchSafe := branchesIH context scope ty branches middle nodes afterBranches safe.1 generatedBranches
        have fallbackSafe := expressionIH context scope otherwise afterBranches fallback afterFallback safe.2 generatedFallback
        simp [nodeInitializersSafe, nodeHasReturn, branchSafe.1, branchSafe.2, fallbackSafe.1, fallbackSafe.2]
    · intro context scope source start types nodes finish safe accepted
      cases source with
      | nil => simp [callArgumentsIn, StateT.run_pure, pure, Except.pure] at accepted; rcases accepted with ⟨rfl, rfl, rfl⟩; constructor <;> rfl
      | cons argument rest =>
        cases argument <;> simp [argumentsPureSyntax] at safe
        simp [callArgumentsIn, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
        rename_i value
        obtain ⟨first, middle, generatedFirst, tailTypes, tailNodes, generatedRest, _, same⟩ := accepted
        subst nodes
        have firstSafe := expressionIH context scope value start first middle safe.1 generatedFirst
        have tailSafe := argumentsIH context scope rest middle tailTypes tailNodes finish safe.2 generatedRest
        simp [argumentsInitializersSafe, argumentsHaveReturn, firstSafe.1, firstSafe.2, tailSafe.1, tailSafe.2]
    · intro context scope source start types nodes finish safe accepted
      cases source with
      | nil => simp [recordFieldsIn, StateT.run_pure, pure, Except.pure] at accepted; rcases accepted with ⟨rfl, rfl, rfl⟩; constructor <;> rfl
      | cons field rest =>
        cases field <;> simp [fieldsPureSyntax] at safe
        simp [recordFieldsIn, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
        rename_i name value
        obtain ⟨first, middle, generatedFirst, tailTypes, tailNodes, generatedRest, _, same⟩ := accepted
        subst nodes
        have firstSafe := expressionIH context scope value start first middle safe.1 generatedFirst
        have tailSafe := fieldsIH context scope rest middle tailTypes tailNodes finish safe.2 generatedRest
        simp [fieldsInitializersSafe, fieldsHaveReturn, firstSafe.1, firstSafe.2, tailSafe.1, tailSafe.2]
    · intro context scope result source start nodes finish safe accepted
      cases source with
      | nil => simp [conditionalBranchesIn, StateT.run_pure, pure, Except.pure] at accepted; rcases accepted with ⟨rfl, rfl⟩; constructor <;> rfl
      | cons branch rest =>
        rcases branch with ⟨condition, value⟩
        simp [branchesPureSyntax] at safe
        simp [conditionalBranchesIn, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
        obtain ⟨first, middle, generatedFirst, second, afterSecond, generatedSecond,
          a, b, _, c, d, _, tail, generatedRest, same⟩ := accepted
        subst nodes
        have firstSafe := expressionIH context scope condition start first middle safe.1.1 generatedFirst
        have secondSafe := expressionIH context scope value middle second afterSecond safe.1.2 generatedSecond
        have tailSafe := branchesIH context scope result rest d tail finish safe.2 generatedRest
        simp [expressionBranchesInitializersSafe, expressionBranchesHaveReturn,
          firstSafe.1, firstSafe.2, secondSafe.1, secondSafe.2, tailSafe.1, tailSafe.2]
    · intro names scope result completion source start nodes finish safe accepted
      cases source with
      | nil =>
        cases completion <;> simp [blockWithCompletion, StateT.run_bind, StateT.run_pure,
          StateT.run_map, except_bind_ok, except_map_ok, pure, Except.pure] at accepted
        all_goals simp [StateT.pure, StateT.run, Bind.bind, Except.bind, pure, Except.pure] at accepted
        all_goals try obtain ⟨_, _, _, same⟩ := accepted
        all_goals try subst nodes
        all_goals rfl
      | cons statement rest =>
        simp [sourceBlockInitializersSafe] at safe
        cases statement
        case expression value =>
          have expressionSafe := source_expression_safe_cases value safe.1
          obtain ⟨generated, afterValue, generatedValue, a, afterPropagation, _, checked⟩ := by
            simpa [blockWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] using accepted
          have valueSafe : nodeInitializersSafe generated.node = true := by
            rcases expressionSafe with pure | ⟨body, rfl, block⟩
            · exact (expressionIH (some (names, result)) scope value start generated afterValue pure generatedValue).1
            · exact valueBlockIH (some (names, result)) scope body start generated afterValue block generatedValue
          cases rest with
          | nil =>
            simp at checked
            cases completion <;> simp [StateT.run_bind, StateT.run_pure, StateT.run_map,
              except_bind_ok, except_map_ok, pure, Except.pure] at checked
            all_goals simp [StateT.pure, StateT.run, pure, Except.pure] at checked
            all_goals obtain ⟨_, same⟩ := checked
            all_goals subst nodes
            all_goals simp [blockInitializersSafe, valueSafe]
          | cons first tail =>
            simp [StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at checked
            obtain ⟨_, middle, _, following, generatedRest, same⟩ := checked
            subst nodes
            have followingSafe := blockIH names scope result completion (first :: tail) middle following finish safe.2 generatedRest
            simp [blockInitializersSafe, valueSafe, followingSafe]
        all_goals simp [sourceStatementInitializersSafe, sourceOptionalBlockSafe] at safe
        all_goals simp [blockWithCompletion, StateT.run_bind, StateT.run_pure,
          StateT.run_map, except_bind_ok, except_map_ok] at accepted
        case binding kind target annotation initializer =>
          cases target <;> simp [blockWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map,
            generator_run_throw, except_bind_ok, except_map_ok] at accepted
          rename_i name
          obtain ⟨value, afterValue, generatedValue, a, afterPropagation, _, checked⟩ := accepted
          have valueSafe := expressionIH (some (names, result)) scope initializer start value afterValue safe.1 generatedValue
          cases annotation <;> simp [StateT.run_bind, StateT.run_map, StateT.run_pure,
            except_bind_ok, except_map_ok] at checked
          all_goals try (split at checked <;> try simp [generator_run_throw, StateT.run_bind, StateT.run_map,
            StateT.run_pure, except_bind_ok, except_map_ok] at checked)
          all_goals
            obtain ⟨_, _, _, binder, afterBinder, _, following, generatedRest, same⟩ := checked
            subst nodes
            have followingSafe := blockIH names _ result completion rest afterBinder following finish safe.2 generatedRest
            by_cases mutableKind : kind = .var <;>
              simp [blockInitializersSafe, mutableKind, valueSafe.1, valueSafe.2, followingSafe]
        case assign target op value =>
          cases target <;> cases op <;>
            simp [blockWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map,
              generator_run_throw, except_bind_ok, except_map_ok] at accepted
          obtain ⟨binding, afterResolve, _, checked⟩ := accepted
          split at checked <;> simp [generator_run_throw, StateT.run_bind, StateT.run_pure, StateT.run_map,
            except_bind_ok, except_map_ok] at checked
          all_goals try simp [Bind.bind, Except.bind] at checked
          obtain ⟨generated, afterValue, generatedValue, a, b, _, c, afterStore, _, following, generatedRest, same⟩ := checked
          subst nodes
          have valueSafe := expressionIH (some (names, result)) scope value afterResolve generated afterValue safe.1 generatedValue
          have followingSafe := blockIH names scope result completion rest afterStore following finish safe.2 generatedRest
          simp [blockInitializersSafe, valueSafe.1, followingSafe]
        case tailName name =>
          cases rest with
          | nil =>
            simp [StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
            obtain ⟨generated, middle, built, checked⟩ := accepted
            have valueSafe := expressionIH (some (names, result)) scope (.ident name) start generated middle rfl built
            cases completion <;> simp [StateT.run_pure, StateT.run_map, except_map_ok, pure, Except.pure] at checked
            all_goals try simp [StateT.pure, StateT.run, pure, Except.pure] at checked
            all_goals obtain ⟨_, same⟩ := checked <;> try subst nodes
            all_goals simp [blockInitializersSafe, valueSafe.1]
          | cons first tail =>
            simp [generator_run_throw, StateT.run_bind, StateT.run_map, except_bind_ok, except_map_ok] at accepted
            all_goals simp [Bind.bind, Except.bind] at accepted
        case returnValue value =>
          cases value <;> simp [sourceStatementInitializersSafe, sourceOptionalExpressionSafe] at safe
          all_goals simp [blockWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map,
            generator_run_throw, except_bind_ok, except_map_ok] at accepted
          rename_i value
          obtain ⟨generated, middle, generatedValue, a, b, _, c, afterEmit, _, checked⟩ := accepted
          have valueSafe := expressionIH (some (names, result)) scope value start generated middle safe.1 generatedValue
          cases rest with
          | nil =>
            simp [StateT.run_pure, StateT.pure, StateT.run, pure, Except.pure] at checked
            obtain ⟨same, _⟩ := checked
            subst nodes
            simp [blockInitializersSafe, valueSafe.1]
          | cons first tail =>
            simp [StateT.run_map, except_map_ok] at checked
            obtain ⟨following, generatedRest, same⟩ := checked
            subst nodes
            have followingSafe := blockIH names scope result none (first :: tail) afterEmit following finish safe.2 generatedRest
            simp [blockInitializersSafe, valueSafe.1, followingSafe]
        case ifStmt branches otherwise =>
          obtain ⟨generatedBranches, middle, builtBranches, checked⟩ := accepted
          have branchesSafe := statementBranchesIH names scope result (if rest = [] then completion else none)
            branches start generatedBranches middle safe.1.1 builtBranches
          cases otherwise <;> cases rest <;>
            simp [StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok,
              pure, Except.pure] at checked
          all_goals
            obtain ⟨fallback, afterFallback, builtFallback, checked⟩ := checked
            have fallbackSafe := blockIH names scope result _ _ middle fallback afterFallback (by first | rfl | exact safe.1.2) builtFallback
            simp [StateT.pure, StateT.run, pure, Except.pure] at checked
          all_goals first
            | (obtain ⟨same, _⟩ := checked; subst nodes; simp [blockInitializersSafe, branchesSafe, fallbackSafe])
            | (obtain ⟨following, generatedRest, same⟩ := checked; subst nodes;
               have followingSafe := blockIH names scope result completion _ afterFallback following finish safe.2 generatedRest;
               simp [blockInitializersSafe, branchesSafe, fallbackSafe, followingSafe])
    · intro names scope result completion source start nodes finish safe accepted
      cases source with
      | nil => simp [statementBranchesWithCompletion, StateT.run_pure, pure, Except.pure] at accepted; rcases accepted with ⟨rfl, rfl⟩; rfl
      | cons branch rest =>
        rcases branch with ⟨condition, body⟩
        simp [sourceStatementBranchesSafe] at safe
        simp [statementBranchesWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
        obtain ⟨generated, middle, builtCondition, a, b, _, c, afterEmit, _, generatedBody, afterBody, builtBody,
          following, builtRest, same⟩ := accepted
        subst nodes
        have conditionSafe := expressionIH (some (names, result)) scope condition start generated middle safe.1.1 builtCondition
        have bodySafe := blockIH names scope result completion body afterEmit generatedBody afterBody safe.1.2 builtBody
        have restSafe := statementBranchesIH names scope result completion rest afterBody following finish safe.2 builtRest
        simp [statementBranchesInitializersSafe, conditionSafe.1, bodySafe, restSafe]
    · intro names scope result completion source start nodes finish safe accepted
      cases source with
      | nil => simp [expressionBodyPureSyntax, expressionArmPureSyntax] at safe
      | cons statement rest =>
        cases rest with
        | cons head tail => simp [expressionBodyPureSyntax, expressionArmPureSyntax] at safe
        | nil =>
          cases statement <;> simp [expressionBodyPureSyntax, expressionArmPureSyntax] at safe
          all_goals simp [blockWithCompletion, StateT.run_bind, StateT.run_pure, StateT.run_map,
            except_bind_ok, except_map_ok] at accepted
          case expression value =>
            obtain ⟨generated, middle, built, _, afterPropagation, _, checked⟩ := accepted
            have valueSafe := expressionIH (some (names, result)) scope value start generated middle safe built
            cases completion <;> simp [StateT.run_pure, StateT.run_map, except_map_ok, pure, Except.pure] at checked
            all_goals try simp [StateT.pure, StateT.run, pure, Except.pure] at checked
            all_goals obtain ⟨_, same⟩ := checked <;> try subst nodes
            all_goals simp [blockInitializersSafe, blockHasReturn, valueSafe.1, valueSafe.2]
          case tailName name =>
            obtain ⟨generated, middle, built, checked⟩ := accepted
            have valueSafe := expressionIH (some (names, result)) scope (.ident name) start generated middle rfl built
            cases completion <;> simp [StateT.run_pure, StateT.run_map, except_map_ok, pure, Except.pure] at checked
            all_goals try simp [StateT.pure, StateT.run, pure, Except.pure] at checked
            all_goals obtain ⟨_, same⟩ := checked <;> try subst nodes
            all_goals simp [blockInitializersSafe, blockHasReturn, valueSafe.1, valueSafe.2]
    · intro context scope body start generated finish safe accepted
      cases context with
      | none => simp [expressionIn, generator_run_throw] at accepted
      | some pair =>
        rcases pair with ⟨names, result⟩
        simp [expressionIn, StateT.run_bind, StateT.run_pure, StateT.run_map, except_bind_ok, except_map_ok] at accepted
        obtain ⟨completion, middle, _, nodes, built, same⟩ := accepted
        subst generated
        exact blockIH names scope result (some completion) body middle nodes finish safe built

end Xsh.Conformance.Connected

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Typing.Connected Xsh.Conformance.Connected

theorem admitted_built_scoped_entry_initializers_safe
    (fuel : Nat) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (entry : Function) (sourceId : Nat) (text : String)
    (admitted : admitSource sourceId text = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok entry) : blockInitializersSafe entry.body = true := by
  obtain ⟨source, document, names, parameters, sourceAt, _, _, _, _, generated, _, _⟩ :=
    built_scoped_entry_has_checked_function fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
      binderTypes fields inhabitant entry built
  have sourceSafe := admitted_function_initializers_safe sourceId text unit admitted source (List.mem_of_getElem? sourceAt)
  unfold generateScopedFunctionBody at generated
  simp [sourceAt, Except.mapError, except_bind_ok, except_map_ok] at generated
  obtain ⟨finish, generated⟩ := generated
  cases execution : (block fuel names parameters document.body.result source.body).run
      (initialBlockState parameters document.body.result) with
  | error error => simp [execution] at generated
  | ok output =>
    rcases output with ⟨nodes, finalState⟩
    simp [execution] at generated
    rcases generated with ⟨sameNodes, sameState⟩
    rw [← sameNodes]
    exact (generation_shape fuel).2.2.2.2.1 names parameters document.body.result (some document.body.result)
      source.body (initialBlockState parameters document.body.result) nodes finalState sourceSafe (by simpa [block] using execution)
end Xsh.Semantics.Connected

namespace Xsh.Semantics.Connected.AuthenticatedMembership
open Xsh.Foundation Xsh.Syntax Xsh.Syntax.Foundation Xsh.Typing.Connected Xsh.Conformance.Connected
open Xsh.Semantics.Environments Xsh.Core CoreBridge

theorem admitted_source_built_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex callIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (derived : deriveSelectedInvocation unit facts scopes bodyIndex callIndex = some selected) :
    admitSource sourceId source = .ok unit ∧
    ∀ final events, Execution (invocationMachine base selected function) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  apply source_built_invocation_store_membership_of_safe_initializers base unit facts scopes fuel declaration bodyIndex
    callIndex ordered steps solvedCount binderTypes fields inhabitant function selected response sourceId source admitted built derived
  exact admitted_built_scoped_entry_initializers_safe fuel unit facts scopes declaration bodyIndex ordered steps solvedCount
    binderTypes fields inhabitant function sourceId source admitted built

theorem admitted_source_entry_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (fuel declaration bodyIndex : Nat)
    (ordered : List Constraint) (steps : List DerivationStep) (solvedCount : Nat)
    (binderTypes : BinderTypes) (fields : FieldResults) (inhabitant : List (Variable × MonoType))
    (function : Function) (selected : SelectedInvocation) (arguments : List Value)
    (normalized : List (Variable × MonoType)) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (built : buildScopedEntry fuel unit facts scopes declaration bodyIndex ordered steps solvedCount binderTypes fields
      inhabitant = .ok function)
    (instantiated : instantiateFunction identity function.scheme selected.typeArguments =
      some (selected.parameters, selected.result, normalized))
    (argumentsTyped : RuntimeArguments (invocationMachineWithArguments base selected function arguments).functions
      arguments selected.parameters) :
    ∀ final events, Execution (invocationMachineWithArguments base selected function arguments) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  have safe := admitted_built_scoped_entry_initializers_safe fuel unit facts scopes declaration bodyIndex ordered steps
    solvedCount binderTypes fields inhabitant function sourceId source admitted built
  have certified := built_scoped_entry_certified_if_initializers_safe fuel unit facts scopes declaration bodyIndex
    ordered steps solvedCount binderTypes fields inhabitant function
      (invocationMachineWithArguments base selected function arguments) built safe
  have typed := invocation_machine_with_arguments_typed base selected function arguments normalized instantiated
    argumentsTyped certified
  intro final events execution cell entry core present embedded
  exact typed_execution_store_membership [] (fun _ => .ordinary) (fun _ => none) response execution typed
    cell entry core present embedded

/-- Each user-function entry is produced by the scoped builder for this admitted
unit. Builtin table entries do not require a source body. -/
def SourceBuiltFunctionTable (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (functions : FunctionTable) : Prop :=
  ∀ declaration function, functions declaration = some (.function function) →
    ∃ fuel sourceDeclaration bodyIndex ordered steps solvedCount binderTypes fields inhabitant,
      buildScopedEntry fuel unit facts scopes sourceDeclaration bodyIndex ordered steps solvedCount binderTypes fields
        inhabitant = .ok function

theorem admitted_source_table_invocation_store_membership
    (base : Machine) (unit : SourceUnit) (facts : ScopedFactsDocument)
    (scopes : List (SourceSite × List Nat)) (functions : FunctionTable)
    (function : Function) (selected : SelectedInvocation) (arguments : List Value)
    (normalized : List (Variable × MonoType)) (response : Xsh.Values.IntValue)
    (sourceId : Nat) (source : String) (admitted : admitSource sourceId source = .ok unit)
    (tableBuilt : SourceBuiltFunctionTable unit facts scopes functions)
    (found : functions selected.declaration = some (.function function))
    (instantiated : instantiateFunction identity function.scheme selected.typeArguments =
      some (selected.parameters, selected.result, normalized))
    (argumentsTyped : RuntimeArguments functions arguments selected.parameters) :
    ∀ final events, Execution (invocationMachineWithTable base selected functions arguments) events final →
      ∀ cell (entry : StoreCell RuntimeType Value StoreTyped) core, final.store cell = some entry →
        embedType entry.contents.typeTag = some core →
        Membership.value (world final.functions) core (embedValue entry.contents.value) := by
  have certified : ∀ declaration candidate, functions declaration = some (.function candidate) →
      FunctionBodyCertified [] (fun _ => .ordinary) (invocationMachineWithTable base selected functions arguments) candidate := by
    intro declaration candidate present
    obtain ⟨fuel, sourceDeclaration, bodyIndex, ordered, steps, solvedCount, binderTypes, fields, inhabitant, built⟩ :=
      tableBuilt declaration candidate present
    have safe := admitted_built_scoped_entry_initializers_safe fuel unit facts scopes sourceDeclaration bodyIndex ordered steps
      solvedCount binderTypes fields inhabitant candidate sourceId source admitted built
    exact built_scoped_entry_certified_if_initializers_safe fuel unit facts scopes sourceDeclaration bodyIndex ordered steps
      solvedCount binderTypes fields inhabitant candidate (invocationMachineWithTable base selected functions arguments) built safe
  have typed := invocation_machine_with_table_typed base selected functions function arguments normalized instantiated
    argumentsTyped found certified
  intro final events execution cell entry core present embedded
  exact typed_execution_store_membership [] (fun _ => .ordinary) (fun _ => none) response execution typed
    cell entry core present embedded

end Xsh.Semantics.Connected.AuthenticatedMembership
