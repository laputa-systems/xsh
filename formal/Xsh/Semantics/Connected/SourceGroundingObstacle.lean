import Xsh.Semantics.Connected.AuthenticatedSourceMembership

namespace Xsh.Semantics.Connected
open Xsh.Foundation Xsh.Syntax Xsh.Typing.Connected Xsh.Conformance.Connected

private def obstacleText := "pure scoped(value) { without time { return value }; value }\n"
private def obstacleRegion : Expr := .valueBlock [.returnValue (some (.ident scopedInput))]
private def obstacleFunction : SourceFunction := ⟨.pure, none, scopedFunctionName, ⟨0, 5, 6⟩, ⟨0, 19, 40⟩,
  [⟨scopedInput, ⟨0, 12, 5⟩, none⟩], none,
  [.expression obstacleRegion, .tailName scopedInput],
  [(⟨0, 34, 16⟩, obstacleRegion), (⟨0, 43, 5⟩, .ident scopedInput)],
  [(⟨0, 21, 29⟩, .expression obstacleRegion), (⟨0, 36, 12⟩, .returnValue (some (.ident scopedInput))),
   (⟨0, 52, 5⟩, .tailName scopedInput)],
  [⟨⟨0, 21, 12⟩, ⟨0, 34, 16⟩, [.time]⟩]⟩
private def obstacleUnit : SourceUnit := ⟨0,
  ["Int", "Bool", "Str", "Result", "pure", "scoped", "value", "without", "time", "return"],
  [.function obstacleFunction]⟩
private def obstacleSite : SourceSite := ⟨0, 19, 40⟩
private def obstacleVariable : Variable := ⟨1, .value⟩
private def obstacleBody : BodyDocument := ⟨obstacleSite, .pure, [0], [("value", .variable scopedVariable)],
  .variable scopedVariable, false, .unknown, false, [],
  [(0, ⟨0, 34, 16⟩, .variable obstacleVariable), (1, ⟨0, 43, 5⟩, .variable scopedVariable)],
  [(2, ⟨0, 52, 5⟩, .variable scopedVariable)], [scopedValueRead], [(1, scopedValueRead)], [(2, scopedValueRead)], []⟩
private def obstacleFacts : ScopedFactsDocument := ⟨[⟨0, "scoped", none, obstacleSite⟩], [⟨obstacleBody, []⟩], []⟩
private def obstacleScopes := [(obstacleSite, [0])]
private def obstacleOrdered : List Constraint := [.equal (.variable scopedVariable) (.variable scopedVariable),
  .equal (.variable scopedVariable) (.variable scopedVariable)]
private def obstacleBuilt := buildScopedEntry 128 obstacleUnit obstacleFacts obstacleScopes 0 0 obstacleOrdered
  [.reflexive, .reflexive] 2 (fun _ => none) (fun _ => none) [(scopedVariable, .primitive .integer)]

