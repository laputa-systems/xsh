import Xsh.Validation.Core.Narrow
import Xsh.Proofs.Core.Statements

namespace Xsh.Validation.Core.NarrowPaths

open Xsh.Core
open Xsh.Semantics.Environments
open Xsh.Semantics.CoreWorld
open Xsh.Semantics.CoreWrites
open Xsh.Proofs.Core.Writes

variable {Declaration Identity Source : Type}

abbrev FieldPath := List String

def selectors (path : FieldPath) : List Selector := path.map Selector.field

def fieldPrefix : List Selector → FieldPath
  | .field name :: rest => name :: fieldPrefix rest
  | _ => []

def isField : Selector → Bool
  | .field _ => true
  | .index _ | .key _ => false

def checkerPath (path : List Selector) : FieldPath :=
  if path.all isField && decide (path.length ≤ 128) then fieldPrefix path else []

def selectorShape : Selector → Option String
  | .field name => some name
  | .index _ | .key _ => none

def targetShape (label : Xsh.Foundation.NameId → String) : Xsh.Syntax.AssignTarget →
    Option (Xsh.Foundation.NameId × List (Option String))
  | .name name => some (name, [])
  | .field base name => (targetShape label base).map fun (root, path) => (root, path ++ [some (label name)])
  | .index base _ => (targetShape label base).map fun (root, path) => (root, path ++ [none])
  | .env _ => none

def specShape : Xsh.Semantics.CoreStatements.PathSpec → Option String
  | .field name => some name
  | .index _ => none

theorem flatten_matches_target_shape (label : Xsh.Foundation.NameId → String) :
    ∀ target : Xsh.Syntax.AssignTarget,
      (Xsh.Semantics.CoreStatements.flatten label target).map (fun (root, path) => (root, path.map specShape)) =
        targetShape label target
  | .name _ => rfl
  | .env _ => rfl
  | .field base name => by
    simp only [Xsh.Semantics.CoreStatements.flatten, targetShape]
    cases prior : Xsh.Semantics.CoreStatements.flatten label base with
    | none =>
      have absent := flatten_matches_target_shape label base
      simp [prior] at absent
      rw [← absent]
      rfl
    | some pair =>
      obtain ⟨root, path⟩ := pair
      have matched := flatten_matches_target_shape label base
      simp [prior] at matched
      rw [← matched]
      simp [List.map_append, specShape]
  | .index base index => by
    simp only [Xsh.Semantics.CoreStatements.flatten, targetShape]
    cases prior : Xsh.Semantics.CoreStatements.flatten label base with
    | none =>
      have absent := flatten_matches_target_shape label base
      simp [prior] at absent
      rw [← absent]
      rfl
    | some pair =>
      obtain ⟨root, path⟩ := pair
      have matched := flatten_matches_target_shape label base
      simp [prior] at matched
      rw [← matched]
      simp [List.map_append, specShape]

def IndexSelectorSound (world : World Declaration Identity Source)
    (oracles : Xsh.Semantics.CoreStatements.Oracles world) : Prop :=
  ∀ environment store type expression selector after,
    oracles.selector environment store type expression = .ok (selector, after) → selectorShape selector = none

theorem evaluated_sides_match_shape (world : World Declaration Identity Source)
    (oracles : Xsh.Semantics.CoreStatements.Oracles world) (safe : IndexSelectorSound world oracles)
    (raises : Raises Declaration Identity Source) (environment : Environment) :
    ∀ (path : List Xsh.Semantics.CoreStatements.PathSpec) (sourceType checkedType : Option (ValueType Declaration))
      (store after : Store world) (selectors : List Selector),
      evaluateSelectors raises checkedType (Xsh.Semantics.CoreStatements.sides oracles environment sourceType path) store =
        .ok (selectors, after) → selectors.map selectorShape = path.map specShape
  | [], _, _, _, _, selectors, evaluated => by
    simp [Xsh.Semantics.CoreStatements.sides, evaluateSelectors] at evaluated
    simp [evaluated.1]
  | .field name :: rest, sourceType, checkedType, store, after, selectors, evaluated => by
    simp only [Xsh.Semantics.CoreStatements.sides, evaluateSelectors] at evaluated
    split at evaluated
    · simp at evaluated
    · split at evaluated
      · simp at evaluated
      · rename_i remaining final remainingAt
        simp only [Except.ok.injEq, Prod.mk.injEq] at evaluated
        obtain ⟨rfl, rfl⟩ := evaluated
        simp only [List.map_cons, selectorShape, specShape]
        congr 1
        exact evaluated_sides_match_shape world oracles safe raises environment rest _ _ store final remaining remainingAt
  | .index expression :: rest, sourceType, checkedType, store, after, selectors, evaluated => by
    simp only [Xsh.Semantics.CoreStatements.sides, evaluateSelectors] at evaluated
    cases first : oracles.selector environment store sourceType expression with
    | error failure => simp [first] at evaluated
    | ok result =>
      obtain ⟨selector, intermediate⟩ := result
      simp only [first] at evaluated
      split at evaluated
      · simp at evaluated
      · split at evaluated
        · simp at evaluated
        · rename_i remaining final remainingAt
          simp only [Except.ok.injEq, Prod.mk.injEq] at evaluated
          obtain ⟨rfl, rfl⟩ := evaluated
          simp only [List.map_cons, specShape, safe environment store sourceType expression selector intermediate first]
          congr 1
          exact evaluated_sides_match_shape world oracles safe raises environment rest _ _ intermediate final remaining remainingAt

def checkerShape (shape : List (Option String)) : FieldPath :=
  if shape.all Option.isSome && decide (shape.length ≤ 128) then shape.filterMap id else []

theorem selector_shape_field_check (path : List Selector) :
    (path.map selectorShape).all Option.isSome = path.all isField := by
  induction path with
  | nil => rfl
  | cons head rest ih => cases head <;> simp [selectorShape, isField, ih]

theorem selector_shape_field_prefix (path : List Selector) (fields : path.all isField = true) :
    (path.map selectorShape).filterMap id = fieldPrefix path := by
  induction path with
  | nil => rfl
  | cons head rest ih =>
    cases head with
    | field name =>
      simp only [List.all_cons, isField, Bool.true_and] at fields
      simpa only [List.map_cons, List.filterMap_cons, selectorShape, id, fieldPrefix] using
        congrArg (List.cons name) (ih fields)
    | key key => simp [isField] at fields
    | index index => simp [isField] at fields

theorem checker_path_matches_shape (path : List Selector) :
    checkerPath path = checkerShape (path.map selectorShape) := by
  unfold checkerPath checkerShape
  simp only [selector_shape_field_check, List.length_map]
  split
  · rename_i accepted
    simp only [Bool.and_eq_true, decide_eq_true_eq] at accepted
    rw [selector_shape_field_prefix path accepted.1]
  · rfl

def disjoint : FieldPath → FieldPath → Bool
  | [], _ | _, [] => false
  | left :: leftRest, right :: rightRest =>
      if left = right then disjoint leftRest rightRest else true

