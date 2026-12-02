import Xsh.Validation.Core.Intro

namespace Xsh.Validation.Core.Format

open Xsh.Validation.RelPath Xsh.Validation.Core.Paths Xsh.Validation.Core.Intro

inductive Part (Expr : Type) where
  | text (bytes : PathBytes)
  | hole (expression : Expr) (spec : Option String)

private inductive Atom where
  | byte (value : UInt8)
  | hole (path : RelPathValue)
  deriving DecidableEq

private def endsHole : List (Part Expr) → Bool
  | [] => true
  | .text bytes :: _ => bytes.head? == some slashByte
  | .hole _ _ :: _ => false

private def atoms (lookup : Expr → Option RelPathValue) : List (Part Expr) → Option (List Atom)
  | [] => some []
  | .text bytes :: rest => (atoms lookup rest).map (bytes.map Atom.byte ++ ·)
  | .hole expr none :: rest => if endsHole rest then do
      let path ← lookup expr
      return .hole path :: (← atoms lookup rest)
    else none
  | .hole _ (some _) :: _ => none

private def bytesOf : List Atom → Option PathBytes
  | [] => some []
  | .byte b :: rest => (bytesOf rest).map (b :: ·)
  | .hole _ :: _ => none

private def component (items : List Atom) : Option Segment :=
  match items with
  | [.hole path] => some (.slot path.val)
  | _ => (bytesOf items).map Segment.text

private def spelling : Atom → PathBytes
  | .byte byte => [byte]
  | .hole path => path.val

private def segmentBytes : Segment → PathBytes
  | .text bytes | .slot bytes => bytes

private theorem bytesOf_exact {items : List Atom} {bytes : PathBytes} (ok : bytesOf items = some bytes) :
    bytes = items.flatMap spelling := by
  induction items generalizing bytes with
  | nil => simpa [bytesOf] using ok.symm
  | cons head rest ih =>
    cases head with
    | hole => simp [bytesOf] at ok
    | byte b =>
      cases sub : bytesOf rest with
      | none => simp [bytesOf, sub] at ok
      | some tail =>
        simp [bytesOf, sub] at ok
        subst bytes
        simp [spelling, ih sub]

private theorem component_exact (items : List Atom) (segment : Segment) (ok : component items = some segment) :
    segmentBytes segment = items.flatMap spelling ∧ SlotsRelative [segment] := by
  unfold component at ok
  split at ok
  · cases ok; simp [segmentBytes, spelling, SlotsRelative, Subtype.property]
  · cases sub : bytesOf items with
    | none => simp [sub] at ok
    | some bytes =>
      simp [sub] at ok
      subst segment
      exact ⟨bytesOf_exact sub, trivial⟩

private theorem join_append (a b : List Component) (ha : a ≠ []) (hb : b ≠ []) :
    join (a ++ b) = join a ++ [slashByte] ++ join b := by
  induction a with
  | nil => contradiction
  | cons h t ih =>
    cases t with
    | nil => cases b <;> simp_all [join, List.intercalate_cons_cons]
    | cons j u =>
      have tail := ih (List.cons_ne_nil j u)
      simpa [join, List.intercalate_cons_cons, List.append_assoc] using congrArg (fun bytes => h ++ [slashByte] ++ bytes) tail

private theorem rendered_components_nonempty (segment : Segment) (rest : List Segment) :
    renderComponents (segment :: rest) ≠ [] := by
  cases segment <;> simp [renderComponents, Xsh.Validation.Core.Preserve.components_ne_nil]

private theorem render_exact : ∀ segments : List Segment,
    render segments = join (segments.map segmentBytes)
  | [] => rfl
  | [.text _] => by simp [render, join, renderComponents, segmentBytes]
  | [.slot _] => by simp [render, renderComponents, join, segmentBytes, components, List.intercalate_splitOn]
  | head :: next :: rest => by
    have tail := render_exact (next :: rest)
    have nonempty := rendered_components_nonempty next rest
    cases head with
    | text bytes =>
      change join ([bytes] ++ renderComponents (next :: rest)) = _
      rw [join_append _ _ (by simp) nonempty]
      simp [render, join] at tail
      simp [join, List.intercalate_cons_cons, segmentBytes, List.append_assoc, tail]
    | slot path =>
      change join (components path ++ renderComponents (next :: rest)) = _
      rw [join_append _ _ (Xsh.Validation.Core.Preserve.components_ne_nil _) nonempty]
      simp [render, join] at tail
      simp [join, components, List.intercalate_splitOn, List.intercalate_cons_cons, segmentBytes, List.append_assoc, tail]

private theorem join_spellings : ∀ parts : List (List Atom),
    join (parts.map (List.flatMap spelling)) = ([Atom.byte slashByte].intercalate parts).flatMap spelling
  | [] => rfl
  | [_] => by simp [join]
  | h :: j :: rest => by
    have tail := join_spellings (j :: rest)
    simpa [join, List.intercalate_cons_cons, spelling, List.append_assoc] using
      congrArg (fun bytes => h.flatMap spelling ++ [slashByte] ++ bytes) tail