private def obstacleCheck : Bool := match obstacleBuilt with
  | .ok f => match f.body with
    | [.evaluated (.valueBlock (.variable v) [.returned (.read first [])]), .evaluated (.read second [])] =>
      decide (v = obstacleVariable) && decide (first = scopedFixtureInput) && decide (second = scopedFixtureInput) &&
        decide (f.elaboration obstacleVariable = .variable obstacleVariable) &&
        (instantiateFunction identity f.scheme [(scopedVariable, .primitive .integer)]).isSome &&
        decide (monoRuntime (substitute (compose identity (compose
          (schemeSubstitution f.scheme (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
          (.variable v)) = none) &&
        decide (substitute (compose identity (compose
          (schemeSubstitution f.scheme (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
          (.variable v) = .variable v)
    | _ => false
  | .error _ => false

set_option maxRecDepth 100000 in
set_option maxHeartbeats 0 in
private theorem obstacle_checked : obstacleCheck = true := by decide +kernel

private def obstacleTokens : List SourceToken := [
  sourceToken 0 0 4 (.word "pure"), sourceToken 0 5 6 (.word "scoped"),
  sourceToken 0 11 1 (.symbol "("), sourceToken 0 12 5 (.word "value"),
  sourceToken 0 17 1 (.symbol ")"), sourceToken 0 19 1 (.symbol "{"),
  sourceToken 0 21 7 (.word "without"), sourceToken 0 29 4 (.word "time"),
  sourceToken 0 34 1 (.symbol "{"), sourceToken 0 36 6 (.word "return"),
  sourceToken 0 43 5 (.word "value"), sourceToken 0 49 1 (.symbol "}"),
  sourceToken 0 50 1 (.symbol ";"), sourceToken 0 52 5 (.word "value"),
  sourceToken 0 58 1 (.symbol "}"), sourceToken 0 59 1 .newline]

set_option maxRecDepth 100000 in
set_option maxHeartbeats 0 in
private theorem obstacle_tokens : tokenizeText 0 obstacleText = .ok obstacleTokens := by rfl

set_option maxRecDepth 100000 in
set_option maxHeartbeats 0 in
private theorem obstacle_admitted : admitSource 0 obstacleText = .ok obstacleUnit := by
  unfold admitSource
  rw [obstacle_tokens]
  rfl

private theorem obstacle_parts : ∃ f, obstacleBuilt = .ok f ∧
    (match f.body with
     | [.evaluated (.valueBlock (.variable v) [.returned (.read first [])]), .evaluated (.read second [])] =>
       v = obstacleVariable ∧ first = scopedFixtureInput ∧ second = scopedFixtureInput ∧
       f.elaboration obstacleVariable = .variable obstacleVariable ∧
       (instantiateFunction identity f.scheme [(scopedVariable, .primitive .integer)]).isSome = true ∧
       monoRuntime (substitute (compose identity (compose
         (schemeSubstitution f.scheme (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
         (.variable v)) = none ∧
       substitute (compose identity (compose
         (schemeSubstitution f.scheme (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
         (.variable v) = .variable v
     | _ => False) := by
  have checked := obstacle_checked
  cases built : obstacleBuilt with
  | error failure => simp [obstacleCheck, built] at checked
  | ok f =>
    refine ⟨f, rfl, ?_⟩
    simp only [obstacleCheck, built] at checked
    split at checked <;> simp_all
    rcases checked with ⟨⟨⟨⟨⟨⟨same, _⟩, _⟩, _⟩, _⟩, closed⟩, unchanged⟩
    exact ⟨by simpa [same] using closed, by simpa [same] using unchanged⟩

theorem source_built_identity_grounding_counterexample :
    ∃ unit facts scopes ordered f,
      admitSource 0 "pure scoped(value) { without time { return value }; value }\n" = .ok unit ∧
      buildScopedEntry 128 unit facts scopes 0 0 ordered [.reflexive, .reflexive] 2
        (fun _ => none) (fun _ => none) [(scopedVariable, .primitive .integer)] = .ok f ∧
      (∃ parameters result normalized, instantiateFunction identity f.scheme [(scopedVariable, .primitive .integer)] =
        some (parameters, result, normalized)) ∧
      (∀ scope result completion,
        ¬ GroundBlock (compose identity (compose (schemeSubstitution f.scheme
          (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
          (compose identity (compose (schemeSubstitution f.scheme
            (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration))
          (fun _ => .ordinary) scope result completion f.body) ∧
      ∃ extension, WellSorted extension ∧
        monoRuntime (substitute (compose extension (compose identity (compose (schemeSubstitution f.scheme
          (witnessSubstitution [(scopedVariable, .primitive .integer)])) f.elaboration)))
          (.variable ⟨1, .value⟩)) = some .unit := by
  obtain ⟨f, built, parts⟩ := obstacle_parts
  refine ⟨obstacleUnit, obstacleFacts, obstacleScopes, obstacleOrdered, f, obstacle_admitted, built, ?_, ?_, ?_⟩
  · split at parts <;> simp_all [Option.isSome_iff_exists]
  · intro scope result completion
    split at parts
    next v first second shape =>
      obtain ⟨sameV, sameFirst, sameSecond, principal, instantiated, notClosed, unchanged⟩ := parts
      rw [shape]
      intro ground
      cases ground with
      | evaluatedNext node rest =>
        cases node with
        | valueBlock body closed =>
          rw [notClosed] at closed
          contradiction
    next impossible => contradiction
  · split at parts
    next v first second shape =>
      obtain ⟨sameV, sameFirst, sameSecond, principal, instantiated, notClosed, unchanged⟩ := parts
      subst v
      refine ⟨bindVariable obstacleVariable (.primitive .unit), ?_, ?_⟩
      · exact bind_variable_well_sorted obstacleVariable (.primitive .unit) (by trivial) (by rfl)
      · rw [substitute_compose]
        unfold obstacleVariable at unchanged
        rw [unchanged]
        simp [substitute, bindVariable, obstacleVariable, monoRuntime]
    next impossible => contradiction

end Xsh.Semantics.Connected