theorem disjoint_matches_prefixes (left right : FieldPath) :
    disjoint left right = !(left.isPrefixOf right || right.isPrefixOf left) := by
  induction left generalizing right with
  | nil => simp [disjoint]
  | cons name rest ih =>
    cases right with
    | nil => simp [disjoint]
    | cons other later =>
      by_cases same : name = other
      · subst other
        simpa [disjoint, List.isPrefixOf_cons_cons] using ih later
      · have different : (name == other) = false := by simpa using same
        have reverse : (other == name) = false := by simpa using Ne.symm same
        simp [disjoint, same, List.isPrefixOf_cons_cons, different, reverse]

theorem lookup_replace_other (name other : String) (different : name ≠ other)
    (replacement : Value Declaration Identity Source) :
    ∀ fields : List (String × Value Declaration Identity Source),
      (replaceField name replacement fields).lookup other = fields.lookup other
  | [] => by simp [replaceField]
  | (key, value) :: rest => by
    by_cases hit : key = name
    · subst key
      have differentNames : (other == name) = false := by simpa using Ne.symm different
      simp [replaceField, List.lookup, differentNames]
    · by_cases observed : other = key
      · subst key
        simp [replaceField, hit, List.lookup]
      · simp [replaceField, hit, List.lookup, lookup_replace_other name other different replacement rest]

theorem update_disjoint_field_read (world : MembershipWorld Declaration Identity Source)
    (raises : Raises Declaration Identity Source)
    (leaf : Option (Value Declaration Identity Source) → Except (PathError Declaration Identity Source)
      (Value Declaration Identity Source)) :
    ∀ (written : List Selector) (observed : FieldPath) (type : ValueType Declaration)
      (original updated found : Value Declaration Identity Source),
      disjoint (fieldPrefix written) observed = true →
      readPath original (selectors observed) = some found →
      update world raises leaf type original written = .ok updated →
      readPath updated (selectors observed) = some found
  | [], _, _, _, _, _, apart, _, _ => by simp [fieldPrefix, disjoint] at apart
  | .index _ :: _, _, _, _, _, _, apart, _, _ => by simp [fieldPrefix, disjoint] at apart
  | .key _ :: _, _, _, _, _, _, apart, _, _ => by simp [fieldPrefix, disjoint] at apart
  | .field _ :: _, [], _, _, _, _, apart, _, _ => by simp [fieldPrefix, disjoint] at apart
  | .field name :: rest, sought :: later, type, original, updated, found, apart, read, changed => by
    simp only [update] at changed
    split at changed
    · rename_i row fields rowAt fieldsAt
      split at changed
      · rename_i child childType childAt typeAt
        obtain ⟨replacement, inner, rfl⟩ := map_ok changed
        by_cases same : name = sought
        · subst sought
          simp only [fieldPrefix, disjoint, ite_true] at apart
          have oldFields : original.eraseNominal = .record fields := by
            unfold Membership.recordFields at fieldsAt
            split at fieldsAt <;> simp_all [selectors, readPath]
          simp only [selectors, List.map_cons, readPath, oldFields, childAt, Option.bind_some] at read
          simp only [selectors, List.map_cons, readPath, Value.eraseNominal,
            lookup_replaceField_same name replacement childAt, Option.bind_some]
          exact update_disjoint_field_read world raises leaf rest later childType child replacement found apart read inner
        · have oldFields : original.eraseNominal = .record fields := by
            unfold Membership.recordFields at fieldsAt
            split at fieldsAt <;> simp_all [selectors, readPath]
          simp only [selectors, List.map_cons, readPath, oldFields] at read
          simpa only [selectors, List.map_cons, readPath, Value.eraseNominal,
            lookup_replace_other name sought same replacement fields] using read
      · simp at changed
    · simp at changed

abbrev PathFacts (Declaration : Type) := CellId → FieldPath → Option (ValueType Declaration)

def PathFactsSound (world : World Declaration Identity Source) (facts : PathFacts Declaration)
    (store : Store world) : Prop :=
  ∀ cell path type, facts cell path = some type → ∃ stored value, store cell = some stored ∧
    readPath stored.contents.value (selectors path) = some value ∧ Membership.value world.membership type value

def learnPath (facts : PathFacts Declaration) (cell : CellId) (path : FieldPath)
    (type : ValueType Declaration) : PathFacts Declaration :=
  fun other otherPath => if other = cell ∧ otherPath = path then some type else facts other otherPath

theorem learn_path_sound [DecidableEq Declaration] (world : World Declaration Identity Source)
    (contracts : ContractDecisions world.membership) (facts : PathFacts Declaration) (store : Store world)
    (sound : PathFactsSound world facts store) (cell : CellId) (path : FieldPath) (stored : Cell world)
    (present : store cell = some stored) (type : ValueType Declaration) (value : Value Declaration Identity Source)
    (read : readPath stored.contents.value (selectors path) = some value)
    (passed : Xsh.Validation.Core.Narrow.typeTest world.membership contracts type value = true) :
    PathFactsSound world (learnPath facts cell path type) store := by
  intro other otherPath otherType known
  by_cases same : other = cell ∧ otherPath = path
  · obtain ⟨rfl, rfl⟩ := same
    simp [learnPath] at known
    subst known
    exact ⟨stored, value, present, read, (Xsh.Validation.Core.Narrow.typeTest_iff _ _ _ _).mp passed⟩
  · simp only [learnPath, same, ite_false] at known
    exact sound other otherPath otherType known

def forgetOverlapping (facts : PathFacts Declaration) (writtenCell : CellId) (written : List Selector) : PathFacts Declaration :=
  fun cell path => if cell = writtenCell then if disjoint (fieldPrefix written) path then facts cell path else none else facts cell path

def forgetCheckerOverlaps (facts : PathFacts Declaration) (writtenCell : CellId)
    (written : List Selector) : PathFacts Declaration :=
  fun cell path => if cell = writtenCell then if disjoint (checkerPath written) path then facts cell path else none else facts cell path

theorem checker_path_disjoint (written : List Selector) (observed : FieldPath)
    (apart : disjoint (checkerPath written) observed = true) : disjoint (fieldPrefix written) observed = true := by
  unfold checkerPath at apart
  split at apart
  · exact apart
  · simp [disjoint] at apart

def forgetCells (facts : PathFacts Declaration) (mayWrite : CellId → Bool) : PathFacts Declaration :=
  fun cell path => if mayWrite cell then none else facts cell path

theorem forget_written_cells_sound (world : World Declaration Identity Source) (facts : PathFacts Declaration)
    (store next : Store world) (mayWrite : CellId → Bool) (sound : PathFactsSound world facts store)
    (unchanged : ∀ cell, mayWrite cell = false → next cell = store cell) :
    PathFactsSound world (forgetCells facts mayWrite) next := by
  intro cell path type known
  cases written : mayWrite cell with
  | true => simp [forgetCells, written] at known
  | false =>
    have prior : facts cell path = some type := by simpa [forgetCells, written] using known
    obtain ⟨stored, value, present, read, member⟩ := sound cell path type prior
    exact ⟨stored, value, by rw [unchanged cell written]; exact present, read, member⟩

variable [DecidableEq Declaration]