private theorem components_exact (parts : List (List Atom)) (segments : List Segment)
    (parsed : parts.mapM component = some segments) :
    segments.map segmentBytes = parts.map (List.flatMap spelling) ∧ SlotsRelative segments := by
  induction parts generalizing segments with
  | nil => simp at parsed; subst segments; exact ⟨rfl, trivial⟩
  | cons head rest ih =>
    cases single : component head <;> cases tail : rest.mapM component <;> simp [single, tail] at parsed
    rename_i entry remaining
    subst segments
    obtain ⟨same, good⟩ := component_exact _ _ single
    obtain ⟨later, relative⟩ := ih _ tail
    exact ⟨by simp [same, later], by cases entry <;> simp_all [SlotsRelative]⟩

def check (lookup : Expr → Option RelPathValue) (parts : List (Part Expr)) : Bool := Id.run do
  let some items := atoms lookup parts | return false
  let some segments := (items.splitOn (.byte slashByte)).mapM component | return false
  return decide (judgeFormat segments)

def renderParts (lookup : Expr → Option RelPathValue) : List (Part Expr) → Option PathBytes
  | [] => some []
  | .text bytes :: rest => (renderParts lookup rest).map (bytes ++ ·)
  | .hole expr none :: rest => do
    let path ← lookup expr
    return path.val ++ (← renderParts lookup rest)
  | .hole _ (some _) :: _ => none

private theorem atom_bytes (lookup : Expr → Option RelPathValue) (parts : List (Part Expr)) (items : List Atom)
    (resolved : atoms lookup parts = some items) : renderParts lookup parts = some (items.flatMap spelling) := by
  induction parts generalizing items with
  | nil => simp [atoms] at resolved; subst items; rfl
  | cons h t ih =>
    cases h with
    | text bytes =>
      cases sub : atoms lookup t with
      | none => simp [atoms, sub] at resolved
      | some next =>
        simp [atoms, sub] at resolved
        subst items
        simp [renderParts, ih next sub, List.flatMap_map, spelling]
    | hole expr spec =>
      cases spec with
      | some _ => simp [atoms] at resolved
      | none =>
        cases boundary : endsHole t with
        | false => simp [atoms, boundary] at resolved
        | true =>
          cases found : lookup expr <;> cases sub : atoms lookup t <;> simp [atoms, boundary, found, sub] at resolved
          subst items
          simp [renderParts, found, ih _ sub, spelling]

private theorem accepted_renders_relative (lookup : Expr → Option RelPathValue) (parts : List (Part Expr))
    (accepted : check lookup parts = true) :
    ∃ bytes, renderParts lookup parts = some bytes ∧ isRelPath bytes := by
  cases resolved : atoms lookup parts with
  | none => simp [check, resolved] at accepted
  | some items =>
    cases parsed : (items.splitOn (.byte slashByte)).mapM component with
    | none => simp [check, resolved, parsed] at accepted
    | some segments =>
      have judged : judgeFormat segments := by simpa [check, resolved, parsed] using accepted
      obtain ⟨same, good⟩ := components_exact _ _ parsed
      have relative := format_literal_relative judged good
      rw [render_exact, same, join_spellings, List.intercalate_splitOn] at relative
      exact ⟨_, atom_bytes lookup parts items resolved, relative⟩

private theorem invalid_suffix (lookup : Expr → Option RelPathValue) (before after : List (Part Expr))
    (bad : atoms lookup after = none) : atoms lookup (before ++ after) = none := by
  induction before with
  | nil => exact bad
  | cons head tail ih =>
    cases head with
    | text bytes => simp [atoms, ih]
    | hole expr spec =>
      cases spec with
      | some _ => rfl
      | none =>
        cases right : endsHole (tail ++ after) <;> cases ok : lookup expr <;> simp [atoms, right, ok, ih]

theorem source_format_introduction (lookup : Expr → Option RelPathValue) :
    (∀ parts, check lookup parts = true → ∃ bytes, renderParts lookup parts = some bytes ∧ isRelPath bytes) ∧
    (∀ before after x y, check lookup (before ++ .hole x none :: .hole y none :: after) = false) ∧
    (∀ before after x spec, check lookup (before ++ .hole x (some spec) :: after) = false) ∧
    (∀ x y first second, lookup x = some first → lookup y = some second →
      check lookup [.hole x none, .text [slashByte], .hole y none] = true ∧
      renderParts lookup [.hole x none, .text [slashByte], .hole y none] = some (first.val ++ [slashByte] ++ second.val)) := by
  refine ⟨accepted_renders_relative lookup, ?_, ?_, ?_⟩
  · intro before after x y
    have bad := invalid_suffix lookup before (.hole x none :: .hole y none :: after) (by simp [atoms, endsHole])
    simp [check, bad]
  · intro before after x spec
    have bad := invalid_suffix lookup before (.hole x (some spec) :: after) rfl
    simp [check, bad]
  · intro x y first second l r
    constructor
    · simp [check, atoms, endsHole, l, r, List.splitOn_cons_eq_ite_modifyHead, component,
        judgeFormat, TextFree, templateComponents, join, List.splitOn_nil]
      decide
    · simp [renderParts, l, r, List.append_assoc]

end Xsh.Validation.Core.Format