theorem assignment_forgets_overlapping_paths (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (facts : PathFacts Declaration) (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (right : Value Declaration Identity Source)
    (sound : PathFactsSound world facts store)
    (committed : assignPath world decisions raises operate store cell written op right = .committed next) :
    PathFactsSound world (forgetOverlapping facts cell written) next := by
  obtain ⟨current, updated, present, changed, ⟨replaced, replacedAt, _, replacedValue, _⟩, others⟩ :=
    assignPath_committed_effect world decisions raises operate store next cell written op right committed
  intro other path type known
  by_cases same : other = cell
  · subst other
    cases apart : disjoint (fieldPrefix written) path with
    | false => simp [forgetOverlapping, apart] at known
    | true =>
      have original : facts cell path = some type := by simpa [forgetOverlapping, apart] using known
      obtain ⟨stored, found, storedAt, read, member⟩ := sound cell path type original
      rw [present] at storedAt
      cases storedAt
      refine ⟨replaced, found, replacedAt, ?_, member⟩
      rw [replacedValue]
      exact update_disjoint_field_read world.membership raises (leafUpdate raises operate op right)
        written path current.contents.typeTag current.contents.value updated found apart read changed
  · have original : facts other path = some type := by simpa [forgetOverlapping, same] using known
    obtain ⟨stored, found, storedAt, read, member⟩ := sound other path type original
    exact ⟨stored, found, by rw [others other same]; exact storedAt, read, member⟩

theorem assignment_preserves_checker_facts (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (facts : PathFacts Declaration) (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (right : Value Declaration Identity Source)
    (sound : PathFactsSound world facts store)
    (committed : assignPath world decisions raises operate store cell written op right = .committed next) :
    PathFactsSound world (forgetCheckerOverlaps facts cell written) next := by
  have preserved := assignment_forgets_overlapping_paths world decisions raises operate facts store next cell written op right sound committed
  intro other path type known
  apply preserved other path type
  by_cases same : other = cell
  · subst other
    cases apart : disjoint (checkerPath written) path with
    | false => simp [forgetCheckerOverlaps, apart] at known
    | true =>
      have narrower := checker_path_disjoint written path apart
      simpa [forgetCheckerOverlaps, forgetOverlapping, apart, narrower] using known
  · simpa [forgetCheckerOverlaps, forgetOverlapping, same] using known

def forgetSourceOverlaps (facts : PathFacts Declaration) (writtenCell : CellId)
    (shape : List (Option String)) : PathFacts Declaration :=
  fun cell path => if cell = writtenCell then if disjoint (checkerShape shape) path then facts cell path else none else facts cell path

theorem source_assignment_preserves_facts (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (label : Xsh.Foundation.NameId → String) (resolve : Xsh.Foundation.NameId → Option CellId)
    (target : Xsh.Syntax.AssignTarget) (root : Xsh.Foundation.NameId) (shape : List (Option String))
    (facts : PathFacts Declaration) (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (right : Value Declaration Identity Source)
    (targetAt : targetShape label target = some (root, shape)) (binding : resolve root = some cell)
    (shapeAt : written.map selectorShape = shape) (sound : PathFactsSound world facts store)
    (committed : assignPath world decisions raises operate store cell written op right = .committed next) :
    targetShape label target = some (root, shape) ∧ resolve root = some cell ∧
      PathFactsSound world (forgetSourceOverlaps facts cell shape) next := by
  refine ⟨targetAt, binding, ?_⟩
  have preserved := assignment_preserves_checker_facts world decisions raises operate facts store next cell written op right sound committed
  have samePath : checkerPath written = checkerShape shape := by
    rw [checker_path_matches_shape, shapeAt]
  have sameFacts : forgetCheckerOverlaps facts cell written = forgetSourceOverlaps facts cell shape := by
    funext other path
    simp [forgetCheckerOverlaps, forgetSourceOverlaps, samePath]
  rw [← sameFacts]
  exact preserved

structure StampedFact where
  identity : Nat
  revision : Nat
  path : FieldPath

theorem completed_source_assignment_preserves_facts
    (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (oracles : Xsh.Semantics.CoreStatements.Oracles world) (safe : IndexSelectorSound world oracles)
    (state final : Xsh.Semantics.CoreStatements.State world) (target : Xsh.Syntax.AssignTarget)
    (op : Xsh.Syntax.AssignOp) (expression : Xsh.Syntax.Expr) (facts : PathFacts Declaration)
    (notEnvironment : ∀ key, target ≠ .env key)
    (stagedSound : ∀ root sourcePath cell current selected after selectors right,
      Xsh.Semantics.CoreStatements.flatten oracles.spelling target = some (root, sourcePath) →
      state.environment.cellOf root = .ok cell → state.store cell = some current →
      evaluateSelectors raises (some current.contents.typeTag)
        (Xsh.Semantics.CoreStatements.sides oracles state.environment (some current.contents.typeTag) sourcePath)
        state.store = .ok (selectors, selected) →
      oracles.evaluate state.environment selected expression = .ok (right, after) →
      PathFactsSound world facts after)
    (completed : Xsh.Semantics.CoreStatements.assignStatementAt world decisions raises operate oracles state target op expression =
      .completed final) :
    ∃ root sourcePath cell, Xsh.Semantics.CoreStatements.flatten oracles.spelling target = some (root, sourcePath) ∧
      state.environment.cellOf root = .ok cell ∧
      PathFactsSound world (forgetSourceOverlaps facts cell (sourcePath.map specShape)) final.store := by
  cases flattened : Xsh.Semantics.CoreStatements.flatten oracles.spelling target with
  | none =>
    cases target <;> simp_all [Xsh.Semantics.CoreStatements.assignStatementAt]
  | some result =>
    obtain ⟨root, sourcePath⟩ := result
    cases resolved : state.environment.cellOf root with
    | error fault =>
      rw [Xsh.Proofs.Core.Statements.assignStatementAt_unresolved world decisions raises operate oracles state target op
        expression root sourcePath fault notEnvironment flattened resolved] at completed
      cases completed
    | ok cell =>
      rw [Xsh.Proofs.Core.Statements.assignStatementAt_resolves world decisions raises operate oracles state target op
        expression root sourcePath cell notEnvironment flattened resolved] at completed
      cases present : state.store cell with
      | none => simp [assignStatement, present, Xsh.Semantics.CoreStatements.lift] at completed
      | some current =>
        simp only [present, Option.map_some] at completed
        cases evaluated : evaluateSelectors raises (some current.contents.typeTag)
            (Xsh.Semantics.CoreStatements.sides oracles state.environment (some current.contents.typeTag) sourcePath)
            state.store with
        | error failure => simp [assignStatement, present, evaluated, Xsh.Semantics.CoreStatements.lift] at completed
        | ok selectedResult =>
          obtain ⟨selectors, selected⟩ := selectedResult
          cases ran : oracles.evaluate state.environment selected expression with
          | error failure => simp [assignStatement, present, evaluated, ran, Xsh.Semantics.CoreStatements.lift] at completed
          | ok result =>
            obtain ⟨right, after⟩ := result
            have shaped := evaluated_sides_match_shape world oracles safe raises state.environment sourcePath
              (some current.contents.typeTag) (some current.contents.typeTag) state.store selected selectors evaluated
            have assignment := Xsh.Proofs.Core.Writes.assignStatement_commits_after_right world decisions raises operate
              state.store selected after cell
              (Xsh.Semantics.CoreStatements.sides oracles state.environment (some current.contents.typeTag) sourcePath)
              selectors op current present evaluated (fun store => oracles.evaluate state.environment store expression) right ran
            rw [assignment] at completed
            cases assigned : assignPath world decisions raises operate after cell selectors op right with
            | failed failure kept => simp [assigned, Xsh.Semantics.CoreStatements.lift] at completed
            | internal fault kept => simp [assigned, Xsh.Semantics.CoreStatements.lift] at completed
            | committed next =>
              simp [assigned, Xsh.Semantics.CoreStatements.lift] at completed
              subst final
              refine ⟨root, sourcePath, cell, rfl, resolved, ?_⟩
              have sound := stagedSound root sourcePath cell current selected after selectors right flattened resolved present evaluated ran
              have preserves := assignment_preserves_checker_facts world decisions raises operate facts after next cell selectors op right sound assigned
              have samePath : checkerPath selectors = checkerShape (sourcePath.map specShape) := by
                rw [checker_path_matches_shape, shaped]
              have sameFacts : forgetCheckerOverlaps facts cell selectors =
                  forgetSourceOverlaps facts cell (sourcePath.map specShape) := by
                funext other path
                simp [forgetCheckerOverlaps, forgetSourceOverlaps, samePath]
              rw [← sameFacts]
              exact preserves

structure BindingStamp where
  identity : Nat
  revision : Nat
  floor : Nat
  mutations : List (Nat × FieldPath)

def maxRevision : Nat := 18446744073709551615

def stampAccepts (stamp : BindingStamp) (fact : StampedFact) : Prop :=
  stamp.identity = fact.identity ∧ stamp.revision < maxRevision ∧ fact.revision ≥ stamp.floor ∧
    fact.revision ≤ stamp.revision ∧
    ∀ mutation ∈ stamp.mutations, mutation.1 ≤ fact.revision ∨ disjoint mutation.2 fact.path = true

def stampMutate (stamp : BindingStamp) (path : FieldPath) : BindingStamp :=
  let next := min (stamp.revision + 1) maxRevision
  if stamp.mutations.length = 128 then
    ⟨stamp.identity, next, next, [(next, path)]⟩
  else
    ⟨stamp.identity, next, stamp.floor, stamp.mutations ++ [(next, path)]⟩

theorem stamp_mutation_rejects_overlap (stamp : BindingStamp) (fact : StampedFact) (path : FieldPath)
    (prior : fact.revision ≤ stamp.revision) (overlap : disjoint path fact.path = false) :
    ¬ stampAccepts (stampMutate stamp path) fact := by
  intro accepted
  obtain ⟨identity, below, floor, revision, later⟩ := accepted
  have nextAbove : fact.revision < min (stamp.revision + 1) maxRevision := by
    simp only [stampMutate] at below
    split at below <;> simp_all <;> omega
  have present : (min (stamp.revision + 1) maxRevision, path) ∈ (stampMutate stamp path).mutations := by
    simp only [stampMutate]
    split <;> simp
  have retained := later _ present
  simp only at retained
  rcases retained with old | disjointPaths
  · omega
  · rw [overlap] at disjointPaths
    cases disjointPaths

theorem stamp_mutation_acceptance_backwards (stamp : BindingStamp) (fact : StampedFact) (path : FieldPath)
    (prior : fact.revision ≤ stamp.revision) (accepted : stampAccepts (stampMutate stamp path) fact) :
    stampAccepts stamp fact := by
  obtain ⟨identity, below, floor, revision, later⟩ := accepted
  have nextAbove : fact.revision < min (stamp.revision + 1) maxRevision := by
    simp only [stampMutate] at below
    split at below <;> simp_all <;> omega
  have notCompacted : stamp.mutations.length ≠ 128 := by
    intro compacted
    simp [stampMutate, compacted] at floor
    omega
  simp only [stampMutate, notCompacted, ↓reduceIte] at identity below floor later
  refine ⟨identity, ?_, floor, prior, ?_⟩
  · omega
  · intro mutation present
    exact later mutation (by simp [present])

theorem accepted_stamp_after_write_is_disjoint (stamp : BindingStamp) (fact : StampedFact) (path : FieldPath)
    (prior : fact.revision ≤ stamp.revision) (accepted : stampAccepts (stampMutate stamp path) fact) :
    disjoint path fact.path = true := by
  cases apart : disjoint path fact.path with
  | false => exact False.elim (stamp_mutation_rejects_overlap stamp fact path prior apart accepted)
  | true => rfl

def stampMutations : BindingStamp → List FieldPath → BindingStamp
  | stamp, [] => stamp
  | stamp, path :: rest => stampMutations (stampMutate stamp path) rest

theorem stamp_mutations_preserve_identity (stamp : BindingStamp) (paths : List FieldPath) :
    (stampMutations stamp paths).identity = stamp.identity := by
  induction paths generalizing stamp with
  | nil => rfl
  | cons path rest ih =>
    rw [stampMutations, ih]
    simp only [stampMutate]
    split <;> rfl

theorem stamp_mutate_revision (stamp : BindingStamp) (path : FieldPath) :
    (stampMutate stamp path).revision = min (stamp.revision + 1) maxRevision := by
  simp only [stampMutate]
  split <;> rfl

theorem stamp_mutations_acceptance_backwards (stamp : BindingStamp) (fact : StampedFact)
    (paths : List FieldPath) (bound : stamp.revision ≤ maxRevision) (prior : fact.revision ≤ stamp.revision)
    (accepted : stampAccepts (stampMutations stamp paths) fact) : stampAccepts stamp fact := by
  induction paths generalizing stamp with
  | nil => exact accepted
  | cons path rest ih =>
    have nextBound : (stampMutate stamp path).revision ≤ maxRevision := by
      rw [stamp_mutate_revision]
      exact Nat.min_le_right _ _
    have nextPrior : fact.revision ≤ (stampMutate stamp path).revision := by
      rw [stamp_mutate_revision]
      omega
    have first := ih (stampMutate stamp path) nextBound nextPrior accepted
    exact stamp_mutation_acceptance_backwards stamp fact path prior first

theorem accepted_stamp_survives_only_disjoint_writes (stamp : BindingStamp) (fact : StampedFact)
    (paths : List FieldPath) (bound : stamp.revision ≤ maxRevision) (prior : fact.revision ≤ stamp.revision)
    (accepted : stampAccepts (stampMutations stamp paths) fact) :
    ∀ path ∈ paths, disjoint path fact.path = true := by
  induction paths generalizing stamp with
  | nil => intro path present; cases present
  | cons first rest ih =>
    have nextBound : (stampMutate stamp first).revision ≤ maxRevision := by
      rw [stamp_mutate_revision]
      exact Nat.min_le_right _ _
    have nextPrior : fact.revision ≤ (stampMutate stamp first).revision := by
      rw [stamp_mutate_revision]
      omega
    have firstAccepted := stamp_mutations_acceptance_backwards (stampMutate stamp first) fact rest nextBound nextPrior accepted
    intro path present
    rcases List.mem_cons.mp present with same | later
    · subst path
      exact accepted_stamp_after_write_is_disjoint stamp fact first prior firstAccepted
    · exact ih (stampMutate stamp first) nextBound nextPrior accepted path later

def stampPathsSince (stamp original : BindingStamp) : List FieldPath :=
  if stamp.revision = maxRevision ∨ original.revision < stamp.floor then [[]]
  else (stamp.mutations.filter fun mutation => decide (original.revision < mutation.1)).map Prod.snd

def StampReports (original current : BindingStamp) (paths : List FieldPath) : Prop :=
  current.revision = maxRevision ∨ original.revision < current.floor ∨
    ∀ path ∈ paths, ∃ revision, original.revision < revision ∧ (revision, path) ∈ current.mutations

theorem stamp_mutate_floor (stamp : BindingStamp) (path : FieldPath)
    (valid : stamp.floor ≤ stamp.revision) (bound : stamp.revision ≤ maxRevision) :
    (stampMutate stamp path).floor ≤ (stampMutate stamp path).revision := by
  simp only [stampMutate]
  split <;> simp_all <;> omega

theorem stamp_reports_advance (original current : BindingStamp) (past : List FieldPath) (path : FieldPath)
    (age : original.revision ≤ current.revision) (reported : StampReports original current past) :
    StampReports original (stampMutate current path) (past ++ [path]) := by
  by_cases exhausted : min (current.revision + 1) maxRevision = maxRevision
  · left
    simpa [stamp_mutate_revision] using exhausted
  · have nextAbove : current.revision < min (current.revision + 1) maxRevision := by omega
    by_cases compacted : current.mutations.length = 128
    · right; left
      simp [stampMutate, compacted]
      omega
    · have shape : stampMutate current path = ⟨current.identity, min (current.revision + 1) maxRevision,
          current.floor, current.mutations ++ [(min (current.revision + 1) maxRevision, path)]⟩ := by
        simp [stampMutate, compacted]
      rcases reported with previousMax | previousFloor | previousPaths
      · omega
      · right; left
        simpa [shape] using previousFloor
      · right; right
        intro observed present
        simp only [List.mem_append, List.mem_singleton] at present
        rcases present with old | same
        · obtain ⟨revision, newer, found⟩ := previousPaths observed old
          refine ⟨revision, newer, ?_⟩
          simp [shape, found]
        · subst observed
          refine ⟨min (current.revision + 1) maxRevision, ?_, ?_⟩
          · omega
          · simp [shape]

theorem stamp_mutations_report_all_aux (original current : BindingStamp) (past paths : List FieldPath)
    (age : original.revision ≤ current.revision) (floorBound : current.floor ≤ current.revision)
    (bound : current.revision ≤ maxRevision) (reported : StampReports original current past) :
    StampReports original (stampMutations current paths) (past ++ paths) := by
  induction paths generalizing current past with
  | nil => simpa [stampMutations] using reported
  | cons path rest ih =>
    have nextAge : original.revision ≤ (stampMutate current path).revision := by
      rw [stamp_mutate_revision]
      omega
    have nextBound : (stampMutate current path).revision ≤ maxRevision := by
      rw [stamp_mutate_revision]
      exact Nat.min_le_right _ _
    have nextFloor := stamp_mutate_floor current path floorBound bound
    have nextReported := stamp_reports_advance original current past path age reported
    simpa [stampMutations, List.append_assoc] using
      ih (stampMutate current path) (past ++ [path]) nextAge nextFloor nextBound nextReported

theorem branch_paths_cover_mutations (original : BindingStamp) (paths : List FieldPath)
    (floorBound : original.floor ≤ original.revision) (bound : original.revision ≤ maxRevision) :
    ∀ path ∈ paths, [] ∈ stampPathsSince (stampMutations original paths) original ∨
      path ∈ stampPathsSince (stampMutations original paths) original := by
  have reported := stamp_mutations_report_all_aux original original [] paths (Nat.le_refl _) floorBound bound
    (Or.inr (Or.inr (by intro path present; cases present)))
  simp only [List.nil_append] at reported
  intro path present
  rcases reported with exhausted | compacted | recorded
  · exact Or.inl (by simp [stampPathsSince, exhausted])
  · exact Or.inl (by simp [stampPathsSince, compacted])
  · by_cases fallback : (stampMutations original paths).revision = maxRevision ∨
        original.revision < (stampMutations original paths).floor
    · exact Or.inl (by simp [stampPathsSince, fallback])
    · right
      obtain ⟨revision, newer, found⟩ := recorded path present
      simp only [stampPathsSince, fallback, ↓reduceIte]
      apply List.mem_map.mpr
      refine ⟨(revision, path), ?_, rfl⟩
      exact List.mem_filter.mpr ⟨found, by simpa using newer⟩

structure PathWrite (Declaration Identity Source : Type) where
  cell : CellId
  path : List Selector
  op : Xsh.Syntax.AssignOp
  right : Value Declaration Identity Source

inductive CommittedWrites (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source) :
    Store world → List (PathWrite Declaration Identity Source) → Store world → Prop where
  | nil (store) : CommittedWrites world decisions raises operate store [] store
  | cons {store middle final write rest} :
      assignPath world decisions raises operate store write.cell write.path write.op write.right = .committed middle →
      CommittedWrites world decisions raises operate middle rest final →
      CommittedWrites world decisions raises operate store (write :: rest) final

def forgetWrites (facts : PathFacts Declaration) : List (PathWrite Declaration Identity Source) → PathFacts Declaration
  | [] => facts
  | write :: rest => forgetWrites (forgetCheckerOverlaps facts write.cell write.path) rest

omit [DecidableEq Declaration] in
theorem forgetCheckerOverlaps_idempotent (facts : PathFacts Declaration) (cell : CellId) (path : List Selector) :
    forgetCheckerOverlaps (forgetCheckerOverlaps facts cell path) cell path = forgetCheckerOverlaps facts cell path := by
  funext other observed
  simp [forgetCheckerOverlaps]
  split <;> simp_all

omit [DecidableEq Declaration] in
theorem forgetCheckerOverlaps_commute (facts : PathFacts Declaration) (first second : CellId)
    (left right : List Selector) :
    forgetCheckerOverlaps (forgetCheckerOverlaps facts first left) second right =
      forgetCheckerOverlaps (forgetCheckerOverlaps facts second right) first left := by
  funext other observed
  simp only [forgetCheckerOverlaps]
  repeat' split <;> simp_all

omit [DecidableEq Declaration] in
theorem forgetWrites_commute_one (facts : PathFacts Declaration) (writes : List (PathWrite Declaration Identity Source))
    (cell : CellId) (path : List Selector) :
    forgetWrites (forgetCheckerOverlaps facts cell path) writes =
      forgetCheckerOverlaps (forgetWrites facts writes) cell path := by
  induction writes generalizing facts with
  | nil => rfl
  | cons write rest ih =>
    simp only [forgetWrites]
    rw [forgetCheckerOverlaps_commute, ih]

omit [DecidableEq Declaration] in
theorem forgetWrites_stable_member (facts : PathFacts Declaration) (writes : List (PathWrite Declaration Identity Source))
    (write : PathWrite Declaration Identity Source) (present : write ∈ writes) :
    forgetCheckerOverlaps (forgetWrites facts writes) write.cell write.path = forgetWrites facts writes := by
  induction writes generalizing facts with
  | nil => cases present
  | cons head rest ih =>
    rcases List.mem_cons.mp present with same | later
    · subst head
      simp only [forgetWrites]
      rw [← forgetWrites_commute_one, forgetCheckerOverlaps_idempotent]
    · simp only [forgetWrites]
      exact ih _ later

omit [DecidableEq Declaration] in
theorem forget_checker_overlaps_sound (world : World Declaration Identity Source)
    (facts : PathFacts Declaration) (store : Store world) (cell : CellId) (path : List Selector)
    (sound : PathFactsSound world facts store) :
    PathFactsSound world (forgetCheckerOverlaps facts cell path) store := by
  intro other observed type known
  by_cases same : other = cell
  · subst other
    cases apart : disjoint (checkerPath path) observed with
    | false => simp [forgetCheckerOverlaps, apart] at known
    | true => exact sound cell observed type (by simpa [forgetCheckerOverlaps, apart] using known)
  · exact sound other observed type (by simpa [forgetCheckerOverlaps, same] using known)

omit [DecidableEq Declaration] in
theorem forget_writes_sound (world : World Declaration Identity Source)
    (facts : PathFacts Declaration) (store : Store world) (writes : List (PathWrite Declaration Identity Source))
    (sound : PathFactsSound world facts store) : PathFactsSound world (forgetWrites facts writes) store := by
  induction writes generalizing facts with
  | nil => exact sound
  | cons head rest ih => exact ih _ (forget_checker_overlaps_sound world facts store head.cell head.path sound)

theorem committed_writes_preserve_checker_facts (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (facts : PathFacts Declaration) (store next : Store world) (writes : List (PathWrite Declaration Identity Source))
    (sound : PathFactsSound world facts store) (execution : CommittedWrites world decisions raises operate store writes next) :
    PathFactsSound world (forgetWrites facts writes) next := by
  induction execution generalizing facts with
  | nil => exact sound
  | @cons before middle final write rest committed remaining ih =>
    exact ih (forgetCheckerOverlaps facts write.cell write.path)
      (assignment_preserves_checker_facts world decisions raises operate facts before middle write.cell write.path
        write.op write.right sound committed)

theorem preinvalidated_writes_stay_sound (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (facts : PathFacts Declaration) (store next : Store world)
    (planned actual : List (PathWrite Declaration Identity Source))
    (sound : PathFactsSound world facts store)
    (included : ∀ write ∈ actual, ∃ plannedWrite ∈ planned,
      write.cell = plannedWrite.cell ∧ checkerPath write.path = checkerPath plannedWrite.path)
    (execution : CommittedWrites world decisions raises operate store actual next) :
    PathFactsSound world (forgetWrites facts planned) next := by
  have stable : forgetWrites (forgetWrites facts planned) actual = forgetWrites facts planned := by
    clear execution
    induction actual with
    | nil => rfl
    | cons write rest ih =>
      simp only [forgetWrites]
      obtain ⟨plannedWrite, present, sameCell, samePath⟩ := included write (by simp)
      have sameInvalidation : forgetCheckerOverlaps (forgetWrites facts planned) write.cell write.path =
          forgetCheckerOverlaps (forgetWrites facts planned) plannedWrite.cell plannedWrite.path := by
        funext other path
        simp [forgetCheckerOverlaps, sameCell, samePath]
      rw [sameInvalidation, forgetWrites_stable_member facts planned plannedWrite present]
      exact ih (fun other member => included other (List.mem_cons_of_mem _ member))
  have result := committed_writes_preserve_checker_facts world decisions raises operate (forgetWrites facts planned)
    store next actual (forget_writes_sound world facts store planned sound) execution
  rw [stable] at result
  exact result

structure PathFact (Declaration : Type) where
  cell : CellId
  path : FieldPath
  type : ValueType Declaration
  deriving DecidableEq

def PathFactHolds (world : World Declaration Identity Source) (store : Store world)
    (fact : PathFact Declaration) : Prop :=
  ∃ stored value, store fact.cell = some stored ∧ readPath stored.contents.value (selectors fact.path) = some value ∧
    Membership.value world.membership fact.type value

def survivesCheckerWrite (cell : CellId) (written : List Selector) (fact : PathFact Declaration) : Bool :=
  if fact.cell = cell then disjoint (checkerPath written) fact.path else true

theorem checker_write_preserves_fact (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (right : Value Declaration Identity Source) (fact : PathFact Declaration)
    (held : PathFactHolds world store fact) (survives : survivesCheckerWrite cell written fact = true)
    (committed : assignPath world decisions raises operate store cell written op right = .committed next) :
    PathFactHolds world next fact := by
  let facts : PathFacts Declaration := fun other path =>
    if other = fact.cell ∧ path = fact.path then some fact.type else none
  have sound : PathFactsSound world facts store := by
    intro other path type known
    unfold facts at known
    split at known
    · rename_i same
      obtain ⟨rfl, rfl⟩ := same
      cases known
      exact held
    · simp at known
  have preserved := assignment_preserves_checker_facts world decisions raises operate facts store next cell written op right sound committed
  apply preserved fact.cell fact.path fact.type
  by_cases same : fact.cell = cell
  · have apart : disjoint (checkerPath written) fact.path = true := by
      simpa [survivesCheckerWrite, same] using survives
    simp [forgetCheckerOverlaps, facts, same, apart]
  · simp [forgetCheckerOverlaps, facts, same]

theorem write_sequence_preserves_fact (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (writes : List (PathWrite Declaration Identity Source)) (fact : PathFact Declaration)
    (held : PathFactHolds world store fact)
    (survives : ∀ write ∈ writes, survivesCheckerWrite write.cell write.path fact = true)
    (execution : CommittedWrites world decisions raises operate store writes next) : PathFactHolds world next fact := by
  induction execution with
  | nil => exact held
  | @cons before middle final write rest committed remaining ih =>
    have current := checker_write_preserves_fact world decisions raises operate before middle write.cell write.path
      write.op write.right fact held (survives write (by simp)) committed
    exact ih current (fun later present => survives later (List.mem_cons_of_mem _ present))

def stampPathsFor (cell : CellId) (writes : List (PathWrite Declaration Identity Source)) : List FieldPath :=
  writes.filterMap fun write => if write.cell = cell then some (checkerPath write.path) else none

def forgetReportedPath (facts : PathFacts Declaration) (cell : CellId) (written : FieldPath) : PathFacts Declaration :=
  fun other observed => if other = cell then if disjoint written observed then facts other observed else none else facts other observed

def forgetReportedPaths (facts : PathFacts Declaration) (cell : CellId) : List FieldPath → PathFacts Declaration
  | [] => facts
  | path :: rest => forgetReportedPaths (forgetReportedPath facts cell path) cell rest

omit [DecidableEq Declaration] in
theorem forget_reported_paths_retained (facts : PathFacts Declaration) (cell other : CellId)
    (paths : List FieldPath) (observed : FieldPath) (type : ValueType Declaration)
    (retained : forgetReportedPaths facts cell paths other observed = some type) :
    facts other observed = some type ∧ (other = cell → ∀ path ∈ paths, disjoint path observed = true) := by
  induction paths generalizing facts with
  | nil => exact ⟨retained, by simp⟩
  | cons head rest ih =>
    obtain ⟨prior, later⟩ := ih (forgetReportedPath facts cell head) retained
    by_cases same : other = cell
    · cases apart : disjoint head observed with
      | false => simp [forgetReportedPath, same, apart] at prior
      | true =>
        refine ⟨by simpa [forgetReportedPath, same, apart] using prior, ?_⟩
        intro _ path present
        rcases List.mem_cons.mp present with equal | member
        · subst path; exact apart
        · exact later same path member
    · refine ⟨by simpa [forgetReportedPath, same] using prior, ?_⟩
      intro equality
      exact False.elim (same equality)

omit [DecidableEq Declaration] in
theorem forget_reported_paths_keeps_disjoint (facts : PathFacts Declaration) (cell : CellId)
    (paths : List FieldPath) (observed : FieldPath) (type : ValueType Declaration)
    (known : facts cell observed = some type)
    (apart : ∀ path ∈ paths, disjoint path observed = true) :
    forgetReportedPaths facts cell paths cell observed = some type := by
  induction paths generalizing facts with
  | nil => exact known
  | cons head rest ih =>
    have headApart := apart head (by simp)
    have restApart : ∀ path ∈ rest, disjoint path observed = true := by
      intro path present
      exact apart path (List.mem_cons_of_mem _ present)
    apply ih (forgetReportedPath facts cell head)
    · simpa [forgetReportedPath, headApart] using known
    · exact restApart

theorem branch_report_preserves_store_facts (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (writes : List (PathWrite Declaration Identity Source)) (cell : CellId)
    (stamp : BindingStamp) (facts : PathFacts Declaration)
    (floorBound : stamp.floor ≤ stamp.revision) (bound : stamp.revision ≤ maxRevision)
    (sound : PathFactsSound world facts store)
    (execution : CommittedWrites world decisions raises operate store writes next) :
    (stampMutations stamp (stampPathsFor cell writes)).identity = stamp.identity ∧
    ∀ observed type, forgetReportedPaths facts cell
      (stampPathsSince (stampMutations stamp (stampPathsFor cell writes)) stamp) cell observed = some type →
      PathFactHolds world next ⟨cell, observed, type⟩ := by
  refine ⟨stamp_mutations_preserve_identity stamp (stampPathsFor cell writes), ?_⟩
  intro observed type known
  let reported := stampPathsSince (stampMutations stamp (stampPathsFor cell writes)) stamp
  obtain ⟨prior, disjointReported⟩ := forget_reported_paths_retained facts cell cell reported observed type known
  obtain ⟨stored, value, atCell, read, member⟩ := sound cell observed type prior
  let fact : PathFact Declaration := ⟨cell, observed, type⟩
  have held : PathFactHolds world store fact := ⟨stored, value, atCell, read, member⟩
  have coverage := branch_paths_cover_mutations stamp (stampPathsFor cell writes) floorBound bound
  have survive : ∀ write ∈ writes, survivesCheckerWrite write.cell write.path fact = true := by
    intro write present
    by_cases same : write.cell = cell
    · have listed : checkerPath write.path ∈ stampPathsFor cell writes := by
        apply List.mem_filterMap.mpr
        exact ⟨write, present, by simp [same]⟩
      rcases coverage (checkerPath write.path) listed with rootPath | recorded
      · have impossible := disjointReported rfl [] rootPath
        simp [disjoint] at impossible
      · have apart := disjointReported rfl (checkerPath write.path) recorded
        simpa [survivesCheckerWrite, fact, same] using apart
    · simp [survivesCheckerWrite, fact, Ne.symm same]
  exact write_sequence_preserves_fact world decisions raises operate store next writes fact held survive execution

theorem branch_join_preserves_reached_facts (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (writes : List (PathWrite Declaration Identity Source)) (cell : CellId)
    (stamp : BindingStamp) (facts : PathFacts Declaration) (reports : List (List FieldPath))
    (floorBound : stamp.floor ≤ stamp.revision) (bound : stamp.revision ≤ maxRevision)
    (sound : PathFactsSound world facts store)
    (execution : CommittedWrites world decisions raises operate store writes next)
    (reaching : stampPathsSince (stampMutations stamp (stampPathsFor cell writes)) stamp ∈ reports) :
    ∀ observed type, forgetReportedPaths facts cell reports.flatten cell observed = some type →
      PathFactHolds world next ⟨cell, observed, type⟩ := by
  intro observed type known
  obtain ⟨original, apart⟩ := forget_reported_paths_retained facts cell cell reports.flatten observed type known
  have selected : ∀ path ∈ stampPathsSince (stampMutations stamp (stampPathsFor cell writes)) stamp,
      disjoint path observed = true := by
    intro path present
    apply apart rfl path
    exact List.mem_flatten.mpr ⟨_, reaching, present⟩
  have retained := forget_reported_paths_keeps_disjoint facts cell _ observed type original selected
  exact (branch_report_preserves_store_facts world decisions raises operate store next writes cell stamp facts
    floorBound bound sound execution).2 observed type retained

theorem accepted_alias_survives_writes (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (writes : List (PathWrite Declaration Identity Source))
    (fact : PathFact Declaration) (stamp : BindingStamp) (alias : StampedFact)
    (samePath : alias.path = fact.path) (bound : stamp.revision ≤ maxRevision) (prior : alias.revision ≤ stamp.revision)
    (held : PathFactHolds world store fact)
    (accepted : stampAccepts (stampMutations stamp (stampPathsFor fact.cell writes)) alias)
    (execution : CommittedWrites world decisions raises operate store writes next) : PathFactHolds world next fact := by
  have apart := accepted_stamp_survives_only_disjoint_writes stamp alias (stampPathsFor fact.cell writes) bound prior accepted
  apply write_sequence_preserves_fact world decisions raises operate store next writes fact held _ execution
  intro write present
  by_cases same : write.cell = fact.cell
  · have listed : checkerPath write.path ∈ stampPathsFor fact.cell writes := by
      apply List.mem_filterMap.mpr
      exact ⟨write, present, by simp [same]⟩
    have disjointPaths := apart (checkerPath write.path) listed
    simpa [survivesCheckerWrite, same, samePath] using disjointPaths
  · simp [survivesCheckerWrite, Ne.symm same]

section BooleanFacts

variable {Fact : Type} [DecidableEq Fact]

def addMissing : List Fact → List Fact → List Fact
  | facts, [] => facts
  | facts, next :: rest => addMissing (if next ∈ facts then facts else facts ++ [next]) rest

def unionFacts (left right : List Fact) : List Fact :=
  let result := addMissing left right
  if result.length > 128 then [] else result

def intersectFacts (left right : List Fact) : List Fact := left.filter (fun fact => decide (fact ∈ right))

theorem addMissing_member {left right : List Fact} {fact : Fact} (present : fact ∈ addMissing left right) :
    fact ∈ left ∨ fact ∈ right := by
  induction right generalizing left with
  | nil => exact Or.inl present
  | cons next rest ih =>
    simp only [addMissing] at present
    by_cases already : next ∈ left
    · simp only [already, ite_true] at present
      rcases ih present with inLeft | inRest
      · exact Or.inl inLeft
      · exact Or.inr (List.mem_cons_of_mem _ inRest)
    · simp only [already, ite_false] at present
      rcases ih present with inLeft | inRest
      · simp only [List.mem_append, List.mem_singleton] at inLeft
        rcases inLeft with inLeft | same
        · exact Or.inl inLeft
        · exact Or.inr (by simp [same])
      · exact Or.inr (List.mem_cons_of_mem _ inRest)

theorem unionFacts_member {left right : List Fact} {fact : Fact} (present : fact ∈ unionFacts left right) :
    fact ∈ left ∨ fact ∈ right := by
  simp only [unionFacts] at present
  split at present
  · simp at present
  · exact addMissing_member present

theorem intersectFacts_member {left right : List Fact} {fact : Fact} (present : fact ∈ intersectFacts left right) :
    fact ∈ left ∧ fact ∈ right := by
  simpa [intersectFacts] using present

structure Conditions (Fact : Type) where
  whenTrue : List Fact
  whenFalse : List Fact

def negateConditions (conditions : Conditions Fact) : Conditions Fact where
  whenTrue := conditions.whenFalse
  whenFalse := conditions.whenTrue

def andConditions (left right : Conditions Fact) : Conditions Fact where
  whenTrue := unionFacts left.whenTrue right.whenTrue
  whenFalse := intersectFacts left.whenFalse (unionFacts left.whenTrue right.whenFalse)

def orConditions (left right : Conditions Fact) : Conditions Fact where
  whenTrue := intersectFacts left.whenTrue (unionFacts left.whenFalse right.whenTrue)
  whenFalse := unionFacts left.whenFalse right.whenFalse

def ConditionsSound (holds : Fact → Prop) (outcome : Bool) (conditions : Conditions Fact) : Prop :=
  ∀ fact ∈ (if outcome then conditions.whenTrue else conditions.whenFalse), holds fact

omit [DecidableEq Fact] in
theorem negate_conditions_sound (holds : Fact → Prop) (conditions : Conditions Fact) (outcome : Bool)
    (sound : ConditionsSound holds outcome conditions) : ConditionsSound holds (!outcome) (negateConditions conditions) := by
  cases outcome <;> simpa [ConditionsSound, negateConditions] using sound

theorem and_conditions_sound (before after : Fact → Prop) (left right : Conditions Fact)
    (leftOutcome rightOutcome : Bool) (leftSound : ConditionsSound before leftOutcome left)
    (rightSound : leftOutcome = true → ConditionsSound after rightOutcome right)
    (preserved : ∀ fact ∈ left.whenTrue, before fact → after fact) :
    ConditionsSound (if leftOutcome then after else before) (leftOutcome && rightOutcome) (andConditions left right) := by
  cases leftOutcome <;> cases rightOutcome <;>
    simp only [ConditionsSound, andConditions, Bool.false_and, Bool.true_and, ↓reduceIte] at *
  · intro fact present
    exact leftSound fact (intersectFacts_member present).1
  · intro fact present
    exact leftSound fact (intersectFacts_member present).1
  · intro fact present
    obtain ⟨_, combined⟩ := intersectFacts_member present
    rcases unionFacts_member combined with fromLeft | fromRight
    · exact preserved fact fromLeft (leftSound fact fromLeft)
    · exact rightSound trivial fact fromRight
  · intro fact present
    rcases unionFacts_member present with fromLeft | fromRight
    · exact preserved fact fromLeft (leftSound fact fromLeft)
    · exact rightSound trivial fact fromRight

theorem or_conditions_sound (before after : Fact → Prop) (left right : Conditions Fact)
    (leftOutcome rightOutcome : Bool) (leftSound : ConditionsSound before leftOutcome left)
    (rightSound : leftOutcome = false → ConditionsSound after rightOutcome right)
    (preserved : ∀ fact ∈ left.whenFalse, before fact → after fact) :
    ConditionsSound (if leftOutcome then before else after) (leftOutcome || rightOutcome) (orConditions left right) := by
  cases leftOutcome <;> cases rightOutcome <;>
    simp only [ConditionsSound, orConditions, Bool.false_or, Bool.true_or, ↓reduceIte] at *
  · intro fact present
    rcases unionFacts_member present with fromLeft | fromRight
    · exact preserved fact fromLeft (leftSound fact fromLeft)
    · exact rightSound trivial fact fromRight
  · intro fact present
    obtain ⟨_, combined⟩ := intersectFacts_member present
    rcases unionFacts_member combined with fromLeft | fromRight
    · exact preserved fact fromLeft (leftSound fact fromLeft)
    · exact rightSound trivial fact fromRight
  · intro fact present
    exact leftSound fact (intersectFacts_member present).1
  · intro fact present
    exact leftSound fact (intersectFacts_member present).1

def retainConditions (keep : Fact → Bool) (conditions : Conditions Fact) : Conditions Fact where
  whenTrue := conditions.whenTrue.filter keep
  whenFalse := conditions.whenFalse.filter keep

end BooleanFacts

theorem and_after_checker_write (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (rightValue : Value Declaration Identity Source)
    (left right : Conditions (PathFact Declaration)) (rightOutcome : Bool)
    (leftSound : ConditionsSound (PathFactHolds world store) true left)
    (rightSound : ConditionsSound (PathFactHolds world next) rightOutcome right)
    (committed : assignPath world decisions raises operate store cell written op rightValue = .committed next) :
    ConditionsSound (PathFactHolds world next) rightOutcome
      (andConditions (retainConditions (survivesCheckerWrite cell written) left) right) := by
  have before : ConditionsSound (PathFactHolds world store) true
      (retainConditions (survivesCheckerWrite cell written) left) := by
    intro fact present
    exact leftSound fact (List.mem_filter.mp present).1
  have preserved : ∀ fact ∈ (retainConditions (survivesCheckerWrite cell written) left).whenTrue,
      PathFactHolds world store fact → PathFactHolds world next fact := by
    intro fact present held
    exact checker_write_preserves_fact world decisions raises operate store next cell written op rightValue fact held
      (List.mem_filter.mp present).2 committed
  simpa using and_conditions_sound (PathFactHolds world store) (PathFactHolds world next)
    (retainConditions (survivesCheckerWrite cell written) left) right true rightOutcome before
    (fun _ => rightSound) preserved

theorem or_after_checker_write (world : World Declaration Identity Source) (decisions : Decisions world)
    (raises : Raises Declaration Identity Source) (operate : Operate Declaration Identity Source)
    (store next : Store world) (cell : CellId) (written : List Selector)
    (op : Xsh.Syntax.AssignOp) (rightValue : Value Declaration Identity Source)
    (left right : Conditions (PathFact Declaration)) (rightOutcome : Bool)
    (leftSound : ConditionsSound (PathFactHolds world store) false left)
    (rightSound : ConditionsSound (PathFactHolds world next) rightOutcome right)
    (committed : assignPath world decisions raises operate store cell written op rightValue = .committed next) :
    ConditionsSound (PathFactHolds world next) rightOutcome
      (orConditions (retainConditions (survivesCheckerWrite cell written) left) right) := by
  have before : ConditionsSound (PathFactHolds world store) false
      (retainConditions (survivesCheckerWrite cell written) left) := by
    intro fact present
    exact leftSound fact (List.mem_filter.mp present).1
  have preserved : ∀ fact ∈ (retainConditions (survivesCheckerWrite cell written) left).whenFalse,
      PathFactHolds world store fact → PathFactHolds world next fact := by
    intro fact present held
    exact checker_write_preserves_fact world decisions raises operate store next cell written op rightValue fact held
      (List.mem_filter.mp present).2 committed
  simpa using or_conditions_sound (PathFactHolds world store) (PathFactHolds world next)
    (retainConditions (survivesCheckerWrite cell written) left) right false rightOutcome before
    (fun _ => rightSound) preserved

end Xsh.Validation.Core.NarrowPaths
